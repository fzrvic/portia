pub fn validate_workspace_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Workspace name cannot be empty".to_string());
    }
    if trimmed.len() > 255 {
        return Err("Workspace name must be 255 characters or shorter".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn slugify_workspace_name(name: &str) -> String {
    name.trim().to_lowercase().replace(' ', "-")
}

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum LocalWorkspaceState {
    Provisioning,
    Ready,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalWorkspace {
    pub id: Uuid,
    pub name: String,
    pub state: LocalWorkspaceState,
    pub error: Option<String>,
    pub created_at: i64,
}
