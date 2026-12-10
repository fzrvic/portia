//! Native-only sidecar ownership. The webview cannot launch arbitrary commands.
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

pub struct Sidecar {
    child: Mutex<Child>,
    input: Mutex<Option<ChildStdin>>,
    output: Mutex<BufReader<ChildStdout>>,
}
impl Sidecar {
    pub fn start(engine: &Path, root: &Path, runtime: &Path) -> Result<Self, String> {
        Self::start_with_extensions(engine, root, runtime, None)
    }
    pub fn start_with_extensions(
        engine: &Path,
        root: &Path,
        runtime: &Path,
        extensions: Option<&Path>,
    ) -> Result<Self, String> {
        let mut command = Command::new(engine);
        command.arg(root).arg(runtime);
        if let Some(extensions) = extensions {
            command.arg(extensions);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("Cannot start bundled engine: {e}"))?;
        let input = child.stdin.take().ok_or("Missing engine stdin")?;
        let output = child.stdout.take().ok_or("Missing engine stdout")?;
        Ok(Self {
            child: Mutex::new(child),
            input: Mutex::new(Some(input)),
            output: Mutex::new(BufReader::new(output)),
        })
    }
    pub fn proof(&self, fixture: &Path) -> Result<serde_json::Value, String> {
        self.request(serde_json::json!({"version":1,"id":"packaging-proof","fixture":fixture}))
    }
    pub fn local(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        self.request(serde_json::json!({"version":1,"id":"local-workspace","request":request}))
    }
    fn request(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        // Serialize requests and responses without blocking the shutdown control path.
        let mut output = self.output.lock().map_err(|e| e.to_string())?;
        {
            let mut input = self.input.lock().map_err(|e| e.to_string())?;
            let input = input.as_mut().ok_or("Engine is shutting down")?;
            writeln!(input, "{}", request).map_err(|e| e.to_string())?;
            input.flush().map_err(|e| e.to_string())?;
        }
        let mut line = String::new();
        output.read_line(&mut line).map_err(|e| e.to_string())?;
        if line.is_empty() {
            return Err("Engine exited before returning a result".into());
        }
        let response: serde_json::Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if response["version"] != 1 || response["id"] != request["id"] {
            return Err("Invalid engine response".into());
        }
        if let Some(error) = response["error"].as_str() {
            return Err(error.into());
        }
        response
            .get("result")
            .cloned()
            .ok_or_else(|| "Missing engine result".into())
    }
    pub fn shutdown(&self) {
        if let Ok(mut input) = self.input.lock() {
            input.take();
        }
        if let Ok(mut child) = self.child.lock() {
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(3) {
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
impl Drop for Sidecar {
    fn drop(&mut self) {
        self.shutdown();
    }
}
