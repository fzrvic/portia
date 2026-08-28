use chrono::{DateTime, Utc};
use sqlx::FromRow;
use uuid::Uuid;

use super::error::DbtRepositoryError;

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct DbtMaterializationRun {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    pub revision_id: Uuid,
    pub model_id: Uuid,
    pub workflow_id: String,
    pub status: String,
    pub relation_name: Option<String>,
    pub target_database_path: Option<String>,
    pub manifest_key: Option<String>,
    pub run_results_key: Option<String>,
    pub logs_key: Option<String>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub artifacts_purged_at: Option<DateTime<Utc>>,
}

#[async_trait::async_trait]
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
    use serde_json::Value;

    use super::{DbtMaterializationRepository, DbtMaterializationRun};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_repository(_: Option<&dyn DbtMaterializationRepository>) {}

        accepts_repository(None);
    }

    #[test]
    fn materialization_run_preserves_its_serialized_contract() {
        let run = DbtMaterializationRun {
            id: "11111111-1111-1111-1111-111111111111".parse().unwrap(),
            workspace_id: "22222222-2222-2222-2222-222222222222".parse().unwrap(),
            project_id: "33333333-3333-3333-3333-333333333333".parse().unwrap(),
            revision_id: "44444444-4444-4444-4444-444444444444".parse().unwrap(),
            model_id: "55555555-5555-5555-5555-555555555555".parse().unwrap(),
            workflow_id: "dbt-materialization-1".to_string(),
            status: "COMPLETED".to_string(),
            relation_name: Some("orders".to_string()),
            target_database_path: None,
            manifest_key: None,
            run_results_key: None,
            logs_key: None,
            error_message: None,
            created_at: Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap(),
            started_at: None,
            completed_at: None,
            artifacts_purged_at: None,
        };

        let value = serde_json::to_value(run).unwrap();
        let object = value.as_object().unwrap();

        assert_eq!(object.len(), 17);
        assert_eq!(
            object.get("id"),
            Some(&Value::String(
                "11111111-1111-1111-1111-111111111111".to_string()
            ))
        );
        assert_eq!(
            object.get("created_at"),
            Some(&Value::String("2026-08-28T12:00:00Z".to_string()))
        );
        assert_eq!(object.get("target_database_path"), Some(&Value::Null));
        assert_eq!(object.get("artifacts_purged_at"), Some(&Value::Null));
    }
}
