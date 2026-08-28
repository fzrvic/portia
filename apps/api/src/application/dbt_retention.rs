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

use crate::{
    application::ports::dbt::{DbtMaterializationRepository, DbtProjectRepository},
    application::ports::dbt_project_store::DbtProjectStore,
    infrastructure::storage::object_storage,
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
    policy: DbtRetentionPolicy,
}

impl DbtRetentionService {
    pub fn new(
        materializations: Arc<dyn DbtMaterializationRepository>,
        projects: Arc<dyn DbtProjectRepository>,
        project_store: Arc<dyn DbtProjectStore>,
    ) -> Self {
        Self {
            materializations,
            projects,
            project_store,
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
                object_storage::delete_prefix(&artifact_prefix(run.workspace_id, run.id)).await?;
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
    use chrono::{TimeZone, Utc};

    use super::{artifact_prefix, retention_interval_from, DbtRetentionPolicy, DBT_RETENTION_DAYS};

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
