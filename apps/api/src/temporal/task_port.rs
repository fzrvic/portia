//! Application-owned cancellation and progress boundary for long-running use cases.

#[async_trait::async_trait]
pub trait TaskCancellation: Send {
    async fn cancelled(self: Box<Self>);
}

pub struct NeverCancelled;

#[async_trait::async_trait]
impl TaskCancellation for NeverCancelled {
    async fn cancelled(self: Box<Self>) {
        std::future::pending::<()>().await;
    }
}

pub trait TaskContext: Send + Sync {
    fn is_cancelled(&self) -> bool;
    fn heartbeat(&self);

    fn cancellation(&self) -> Box<dyn TaskCancellation> {
        Box::new(NeverCancelled)
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct UncancellableTask;

impl TaskContext for UncancellableTask {
    fn is_cancelled(&self) -> bool {
        false
    }

    fn heartbeat(&self) {}
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::{TaskCancellation, TaskContext, UncancellableTask};

    struct ImmediatelyCancelled;

    #[async_trait::async_trait]
    impl TaskCancellation for ImmediatelyCancelled {
        async fn cancelled(self: Box<Self>) {}
    }

    struct TestTaskContext {
        cancelled: bool,
        heartbeats: Arc<Mutex<usize>>,
    }

    impl TaskContext for TestTaskContext {
        fn is_cancelled(&self) -> bool {
            self.cancelled
        }

        fn heartbeat(&self) {
            *self.heartbeats.lock().unwrap() += 1;
        }

        fn cancellation(&self) -> Box<dyn TaskCancellation> {
            Box::new(ImmediatelyCancelled)
        }
    }

    #[tokio::test]
    async fn uncancellable_task_never_reports_cancellation() {
        let context = UncancellableTask;
        assert!(!context.is_cancelled());
        context.heartbeat();
        assert!(
            tokio::time::timeout(Duration::from_millis(5), context.cancellation().cancelled())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn task_context_supports_heartbeats_and_immediate_cancellation() {
        let heartbeats = Arc::new(Mutex::new(0));
        let context = TestTaskContext {
            cancelled: true,
            heartbeats: heartbeats.clone(),
        };
        assert!(context.is_cancelled());
        context.heartbeat();
        assert_eq!(*heartbeats.lock().unwrap(), 1);
        context.cancellation().cancelled().await;
    }
}
