use temporalio_sdk::activities::ActivityContext;

use crate::application::ports::task::{TaskCancellation, TaskContext};

#[derive(Clone)]
pub(super) struct TemporalTaskContext(ActivityContext);

impl TemporalTaskContext {
    pub(super) fn new(context: ActivityContext) -> Self {
        Self(context)
    }
}

struct TemporalTaskCancellation(ActivityContext);

#[async_trait::async_trait]
impl TaskCancellation for TemporalTaskCancellation {
    async fn cancelled(self: Box<Self>) {
        self.0.cancelled().await;
    }
}

impl TaskContext for TemporalTaskContext {
    fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }

    fn heartbeat(&self) {
        self.0.record_heartbeat(vec![]);
    }

    fn cancellation(&self) -> Box<dyn TaskCancellation> {
        Box::new(TemporalTaskCancellation(self.0.clone()))
    }
}
