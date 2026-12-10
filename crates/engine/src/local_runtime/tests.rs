use super::{
    metadata::Metadata,
    model::RecoveryMode,
    repository::{SqliteTaskRepository, TaskRepository},
};
use crate::{
    job_status::JobStatus,
    workspaces::{
        model::{LocalWorkspace, LocalWorkspaceState},
        provisioning::WorkspaceProvisioner,
        repository::{LocalWorkspaceRepository, SqliteWorkspaceRepository},
        service::LocalWorkspaceService,
    },
};
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;
struct Store {
    root: std::path::PathBuf,
    metadata: Metadata,
    tasks: SqliteTaskRepository,
    workspaces: SqliteWorkspaceRepository,
}
impl Store {
    fn new() -> Self {
        let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
        std::fs::create_dir_all(&root).unwrap();
        let metadata = Metadata::open(
            root.join("metadata.sqlite"),
            1,
            &format!(
                "{}\n{}",
                crate::workspaces::repository::SCHEMA,
                super::repository::SCHEMA
            ),
        )
        .unwrap();
        Self {
            tasks: SqliteTaskRepository::new(metadata.clone()),
            workspaces: SqliteWorkspaceRepository::new(metadata.clone()),
            metadata,
            root,
        }
    }
    fn workspace(&self) -> Uuid {
        let id = Uuid::new_v4();
        self.workspaces
            .insert(&LocalWorkspace {
                id,
                name: "Test".into(),
                state: LocalWorkspaceState::Ready,
                error: None,
                created_at: 0,
            })
            .unwrap();
        id
    }
    fn task(&self, ws: Uuid, mode: RecoveryMode, max: u32) -> super::model::LocalTask {
        self.tasks
            .enqueue(ws, "test", json!({"version":1}), mode, max, 0)
            .unwrap()
    }
}
impl Drop for Store {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}
#[test]
fn recovery_replays_only_safe_work_and_preserves_checkpoints() {
    let store = Store::new();
    let first = store.workspace();
    let second = store.workspace();
    let safe = store.task(first, RecoveryMode::RetrySafe, 2);
    let write = store.task(second, RecoveryMode::Interrupt, 1);
    store.tasks.claim(0).unwrap().unwrap();
    store.tasks.claim(0).unwrap().unwrap();
    store
        .tasks
        .checkpoint(write.id, json!({"phase":"promoting"}), 1)
        .unwrap();
    store.tasks.recover(10).unwrap();
    assert_eq!(
        store.tasks.get(first, safe.id).unwrap().status,
        JobStatus::Queued
    );
    let failed = store.tasks.get(second, write.id).unwrap();
    assert_eq!(failed.status, JobStatus::Failed);
    assert_eq!(failed.checkpoint, json!({"phase":"promoting"}));
    store.tasks.recover(11).unwrap();
    assert_eq!(
        store.tasks.get(second, write.id).unwrap().revision,
        failed.revision
    );
    assert_eq!(store.tasks.claim(11).unwrap().unwrap().attempts, 2);
    store.tasks.recover(12).unwrap();
    assert_eq!(
        store.tasks.get(first, safe.id).unwrap().status,
        JobStatus::Failed
    );
}
#[test]
fn cancellation_is_workspace_scoped_and_terminal_states_are_stable() {
    let store = Store::new();
    let ws = store.workspace();
    let task = store.task(ws, RecoveryMode::RetrySafe, 3);
    assert!(store.tasks.get(Uuid::new_v4(), task.id).is_err());
    assert!(store.tasks.cancel(Uuid::new_v4(), task.id, 1).is_err());
    let cancelled = store.tasks.cancel(ws, task.id, 2).unwrap();
    assert_eq!(cancelled.status, JobStatus::Cancelled);
    assert!(store.tasks.claim(2).unwrap().is_none());
    let terminal = store.tasks.cancel(ws, task.id, 3).unwrap();
    assert_eq!(terminal.revision, cancelled.revision);
    assert!(store.tasks.checkpoint(task.id, json!({}), 4).is_err());
}
#[test]
fn cancellation_wins_read_results_but_cannot_hide_a_committed_write() {
    let store = Store::new();
    let ws = store.workspace();
    let query = store.task(ws, RecoveryMode::RetrySafe, 3);
    store.tasks.claim(0).unwrap().unwrap();
    store.tasks.cancel(ws, query.id, 1).unwrap();
    store
        .tasks
        .finish(
            query.id,
            JobStatus::Completed,
            Some(json!({"answer":42})),
            None,
            true,
            2,
        )
        .unwrap();
    let query = store.tasks.get(ws, query.id).unwrap();
    assert_eq!(query.status, JobStatus::Cancelled);
    assert!(query.result.is_none());
    let write = store.task(ws, RecoveryMode::Interrupt, 1);
    store.tasks.claim(3).unwrap().unwrap();
    store.tasks.cancel(ws, write.id, 4).unwrap();
    store
        .tasks
        .finish(
            write.id,
            JobStatus::Completed,
            Some(json!({"committed":true})),
            None,
            false,
            5,
        )
        .unwrap();
    let write = store.tasks.get(ws, write.id).unwrap();
    assert_eq!(write.status, JobStatus::Completed);
    assert!(write.cancel_requested);
    assert!(write.result.is_some());
    assert!(store
        .tasks
        .finish(write.id, JobStatus::Failed, None, None, true, 6)
        .is_err());
}
#[test]
fn retries_are_durable_bounded_and_forbidden_for_mutations() {
    let store = Store::new();
    let ws = store.workspace();
    let safe = store.task(ws, RecoveryMode::RetrySafe, 2);
    store.tasks.claim(0).unwrap().unwrap();
    assert!(store.tasks.retry(safe.id, "temporary", 100, 1).unwrap());
    let reopened = SqliteTaskRepository::new(store.metadata.clone());
    assert!(reopened.claim(99).unwrap().is_none());
    assert_eq!(reopened.claim(100).unwrap().unwrap().attempts, 2);
    assert!(!reopened.retry(safe.id, "temporary", 200, 101).unwrap());
    reopened
        .finish(
            safe.id,
            JobStatus::Failed,
            None,
            Some("exhausted"),
            true,
            101,
        )
        .unwrap();
    let mutation = store.task(ws, RecoveryMode::Interrupt, 3);
    reopened.claim(102).unwrap().unwrap();
    assert!(!reopened.retry(mutation.id, "temporary", 200, 103).unwrap());
}
#[test]
fn concurrent_claimers_serialize_each_workspace() {
    let store = Store::new();
    let ws = store.workspace();
    store.task(ws, RecoveryMode::RetrySafe, 2);
    store.task(ws, RecoveryMode::RetrySafe, 2);
    let barrier = Arc::new(std::sync::Barrier::new(3));
    let mut threads = vec![];
    for _ in 0..2 {
        let repository = store.tasks.clone();
        let barrier = barrier.clone();
        threads.push(std::thread::spawn(move || {
            barrier.wait();
            repository.claim(0).unwrap()
        }));
    }
    barrier.wait();
    let claimed = threads
        .into_iter()
        .filter_map(|t| t.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(claimed.len(), 1);
    store
        .tasks
        .finish(claimed[0].id, JobStatus::Completed, None, None, true, 1)
        .unwrap();
    assert!(store.tasks.claim(2).unwrap().is_some());
}
struct FailedProvisioner;
impl WorkspaceProvisioner for FailedProvisioner {
    fn provision(&self, _: Uuid) -> Result<(), String> {
        Err("Disk unavailable".into())
    }
}
#[test]
fn provisioning_failures_are_durable_and_invalid_names_do_not_write() {
    let store = Store::new();
    let service = LocalWorkspaceService::new(
        Arc::new(store.workspaces.clone()),
        Arc::new(FailedProvisioner),
    );
    assert!(service.create("  ", 0).is_err());
    assert!(service.list().unwrap().is_empty());
    assert!(service.create(" Test ", 1).is_err());
    let workspace = service.list().unwrap().pop().unwrap();
    assert_eq!(workspace.state, LocalWorkspaceState::Failed);
    assert_eq!(workspace.error.as_deref(), Some("Disk unavailable"));
    assert!(service.require_ready(workspace.id).is_err());
    assert!(store
        .tasks
        .enqueue(
            workspace.id,
            "query",
            json!({}),
            RecoveryMode::RetrySafe,
            1,
            0
        )
        .is_err());
}
#[test]
fn startup_marks_unfinished_provisioning_failed_before_jobs_are_admitted() {
    let store = Store::new();
    let ws = LocalWorkspace {
        id: Uuid::new_v4(),
        name: "Interrupted".into(),
        state: LocalWorkspaceState::Provisioning,
        error: None,
        created_at: 0,
    };
    store.workspaces.insert(&ws).unwrap();
    store.workspaces.recover().unwrap();
    assert_eq!(
        store.workspaces.get(ws.id).unwrap().state,
        LocalWorkspaceState::Failed
    );
    assert!(store
        .tasks
        .enqueue(ws.id, "query", json!({}), RecoveryMode::RetrySafe, 1, 0)
        .is_err());
}

struct TransientExecutor(std::sync::atomic::AtomicUsize);
impl super::runner::TaskExecutor for TransientExecutor {
    fn execute(
        &self,
        _: &super::model::LocalTask,
        context: &super::runner::TaskContext,
    ) -> Result<super::runner::TaskSuccess, super::runner::TaskFailure> {
        let call = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        context.checkpoint(json!({"call":call})).unwrap();
        if call == 0 {
            Err(super::runner::TaskFailure::Retryable(
                "Transient dependency failure".into(),
            ))
        } else {
            Ok(super::runner::TaskSuccess::read_only(json!({"answer":42})))
        }
    }
}
fn await_terminal(
    repository: &dyn TaskRepository,
    workspace: Uuid,
    id: Uuid,
) -> super::model::LocalTask {
    let start = std::time::Instant::now();
    loop {
        let task = repository.get(workspace, id).unwrap();
        if task.status.is_terminal() {
            return task;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "Task never completed: {task:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
#[test]
fn worker_retries_transient_errors_only_when_replay_is_explicitly_safe() {
    let store = Store::new();
    let workspace = store.workspace();
    let task = store.task(workspace, RecoveryMode::RetrySafe, 2);
    let executor = Arc::new(TransientExecutor(std::sync::atomic::AtomicUsize::new(0)));
    let mut runner =
        super::runner::LocalRunner::start(Arc::new(store.tasks.clone()), executor.clone()).unwrap();
    let completed = await_terminal(&store.tasks, workspace, task.id);
    assert_eq!(completed.status, JobStatus::Completed);
    assert_eq!(completed.attempts, 2);
    assert_eq!(completed.checkpoint, json!({"call":1}));
    assert_eq!(completed.result, Some(json!({"answer":42})));
    runner.join().unwrap();
    let task = store.task(workspace, RecoveryMode::Interrupt, 3);
    let executor = Arc::new(TransientExecutor(std::sync::atomic::AtomicUsize::new(0)));
    let mut runner =
        super::runner::LocalRunner::start(Arc::new(store.tasks.clone()), executor.clone()).unwrap();
    let failed = await_terminal(&store.tasks, workspace, task.id);
    assert_eq!(failed.status, JobStatus::Failed);
    assert_eq!(failed.attempts, 1);
    assert_eq!(executor.0.load(std::sync::atomic::Ordering::SeqCst), 1);
    runner.join().unwrap();
}
