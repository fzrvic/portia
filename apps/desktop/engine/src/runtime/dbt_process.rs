use portia_engine::{
    dbt::local::execution::LocalDbtProcess, local_runtime::cancellation::Cancellation,
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
pub struct BundledDbtProcess {
    executable: PathBuf,
    timeout: Duration,
}
impl BundledDbtProcess {
    pub fn new(executable: PathBuf, timeout: Duration) -> Self {
        Self {
            executable,
            timeout,
        }
    }
}
impl LocalDbtProcess for BundledDbtProcess {
    fn run(&self, request: &Path, log: &Path, cancellation: &Cancellation) -> Result<(), String> {
        if !self.executable.is_absolute() || !self.executable.is_file() {
            return Err(
                "Bundled dbt runtime is unavailable; rebuild the native runtime resources".into(),
            );
        }
        crate::process::run_local_runtime(
            &self.executable,
            request,
            log,
            cancellation,
            self.timeout,
        )
    }
}

pub struct UnavailableDbtProcess;
impl LocalDbtProcess for UnavailableDbtProcess {
    fn run(&self, _: &Path, _: &Path, _: &Cancellation) -> Result<(), String> {
        Err("No bundled dbt runtime was configured".into())
    }
}
