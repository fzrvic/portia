use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::datasets::materialization::scope::LakeRefreshScope;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceLakeRefreshInput {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub event_ids: Vec<Uuid>,
    pub scope: LakeRefreshScope,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WorkspaceLakeRefreshJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnvironmentLakeRefreshState {
    pub environment_id: Uuid,
    pub environment_name: String,
    pub provider_type: String,
    pub applied_lake_revision: i64,
    pub refresh_job_id: Uuid,
    pub applied_at: DateTime<Utc>,
}
