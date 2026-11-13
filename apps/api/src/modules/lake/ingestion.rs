use std::{collections::HashMap, sync::Arc};

use uuid::Uuid;

use crate::modules::lake::repository::change_outbox::LakeChangeOutboxRepository;
use crate::modules::{
    lake::{
        LakeCatalogManager, LakeChangeEvent, LakeChangeType, LakeJobRepository, LakeProducerType,
        LakeRepository, LakeTableName,
    },
    raw_assets::{RawRepository, RawStorageManager},
};
use crate::shared::temporal::TaskContext;
use crate::shared::workload::LimitedWorkloadService;

pub use crate::shared::temporal::commands::LakeIngestionCommand;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LakeIngestionResult {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub created_tables: usize,
}

#[derive(Clone)]
pub struct LakeIngestionService {
    job_repo: Arc<dyn LakeJobRepository>,
    raw_repo: Arc<dyn RawRepository>,
    raw_storage: Arc<dyn RawStorageManager>,
    catalog: Arc<dyn LakeCatalogManager>,
    lake_repo: Arc<dyn LakeRepository>,
    workload: LimitedWorkloadService,
    lake_change_outbox: Option<Arc<dyn LakeChangeOutboxRepository>>,
}

impl LakeIngestionService {
    pub fn new(
        job_repo: Arc<dyn LakeJobRepository>,
        raw_repo: Arc<dyn RawRepository>,
        raw_storage: Arc<dyn RawStorageManager>,
        catalog: Arc<dyn LakeCatalogManager>,
        lake_repo: Arc<dyn LakeRepository>,
        workload: LimitedWorkloadService,
    ) -> Self {
        Self {
            job_repo,
            raw_repo,
            raw_storage,
            catalog,
            lake_repo,
            workload,
            lake_change_outbox: None,
        }
    }

    pub fn with_outbox(
        job_repo: Arc<dyn LakeJobRepository>,
        raw_repo: Arc<dyn RawRepository>,
        raw_storage: Arc<dyn RawStorageManager>,
        catalog: Arc<dyn LakeCatalogManager>,
        lake_repo: Arc<dyn LakeRepository>,
        workload: LimitedWorkloadService,
        lake_change_outbox: Arc<dyn LakeChangeOutboxRepository>,
    ) -> Self {
        Self {
            job_repo,
            raw_repo,
            raw_storage,
            catalog,
            lake_repo,
            workload,
            lake_change_outbox: Some(lake_change_outbox),
        }
    }

    pub async fn run(
        &self,
        job_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<LakeIngestionResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_inner(job_id, context).await {
            Ok(result) => Ok(result),
            Err(error) => {
                let _ = self.job_repo.fail_lake_import_job(job_id, &error).await;
                Err(error)
            }
        }
    }

