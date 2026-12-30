//! Workflow orchestration routing policy and queue validation.

use std::{collections::HashSet, env, fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::temporal::task_identity::DurableTaskKind;

pub const RUST_TASK_QUEUE: &str = "portia-jobs";
pub const PYTHON_TASK_QUEUE: &str = "portia-jobs-py-v1";
pub const DBT_RUNNER_TASK_QUEUE: &str = "portia-dbt-runner";

/// Target orchestrator owning a dispatched workflow outbox row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DispatchOrchestrator {
    Rust,
    Python,
}

impl DispatchOrchestrator {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Python => "python",
        }
    }
}

impl fmt::Display for DispatchOrchestrator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for DispatchOrchestrator {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "rust" => Ok(Self::Rust),
            "python" => Ok(Self::Python),
            other => Err(format!("Unknown dispatch orchestrator: '{other}'")),
        }
    }
}

/// Validated `(orchestrator, task_queue)` destination persisted on each outbox row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowRoute {
    pub orchestrator: DispatchOrchestrator,
    pub task_queue: String,
}

impl WorkflowRoute {
    pub fn rust() -> Self {
        Self {
            orchestrator: DispatchOrchestrator::Rust,
            task_queue: RUST_TASK_QUEUE.to_string(),
        }
    }

    pub fn python_default() -> Self {
        Self {
            orchestrator: DispatchOrchestrator::Python,
            task_queue: PYTHON_TASK_QUEUE.to_string(),
        }
    }

    pub fn python(task_queue: impl Into<String>) -> Result<Self, String> {
        Self::new(DispatchOrchestrator::Python, task_queue)
    }

    pub fn new(
        orchestrator: DispatchOrchestrator,
        task_queue: impl Into<String>,
    ) -> Result<Self, String> {
        let task_queue = task_queue.into();
        let trimmed = task_queue.trim();
        match orchestrator {
            DispatchOrchestrator::Rust => {
                if task_queue != RUST_TASK_QUEUE {
                    return Err(format!(
                        "Rust orchestrator must use task queue '{RUST_TASK_QUEUE}', got '{task_queue}'"
                    ));
                }
            }
            DispatchOrchestrator::Python => {
                if trimmed.is_empty() {
                    return Err("Python task queue cannot be empty".to_string());
                }
                if task_queue != trimmed {
                    return Err(format!(
                        "Python task queue cannot have leading or trailing whitespace: '{task_queue}'"
                    ));
                }
                if task_queue == RUST_TASK_QUEUE || task_queue == DBT_RUNNER_TASK_QUEUE {
                    return Err(format!(
                        "Python orchestrator must not use reserved task queue '{task_queue}'"
                    ));
                }
            }
        }
        Ok(Self {
            orchestrator,
            task_queue,
        })
    }
}

/// Workspace eligibility filter for Python workflow routing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceScope {
    None,
    All,
    Only(HashSet<Uuid>),
}

impl WorkspaceScope {
    pub fn matches(&self, workspace_id: Uuid) -> bool {
        match self {
            Self::None => false,
            Self::All => true,
            Self::Only(ids) => ids.contains(&workspace_id),
        }
    }
}

/// Fail-closed routing policy selecting Rust vs Python orchestration per task kind and workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowRoutingPolicy {
    python_task_queue: String,
    python_task_kinds: HashSet<DurableTaskKind>,
    python_workspaces: WorkspaceScope,
}

impl WorkflowRoutingPolicy {
    pub fn rust_only() -> Self {
        Self {
            python_task_queue: PYTHON_TASK_QUEUE.to_string(),
            python_task_kinds: HashSet::new(),
            python_workspaces: WorkspaceScope::None,
        }
    }

    pub fn with_python_routes(
        python_task_queue: impl Into<String>,
        python_task_kinds: HashSet<DurableTaskKind>,
        python_workspaces: WorkspaceScope,
    ) -> Result<Self, String> {
        let validated = WorkflowRoute::python(python_task_queue)?;
        Ok(Self {
            python_task_queue: validated.task_queue,
            python_task_kinds,
            python_workspaces,
        })
    }

    pub fn from_env() -> Result<Self, String> {
        Self::from_env_map(|key| env::var(key).ok())
    }

