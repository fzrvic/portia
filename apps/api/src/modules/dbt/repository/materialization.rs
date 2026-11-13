use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::error::DbtRepositoryError;
use crate::modules::dbt::model::DbtMaterializationRun;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait DbtMaterializationRepository: Send + Sync {
    async fn create(
        &self,
        run_id: Uuid,
        workspace_id: Uuid,
        project_id: Uuid,
        revision_id: Uuid,
        model_id: Uuid,
        workflow_id: &str,
    ) -> Result<DbtMaterializationRun, DbtRepositoryError>;
    async fn find(
        &self,
        workspace_id: Uuid,
        run_id: Uuid,
    ) -> Result<Option<DbtMaterializationRun>, DbtRepositoryError>;
    async fn find_by_id(
        &self,
        run_id: Uuid,
    ) -> Result<Option<DbtMaterializationRun>, DbtRepositoryError>;
    async fn list(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<DbtMaterializationRun>, DbtRepositoryError>;
    async fn start(
        &self,
        run_id: Uuid,
    ) -> Result<Option<DbtMaterializationRun>, DbtRepositoryError>;
    async fn fail(&self, run_id: Uuid, error: &str) -> Result<(), DbtRepositoryError>;
    async fn cancel(&self, run_id: Uuid, reason: &str) -> Result<(), DbtRepositoryError>;
    async fn complete(
        &self,
        run_id: Uuid,
        relation_name: &str,
        target_database_path: &str,
        manifest_key: &str,
        run_results_key: &str,
        logs_key: &str,
    ) -> Result<(), DbtRepositoryError>;
    async fn list_expired_artifacts(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<DbtMaterializationRun>, DbtRepositoryError>;
    async fn mark_artifacts_purged(&self, run_id: Uuid) -> Result<(), DbtRepositoryError>;
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::DbtMaterializationRepository;
    use crate::modules::dbt::model::{DbtMaterializationRun, MaterializationStatus};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_repository(_: Option<&dyn DbtMaterializationRepository>) {}

        accepts_repository(None);
    }

    #[test]
    fn materialization_run_record_preserves_its_fields() {
        let id: Uuid = "11111111-1111-1111-1111-111111111111".parse().unwrap();
        let run = DbtMaterializationRun::new(
            id,
            "22222222-2222-2222-2222-222222222222".parse().unwrap(),
            "33333333-3333-3333-3333-333333333333".parse().unwrap(),
            "44444444-4444-4444-4444-444444444444".parse().unwrap(),
            "55555555-5555-5555-5555-555555555555".parse().unwrap(),
            "dbt-materialization-1",
            MaterializationStatus::Completed,
            Some("orders".to_string()),
            None,
            None,
            None,
            None,
            None,
            Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap(),
            None,
            None,
            None,
        )
        .unwrap();

        assert_eq!(run.id, id);
        assert_eq!(run.status, MaterializationStatus::Completed);
        assert_eq!(run.relation_name.as_deref(), Some("orders"));
    }
}
