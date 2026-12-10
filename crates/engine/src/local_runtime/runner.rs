//! Scheduling infrastructure never interprets feature payloads or promotes files.
use super::{
    cancellation::Cancellation, metadata::now_millis, model::LocalTask, repository::TaskRepository,
};
use crate::job_status::JobStatus;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Condvar, Mutex,
};
use uuid::Uuid;

pub struct TaskSuccess {
    pub value: serde_json::Value,
    pub effects_committed: bool,
}
impl TaskSuccess {
    pub fn read_only(value: serde_json::Value) -> Self {
        Self {
            value,
            effects_committed: false,
        }
    }
    pub fn committed(value: serde_json::Value) -> Self {
        Self {
            value,
            effects_committed: true,
        }
    }
}
pub enum TaskFailure {
    Permanent(String),
    Retryable(String),
}
impl From<String> for TaskFailure {
    fn from(error: String) -> Self {
        Self::Permanent(error)
    }
}
pub trait TaskExecutor: Send + Sync + 'static {
    fn execute(&self, task: &LocalTask, context: &TaskContext) -> Result<TaskSuccess, TaskFailure>;
}
pub struct TaskContext {
    pub cancellation: Cancellation,
    repository: Arc<dyn TaskRepository>,
    id: Uuid,
}
impl TaskContext {
    pub fn checkpoint(&self, value: serde_json::Value) -> Result<(), String> {
        self.repository.checkpoint(self.id, value, now_millis())
    }
}
#[derive(Default)]
struct Control {
    stopped: AtomicBool,
    active: Mutex<Option<(Uuid, Cancellation)>>,
    wake: Condvar,
    waiting: Mutex<()>,
}
#[derive(Clone)]
pub struct RunnerSignal {
    control: Arc<Control>,
}
impl RunnerSignal {
    pub fn stop(&self) {
        self.control.stopped.store(true, Ordering::Release);
        if let Some((_, token)) = &*self
            .control
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
        {
            token.cancel();
        }
        self.control.wake.notify_all();
    }
}
pub struct LocalRunner {
    control: Arc<Control>,
    worker: Option<std::thread::JoinHandle<Result<(), String>>>,
}
impl LocalRunner {
    /// Caller must hold the runtime lease and reconcile feature state first.
    pub fn start(
        repository: Arc<dyn TaskRepository>,
        executor: Arc<dyn TaskExecutor>,
    ) -> Result<Self, String> {
        repository.recover(now_millis())?;
        let control = Arc::new(Control::default());
        let worker_control = control.clone();
        let worker = std::thread::Builder::new()
            .name("portia-local-tasks".into())
            .spawn(move || run(repository, executor, worker_control))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            control,
            worker: Some(worker),
        })
    }
    pub fn ensure_running(&self) -> Result<(), String> {
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            Ok(())
        } else {
            Err("Local task runner stopped; reopen the application to recover".into())
        }
    }
    pub fn signal(&self) -> RunnerSignal {
        RunnerSignal {
            control: self.control.clone(),
        }
    }
    pub fn wake(&self) {
        self.control.wake.notify_all();
    }
    pub fn cancel(&self, id: Uuid) {
        if let Some((active, token)) = &*self
            .control
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
        {
            if *active == id {
                token.cancel();
            }
        }
        self.wake();
    }
    pub fn stop(&self) {
        self.control.stopped.store(true, Ordering::Release);
        if let Some((_, token)) = &*self
            .control
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
        {
            token.cancel();
        }
        self.wake();
    }
    pub fn join(&mut self) -> Result<(), String> {
        self.stop();
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| "Local runner panicked".to_string())??;
        }
        Ok(())
    }
}
impl Drop for LocalRunner {
    fn drop(&mut self) {
        let _ = self.join();
    }
}
fn run(
    repository: Arc<dyn TaskRepository>,
    executor: Arc<dyn TaskExecutor>,
    control: Arc<Control>,
) -> Result<(), String> {
    while !control.stopped.load(Ordering::Acquire) {
        let Some(task) = repository.claim(now_millis())? else {
            let guard = control.waiting.lock().unwrap_or_else(|e| e.into_inner());
            let _ = control
                .wake
                .wait_timeout(guard, std::time::Duration::from_millis(100))
                .map_err(|e| e.to_string())?;
            continue;
        };
        let cancellation = Cancellation::default();
        {
            let mut active = control.active.lock().unwrap_or_else(|e| e.into_inner());
            *active = Some((task.id, cancellation.clone()));
            if control.stopped.load(Ordering::Acquire) {
                cancellation.cancel();
            }
        }
        if repository.get(task.workspace_id, task.id)?.cancel_requested {
            cancellation.cancel();
        }
        let context = TaskContext {
            cancellation: cancellation.clone(),
            repository: repository.clone(),
            id: task.id,
        };
        let _watch = cancellation.watch();
        let result = if cancellation.is_cancelled() {
            Err(TaskFailure::Permanent("Task cancelled".into()))
        } else {
            executor.execute(&task, &context)
        };
        match result {
            Ok(outcome) if outcome.effects_committed => repository.finish(
                task.id,
                JobStatus::Completed,
                Some(outcome.value),
                None,
                false,
                now_millis(),
            )?,
            _ if cancellation.is_cancelled() => repository.finish(
                task.id,
                JobStatus::Cancelled,
                None,
                Some("Task cancelled"),
                true,
                now_millis(),
            )?,
            Ok(outcome) => repository.finish(
                task.id,
                JobStatus::Completed,
                Some(outcome.value),
                None,
                true,
                now_millis(),
            )?,
            Err(TaskFailure::Permanent(error)) => repository.finish(
                task.id,
                JobStatus::Failed,
                None,
                Some(&error),
                true,
                now_millis(),
            )?,
            Err(TaskFailure::Retryable(error)) => {
                let now = now_millis();
                let delay = 250_i64.saturating_mul(1_i64 << task.attempts.min(8));
                if !repository.retry(task.id, &error, now.saturating_add(delay), now)? {
                    repository.finish(task.id, JobStatus::Failed, None, Some(&error), true, now)?;
                }
            }
        }
        *control.active.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    Ok(())
}
