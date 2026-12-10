use crate::sql_engine::EngineInterrupt;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct State {
    cancelled: bool,
    interrupt: Option<EngineInterrupt>,
}
#[derive(Clone, Default)]
pub struct Cancellation {
    state: Arc<Mutex<State>>,
}
impl Cancellation {
    pub fn cancel(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.cancelled = true;
        if let Some(handle) = &state.interrupt {
            handle.interrupt();
        }
    }
    pub fn is_cancelled(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cancelled
    }
    pub fn register(&self, handle: EngineInterrupt) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.cancelled {
            handle.interrupt();
        }
        state.interrupt = Some(handle);
    }
}

pub struct CancellationWatch {
    stopped: std::sync::Arc<std::sync::atomic::AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Cancellation {
    pub fn watch(&self) -> CancellationWatch {
        let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let signal = stopped.clone();
        let cancellation = self.clone();
        let worker = std::thread::spawn(move || {
            while !signal.load(std::sync::atomic::Ordering::Acquire) {
                let state = cancellation.state.lock().unwrap_or_else(|e| e.into_inner());
                if state.cancelled {
                    if let Some(handle) = &state.interrupt {
                        handle.interrupt();
                    }
                }
                drop(state);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        });
        CancellationWatch {
            stopped,
            worker: Some(worker),
        }
    }
}
impl Drop for CancellationWatch {
    fn drop(&mut self) {
        self.stopped
            .store(true, std::sync::atomic::Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
