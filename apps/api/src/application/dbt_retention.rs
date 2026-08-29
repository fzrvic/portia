//! Lifecycle cleanup for non-canonical dbt data.
//!
//! This service deliberately operates through repository and storage ports. It
//! never deletes DuckLake output: materialized Lake tables have their own
//! lifecycle and remain available after an execution artifact expires.

use std::{
    sync::Arc,
    time::{Duration as StdDuration, Instant},
};

use chrono::{DateTime, Duration, Utc};
use tracing::{info, warn};

use crate::application::ports::{
    dbt::{DbtMaterializationRepository, DbtProjectRepository},
    dbt_project_store::DbtProjectStore,
    object_store::ObjectStore,
};

pub const DBT_RETENTION_DAYS: i64 = 7;
const DEFAULT_RETENTION_INTERVAL_SECONDS: u64 = 60 * 60 * 24;

fn artifact_prefix(workspace_id: uuid::Uuid, run_id: uuid::Uuid) -> String {
    format!("dbt/runs/{workspace_id}/{run_id}")
}

#[derive(Debug, Clone, Copy)]
pub struct DbtRetentionPolicy {
    retention: Duration,
}

impl Default for DbtRetentionPolicy {
    fn default() -> Self {
        Self {
            retention: Duration::days(DBT_RETENTION_DAYS),
        }
    }
}

impl DbtRetentionPolicy {
    pub fn cutoff(self, now: DateTime<Utc>) -> DateTime<Utc> {
        now - self.retention
    }
}

/// The cadence is configurable while the approved seven-day retention window
/// remains fixed. Rejecting extremely short intervals avoids accidental storage
/// pressure from a misconfigured production worker.
pub fn retention_interval_from(value: Option<&str>) -> Result<StdDuration, String> {
    let seconds = match value {
        None => DEFAULT_RETENTION_INTERVAL_SECONDS,
        Some(value) => value
            .parse::<u64>()
            .map_err(|_| "DBT_RETENTION_INTERVAL_SECONDS must be a whole number".to_string())?,
    };
    if !(60..=60 * 60 * 24 * 7).contains(&seconds) {
        return Err("DBT_RETENTION_INTERVAL_SECONDS must be between 60 and 604800".to_string());
    }
    Ok(StdDuration::from_secs(seconds))
}

pub fn configured_retention_interval() -> Result<StdDuration, String> {
    retention_interval_from(
        std::env::var("DBT_RETENTION_INTERVAL_SECONDS")
            .ok()
            .as_deref(),
    )
}

#[derive(Debug, Default, Clone, Copy)]
pub struct DbtRetentionSummary {
    pub artifact_candidates: usize,
    pub artifacts_purged: usize,
    pub revision_candidates: usize,
    pub revisions_purged: usize,
    pub failures: usize,
    pub duration_ms: u128,
}

#[derive(Clone)]
pub struct DbtRetentionService {
    materializations: Arc<dyn DbtMaterializationRepository>,
    projects: Arc<dyn DbtProjectRepository>,
    project_store: Arc<dyn DbtProjectStore>,
    object_store: Arc<dyn ObjectStore>,
    policy: DbtRetentionPolicy,
}

impl DbtRetentionService {
    pub fn new(
        materializations: Arc<dyn DbtMaterializationRepository>,
        projects: Arc<dyn DbtProjectRepository>,
        project_store: Arc<dyn DbtProjectStore>,
        object_store: Arc<dyn ObjectStore>,
    ) -> Self {
        Self {
            materializations,
            projects,
            project_store,
            object_store,
            policy: DbtRetentionPolicy::default(),
        }
    }

