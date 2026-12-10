use super::TaskRepository;
use crate::{
    job_status::JobStatus,
    local_runtime::{
        metadata::Metadata,
        model::{LocalTask, RecoveryMode},
    },
};
use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteTaskRepository {
    metadata: Metadata,
}
impl SqliteTaskRepository {
    pub fn new(metadata: Metadata) -> Self {
        Self { metadata }
    }
}
fn decode<T: serde::de::DeserializeOwned>(row: &Row<'_>, column: &str) -> rusqlite::Result<T> {
    let value: String = row.get(column)?;
    serde_json::from_str(&value).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}
fn uuid(row: &Row<'_>, column: &str) -> rusqlite::Result<Uuid> {
    let value: String = row.get(column)?;
    Uuid::parse_str(&value).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}
fn map(row: &Row<'_>) -> rusqlite::Result<LocalTask> {
    let status: String = row.get("status")?;
    let status = status.parse().map_err(|e: String| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::other(e)),
        )
    })?;
    let result: Option<String> = row.get("result")?;
    let result = result
        .map(|value| serde_json::from_str(&value))
        .transpose()
        .map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?;
    Ok(LocalTask {
        id: uuid(row, "id")?,
        workspace_id: uuid(row, "workspace_id")?,
        kind: row.get("kind")?,
        payload: decode(row, "payload")?,
        status,
        checkpoint: decode(row, "checkpoint")?,
        result,
        error: row.get("error")?,
        attempts: row.get("attempts")?,
        max_attempts: row.get("max_attempts")?,
        cancel_requested: row.get("cancel_requested")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        revision: row.get("revision")?,
    })
}
impl TaskRepository for SqliteTaskRepository {
    fn enqueue(
        &self,
        workspace: Uuid,
        kind: &str,
        payload: serde_json::Value,
        recovery: RecoveryMode,
        max_attempts: u32,
        now: i64,
    ) -> Result<LocalTask, String> {
        LocalTask::validate_kind(kind)?;
        if !(1..=10).contains(&max_attempts) {
            return Err("Task attempts must be between 1 and 10".into());
        }
        let id = Uuid::new_v4();
        let connection = self.metadata.connect()?;
        let inserted = connection.execute("INSERT INTO local_tasks (id,workspace_id,kind,payload,status,recovery_mode,max_attempts,available_at,created_at,updated_at) SELECT ?1,?2,?3,?4,'QUEUED',?5,?6,?7,?7,?7 WHERE EXISTS (SELECT 1 FROM local_workspaces WHERE id=?2 AND state='READY')",
            params![id.to_string(), workspace.to_string(), kind, payload.to_string(), recovery.as_str(), max_attempts, now]).map_err(|e|e.to_string())?;
        if inserted != 1 {
            return Err("Workspace is unavailable or not ready".into());
        }
        self.get(workspace, id)
    }
    fn get(&self, workspace: Uuid, id: Uuid) -> Result<LocalTask, String> {
        self.metadata
            .connect()?
            .query_row(
                "SELECT * FROM local_tasks WHERE workspace_id=?1 AND id=?2",
                params![workspace.to_string(), id.to_string()],
                map,
            )
            .optional()
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Local task not found in this workspace".into())
    }
    fn list(&self, workspace: Uuid) -> Result<Vec<LocalTask>, String> {
        let connection = self.metadata.connect()?;
        let mut statement=connection.prepare("SELECT * FROM local_tasks WHERE workspace_id=?1 ORDER BY created_at DESC, rowid DESC LIMIT 100").map_err(|e|e.to_string())?;
        let result = statement
            .query_map([workspace.to_string()], map)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string());
        result
    }
    fn in_progress(&self, kind: &str) -> Result<Vec<LocalTask>, String> {
        let connection = self.metadata.connect()?;
        let mut statement=connection.prepare("SELECT * FROM local_tasks WHERE kind=?1 AND status='PROCESSING' ORDER BY created_at,id").map_err(|e|e.to_string())?;
        let result = statement
            .query_map([kind], map)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string());
        result
    }
    fn claim(&self, now: i64) -> Result<Option<LocalTask>, String> {
        let mut connection = self.metadata.connect()?;
        let transaction = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let id: Option<String> = transaction.query_row("SELECT task.id FROM local_tasks task JOIN local_workspaces workspace ON workspace.id=task.workspace_id WHERE task.status='QUEUED' AND task.available_at<=?1 AND workspace.state='READY' AND NOT EXISTS(SELECT 1 FROM local_tasks active WHERE active.workspace_id=task.workspace_id AND active.status='PROCESSING') ORDER BY task.created_at, task.rowid LIMIT 1", [now], |row|row.get(0)).optional().map_err(|e|e.to_string())?;
        let Some(id) = id else {
            return Ok(None);
        };
        transaction.execute("UPDATE local_tasks SET status='PROCESSING', attempts=attempts+1, updated_at=?2, revision=revision+1 WHERE id=?1",params![id,now]).map_err(|e|e.to_string())?;
        let task = transaction
            .query_row("SELECT * FROM local_tasks WHERE id=?1", [id], map)
            .map_err(|e| e.to_string())?;
        transaction.commit().map_err(|e| e.to_string())?;
        Ok(Some(task))
    }
    fn checkpoint(&self, id: Uuid, value: serde_json::Value, now: i64) -> Result<(), String> {
        let changed=self.metadata.connect()?.execute("UPDATE local_tasks SET checkpoint=?2, updated_at=?3, revision=revision+1 WHERE id=?1 AND status='PROCESSING'",params![id.to_string(),value.to_string(),now]).map_err(|e|e.to_string())?;
        if changed != 1 {
            return Err("Task is no longer running".into());
        }
        Ok(())
    }
    fn finish(
        &self,
        id: Uuid,
        status: JobStatus,
        result: Option<serde_json::Value>,
        error: Option<&str>,
        cancellation_wins: bool,
        now: i64,
    ) -> Result<(), String> {
        if !status.is_terminal() {
            return Err("Task completion must be terminal".into());
        }
        let changed=self.metadata.connect()?.execute("UPDATE local_tasks SET status=CASE WHEN cancel_requested=1 AND ?6=1 THEN 'CANCELLED' ELSE ?2 END, result=CASE WHEN cancel_requested=1 AND ?6=1 THEN NULL ELSE ?3 END, error=CASE WHEN cancel_requested=1 AND ?6=1 THEN 'Task cancelled' ELSE ?4 END, updated_at=?5, revision=revision+1 WHERE id=?1 AND status='PROCESSING'",params![id.to_string(),status.as_str(),result.map(|value|value.to_string()),error,now,cancellation_wins]).map_err(|e|e.to_string())?;
        if changed != 1 {
            return Err("Task is no longer running".into());
        }
        Ok(())
    }
    fn retry(&self, id: Uuid, error: &str, available_at: i64, now: i64) -> Result<bool, String> {
        let changed=self.metadata.connect()?.execute("UPDATE local_tasks SET status='QUEUED', error=?2, available_at=?3, updated_at=?4, revision=revision+1 WHERE id=?1 AND status='PROCESSING' AND recovery_mode='RETRY_SAFE' AND attempts<max_attempts AND cancel_requested=0",params![id.to_string(),error,available_at,now]).map_err(|e|e.to_string())?;
        Ok(changed == 1)
    }
    fn cancel(&self, workspace: Uuid, id: Uuid, now: i64) -> Result<LocalTask, String> {
        self.metadata.connect()?.execute("UPDATE local_tasks SET cancel_requested=1, status=CASE WHEN status='QUEUED' THEN 'CANCELLED' ELSE status END, error=CASE WHEN status='QUEUED' THEN 'Task cancelled before execution' ELSE error END, updated_at=?3, revision=revision+1 WHERE workspace_id=?1 AND id=?2 AND status IN ('QUEUED','PROCESSING')",params![workspace.to_string(),id.to_string(),now]).map_err(|e|e.to_string())?;
        self.get(workspace, id)
    }
    fn recover(&self, now: i64) -> Result<(), String> {
        self.metadata.connect()?.execute("UPDATE local_tasks SET status=CASE WHEN cancel_requested=1 THEN 'CANCELLED' WHEN recovery_mode='RETRY_SAFE' AND attempts<max_attempts THEN 'QUEUED' ELSE 'FAILED' END, error=CASE WHEN cancel_requested=1 THEN 'Task cancelled during application exit' WHEN recovery_mode='RETRY_SAFE' AND attempts<max_attempts THEN 'Resuming safe task after interruption' ELSE 'Interrupted by application exit; operation was not retried' END, result=NULL, available_at=?1, updated_at=?1, revision=revision+1 WHERE status='PROCESSING'",[now]).map_err(|e|e.to_string())?;
        Ok(())
    }
}
