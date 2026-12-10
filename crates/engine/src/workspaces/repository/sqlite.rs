use super::LocalWorkspaceRepository;
use crate::{
    local_runtime::metadata::Metadata,
    workspaces::model::{LocalWorkspace, LocalWorkspaceState},
};
use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;
#[derive(Clone)]
pub struct SqliteWorkspaceRepository {
    metadata: Metadata,
}
impl SqliteWorkspaceRepository {
    pub fn new(metadata: Metadata) -> Self {
        Self { metadata }
    }
}
fn state(value: &LocalWorkspaceState) -> &'static str {
    match value {
        LocalWorkspaceState::Provisioning => "PROVISIONING",
        LocalWorkspaceState::Ready => "READY",
        LocalWorkspaceState::Failed => "FAILED",
    }
}
fn map(row: &Row<'_>) -> rusqlite::Result<LocalWorkspace> {
    let id: String = row.get("id")?;
    let id = Uuid::parse_str(&id).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })?;
    let value: String = row.get("state")?;
    let state = match value.as_str() {
        "PROVISIONING" => LocalWorkspaceState::Provisioning,
        "READY" => LocalWorkspaceState::Ready,
        _ => LocalWorkspaceState::Failed,
    };
    Ok(LocalWorkspace {
        id,
        name: row.get("name")?,
        state,
        error: row.get("error")?,
        created_at: row.get("created_at")?,
    })
}
impl LocalWorkspaceRepository for SqliteWorkspaceRepository {
    fn insert(&self, workspace: &LocalWorkspace) -> Result<(), String> {
        self.metadata.connect()?.execute("INSERT INTO local_workspaces(id,name,state,error,created_at) VALUES(?1,?2,?3,?4,?5)",params![workspace.id.to_string(),workspace.name,state(&workspace.state),workspace.error,workspace.created_at]).map_err(|e|e.to_string())?;
        Ok(())
    }
    fn list(&self) -> Result<Vec<LocalWorkspace>, String> {
        let connection = self.metadata.connect()?;
        let mut statement = connection
            .prepare("SELECT * FROM local_workspaces ORDER BY created_at,id")
            .map_err(|e| e.to_string())?;
        let result = statement
            .query_map([], map)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string());
        result
    }
    fn get(&self, id: Uuid) -> Result<LocalWorkspace, String> {
        self.metadata
            .connect()?
            .query_row(
                "SELECT * FROM local_workspaces WHERE id=?1",
                [id.to_string()],
                map,
            )
            .optional()
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Local workspace not found".into())
    }
    fn transition(
        &self,
        id: Uuid,
        expected: LocalWorkspaceState,
        target: LocalWorkspaceState,
        error: Option<&str>,
    ) -> Result<(), String> {
        if expected != LocalWorkspaceState::Provisioning
            || target == LocalWorkspaceState::Provisioning
        {
            return Err("Invalid workspace lifecycle transition".into());
        }
        let changed = self
            .metadata
            .connect()?
            .execute(
                "UPDATE local_workspaces SET state=?3,error=?4 WHERE id=?1 AND state=?2",
                params![id.to_string(), state(&expected), state(&target), error],
            )
            .map_err(|e| e.to_string())?;
        if changed != 1 {
            return Err("Workspace state changed during provisioning".into());
        }
        Ok(())
    }
    fn recover(&self) -> Result<(), String> {
        self.metadata.connect()?.execute("UPDATE local_workspaces SET state='FAILED',error='Workspace provisioning was interrupted; files were preserved' WHERE state='PROVISIONING'",[]).map_err(|e|e.to_string())?;
        Ok(())
    }
}