    pub fn from_env_map<F: Fn(&str) -> Option<String>>(get: F) -> Result<Self, String> {
        let python_task_queue = get("WORKFLOW_PYTHON_TASK_QUEUE")
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| PYTHON_TASK_QUEUE.to_string());
        let validated = WorkflowRoute::python(python_task_queue)?;

        let python_task_kinds = parse_task_kinds(get("WORKFLOW_PYTHON_TASK_KINDS").as_deref())?;
        let python_workspaces =
            parse_workspace_scope(get("WORKFLOW_PYTHON_WORKSPACE_IDS").as_deref())?;

        Ok(Self {
            python_task_queue: validated.task_queue,
            python_task_kinds,
            python_workspaces,
        })
    }

    pub fn select_route(&self, kind: DurableTaskKind, workspace_id: Uuid) -> WorkflowRoute {
        if self.python_task_kinds.contains(&kind) && self.python_workspaces.matches(workspace_id) {
            WorkflowRoute {
                orchestrator: DispatchOrchestrator::Python,
                task_queue: self.python_task_queue.clone(),
            }
        } else {
            WorkflowRoute::rust()
        }
    }
}

fn all_task_kinds() -> HashSet<DurableTaskKind> {
    [
        DurableTaskKind::KaggleRawImport,
        DurableTaskKind::GoogleDriveRawImport,
        DurableTaskKind::UrlRawImport,
        DurableTaskKind::LakeIngestion,
        DurableTaskKind::DatasetReconciliation,
        DurableTaskKind::QueryExecution,
        DurableTaskKind::WorkspaceLakeRefresh,
        DurableTaskKind::DbtMaterialization,
    ]
    .into_iter()
    .collect()
}

fn parse_task_kinds(raw: Option<&str>) -> Result<HashSet<DurableTaskKind>, String> {
    let Some(raw) = raw else {
        return Ok(HashSet::new());
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(HashSet::new());
    }
    if trimmed == "*" || trimmed.eq_ignore_ascii_case("all") {
        return Ok(all_task_kinds());
    }
    let mut kinds = HashSet::new();
    for entry in trimmed.split(',') {
        let token = entry.trim();
        if token.is_empty() {
            continue;
        }
        let kind: DurableTaskKind = token
            .parse()
            .map_err(|e| format!("Invalid WORKFLOW_PYTHON_TASK_KINDS entry '{token}': {e}"))?;
        kinds.insert(kind);
    }
    Ok(kinds)
}

