use std::sync::Arc;

use uuid::Uuid;

use crate::{
    application::ports::dbt::{DbtModel, DbtProject, DbtProjectRepository},
    application::ports::dbt_project_store::DbtProjectStore,
    domain::transformation::ModelDefinition,
    infrastructure::storage::dbt_project_store::{project_prefix, revision_prefix},
};

#[derive(Clone)]
pub struct DbtProjectApplicationService {
    repo: Arc<dyn DbtProjectRepository>,
    store: Arc<dyn DbtProjectStore>,
}

impl DbtProjectApplicationService {
    pub fn new(repo: Arc<dyn DbtProjectRepository>, store: Arc<dyn DbtProjectStore>) -> Self {
        Self { repo, store }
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
            self.repo
                .create_and_publish_model(
                    project_id,
                    draft_id,
                    &definition.name,
                    &definition.path,
                    &definition.lake_table_name,
                    &test_definitions,
                )
                .await
                .map_err(|error| error.to_string())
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
            self.repo
                .update_and_publish_model(
                    project_id,
                    model_id,
                    draft_id,
                    &definition.name,
                    &definition.path,
                    &definition.lake_table_name,
                    &test_definitions,
                )
                .await
                .map_err(|error| error.to_string())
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
            self.repo
                .delete_and_publish_model(workspace_id, project_id, model_id, draft_id)
                .await
                .map_err(|error| error.to_string())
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
}

fn validate_project_name(value: String) -> Result<String, String> {
    let value = value.trim().to_string();
    if value.is_empty() || value.len() > 255 {
        Err("dbt project name must be between 1 and 255 characters".to_string())
    } else {
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::validate_project_name;
    #[test]
    fn validates_project_names() {
        assert!(validate_project_name(" ".to_string()).is_err());
        assert!(validate_project_name("analytics".to_string()).is_ok());
    }
}
