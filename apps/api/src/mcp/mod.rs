mod error;
mod resources;
mod server;
mod tasks;
mod tools;
mod transport;
mod types;

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use rmcp::{handler::server::router::tool::ToolRouter, task_manager::TaskManager};
use uuid::Uuid;

use crate::AppState;

#[derive(Clone)]
pub(super) struct McpServer {
    pub(super) state: Arc<AppState>,
    pub(super) tool_router: ToolRouter<Self>,
    pub(super) tasks: TaskManager,
    pub(super) import_root: Option<PathBuf>,
    pub(super) task_workflows:
        Arc<tokio::sync::RwLock<HashMap<String, (Uuid, Option<Uuid>, String)>>>,
}

impl McpServer {
    pub(super) fn new(state: Arc<AppState>, import_root: Option<PathBuf>) -> Self {
        Self {
            state,
            tool_router: Self::build_tool_router(),
            tasks: TaskManager::new(),
            import_root,
            task_workflows: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
        }
    }
}

pub use transport::router;