fn parse_workspace_scope(raw: Option<&str>) -> Result<WorkspaceScope, String> {
    let Some(raw) = raw else {
        return Ok(WorkspaceScope::None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(WorkspaceScope::None);
    }
    if trimmed == "*" || trimmed.eq_ignore_ascii_case("all") {
        return Ok(WorkspaceScope::All);
    }
    let mut ids = HashSet::new();
    for entry in trimmed.split(',') {
        let token = entry.trim();
        if token.is_empty() {
            continue;
        }
        let id = Uuid::parse_str(token)
            .map_err(|e| format!("Invalid WORKFLOW_PYTHON_WORKSPACE_IDS entry '{token}': {e}"))?;
        ids.insert(id);
    }
    if ids.is_empty() {
        Ok(WorkspaceScope::None)
    } else {
        Ok(WorkspaceScope::Only(ids))
    }
}

/// Port for selecting the durable orchestrator and task queue at task acceptance time.
pub trait WorkflowRouter: Send + Sync {
    fn route(&self, kind: DurableTaskKind, workspace_id: Uuid) -> WorkflowRoute;
}

impl WorkflowRouter for WorkflowRoutingPolicy {
    fn route(&self, kind: DurableTaskKind, workspace_id: Uuid) -> WorkflowRoute {
        self.select_route(kind, workspace_id)
    }
}

#[derive(Debug, Clone)]
pub struct StaticWorkflowRouter(WorkflowRoutingPolicy);

impl StaticWorkflowRouter {
    pub fn new(policy: WorkflowRoutingPolicy) -> Self {
        Self(policy)
    }

    pub fn rust_only() -> Self {
        Self(WorkflowRoutingPolicy::rust_only())
    }
}

impl WorkflowRouter for StaticWorkflowRouter {
    fn route(&self, kind: DurableTaskKind, workspace_id: Uuid) -> WorkflowRoute {
        self.0.select_route(kind, workspace_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_from(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn default_policy_routes_everything_to_rust() {
        let policy = WorkflowRoutingPolicy::from_env_map(|_| None).unwrap();
        let ws = Uuid::new_v4();
        for kind in all_task_kinds() {
            assert_eq!(policy.select_route(kind, ws), WorkflowRoute::rust());
        }
    }

    #[test]
    fn kinds_without_workspace_scope_fail_closed_to_rust() {
        let map = env_from(&[("WORKFLOW_PYTHON_TASK_KINDS", "query_execution")]);
        let policy = WorkflowRoutingPolicy::from_env_map(|k| map.get(k).cloned()).unwrap();
        assert_eq!(
            policy.select_route(DurableTaskKind::QueryExecution, Uuid::new_v4()),
            WorkflowRoute::rust()
        );
    }

    #[test]
    fn pilot_policy_routes_only_matching_kind_and_workspace() {
        let pilot_ws = Uuid::new_v4();
        let other_ws = Uuid::new_v4();
        let map = env_from(&[
            ("WORKFLOW_PYTHON_TASK_KINDS", "query_execution"),
            ("WORKFLOW_PYTHON_WORKSPACE_IDS", &pilot_ws.to_string()),
        ]);
        let policy = WorkflowRoutingPolicy::from_env_map(|k| map.get(k).cloned()).unwrap();

        assert_eq!(
            policy.select_route(DurableTaskKind::QueryExecution, pilot_ws),
            WorkflowRoute::python_default()
        );
        assert_eq!(
            policy.select_route(DurableTaskKind::QueryExecution, other_ws),
            WorkflowRoute::rust()
        );
        assert_eq!(
            policy.select_route(DurableTaskKind::LakeIngestion, pilot_ws),
            WorkflowRoute::rust()
        );
    }

    #[test]
    fn wildcard_and_custom_python_queue_are_supported() {
        let map = env_from(&[
            ("WORKFLOW_PYTHON_TASK_QUEUE", "portia-jobs-py-v2"),
            ("WORKFLOW_PYTHON_TASK_KINDS", "*"),
            ("WORKFLOW_PYTHON_WORKSPACE_IDS", "all"),
        ]);
        let policy = WorkflowRoutingPolicy::from_env_map(|k| map.get(k).cloned()).unwrap();
        let route = policy.select_route(DurableTaskKind::UrlRawImport, Uuid::new_v4());
        assert_eq!(route.orchestrator, DispatchOrchestrator::Python);
        assert_eq!(route.task_queue, "portia-jobs-py-v2");
    }

    #[test]
    fn rejects_invalid_routes_queues_kinds_and_workspace_ids() {
        assert!(WorkflowRoute::new(DispatchOrchestrator::Rust, "portia-jobs-py-v1").is_err());
        assert!(WorkflowRoute::new(DispatchOrchestrator::Rust, "").is_err());
        assert!(WorkflowRoute::new(DispatchOrchestrator::Python, RUST_TASK_QUEUE).is_err());
        assert!(WorkflowRoute::new(DispatchOrchestrator::Python, DBT_RUNNER_TASK_QUEUE).is_err());
        assert!(WorkflowRoute::new(DispatchOrchestrator::Python, "   ").is_err());
        assert!(WorkflowRoute::new(DispatchOrchestrator::Python, " portia-jobs-py-v1 ").is_err());

        for bad_queue in [RUST_TASK_QUEUE, DBT_RUNNER_TASK_QUEUE] {
            let map = env_from(&[("WORKFLOW_PYTHON_TASK_QUEUE", bad_queue)]);
            assert!(WorkflowRoutingPolicy::from_env_map(|k| map.get(k).cloned()).is_err());
        }

        let bad_kind = env_from(&[("WORKFLOW_PYTHON_TASK_KINDS", "spark_job")]);
        assert!(WorkflowRoutingPolicy::from_env_map(|k| bad_kind.get(k).cloned()).is_err());

        let bad_ws = env_from(&[("WORKFLOW_PYTHON_WORKSPACE_IDS", "not-a-uuid")]);
        assert!(WorkflowRoutingPolicy::from_env_map(|k| bad_ws.get(k).cloned()).is_err());
    }
}
