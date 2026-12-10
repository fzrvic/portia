//! Desktop composition root. No server credentials, environment variables or global paths.
mod dbt_process;
mod executor;
pub mod request;
use portia_engine::dbt::local::{
    artifacts::LocalDbtArtifacts,
    execution::{LocalDbtExecutor, LocalDbtProcess},
    model::BuildInput,
    repository::{LocalDbtRepository, SqliteDbtRepository},
    service::LocalDbtService,
};
use portia_engine::sql_engine::local_dbt::{DuckDbLocalPromotion, DuckDbLocalSnapshot};
use portia_engine::{
    local_runtime::{
        metadata::{now_millis, Metadata, RuntimeLease},
        model::RecoveryMode,
        repository::{SqliteTaskRepository, TaskRepository},
        runner::LocalRunner,
    },
    workspaces::{
        provisioning::WorkspaceFiles,
        repository::{LocalWorkspaceRepository, SqliteWorkspaceRepository},
        service::LocalWorkspaceService,
    },
};
use request::LocalRequest;
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};

pub struct LocalRuntime {
    workspaces: LocalWorkspaceService,
    tasks: Arc<dyn TaskRepository>,
    runner: LocalRunner,
    dbt: LocalDbtService,
    artifacts: LocalDbtArtifacts,
    datasets: Option<Arc<portia_engine::datasets::local::service::LocalDatasetService>>,
    catalog: Option<Arc<portia_engine::lake::local::service::LocalCatalogService>>,
    // Field order releases the lease only after the worker has stopped.
    _lease: RuntimeLease,
}
impl LocalRuntime {
    pub fn open(root: &Path) -> Result<Self, String> {
        Self::with_process(root, Arc::new(dbt_process::UnavailableDbtProcess))
    }
    pub fn open_with_runtime(root: &Path, executable: std::path::PathBuf) -> Result<Self, String> {
        Self::with_process(
            root,
            Arc::new(dbt_process::BundledDbtProcess::new(
                executable,
                std::time::Duration::from_secs(1500),
            )),
        )
    }
    pub fn with_process(root: &Path, process: Arc<dyn LocalDbtProcess>) -> Result<Self, String> {
        Self::compose(root, process, None)
    }
    pub fn open_with_bundle(
        root: &Path,
        executable: std::path::PathBuf,
        extensions: &Path,
    ) -> Result<Self, String> {
        Self::compose(
            root,
            Arc::new(dbt_process::BundledDbtProcess::new(
                executable,
                std::time::Duration::from_secs(1500),
            )),
            Some(portia_engine::sql_engine::extensions::BundledExtensions::new(extensions)?),
        )
    }
    fn compose(
        root: &Path,
        process: Arc<dyn LocalDbtProcess>,
        extensions: Option<portia_engine::sql_engine::extensions::BundledExtensions>,
    ) -> Result<Self, String> {
        let lease = RuntimeLease::acquire(root)?;
        let base = format!(
            "{}\n{}",
            portia_engine::workspaces::repository::SCHEMA,
            portia_engine::local_runtime::repository::SCHEMA
        );
        let metadata = Metadata::open_versioned(
            root.join("metadata.sqlite"),
            &[
                &base,
                portia_engine::dbt::local::repository::SCHEMA,
                portia_engine::lake::local::repository::SCHEMA,
                portia_engine::datasets::local::repository::SCHEMA,
            ],
        )?;
        let repository = Arc::new(SqliteWorkspaceRepository::new(metadata.clone()));
        repository.recover()?;
        let files = Arc::new(WorkspaceFiles::new(&root.join("workspaces"))?);
        let workspaces = LocalWorkspaceService::new(repository, files.clone());
        let tasks: Arc<dyn TaskRepository> = Arc::new(SqliteTaskRepository::new(metadata.clone()));
        let projects: Arc<dyn LocalDbtRepository> =
            Arc::new(SqliteDbtRepository::new(metadata.clone()));
        let artifacts = LocalDbtArtifacts::new(files.clone());
        let promotion = Arc::new(DuckDbLocalPromotion);
        portia_engine::dbt::local::recovery::reconcile(
            tasks.as_ref(),
            projects.as_ref(),
            &files,
            promotion.as_ref(),
        )?;
        portia_engine::raw_assets::local_import::reconcile(tasks.as_ref(), &files)?;
        let dataset_repository: Arc<
            dyn portia_engine::datasets::local::repository::LocalDatasetRepository,
        > = Arc::new(
            portia_engine::datasets::local::repository::SqliteDatasetRepository::new(
                metadata.clone(),
            ),
        );
        portia_engine::datasets::local::execution::reconcile(
            tasks.as_ref(),
            dataset_repository.as_ref(),
        )?;
        let catalog_repository: Arc<
            dyn portia_engine::lake::local::repository::CatalogRepository,
        > = Arc::new(
            portia_engine::lake::local::repository::SqliteCatalogRepository::new(metadata),
        );
        let datasets = extensions.as_ref().map(|_| {
            Arc::new(
                portia_engine::datasets::local::service::LocalDatasetService::new(
                    dataset_repository.clone(),
                    catalog_repository.clone(),
                    tasks.clone(),
                ),
            )
        });
        let environments = extensions.as_ref().map(|_| {
            Arc::new(
                portia_engine::datasets::local::query::EnvironmentQueryDatabase::new(
                    dataset_repository.clone(),
                    catalog_repository.clone(),
                    files.clone(),
                ),
            )
        });
        let catalog=extensions.map(|extensions|{
            let publisher=Arc::new(portia_engine::sql_engine::local_lake::DuckLakePublisher::new(files.clone(),extensions));
            let materializer=Arc::new(portia_engine::sql_engine::local_materialization::DuckDbEnvironmentMaterializer::new(files.clone(),publisher.clone()));
            Arc::new(portia_engine::lake::local::service::LocalCatalogService::new(catalog_repository,publisher)
                .with_consumer(Arc::new(portia_engine::datasets::local::materialization::DatasetPropagation::new(dataset_repository,materializer))))
        });
        // Rebuild projections from authoritative Lake receipts before admitting mutations.
        if let Some(catalog) = &catalog {
            for workspace in workspaces.list()? {
                if workspace.state == portia_engine::workspaces::model::LocalWorkspaceState::Ready
                {
                    if catalog
                        .reconcile(workspace.id, &Default::default())
                        .is_err()
                    {
                        tasks.enqueue(
                            workspace.id,
                            "reconcile_catalog",
                            json!({}),
                            RecoveryMode::RetrySafe,
                            3,
                            now_millis(),
                        )?;
                    }
                }
            }
        }
        let dbt = LocalDbtService::new(projects.clone(), tasks.clone());
        let dbt_executor = LocalDbtExecutor::new(
            projects,
            files.clone(),
            process,
            promotion,
            Arc::new(DuckDbLocalSnapshot),
        );
        let executor = Arc::new(executor::WorkspaceExecutor::new(
            files,
            dbt_executor,
            datasets.clone(),
            environments
                .map(|e| e as Arc<dyn portia_engine::query_execution::local::LocalQueryDatabase>),
        ));
        let executor: Arc<dyn portia_engine::local_runtime::runner::TaskExecutor> =
            if let Some(catalog) = &catalog {
                Arc::new(
                    portia_engine::lake::local::execution::CatalogPublicationExecutor::new(
                        executor,
                        catalog.clone(),
                        tasks.clone(),
                    ),
                )
            } else {
                executor
            };
        let runner = LocalRunner::start(tasks.clone(), executor)?;
        Ok(Self {
            workspaces,
            tasks,
            runner,
            _lease: lease,
            dbt,
            artifacts,
            catalog,
            datasets,
        })
    }
    pub fn signal(&self) -> portia_engine::local_runtime::runner::RunnerSignal {
        self.runner.signal()
    }
    pub fn stop(&mut self) -> Result<(), String> {
        self.runner.join()
    }
    pub fn dispatch(&self, request: LocalRequest) -> Result<Value, String> {
        self.runner.ensure_running()?;
        match request {
            LocalRequest::ListWorkspaces => {
                serde_json::to_value(self.workspaces.list()?).map_err(|e| e.to_string())
            }
            LocalRequest::CreateWorkspace { name } => {
                let workspace = self.workspaces.create(&name, now_millis())?;
                if self.catalog.is_some() {
                    self.tasks.enqueue(
                        workspace.id,
                        "reconcile_catalog",
                        json!({}),
                        RecoveryMode::RetrySafe,
                        3,
                        now_millis(),
                    )?;
                    self.runner.wake();
                }
                serde_json::to_value(workspace).map_err(|e| e.to_string())
            }
            LocalRequest::GetCatalog { workspace_id } => {
                self.workspaces.require_ready(workspace_id)?;
                serde_json::to_value(
                    self.catalog
                        .as_ref()
                        .ok_or("This runtime has no bundled DuckLake extension")?
                        .status(workspace_id)?,
                )
                .map_err(|e| e.to_string())
            }
            LocalRequest::RefreshCatalog { workspace_id } => {
                self.workspaces.require_ready(workspace_id)?;
                self.catalog
                    .as_ref()
                    .ok_or("This runtime has no bundled DuckLake extension")?
                    .mark_pending(workspace_id)?;
                let task = self.tasks.enqueue(
                    workspace_id,
                    "reconcile_catalog",
                    json!({}),
                    RecoveryMode::RetrySafe,
                    3,
                    now_millis(),
                )?;
                self.runner.wake();
                serde_json::to_value(task).map_err(|e| e.to_string())
            }
            LocalRequest::ListDatasets { workspace_id } => {
                self.workspaces.require_ready(workspace_id)?;
                serde_json::to_value(
                    self.datasets
                        .as_ref()
                        .ok_or("Datasets require the bundled local catalog")?
                        .datasets(workspace_id)?,
                )
                .map_err(|e| e.to_string())
            }
            LocalRequest::ListEnvironments { workspace_id } => {
                self.workspaces.require_ready(workspace_id)?;
                serde_json::to_value(
                    self.datasets
                        .as_ref()
                        .ok_or("Environments require the bundled local catalog")?
                        .environments(workspace_id)?,
                )
                .map_err(|e| e.to_string())
            }
            LocalRequest::ChangeDataset {
                workspace_id,
                change,
            } => {
                self.workspaces.require_ready(workspace_id)?;
                let task = self
                    .datasets
                    .as_ref()
                    .ok_or("Datasets require the bundled local catalog")?
                    .enqueue(workspace_id, change)?;
                self.runner.wake();
                serde_json::to_value(task).map_err(|e| e.to_string())
            }
            LocalRequest::SubmitQuery {
                workspace_id,
                sql,
                environment_id,
            } => {
                self.workspaces.require_ready(workspace_id)?;
                if sql.trim().is_empty() {
                    return Err("SQL text cannot be empty".into());
                }
                if sql.len() > 1_000_000 {
                    return Err("SQL text exceeds the local request limit".into());
                }
                let task = self.tasks.enqueue(
                    workspace_id,
                    "query",
                    json!({"sql":sql,"environment_id":environment_id}),
                    RecoveryMode::RetrySafe,
                    3,
                    now_millis(),
                )?;
                self.runner.wake();
                serde_json::to_value(task).map_err(|e| e.to_string())
            }
            LocalRequest::ImportSqlite {
                workspace_id,
                source,
                table,
            } => {
                self.workspaces.require_ready(workspace_id)?;
                if table.trim().is_empty() {
                    return Err("A source table name is required".into());
                }
                let source = source.canonicalize().map_err(|e| e.to_string())?;
                if !source.is_file() {
                    return Err("SQLite import source must be a file".into());
                }
                let task = self.tasks.enqueue(
                    workspace_id,
                    "sqlite_import",
                    json!({"source":source,"table":table}),
                    RecoveryMode::Interrupt,
                    1,
                    now_millis(),
                )?;
                self.runner.wake();
                serde_json::to_value(task).map_err(|e| e.to_string())
            }
            LocalRequest::ListDbtProjects { workspace_id } => {
                self.workspaces.require_ready(workspace_id)?;
                serde_json::to_value(self.dbt.list_projects(workspace_id)?)
                    .map_err(|e| e.to_string())
            }
            LocalRequest::CreateDbtProject { workspace_id, name } => {
                self.workspaces.require_ready(workspace_id)?;
                serde_json::to_value(self.dbt.create_project(workspace_id, &name)?)
                    .map_err(|e| e.to_string())
            }
            LocalRequest::GetDbtRevision {
                workspace_id,
                project_id,
                revision_id,
            } => {
                self.workspaces.require_ready(workspace_id)?;
                serde_json::to_value(self.dbt.revision(workspace_id, project_id, revision_id)?)
                    .map_err(|e| e.to_string())
            }
            LocalRequest::SaveDbtModel {
                workspace_id,
                project_id,
                expected_revision_id,
                name,
                sql,
                tests,
            } => {
                self.workspaces.require_ready(workspace_id)?;
                serde_json::to_value(self.dbt.save_model(
                    workspace_id,
                    project_id,
                    expected_revision_id,
                    &name,
                    &sql,
                    tests,
                )?)
                .map_err(|e| e.to_string())
            }
            LocalRequest::BuildDbt {
                workspace_id,
                project_id,
                revision_id,
                model_id,
            } => {
                self.workspaces.require_ready(workspace_id)?;
                let task = self.dbt.build(
                    workspace_id,
                    BuildInput {
                        project_id,
                        revision_id,
                        model_id,
                    },
                )?;
                self.runner.wake();
                serde_json::to_value(task).map_err(|e| e.to_string())
            }
            LocalRequest::GetDbtArtifact {
                workspace_id,
                task_id,
                kind,
            } => {
                self.workspaces.require_ready(workspace_id)?;
                let task = self.tasks.get(workspace_id, task_id)?;
                if task.kind != "dbt_build" {
                    return Err("This task has no dbt artifacts".into());
                }
                serde_json::to_value(self.artifacts.read(workspace_id, task_id, kind)?)
                    .map_err(|e| e.to_string())
            }
            LocalRequest::ListTasks { workspace_id } => {
                self.workspaces.require_ready(workspace_id)?;
                serde_json::to_value(self.tasks.list(workspace_id)?).map_err(|e| e.to_string())
            }
            LocalRequest::GetTask {
                workspace_id,
                task_id,
            } => {
                self.workspaces.require_ready(workspace_id)?;
                serde_json::to_value(self.tasks.get(workspace_id, task_id)?)
                    .map_err(|e| e.to_string())
            }
            LocalRequest::CancelTask {
                workspace_id,
                task_id,
            } => {
                self.workspaces.require_ready(workspace_id)?;
                let task = self.tasks.cancel(workspace_id, task_id, now_millis())?;
                self.runner.cancel(task_id);
                serde_json::to_value(task).map_err(|e| e.to_string())
            }
        }
    }
}
