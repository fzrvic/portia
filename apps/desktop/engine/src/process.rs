//! A child is always reaped on completion, timeout, cancellation, or owner drop.
use std::{
    path::Path,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub struct ManagedChild(Child);
impl Drop for ManagedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn run_runtime(
    executable: &Path,
    request: &Path,
    log: &Path,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<(), String> {
    let output = std::fs::File::create(log).map_err(|e| e.to_string())?;
    let error_output = output.try_clone().map_err(|e| e.to_string())?;
    let mut command = Command::new(executable);
    command
        .arg("--request")
        .arg(request)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(error_output);
    run_command(command, cancelled, timeout).map_err(|e| format!("{e}; see {}", log.display()))
}

fn run_command(command: Command, cancelled: &AtomicBool, timeout: Duration) -> Result<(), String> {
    run_command_with(command, &|| cancelled.load(Ordering::Acquire), timeout)
}
fn run_command_with(
    mut command: Command,
    cancelled: &dyn Fn() -> bool,
    timeout: Duration,
) -> Result<(), String> {
    if cancelled() {
        return Err("dbt runtime cancelled".into());
    }
    let child = command.spawn().map_err(|e| e.to_string())?;
    let mut child = ManagedChild(child);
    let started = Instant::now();
    loop {
        if cancelled() {
            return Err("dbt runtime cancelled".into());
        }
        if started.elapsed() >= timeout {
            return Err("Bundled dbt runtime timed out".into());
        }
        if let Some(status) = child.0.try_wait().map_err(|e| e.to_string())? {
            return if status.success() {
                Ok(())
            } else {
                Err(format!("Bundled dbt runtime failed ({status})"))
            };
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

pub fn run_local_runtime(
    executable: &Path,
    request: &Path,
    log: &Path,
    cancellation: &portia_engine::local_runtime::cancellation::Cancellation,
    timeout: Duration,
) -> Result<(), String> {
    let output = std::fs::File::create(log).map_err(|e| e.to_string())?;
    let error = output.try_clone().map_err(|e| e.to_string())?;
    let mut command = Command::new(executable);
    command
        .args(["--watch-parent", "--request"])
        .arg(request)
        .stdin(Stdio::piped())
        .stdout(output)
        .stderr(error);
    run_command_with(command, &|| cancellation.is_cancelled(), timeout)
        .map_err(|e| format!("{e}; see {}", log.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn child_command(mode: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "process::tests::child", "--nocapture"])
            .env("PORTIA_PROCESS_TEST", mode)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }
    #[test]
    fn child() {
        match std::env::var("PORTIA_PROCESS_TEST").as_deref() {
            Ok("sleep") => std::thread::sleep(Duration::from_secs(30)),
            Ok("fail") => panic!("child failure"),
            _ => (),
        }
    }
    #[test]
    fn child_failure_is_reported() {
        assert!(run_command(
            child_command("fail"),
            &AtomicBool::new(false),
            Duration::from_secs(5)
        )
        .unwrap_err()
        .contains("failed"));
    }
    #[test]
    fn successful_child_is_reaped() {
        run_command(
            child_command("ok"),
            &AtomicBool::new(false),
            Duration::from_secs(5),
        )
        .unwrap();
    }
    #[test]
    fn timeout_kills_and_reaps_a_live_child() {
        let started = Instant::now();
        assert!(run_command(
            child_command("sleep"),
            &AtomicBool::new(false),
            Duration::from_millis(100)
        )
        .unwrap_err()
        .contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
    #[test]
    fn cancellation_kills_and_reaps_a_live_child() {
        let cancelled = std::sync::Arc::new(AtomicBool::new(false));
        let signal = cancelled.clone();
        let cancel = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            signal.store(true, Ordering::Release);
        });
        assert!(
            run_command(child_command("sleep"), &cancelled, Duration::from_secs(30))
                .unwrap_err()
                .contains("cancelled")
        );
        cancel.join().unwrap();
    }
}
