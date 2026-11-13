use std::sync::Arc;

use uuid::Uuid;

use crate::{
    application::ports::{
        dbt::{
            DbtMaterializationRepository, DbtMaterializationRun, DbtModel, DbtProject,
            DbtProjectRepository,
        },
        dbt_project_store::DbtProjectStore,
        task_dispatch::WorkflowDispatchOutboxRepository,
    },
    domain::dbt::{
        validate_project_name, DbtModelMutation, DbtModelMutationResult, ModelDefinition,
    },
    infrastructure::storage::dbt_project_store::{project_prefix, revision_prefix},
};

#[derive(Debug)]
pub enum StartMaterializationError {
    ModelNotFound,
    NoPublishedRevision,
    AlreadyActive(Uuid),
    NotConfigured,
    Other(String),
}

impl std::fmt::Display for StartMaterializationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ModelNotFound => write!(f, "dbt model not found"),
            Self::NoPublishedRevision => write!(f, "dbt model has no published revision"),
            Self::AlreadyActive(id) => write!(
                f,
                "a dbt materialization is already active for this workspace (run {id})"
            ),
            Self::NotConfigured => write!(f, "materialization repository not configured"),
            Self::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for StartMaterializationError {}

#[derive(Clone)]
pub struct DbtProjectApplicationService {
    repo: Arc<dyn DbtProjectRepository>,
    store: Arc<dyn DbtProjectStore>,
    materialization_repo: Option<Arc<dyn DbtMaterializationRepository>>,
    workflow_outbox: Option<Arc<dyn WorkflowDispatchOutboxRepository>>,
}

impl DbtProjectApplicationService {
    pub fn new(repo: Arc<dyn DbtProjectRepository>, store: Arc<dyn DbtProjectStore>) -> Self {
        Self {
            repo,
            store,
            materialization_repo: None,
            workflow_outbox: None,
        }
    }

