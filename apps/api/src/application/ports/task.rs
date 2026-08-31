//! Application-owned cancellation and progress boundary for long-running use cases.

pub trait TaskContext: Send + Sync {
    fn is_cancelled(&self) -> bool;
    fn heartbeat(&self);
}

#[derive(Debug, Default, Clone, Copy)]
pub struct UncancellableTask;

impl TaskContext for UncancellableTask {
    fn is_cancelled(&self) -> bool {
        false
    }

    fn heartbeat(&self) {}
}