    pub async fn run_command(
        &self,
        command: LakeIngestionCommand,
        context: &dyn TaskContext,
    ) -> Result<LakeIngestionResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_command_inner(command.clone(), context).await {
            Ok(result) => Ok(result),
            Err(error) => {
                let _ = self
                    .job_repo
                    .fail_lake_import_job(command.job_id, &error)
                    .await;
                Err(error)
            }
        }
    }

    async fn run_command_inner(
        &self,
        command: LakeIngestionCommand,
        context: &dyn TaskContext,
    ) -> Result<LakeIngestionResult, String> {
        let job_id = command.job_id;
        let workspace_id = command.workspace_id;
        if let Ok(Some(job)) = self.job_repo.find_lake_import_job_by_id(job_id).await {
            if job.status == "COMPLETED" {
                let ids: Vec<Uuid> = serde_json::from_value(job.created_table_ids)
                    .map_err(|error| error.to_string())?;
                return Ok(LakeIngestionResult {
                    job_id,
                    workspace_id: job.workspace_id,
                    created_tables: ids.len(),
                });
            }
        }
        let _ = self.job_repo.start_lake_import_job(job_id).await;

        let files = self
            .raw_repo
            .get_raw_files_by_ids(workspace_id, &command.raw_file_ids)
            .await?;
        if files.len() != command.raw_file_ids.len() {
            return Err("A selected raw file was not found".to_string());
        }

        let mut created = Vec::new();
        for file in files {
            if context.is_cancelled() {
                self.compensate(workspace_id, &created).await;
                return Err("Lake import cancelled".to_string());
            }
            context.heartbeat();
            if let Err(error) = self.raw_storage.hydrate_asset(file.asset_id).await {
                self.compensate(workspace_id, &created).await;
                return Err(error);
            }
            let requested = command
                .table_names
                .get(&file.id)
                .cloned()
                .unwrap_or_else(|| {
                    std::path::Path::new(&file.original_file_name)
                        .file_stem()
                        .and_then(|value| value.to_str())
                        .unwrap_or("table")
                        .to_string()
                });
            let requested = LakeTableName::new(&requested)?;
            let imports = match self
                .catalog
                .import_file(workspace_id, &file, &requested)
                .await
            {
                Ok(imports) => imports,
                Err(error) => {
                    self.compensate(workspace_id, &created).await;
                    return Err(error);
                }
            };
            for imported in imports {
                match self
                    .lake_repo
                    .register_raw_file_table(
                        workspace_id,
                        file.id,
                        imported.name.as_str(),
                        imported.source_relation.as_deref(),
                        imported.row_count(),
                        imported.schema_json(),
                    )
                    .await
                {
                    Ok(record) => {
                        if let Some(outbox) = &self.lake_change_outbox {
                            let _ = outbox
                                .record_event(&LakeChangeEvent::new(
                                    workspace_id,
                                    Some(record.id),
                                    LakeChangeType::Created,
                                    LakeProducerType::RawFile,
                                    Some(file.id),
                                    None,
                                    None,
                                ))
                                .await;
                        }
                        created.push((record.id, imported.name));
                    }
                    Err(error) => {
                        let _ = self.catalog.drop_table(workspace_id, &imported.name).await;
                        self.compensate(workspace_id, &created).await;
                        return Err(error);
                    }
                }
            }
        }
        let ids = created.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        if let Err(error) = self.job_repo.complete_lake_import_job(job_id, &ids).await {
            self.compensate(workspace_id, &created).await;
            return Err(error);
        }
        Ok(LakeIngestionResult {
            job_id,
            workspace_id,
            created_tables: ids.len(),
        })
    }

    async fn run_inner(
        &self,
        job_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<LakeIngestionResult, String> {
        let job = match self.job_repo.start_lake_import_job(job_id).await? {
            Some(job) => job,
            None => self
                .job_repo
                .find_lake_import_job_by_id(job_id)
                .await?
                .ok_or_else(|| "Lake import job not found".to_string())?,
        };
        if job.status == "COMPLETED" {
            let ids: Vec<Uuid> =
                serde_json::from_value(job.created_table_ids).map_err(|error| error.to_string())?;
            return Ok(LakeIngestionResult {
                job_id,
                workspace_id: job.workspace_id,
                created_tables: ids.len(),
            });
        }

        let raw_file_ids: Vec<Uuid> =
            serde_json::from_value(job.raw_file_ids).map_err(|error| error.to_string())?;
        let names: HashMap<Uuid, String> =
            serde_json::from_value(job.table_names).map_err(|error| error.to_string())?;
        let files = self
            .raw_repo
            .get_raw_files_by_ids(job.workspace_id, &raw_file_ids)
            .await?;
        if files.len() != raw_file_ids.len() {
            return Err("A selected raw file was not found".to_string());
        }

        let mut created = Vec::new();
        for file in files {
            if context.is_cancelled() {
                self.compensate(job.workspace_id, &created).await;
                return Err("Lake import cancelled".to_string());
            }
            context.heartbeat();
            if let Err(error) = self.raw_storage.hydrate_asset(file.asset_id).await {
                self.compensate(job.workspace_id, &created).await;
                return Err(error);
            }
            let requested = names.get(&file.id).cloned().unwrap_or_else(|| {
                std::path::Path::new(&file.original_file_name)
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .unwrap_or("table")
                    .to_string()
            });
            let requested = LakeTableName::new(&requested)?;
            let imports = match self
                .catalog
                .import_file(job.workspace_id, &file, &requested)
                .await
            {
                Ok(imports) => imports,
                Err(error) => {
                    self.compensate(job.workspace_id, &created).await;
                    return Err(error);
                }
            };
            for imported in imports {
                match self
                    .lake_repo
                    .register_raw_file_table(
                        job.workspace_id,
                        file.id,
                        imported.name.as_str(),
                        imported.source_relation.as_deref(),
                        imported.row_count(),
                        imported.schema_json(),
                    )
                    .await
                {
                    Ok(record) => {
                        if let Some(outbox) = &self.lake_change_outbox {
                            let _ = outbox
                                .record_event(&LakeChangeEvent::new(
                                    job.workspace_id,
                                    Some(record.id),
                                    LakeChangeType::Created,
                                    LakeProducerType::RawFile,
                                    Some(file.id),
                                    None,
                                    None,
                                ))
                                .await;
                        }
                        created.push((record.id, imported.name));
                    }
                    Err(error) => {
                        let _ = self
                            .catalog
                            .drop_table(job.workspace_id, &imported.name)
                            .await;
                        self.compensate(job.workspace_id, &created).await;
                        return Err(error);
                    }
                }
            }
        }
        let ids = created.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        if let Err(error) = self.job_repo.complete_lake_import_job(job_id, &ids).await {
            self.compensate(job.workspace_id, &created).await;
            return Err(error);
        }
        Ok(LakeIngestionResult {
            job_id,
            workspace_id: job.workspace_id,
            created_tables: ids.len(),
        })
    }

    async fn compensate(&self, workspace_id: Uuid, created: &[(Uuid, LakeTableName)]) {
        for (table_id, name) in created.iter().rev() {
            let _ = self
                .lake_repo
                .delete_lake_table(workspace_id, *table_id)
                .await;
            let _ = self.catalog.drop_table(workspace_id, name).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(test)]
    use crate::modules::lake::catalog::MockLakeCatalogManager;
    #[cfg(test)]
    use crate::modules::raw_assets::storage::MockRawStorageManager;
    use crate::modules::{
        lake::{
            model::LakeImportJob as LakeImportJobRecord,
            repository::{MockLakeJobRepository, MockLakeRepository},
        },
        raw_assets::repository::MockRawRepository,
    };
    use crate::shared::temporal::TaskContext;
    use crate::shared::workload::{WorkloadClass, WorkloadLimiter, WorkloadPermit};
    use chrono::Utc;

    struct TestPermit;
    impl WorkloadPermit for TestPermit {}
    struct UnlimitedLimiter;
    #[async_trait::async_trait]
    impl WorkloadLimiter for UnlimitedLimiter {
        async fn acquire(&self, _: WorkloadClass) -> Result<Box<dyn WorkloadPermit>, String> {
            Ok(Box::new(TestPermit))
        }
    }

    struct MockTaskCtx {
        cancelled: bool,
    }
    impl TaskContext for MockTaskCtx {
        fn is_cancelled(&self) -> bool {
            self.cancelled
        }
        fn heartbeat(&self) {}
    }

    #[tokio::test]
    async fn recovers_already_completed_lake_import_job() {
        let job_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let table_id = Uuid::new_v4();
        let job = LakeImportJobRecord {
            id: job_id,
            workspace_id: ws_id,
            workflow_id: format!("lake-import-{job_id}"),
            raw_file_ids: serde_json::json!([Uuid::new_v4()]),
            table_names: serde_json::json!({}),
            created_table_ids: serde_json::json!([table_id]),
            status: "COMPLETED".to_string(),
            error_message: None,
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: Some(Utc::now()),
        };

        let mut job_repo = MockLakeJobRepository::new();
        let j_clone = job.clone();
        job_repo
            .expect_start_lake_import_job()
            .with(mockall::predicate::eq(job_id))
            .returning(move |_| Box::pin(async move { Ok(None) }));
        job_repo
            .expect_find_lake_import_job_by_id()
            .with(mockall::predicate::eq(job_id))
            .returning(move |_| {
                let res = j_clone.clone();
                Box::pin(async move { Ok(Some(res)) })
            });

        let raw_repo = MockRawRepository::new();
        let raw_storage = MockRawStorageManager::new();
        let catalog = MockLakeCatalogManager::new();
        let lake_repo = MockLakeRepository::new();

        let service = LakeIngestionService::new(
            Arc::new(job_repo),
            Arc::new(raw_repo),
            Arc::new(raw_storage),
            Arc::new(catalog),
            Arc::new(lake_repo),
            LimitedWorkloadService::new(Arc::new(UnlimitedLimiter), WorkloadClass::Repository),
        );

        let ctx = MockTaskCtx { cancelled: false };
        let res = service.run(job_id, &ctx).await.unwrap();
        assert_eq!(res.job_id, job_id);
        assert_eq!(res.workspace_id, ws_id);
        assert_eq!(res.created_tables, 1);
    }

    #[test]
    fn lake_ingestion_command_validates_inputs() {
        let job_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();

        let valid = LakeIngestionCommand::new(job_id, ws_id, vec![file_id], HashMap::new());
        assert!(valid.is_ok());

        assert!(
            LakeIngestionCommand::new(Uuid::nil(), ws_id, vec![file_id], HashMap::new()).is_err()
        );
        assert!(
            LakeIngestionCommand::new(job_id, Uuid::nil(), vec![file_id], HashMap::new()).is_err()
        );
        assert!(LakeIngestionCommand::new(job_id, ws_id, vec![], HashMap::new()).is_err());
    }

    #[tokio::test]
    async fn run_command_recovers_completed_job() {
        let job_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        let table_id = Uuid::new_v4();

        let cmd = LakeIngestionCommand::new(job_id, ws_id, vec![file_id], HashMap::new()).unwrap();

        let mut job_repo = MockLakeJobRepository::new();
        job_repo
            .expect_find_lake_import_job_by_id()
            .with(mockall::predicate::eq(job_id))
            .returning(move |_| {
                Box::pin(async move {
                    Ok(Some(LakeImportJobRecord {
                        id: job_id,
                        workspace_id: ws_id,
                        workflow_id: format!("lake-import-{job_id}"),
                        raw_file_ids: serde_json::json!([file_id]),
                        table_names: serde_json::json!({}),
                        created_table_ids: serde_json::json!([table_id]),
                        status: "COMPLETED".to_string(),
                        error_message: None,
                        created_at: Utc::now(),
                        started_at: Some(Utc::now()),
                        completed_at: Some(Utc::now()),
                    }))
                })
            });

        let service = LakeIngestionService::new(
            Arc::new(job_repo),
            Arc::new(MockRawRepository::new()),
            Arc::new(MockRawStorageManager::new()),
            Arc::new(MockLakeCatalogManager::new()),
            Arc::new(MockLakeRepository::new()),
            LimitedWorkloadService::new(Arc::new(UnlimitedLimiter), WorkloadClass::Repository),
        );

        let ctx = MockTaskCtx { cancelled: false };
        let res = service.run_command(cmd, &ctx).await.unwrap();
        assert_eq!(res.job_id, job_id);
        assert_eq!(res.created_tables, 1);
    }
}
