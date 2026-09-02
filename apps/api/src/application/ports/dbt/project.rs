use chrono::{DateTime, Utc};
use serde_json::Value;
use uuid::Uuid;

use super::error::DbtRepositoryError;
use crate::domain::dbt::{DbtModel, DbtProject, DbtProjectRevision};

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait DbtProjectRepository: Send + Sync {
    async fn create_project(
        &self,
        project_id: Uuid,
        workspace_id: Uuid,
        name: &str,
        description: Option<&str>,
        storage_prefix: &str,
    ) -> Result<DbtProject, DbtRepositoryError>;
    async fn list_projects(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<DbtProject>, DbtRepositoryError>;
    async fn find_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Option<DbtProject>, DbtRepositoryError>;
    async fn update_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<DbtProject>, DbtRepositoryError>;
    async fn delete_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<bool, DbtRepositoryError>;
    async fn project_has_active_materialization(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<bool, DbtRepositoryError>;
    async fn create_model(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<DbtModel, DbtRepositoryError>;
    async fn list_models(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Vec<DbtModel>, DbtRepositoryError>;
    async fn find_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<Option<DbtModel>, DbtRepositoryError>;
    async fn delete_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<bool, DbtRepositoryError>;
    async fn has_active_materialization(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<bool, DbtRepositoryError>;
    async fn current_revision(
        &self,
        project_id: Uuid,
    ) -> Result<Option<DbtProjectRevision>, DbtRepositoryError>;
    async fn list_revisions(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Vec<DbtProjectRevision>, DbtRepositoryError>;
    async fn update_model(
        &self,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<Option<DbtModel>, DbtRepositoryError>;
    async fn create_draft_revision(
        &self,
        revision_id: Uuid,
        project_id: Uuid,
        storage_prefix: &str,
    ) -> Result<DbtProjectRevision, DbtRepositoryError>;
    async fn publish_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), DbtRepositoryError>;
    async fn move_models_to_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), DbtRepositoryError>;
    /// Applies a model mutation and makes its already-written draft revision current in
    /// one database transaction. This prevents the database from observing a partial
    /// publication when a later query fails.
    async fn create_and_publish_model(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<DbtModel, DbtRepositoryError>;
    async fn update_and_publish_model(
        &self,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<Option<DbtModel>, DbtRepositoryError>;
    async fn delete_and_publish_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
    ) -> Result<bool, DbtRepositoryError>;
    /// Deletes an unreferenced draft revision after its storage copy failed or its
    /// transactional publication was rolled back.
    async fn discard_draft_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), DbtRepositoryError>;
    async fn list_expired_revision_storage(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<DbtProjectRevision>, DbtRepositoryError>;
    async fn mark_revision_storage_purged(
        &self,
        revision_id: Uuid,
    ) -> Result<(), DbtRepositoryError>;
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::DbtProjectRepository;
    use crate::domain::dbt::{
        DbtModel, DbtProject, DbtProjectName, DbtProjectRevision, RevisionStatus,
    };

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_repository(_: Option<&dyn DbtProjectRepository>) {}

        accepts_repository(None);
    }

    #[test]
    fn project_records_preserve_their_field_contracts() {
        let project_id: Uuid = "11111111-1111-1111-1111-111111111111".parse().unwrap();
        let workspace_id: Uuid = "22222222-2222-2222-2222-222222222222".parse().unwrap();
        let revision_id: Uuid = "33333333-3333-3333-3333-333333333333".parse().unwrap();
        let model_id: Uuid = "44444444-4444-4444-4444-444444444444".parse().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let project = DbtProject::new(
            project_id,
            workspace_id,
            DbtProjectName::new("analytics").unwrap(),
            None,
            Some(revision_id),
            now,
            now,
        );
        assert_eq!(project.id, project_id);
        assert_eq!(project.name.as_str(), "analytics");

        let revision = DbtProjectRevision::new(
            revision_id,
            project_id,
            7,
            "dbt/projects/analytics/revisions/7",
            RevisionStatus::Published,
            now,
            Some(now),
            None,
        )
        .unwrap();
        assert_eq!(revision.revision_number, 7);
        assert_eq!(revision.status, RevisionStatus::Published);

        let model = DbtModel::new(
            model_id,
            project_id,
            Some(revision_id),
            "orders",
            "models/orders.sql",
            "orders",
            true,
            serde_json::json!([]),
            now,
            now,
        )
        .unwrap();
        assert_eq!(model.name, "orders");
        assert_eq!(model.path, "models/orders.sql");
        assert!(model.enabled);
    }
}
