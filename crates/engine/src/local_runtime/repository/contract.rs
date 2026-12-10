use crate::{
    job_status::JobStatus,
    local_runtime::model::{LocalTask, RecoveryMode},
};
use uuid::Uuid;

pub trait TaskRepository: Send + Sync {
    fn enqueue(
        &self,
        workspace: Uuid,
        kind: &str,
        payload: serde_json::Value,
        recovery: RecoveryMode,
        max_attempts: u32,
        now: i64,
    ) -> Result<LocalTask, String>;
    fn get(&self, workspace: Uuid, id: Uuid) -> Result<LocalTask, String>;
    fn list(&self, workspace: Uuid) -> Result<Vec<LocalTask>, String>;
    fn in_progress(&self, kind: &str) -> Result<Vec<LocalTask>, String>;
    fn claim(&self, now: i64) -> Result<Option<LocalTask>, String>;
    fn checkpoint(&self, id: Uuid, value: serde_json::Value, now: i64) -> Result<(), String>;
    fn finish(
        &self,
        id: Uuid,
        status: JobStatus,
        result: Option<serde_json::Value>,
        error: Option<&str>,
        cancellation_wins: bool,
        now: i64,
    ) -> Result<(), String>;
    fn retry(&self, id: Uuid, error: &str, available_at: i64, now: i64) -> Result<bool, String>;
    fn cancel(&self, workspace: Uuid, id: Uuid, now: i64) -> Result<LocalTask, String>;
    fn recover(&self, now: i64) -> Result<(), String>;
}
