//! Persistent run artifacts use generated paths and fixed filenames only.
use crate::workspaces::provisioning::WorkspaceFiles;
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Manifest,
    RunResults,
    Logs,
    RuntimeLog,
}
impl ArtifactKind {
    fn path(self) -> &'static str {
        match self {
            Self::Manifest => "artifacts/manifest.json",
            Self::RunResults => "artifacts/run_results.json",
            Self::Logs => "artifacts/logs.txt",
            Self::RuntimeLog => "runtime.log",
        }
    }
}
#[derive(Serialize)]
pub struct ArtifactText {
    pub content: String,
    pub truncated: bool,
}
#[derive(Clone)]
pub struct LocalDbtArtifacts {
    files: Arc<WorkspaceFiles>,
}
impl LocalDbtArtifacts {
    pub fn new(files: Arc<WorkspaceFiles>) -> Self {
        Self { files }
    }
    pub fn create(&self, workspace: Uuid, task: Uuid) -> Result<PathBuf, String> {
        let directory = self.parent(workspace)?;
        let path = directory.join(task.to_string());
        std::fs::create_dir(&path).map_err(|e| e.to_string())?;
        Ok(path)
    }
    fn parent(&self, workspace: Uuid) -> Result<PathBuf, String> {
        let mut directory = self.files.workspace_directory(workspace)?;
        for component in ["artifacts", "dbt"] {
            directory = directory.join(component);
            match std::fs::create_dir(&directory) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(e.to_string()),
            };
            if directory.canonicalize().map_err(|e| e.to_string())? != directory {
                return Err("Artifact directory must not be a symbolic link".into());
            }
        }
        Ok(directory)
    }
    pub fn read(
        &self,
        workspace: Uuid,
        task: Uuid,
        kind: ArtifactKind,
    ) -> Result<ArtifactText, String> {
        let directory = self.parent(workspace)?.join(task.to_string());
        if directory.canonicalize().map_err(|e| e.to_string())? != directory {
            return Err("Run directory must not be a symbolic link".into());
        }
        let path = directory.join(kind.path());
        if path.canonicalize().map_err(|e| e.to_string())? != path {
            return Err("Artifact file must not be a symbolic link".into());
        }
        let mut bytes = vec![];
        std::fs::File::open(path)
            .map_err(|e| e.to_string())?
            .take(256 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let truncated = bytes.len() > 256 * 1024;
        bytes.truncate(256 * 1024);
        Ok(ArtifactText {
            content: String::from_utf8_lossy(&bytes).into_owned(),
            truncated,
        })
    }
    pub fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        file.write_all(&serde_json::to_vec(value).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())
    }
}