    pub fn with_materialization(
        mut self,
        materialization_repo: Arc<dyn DbtMaterializationRepository>,
        workflow_outbox: Option<Arc<dyn WorkflowDispatchOutboxRepository>>,
    ) -> Self {
        self.materialization_repo = Some(materialization_repo);
        self.workflow_outbox = workflow_outbox;
        self
    }
    pub async fn create_project(
        &self,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
    ) -> Result<DbtProject, String> {
        let name = validate_project_name(name)?;
        let id = Uuid::new_v4();
        self.repo
            .create_project(
                id,
                workspace_id,
                &name,
                description.as_deref(),
                &project_prefix(workspace_id, id),
            )
            .await
            .map_err(|error| error.to_string())
    }
    pub async fn create_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        definition: ModelDefinition,
    ) -> Result<DbtModel, String> {
        let project = self
            .repo
            .find_project(workspace_id, project_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "dbt project not found".to_string())?;
        let revision = self
            .repo
            .current_revision(project_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "dbt project has no published revision".to_string())?;
        let models = self
            .repo
            .list_models(workspace_id, project_id)
            .await
            .map_err(|error| error.to_string())?;
        let draft_id = Uuid::new_v4();
        let draft_prefix = revision_prefix(workspace_id, project.id, draft_id);
        let test_definitions =
            serde_json::to_value(&definition.tests).expect("validated dbt tests always serialize");
        self.repo
            .create_draft_revision(draft_id, project_id, &draft_prefix)
            .await
            .map_err(|error| error.to_string())?;
        let result = async {
            for model in &models {
                let sql = self
                    .store
                    .get_model_sql(&revision.storage_prefix, &model.path)
                    .await?;
                self.store
                    .put_model_sql(&draft_prefix, &model.path, &sql)
                    .await?;
            }
            self.store
                .put_model_sql(&draft_prefix, &definition.path, &definition.sql)
                .await?;
            let mutation = DbtModelMutation::Create {
                name: definition.name,
                path: definition.path,
                lake_table_name: definition.lake_table_name,
                test_definitions,
            };
            self.repo
                .apply_model_mutation_and_publish_revision(
                    workspace_id,
                    project_id,
                    draft_id,
                    mutation,
                )
                .await
                .map_err(|error| error.to_string())
                .and_then(|res| match res {
                    DbtModelMutationResult::Created(model) => Ok(model),
                    _ => Err("failed to create model".to_string()),
                })
        }
        .await;
        self.cleanup_failed_draft(project_id, draft_id, &draft_prefix, result.is_err())
            .await;
        result
    }
    pub async fn update_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        name: String,
        description: Option<String>,
    ) -> Result<Option<DbtProject>, String> {
        let name = validate_project_name(name)?;
        self.repo
            .update_project(workspace_id, project_id, &name, description.as_deref())
            .await
            .map_err(|error| error.to_string())
    }
    pub async fn delete_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<bool, String> {
        if self
            .repo
            .project_has_active_materialization(workspace_id, project_id)
            .await
            .map_err(|error| error.to_string())?
        {
            return Err(
                "cannot delete a dbt project while a materialization is active".to_string(),
            );
        }
        let deleted = self
            .repo
            .delete_project(workspace_id, project_id)
            .await
            .map_err(|error| error.to_string())?;
        if deleted {
            self.store
                .delete_project(&project_prefix(workspace_id, project_id))
                .await?;
        }
        Ok(deleted)
    }
    pub async fn update_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
        definition: ModelDefinition,
    ) -> Result<Option<DbtModel>, String> {
        let project = self
            .repo
            .find_project(workspace_id, project_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "dbt project not found".to_string())?;
        let revision = self
            .repo
            .current_revision(project_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "dbt project has no published revision".to_string())?;
        let existing = self
            .repo
            .find_model(workspace_id, project_id, model_id)
            .await
            .map_err(|error| error.to_string())?;
        let Some(_) = existing else {
            return Ok(None);
        };
        let models = self
            .repo
            .list_models(workspace_id, project_id)
            .await
            .map_err(|error| error.to_string())?;
        let draft_id = Uuid::new_v4();
        let draft_prefix = revision_prefix(workspace_id, project.id, draft_id);
        let test_definitions =
            serde_json::to_value(&definition.tests).expect("validated dbt tests always serialize");
        self.repo
            .create_draft_revision(draft_id, project_id, &draft_prefix)
            .await
            .map_err(|error| error.to_string())?;
        let result = async {
            for model in &models {
                if model.id == model_id {
                    self.store
                        .put_model_sql(&draft_prefix, &definition.path, &definition.sql)
                        .await?;
                } else {
                    let sql = self
                        .store
                        .get_model_sql(&revision.storage_prefix, &model.path)
                        .await?;
                    self.store
                        .put_model_sql(&draft_prefix, &model.path, &sql)
                        .await?;
                }
            }
            let mutation = DbtModelMutation::Update {
                model_id,
                name: definition.name,
                path: definition.path,
                lake_table_name: definition.lake_table_name,
                test_definitions,
            };
            self.repo
                .apply_model_mutation_and_publish_revision(
                    workspace_id,
                    project_id,
                    draft_id,
                    mutation,
                )
                .await
                .map_err(|error| error.to_string())
                .and_then(|res| match res {
                    DbtModelMutationResult::Updated(opt) => Ok(opt),
                    _ => Err("failed to update model".to_string()),
                })
        }
        .await;
        // A concurrent deletion returns None. Its unused draft is also discarded.
        self.cleanup_failed_draft(
            project_id,
            draft_id,
            &draft_prefix,
            result.as_ref().is_err() || matches!(result.as_ref(), Ok(None)),
        )
        .await;
        result
    }
    pub async fn delete_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<bool, String> {
        let project = self
            .repo
            .find_project(workspace_id, project_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "dbt project not found".to_string())?;
        let revision = self
            .repo
            .current_revision(project_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "dbt project has no published revision".to_string())?;
        let models = self
            .repo
            .list_models(workspace_id, project_id)
            .await
            .map_err(|error| error.to_string())?;
        if !models.iter().any(|model| model.id == model_id) {
            return Ok(false);
        }
        if self
            .repo
            .has_active_materialization(workspace_id, project_id, model_id)
            .await
            .map_err(|error| error.to_string())?
        {
            return Err(
                "cannot delete a dbt model while its materialization is active".to_string(),
            );
        }
        let draft_id = Uuid::new_v4();
        let draft_prefix = revision_prefix(workspace_id, project.id, draft_id);
        self.repo
            .create_draft_revision(draft_id, project_id, &draft_prefix)
            .await
            .map_err(|error| error.to_string())?;
        let result = async {
            for model in models.iter().filter(|model| model.id != model_id) {
                let sql = self
                    .store
                    .get_model_sql(&revision.storage_prefix, &model.path)
                    .await?;
                self.store
                    .put_model_sql(&draft_prefix, &model.path, &sql)
                    .await?;
            }
            let mutation = DbtModelMutation::Delete { model_id };
            self.repo
                .apply_model_mutation_and_publish_revision(
                    workspace_id,
                    project_id,
                    draft_id,
                    mutation,
                )
                .await
                .map_err(|error| error.to_string())
                .and_then(|res| match res {
                    DbtModelMutationResult::Deleted(deleted) => Ok(deleted),
                    _ => Err("failed to delete model".to_string()),
                })
        }
        .await;
        self.cleanup_failed_draft(
            project_id,
            draft_id,
            &draft_prefix,
            result.as_ref().is_err() || matches!(result.as_ref(), Ok(false)),
        )
        .await;
        result
    }

    async fn cleanup_failed_draft(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
        storage_prefix: &str,
        should_cleanup: bool,
    ) {
        if !should_cleanup {
            return;
        }
        if let Err(error) = self.store.delete_revision(storage_prefix).await {
            tracing::warn!(%project_id, %revision_id, %error, "failed to delete unsuccessful dbt draft storage");
            return;
        }
        if let Err(error) = self
            .repo
            .discard_draft_revision(project_id, revision_id)
            .await
        {
            tracing::warn!(%project_id, %revision_id, %error, "failed to discard unsuccessful dbt draft revision");
        }
    }

    pub async fn start_materialization(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<DbtMaterializationRun, StartMaterializationError> {
        let materialization_repo = self
            .materialization_repo
            .as_ref()
            .ok_or(StartMaterializationError::NotConfigured)?;

        let model = self
            .repo
            .find_model(workspace_id, project_id, model_id)
            .await
            .map_err(|e| StartMaterializationError::Other(e.to_string()))?
            .ok_or(StartMaterializationError::ModelNotFound)?;

        let revision_id = model
            .revision_id
            .ok_or(StartMaterializationError::NoPublishedRevision)?;

        let run_id = Uuid::new_v4();
        let workflow_id = format!("dbt-materialization-{run_id}");

        let run = materialization_repo
            .create(
                run_id,
                workspace_id,
                project_id,
                revision_id,
                model_id,
                &workflow_id,
            )
            .await
            .map_err(|e| StartMaterializationError::Other(e.to_string()))?;

        if run.id != run_id {
            return Err(StartMaterializationError::AlreadyActive(run.id));
        }

        if let Some(outbox) = &self.workflow_outbox {
            let command = crate::domain::tasks::DbtMaterializationCommand::new(
                run_id,
                workspace_id,
                project_id,
                model_id,
                revision_id,
            )
            .map_err(StartMaterializationError::Other)?;

            let dispatch_envelope =
                crate::application::ports::task_dispatch::WorkflowDispatchEnvelope::from_command(
                    crate::application::durable_tasks::DurableTaskKind::DbtMaterialization,
                    run_id,
                    workspace_id,
                    workflow_id,
                    &command,
                )
                .map_err(StartMaterializationError::Other)?;

            if let Err(error) = outbox.enqueue(&dispatch_envelope).await {
                let _ = materialization_repo.fail(run_id, &error).await;
                return Err(StartMaterializationError::Other(error));
            }
        }

        Ok(run)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::dbt::MockDbtProjectRepository;
    use crate::application::ports::dbt_project_store::MockDbtProjectStore;
    use crate::domain::dbt::{
        DbtModel, DbtModelMutation, DbtModelMutationResult, DbtProject, DbtProjectName,
        DbtProjectRevision, ModelDefinition, RevisionStatus,
    };

    #[tokio::test]
    async fn create_model_orchestrates_storage_and_mutation_publishing() {
        let mut repo = MockDbtProjectRepository::new();
        let mut store = MockDbtProjectStore::new();

        let ws_id = Uuid::new_v4();
        let proj_id = Uuid::new_v4();
        let rev_id = Uuid::new_v4();
        let now = Utc::now();

        let project = DbtProject::new(
            proj_id,
            ws_id,
            DbtProjectName::new("analytics").unwrap(),
            None,
            Some(rev_id),
            now,
            now,
        );
        let revision = DbtProjectRevision::new(
            rev_id,
            proj_id,
            1,
            "prefix/1",
            RevisionStatus::Published,
            now,
            Some(now),
            None,
        )
        .unwrap();

        repo.expect_find_project()
            .with(mockall::predicate::eq(ws_id), mockall::predicate::eq(proj_id))
            .returning(move |_, _| {
                let project = project.clone();
                Box::pin(async move { Ok(Some(project)) })
            });

        repo.expect_current_revision()
            .with(mockall::predicate::eq(proj_id))
            .returning(move |_| {
                let revision = revision.clone();
                Box::pin(async move { Ok(Some(revision)) })
            });

        repo.expect_list_models()
            .with(mockall::predicate::eq(ws_id), mockall::predicate::eq(proj_id))
            .returning(|_, _| Box::pin(async move { Ok(vec![]) }));

        repo.expect_create_draft_revision()
            .returning(|id, proj, prefix| {
                let prefix = prefix.to_string();
                Box::pin(async move {
                    Ok(DbtProjectRevision::draft(id, proj, 2, prefix, Utc::now()).unwrap())
                })
            });

        store
            .expect_put_model_sql()
            .returning(|_, _, _| Box::pin(async move { Ok(()) }));

        let created_model = DbtModel::new(
            Uuid::new_v4(),
            proj_id,
            Some(rev_id),
            "orders",
            "models/orders.sql",
            "orders",
            true,
            serde_json::json!([]),
            now,
            now,
        )
        .unwrap();

        let created_clone = created_model.clone();
        repo.expect_apply_model_mutation_and_publish_revision()
            .returning(move |_, _, _, mutation| {
                let created_clone = created_clone.clone();
                Box::pin(async move {
                    match mutation {
                        DbtModelMutation::Create { name, .. } => {
                            assert_eq!(name, "orders");
                            Ok(DbtModelMutationResult::Created(created_clone))
                        }
                        _ => panic!("unexpected mutation"),
                    }
                })
            });

        let service = DbtProjectApplicationService::new(Arc::new(repo), Arc::new(store));
        let def = ModelDefinition::validate(
            "orders",
            "models/orders.sql",
            "orders",
            "SELECT 1 as id",
        )
        .unwrap();

        let result = service.create_model(ws_id, proj_id, def).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap().name, "orders");
    }

    #[tokio::test]
    async fn delete_model_handles_blocked_active_materialization() {
        let mut repo = MockDbtProjectRepository::new();
        let store = MockDbtProjectStore::new();

        let ws_id = Uuid::new_v4();
        let proj_id = Uuid::new_v4();
        let rev_id = Uuid::new_v4();
        let model_id = Uuid::new_v4();
        let now = Utc::now();

        let project = DbtProject::new(
            proj_id,
            ws_id,
            DbtProjectName::new("analytics").unwrap(),
            None,
            Some(rev_id),
            now,
            now,
        );
        let revision = DbtProjectRevision::new(
            rev_id,
            proj_id,
            1,
            "prefix/1",
            RevisionStatus::Published,
            now,
            Some(now),
            None,
        )
        .unwrap();

        let existing_model = DbtModel::new(
            model_id,
            proj_id,
            Some(rev_id),
            "orders",
            "models/orders.sql",
            "orders",
            true,
            serde_json::json!([]),
            now,
            now,
        )
        .unwrap();

        repo.expect_find_project()
            .returning(move |_, _| {
                let project = project.clone();
                Box::pin(async move { Ok(Some(project)) })
            });
        repo.expect_current_revision()
            .returning(move |_| {
                let revision = revision.clone();
                Box::pin(async move { Ok(Some(revision)) })
            });
        repo.expect_list_models()
            .returning(move |_, _| {
                let existing_model = existing_model.clone();
                Box::pin(async move { Ok(vec![existing_model]) })
            });
        repo.expect_has_active_materialization()
            .returning(|_, _, _| Box::pin(async move { Ok(true) }));

        let service = DbtProjectApplicationService::new(Arc::new(repo), Arc::new(store));
        let result = service.delete_model(ws_id, proj_id, model_id).await;
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("cannot delete a dbt model while its materialization is active"));
    }
}
