use std::path::{Path, PathBuf};
use uuid::Uuid;
pub trait WorkspaceProvisioner: Send + Sync {
    fn provision(&self, id: Uuid) -> Result<(), String>;
}
#[derive(Clone)]
pub struct WorkspaceFiles {
    root: PathBuf,
}
impl WorkspaceFiles {
    pub fn new(root: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
        Ok(Self {
            root: root.canonicalize().map_err(|e| e.to_string())?,
        })
    }
    pub fn workspace_directory(&self, id: Uuid) -> Result<PathBuf, String> {
        let directory = self.root.join(id.to_string());
        if directory.canonicalize().map_err(|e| e.to_string())? != directory {
            return Err("Workspace directory must not be a symbolic link".into());
        }
        Ok(directory)
    }
    /// Creates a feature-owned directory beneath a verified workspace path.
    pub fn capability_directory(&self, id: Uuid, name: &str) -> Result<PathBuf, String> {
        if name.is_empty() || !name.bytes().all(|c| c.is_ascii_lowercase() || c == b'_') {
            return Err("Invalid capability directory name".into());
        }
        let path = self.workspace_directory(id)?.join(name);
        std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        if path.canonicalize().map_err(|e| e.to_string())? != path {
            return Err("Capability directory must not be a symbolic link".into());
        }
        Ok(path)
    }
    pub fn environment_database(
        &self,
        workspace: Uuid,
        environment: Uuid,
        create: bool,
    ) -> Result<PathBuf, String> {
        if environment.is_nil() {
            return Err("Environment ID cannot be nil".into());
        }
        let path = self
            .capability_directory(workspace, "environments")?
            .join(format!("{environment}.duckdb"));
        if path.exists() {
            if path.canonicalize().map_err(|e| e.to_string())? != path {
                return Err("Environment database must not be a symbolic link".into());
            }
        } else if !create {
            return Err("Query environment database is missing".into());
        }
        Ok(path)
    }
    pub fn database(&self, id: Uuid) -> Result<PathBuf, String> {
        let path = self.workspace_directory(id)?.join("active.duckdb");
        if path.canonicalize().map_err(|e| e.to_string())? != path {
            return Err("Workspace database must not be a symbolic link".into());
        }
        Ok(path)
    }
}
impl WorkspaceProvisioner for WorkspaceFiles {
    fn provision(&self, id: Uuid) -> Result<(), String> {
        if id.is_nil() {
            return Err("Workspace ID cannot be nil".into());
        }
        let directory = self.root.join(id.to_string());
        std::fs::create_dir(&directory).map_err(|e| e.to_string())?;
        let directory = self.workspace_directory(id)?;
        let connection =
            duckdb::Connection::open(directory.join("active.duckdb")).map_err(|e| e.to_string())?;
        connection
            .execute_batch("CHECKPOINT")
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
