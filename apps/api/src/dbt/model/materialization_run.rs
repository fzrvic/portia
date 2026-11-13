//! DbtMaterializationRun domain entity representing an execution of a dbt model.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::status::MaterializationStatus;

/// DbtMaterializationRun entity managing execution state and output metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbtMaterializationRun {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    pub revision_id: Uuid,
    pub model_id: Uuid,
    pub workflow_id: String,
    pub status: MaterializationStatus,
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

impl DbtMaterializationRun {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        project_id: Uuid,
        revision_id: Uuid,
        model_id: Uuid,
        workflow_id: impl Into<String>,
        status: MaterializationStatus,
        relation_name: Option<String>,
        target_database_path: Option<String>,
        manifest_key: Option<String>,
        run_results_key: Option<String>,
        logs_key: Option<String>,
        error_message: Option<String>,
        created_at: DateTime<Utc>,
        started_at: Option<DateTime<Utc>>,
        completed_at: Option<DateTime<Utc>>,
        artifacts_purged_at: Option<DateTime<Utc>>,
    ) -> Result<Self, String> {
        let workflow_id = workflow_id.into();
        if workflow_id.trim().is_empty() {
            return Err("Workflow ID cannot be empty".to_string());
        }

        Ok(Self {
            id,
            workspace_id,
            project_id,
            revision_id,
            model_id,
            workflow_id,
            status,
            relation_name,
            target_database_path,
            manifest_key,
            run_results_key,
            logs_key,
            error_message,
            created_at,
            started_at,
            completed_at,
            artifacts_purged_at,
        })
    }

    pub fn start(&mut self, started_at: DateTime<Utc>) -> Result<(), String> {
        if !self.status.can_transition_to(MaterializationStatus::Running) {
            return Err(format!(
                "Cannot transition run from {} to RUNNING",
                self.status
            ));
        }
        self.status = MaterializationStatus::Running;
        self.started_at = Some(started_at);
        Ok(())
    }

    pub fn complete(
        &mut self,
        relation_name: impl Into<String>,
        target_database_path: impl Into<String>,
        manifest_key: impl Into<String>,
        run_results_key: impl Into<String>,
        logs_key: impl Into<String>,
        completed_at: DateTime<Utc>,
    ) -> Result<(), String> {
        if !self
            .status
            .can_transition_to(MaterializationStatus::Completed)
        {
            return Err(format!(
                "Cannot transition run from {} to COMPLETED",
                self.status
            ));
        }
        self.status = MaterializationStatus::Completed;
        self.relation_name = Some(relation_name.into());
        self.target_database_path = Some(target_database_path.into());
        self.manifest_key = Some(manifest_key.into());
        self.run_results_key = Some(run_results_key.into());
        self.logs_key = Some(logs_key.into());
        self.completed_at = Some(completed_at);
        Ok(())
    }

    pub fn fail(
        &mut self,
        error_message: impl Into<String>,
        completed_at: DateTime<Utc>,
    ) -> Result<(), String> {
        if !self.status.can_transition_to(MaterializationStatus::Failed) {
            return Err(format!(
                "Cannot transition run from {} to FAILED",
                self.status
            ));
        }
        self.status = MaterializationStatus::Failed;
        self.error_message = Some(error_message.into());
        self.completed_at = Some(completed_at);
        Ok(())
    }

    pub fn cancel(
        &mut self,
        reason: impl Into<String>,
        completed_at: DateTime<Utc>,
    ) -> Result<(), String> {
        if !self
            .status
            .can_transition_to(MaterializationStatus::Cancelled)
        {
            return Err(format!(
                "Cannot transition run from {} to CANCELLED",
                self.status
            ));
        }
        self.status = MaterializationStatus::Cancelled;
        self.error_message = Some(reason.into());
        self.completed_at = Some(completed_at);
        Ok(())
    }

    pub fn mark_artifacts_purged(&mut self, purged_at: DateTime<Utc>) -> Result<(), String> {
        if !self.status.is_terminal() {
            return Err("Cannot purge artifacts of non-terminal materialization run".to_string());
        }
        self.artifacts_purged_at = Some(purged_at);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn materialization_run_lifecycle_and_transitions() {
        let run_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let proj_id = Uuid::new_v4();
        let rev_id = Uuid::new_v4();
        let model_id = Uuid::new_v4();
        let created_at = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let mut run = DbtMaterializationRun::new(
            run_id,
            ws_id,
            proj_id,
            rev_id,
            model_id,
            "workflow-123",
            MaterializationStatus::Queued,
            None,
            None,
            None,
            None,
            None,
            None,
            created_at,
            None,
            None,
            None,
        )
        .unwrap();

        assert_eq!(run.status, MaterializationStatus::Queued);
        assert!(run.status.is_active());
        assert!(!run.status.is_terminal());

        // Start
        let start_time = Utc.with_ymd_and_hms(2026, 8, 28, 12, 1, 0).unwrap();
        run.start(start_time).unwrap();
        assert_eq!(run.status, MaterializationStatus::Running);
        assert_eq!(run.started_at, Some(start_time));

        // Purge before completion should fail
        assert!(run.mark_artifacts_purged(start_time).is_err());

        // Complete
        let complete_time = Utc.with_ymd_and_hms(2026, 8, 28, 12, 5, 0).unwrap();
        run.complete(
            "orders",
            "/tmp/lake.db",
            "manifest.json",
            "run_results.json",
            "logs.txt",
            complete_time,
        )
        .unwrap();

        assert_eq!(run.status, MaterializationStatus::Completed);
        assert_eq!(run.relation_name.as_deref(), Some("orders"));
        assert!(run.status.is_terminal());

        // Purge after completion should succeed
        assert!(run.mark_artifacts_purged(complete_time).is_ok());
        assert_eq!(run.artifacts_purged_at, Some(complete_time));
    }

    #[test]
    fn handles_failure_and_cancellation_transitions() {
        let created_at = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();
        let mut run = DbtMaterializationRun::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            "workflow-456",
            MaterializationStatus::Queued,
            None,
            None,
            None,
            None,
            None,
            None,
            created_at,
            None,
            None,
            None,
        )
        .unwrap();

        let cancel_time = Utc.with_ymd_and_hms(2026, 8, 28, 12, 2, 0).unwrap();
        run.cancel("User cancelled", cancel_time).unwrap();
        assert_eq!(run.status, MaterializationStatus::Cancelled);
        assert_eq!(run.error_message.as_deref(), Some("User cancelled"));

        // Cannot transition from terminal state
        assert!(run.start(cancel_time).is_err());
    }
}