    /// Deletes expired runner artifacts, superseded revision files, and
    /// abandoned draft payloads. A row is marked only after its object-store
    /// operation succeeds, making retries idempotent and safe after transient
    /// storage failures.
    pub async fn purge_expired(&self, now: DateTime<Utc>) -> Result<DbtRetentionSummary, String> {
        let started = Instant::now();
        let cutoff = self.policy.cutoff(now);
        let runs = self
            .materializations
            .list_expired_artifacts(cutoff)
            .await
            .map_err(|error| error.to_string())?;
        let revisions = self
            .projects
            .list_expired_revision_storage(cutoff)
            .await
            .map_err(|error| error.to_string())?;
        let mut summary = DbtRetentionSummary {
            artifact_candidates: runs.len(),
            revision_candidates: revisions.len(),
            ..Default::default()
        };
        for run in runs {
            let result = async {
                self.object_store
                    .delete_prefix(&artifact_prefix(run.workspace_id, run.id))
                    .await?;
                self.materializations
                    .mark_artifacts_purged(run.id)
                    .await
                    .map_err(|error| error.to_string())
            }
            .await;
            match result {
                Ok(()) => summary.artifacts_purged += 1,
                Err(error) => {
                    summary.failures += 1;
                    warn!(run_id = %run.id, workspace_id = %run.workspace_id, %error, "dbt retention artifact purge failed");
                }
            }
        }
        for revision in revisions {
            let result = async {
                self.project_store
                    .delete_revision(&revision.storage_prefix)
                    .await?;
                self.projects
                    .mark_revision_storage_purged(revision.id)
                    .await
                    .map_err(|error| error.to_string())
            }
            .await;
            match result {
                Ok(()) => summary.revisions_purged += 1,
                Err(error) => {
                    summary.failures += 1;
                    warn!(revision_id = %revision.id, project_id = %revision.project_id, %error, "dbt retention revision purge failed");
                }
            }
        }
        summary.duration_ms = started.elapsed().as_millis();
        info!(
            artifact_candidates = summary.artifact_candidates,
            artifacts_purged = summary.artifacts_purged,
            revision_candidates = summary.revision_candidates,
            revisions_purged = summary.revisions_purged,
            failures = summary.failures,
            duration_ms = summary.duration_ms,
            cutoff = %cutoff,
            "dbt retention cleanup pass completed"
        );
        crate::infrastructure::observability::METRICS.retention(
            "artifact",
            "purged",
            summary.artifacts_purged as u64,
        );
        crate::infrastructure::observability::METRICS.retention(
            "revision",
            "purged",
            summary.revisions_purged as u64,
        );
        crate::infrastructure::observability::METRICS.retention(
            "all",
            "failed",
            summary.failures as u64,
        );
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use async_trait::async_trait;
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{
        artifact_prefix, retention_interval_from, DbtRetentionPolicy, DbtRetentionService,
        DBT_RETENTION_DAYS,
    };
    use crate::application::ports::{
        dbt::{
            DbtMaterializationRepository, DbtMaterializationRun, DbtProject, DbtProjectRepository,
            DbtProjectRevision, DbtRepositoryError,
        },
        dbt_project_store::DbtProjectStore,
        object_store::ObjectStore,
    };

    #[derive(Default)]
    struct FakeObjectStore {
        delete_prefix_calls: AtomicUsize,
    }

    #[async_trait]
    impl ObjectStore for FakeObjectStore {
        async fn get_object(&self, _key: &str) -> Result<Vec<u8>, String> {
            Ok(Vec::new())
        }

        async fn delete_prefix(&self, _prefix: &str) -> Result<(), String> {
            self.delete_prefix_calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        async fn delete(&self, _key: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeProjectStore {
        delete_revision_calls: AtomicUsize,
    }

    #[async_trait]
    impl DbtProjectStore for FakeProjectStore {
        async fn put_model_sql(
            &self,
            _revision_prefix: &str,
            _path: &str,
            _sql: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        async fn get_model_sql(
            &self,
            _revision_prefix: &str,
            _path: &str,
        ) -> Result<String, String> {
            Ok(String::new())
        }
        async fn delete_revision(&self, _storage_prefix: &str) -> Result<(), String> {
            self.delete_revision_calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        async fn delete_project(&self, _project_prefix: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeMaterializationRepo {
        purged_runs: AtomicUsize,
    }

    #[async_trait]
    impl DbtMaterializationRepository for FakeMaterializationRepo {
        async fn create(
            &self,
            _id: Uuid,
            _workspace_id: Uuid,
            _project_id: Uuid,
            _revision_id: Uuid,
            _model_id: Uuid,
            _workflow_id: &str,
        ) -> Result<DbtMaterializationRun, DbtRepositoryError> {
            unimplemented!()
        }
        async fn find(
            &self,
            _workspace_id: Uuid,
            _run_id: Uuid,
        ) -> Result<Option<DbtMaterializationRun>, DbtRepositoryError> {
            Ok(None)
        }
        async fn find_by_id(
            &self,
            _run_id: Uuid,
        ) -> Result<Option<DbtMaterializationRun>, DbtRepositoryError> {
            Ok(None)
        }
        async fn list(
            &self,
            _workspace_id: Uuid,
        ) -> Result<Vec<DbtMaterializationRun>, DbtRepositoryError> {
            Ok(vec![])
        }
        async fn start(
            &self,
            _run_id: Uuid,
        ) -> Result<Option<DbtMaterializationRun>, DbtRepositoryError> {
            Ok(None)
        }
        async fn fail(
            &self,
            _run_id: Uuid,
            _error_message: &str,
        ) -> Result<(), DbtRepositoryError> {
            Ok(())
        }
        async fn cancel(&self, _run_id: Uuid, _reason: &str) -> Result<(), DbtRepositoryError> {
            Ok(())
        }
        async fn complete(
            &self,
            _run_id: Uuid,
            _relation_name: &str,
            _target_database_path: &str,
            _manifest_key: &str,
            _run_results_key: &str,
            _logs_key: &str,
        ) -> Result<(), DbtRepositoryError> {
            Ok(())
        }
        async fn list_expired_artifacts(
            &self,
            _cutoff: chrono::DateTime<Utc>,
        ) -> Result<Vec<DbtMaterializationRun>, DbtRepositoryError> {
            let run = DbtMaterializationRun {
                id: Uuid::new_v4(),
                workspace_id: Uuid::new_v4(),
                project_id: Uuid::new_v4(),
                revision_id: Uuid::new_v4(),
                model_id: Uuid::new_v4(),
                workflow_id: "test-workflow".to_string(),
                status: "COMPLETED".to_string(),
                relation_name: None,
                target_database_path: None,
                manifest_key: None,
                run_results_key: None,
                logs_key: None,
                error_message: None,
                created_at: Utc::now(),
                started_at: None,
                completed_at: None,
                artifacts_purged_at: None,
            };
            Ok(vec![run])
        }
        async fn mark_artifacts_purged(&self, _run_id: Uuid) -> Result<(), DbtRepositoryError> {
            self.purged_runs.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeProjectRepo {
        purged_revisions: AtomicUsize,
    }

    #[async_trait]
    impl DbtProjectRepository for FakeProjectRepo {
        async fn create_project(
            &self,
            _id: Uuid,
            _workspace_id: Uuid,
            _name: &str,
            _description: Option<&str>,
            _storage_prefix: &str,
        ) -> Result<DbtProject, DbtRepositoryError> {
            unimplemented!()
        }
        async fn list_projects(
            &self,
            _workspace_id: Uuid,
        ) -> Result<Vec<DbtProject>, DbtRepositoryError> {
            Ok(vec![])
        }
        async fn find_project(
            &self,
            _workspace_id: Uuid,
            _project_id: Uuid,
        ) -> Result<Option<DbtProject>, DbtRepositoryError> {
            Ok(None)
        }
        async fn update_project(
            &self,
            _workspace_id: Uuid,
            _project_id: Uuid,
            _name: &str,
            _description: Option<&str>,
        ) -> Result<Option<DbtProject>, DbtRepositoryError> {
            Ok(None)
        }
        async fn delete_project(
            &self,
            _workspace_id: Uuid,
            _project_id: Uuid,
        ) -> Result<bool, DbtRepositoryError> {
            Ok(true)
        }
        async fn project_has_active_materialization(
            &self,
            _workspace_id: Uuid,
            _project_id: Uuid,
        ) -> Result<bool, DbtRepositoryError> {
            Ok(false)
        }
        async fn create_model(
            &self,
            _project_id: Uuid,
            _revision_id: Uuid,
            _name: &str,
            _path: &str,
            _lake_table_name: &str,
            _test_definitions: &serde_json::Value,
        ) -> Result<crate::application::ports::dbt::DbtModel, DbtRepositoryError> {
            unimplemented!()
        }
        async fn list_models(
            &self,
            _workspace_id: Uuid,
            _project_id: Uuid,
        ) -> Result<Vec<crate::application::ports::dbt::DbtModel>, DbtRepositoryError> {
            Ok(vec![])
        }
        async fn find_model(
            &self,
            _workspace_id: Uuid,
            _project_id: Uuid,
            _model_id: Uuid,
        ) -> Result<Option<crate::application::ports::dbt::DbtModel>, DbtRepositoryError> {
            Ok(None)
        }
        async fn delete_model(
            &self,
            _workspace_id: Uuid,
            _project_id: Uuid,
            _model_id: Uuid,
        ) -> Result<bool, DbtRepositoryError> {
            Ok(false)
        }
        async fn has_active_materialization(
            &self,
            _workspace_id: Uuid,
            _project_id: Uuid,
            _model_id: Uuid,
        ) -> Result<bool, DbtRepositoryError> {
            Ok(false)
        }
        async fn current_revision(
            &self,
            _project_id: Uuid,
        ) -> Result<Option<DbtProjectRevision>, DbtRepositoryError> {
            Ok(None)
        }
        async fn list_revisions(
            &self,
            _workspace_id: Uuid,
            _project_id: Uuid,
        ) -> Result<Vec<DbtProjectRevision>, DbtRepositoryError> {
            Ok(vec![])
        }
        async fn update_model(
            &self,
            _project_id: Uuid,
            _model_id: Uuid,
            _revision_id: Uuid,
            _name: &str,
            _path: &str,
            _lake_table_name: &str,
            _test_definitions: &serde_json::Value,
        ) -> Result<Option<crate::application::ports::dbt::DbtModel>, DbtRepositoryError> {
            Ok(None)
        }
        async fn create_draft_revision(
            &self,
            _revision_id: Uuid,
            _project_id: Uuid,
            _storage_prefix: &str,
        ) -> Result<DbtProjectRevision, DbtRepositoryError> {
            unimplemented!()
        }
        async fn publish_revision(
            &self,
            _project_id: Uuid,
            _revision_id: Uuid,
        ) -> Result<(), DbtRepositoryError> {
            Ok(())
        }
        async fn move_models_to_revision(
            &self,
            _project_id: Uuid,
            _revision_id: Uuid,
        ) -> Result<(), DbtRepositoryError> {
            Ok(())
        }
        async fn create_and_publish_model(
            &self,
            _project_id: Uuid,
            _revision_id: Uuid,
            _name: &str,
            _path: &str,
            _lake_table_name: &str,
            _test_definitions: &serde_json::Value,
        ) -> Result<crate::application::ports::dbt::DbtModel, DbtRepositoryError> {
            unimplemented!()
        }
        async fn update_and_publish_model(
            &self,
            _project_id: Uuid,
            _model_id: Uuid,
            _revision_id: Uuid,
            _name: &str,
            _path: &str,
            _lake_table_name: &str,
            _test_definitions: &serde_json::Value,
        ) -> Result<Option<crate::application::ports::dbt::DbtModel>, DbtRepositoryError> {
            Ok(None)
        }
        async fn delete_and_publish_model(
            &self,
            _workspace_id: Uuid,
            _project_id: Uuid,
            _model_id: Uuid,
            _revision_id: Uuid,
        ) -> Result<bool, DbtRepositoryError> {
            Ok(true)
        }
        async fn discard_draft_revision(
            &self,
            _project_id: Uuid,
            _revision_id: Uuid,
        ) -> Result<(), DbtRepositoryError> {
            Ok(())
        }
        async fn list_expired_revision_storage(
            &self,
            _cutoff: chrono::DateTime<Utc>,
        ) -> Result<Vec<DbtProjectRevision>, DbtRepositoryError> {
            let revision = DbtProjectRevision {
                id: Uuid::new_v4(),
                project_id: Uuid::new_v4(),
                revision_number: 1,
                storage_prefix: "dbt/projects/rev/1".to_string(),
                status: "PUBLISHED".to_string(),
                created_at: Utc::now(),
                published_at: Some(Utc::now()),
                storage_purged_at: None,
            };
            Ok(vec![revision])
        }
        async fn mark_revision_storage_purged(
            &self,
            _revision_id: Uuid,
        ) -> Result<(), DbtRepositoryError> {
            self.purged_revisions.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[tokio::test]
    async fn purge_expired_operates_cleanly_through_abstract_ports() {
        let object_store = Arc::new(FakeObjectStore::default());
        let project_store = Arc::new(FakeProjectStore::default());
        let materializations = Arc::new(FakeMaterializationRepo::default());
        let projects = Arc::new(FakeProjectRepo::default());

        let service = DbtRetentionService::new(
            materializations.clone(),
            projects.clone(),
            project_store.clone(),
            object_store.clone(),
        );

        let summary = service.purge_expired(Utc::now()).await.unwrap();

        assert_eq!(summary.artifact_candidates, 1);
        assert_eq!(summary.artifacts_purged, 1);
        assert_eq!(summary.revision_candidates, 1);
        assert_eq!(summary.revisions_purged, 1);
        assert_eq!(summary.failures, 0);

        assert_eq!(object_store.delete_prefix_calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            project_store.delete_revision_calls.load(Ordering::SeqCst),
            1
        );
        assert_eq!(materializations.purged_runs.load(Ordering::SeqCst), 1);
        assert_eq!(projects.purged_revisions.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn policy_uses_the_approved_seven_day_retention_window() {
        let now = Utc.with_ymd_and_hms(2026, 8, 19, 12, 0, 0).unwrap();
        assert_eq!(
            DbtRetentionPolicy::default().cutoff(now),
            Utc.with_ymd_and_hms(2026, 8, 12, 12, 0, 0).unwrap()
        );
        assert_eq!(DBT_RETENTION_DAYS, 7);
    }

    #[test]
    fn artifact_prefix_matches_the_runner_layout() {
        let workspace_id = "11111111-1111-1111-1111-111111111111".parse().unwrap();
        let run_id = "22222222-2222-2222-2222-222222222222".parse().unwrap();
        assert_eq!(
            artifact_prefix(workspace_id, run_id),
            "dbt/runs/11111111-1111-1111-1111-111111111111/22222222-2222-2222-2222-222222222222"
        );
    }

    #[test]
    fn retention_schedule_is_configurable_with_safe_bounds() {
        assert_eq!(retention_interval_from(None).unwrap().as_secs(), 86_400);
        assert_eq!(
            retention_interval_from(Some("3600")).unwrap().as_secs(),
            3600
        );
        assert!(retention_interval_from(Some("59")).is_err());
        assert!(retention_interval_from(Some("not-a-number")).is_err());
    }
}
