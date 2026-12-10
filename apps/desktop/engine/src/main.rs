//! Versioned JSON-lines delivery over inherited pipes. No listening network port.
use portia_desktop_engine::runtime::{request::LocalRequest, LocalRuntime};
use serde::Deserialize;
use serde_json::json;
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyRequest {
    version: u32,
    id: String,
    fixture: PathBuf,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LocalEnvelope {
    version: u32,
    id: String,
    request: LocalRequest,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Request {
    Legacy(LegacyRequest),
    Local(LocalEnvelope),
}
fn main() {
    if let Err(error) = serve() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
fn serve() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(2..=3).contains(&args.len()) && args.len() != 3 {
        return Err("usage: portia-desktop-engine <workspace-root> <bundled-dbt-runtime> [bundled-extensions-directory]".into());
    }
    let root = PathBuf::from(&args[0]);
    let bundled_runtime = PathBuf::from(&args[1]);
    let mut runtime = if let Some(extensions) = args.get(2) {
        LocalRuntime::open_with_bundle(&root, bundled_runtime.clone(), &PathBuf::from(extensions))?
    } else {
        LocalRuntime::open_with_runtime(&root, bundled_runtime.clone())?
    };
    let signal = runtime.signal();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancel_reader = cancelled.clone();
    let (send, receive) = std::sync::mpsc::sync_channel::<String>(64);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else {
                break;
            };
            if line.len() > 1_100_000 || send.try_send(line).is_err() {
                break;
            }
        }
        cancel_reader.store(true, Ordering::Release);
        signal.stop();
    });
    for line in receive {
        if cancelled.load(Ordering::Acquire) {
            break;
        }
        let response = match serde_json::from_str::<Request>(&line) {
            Ok(request) => {
                let (version, id, result) = match request {
                    Request::Legacy(request) => {
                        let result = if request.version == 1 {
                            portia_desktop_engine::proof::run(
                                &request.fixture,
                                &root.join("packaging-proof"),
                                &bundled_runtime,
                                &cancelled,
                            )
                            .and_then(|value| {
                                serde_json::to_value(value).map_err(|e| e.to_string())
                            })
                        } else {
                            Err("Unsupported protocol version".into())
                        };
                        (request.version, request.id, result)
                    }
                    Request::Local(request) => {
                        let result = if request.version == 1 {
                            runtime.dispatch(request.request)
                        } else {
                            Err("Unsupported protocol version".into())
                        };
                        (request.version, request.id, result)
                    }
                };
                match result {
                    Ok(result) => json!({"version":version,"id":id,"result":result}),
                    Err(error) => json!({"version":1,"id":id,"error":error}),
                }
            }
            Err(error) => json!({"version":1,"error":error.to_string()}),
        };
        writeln!(io::stdout().lock(), "{response}").map_err(|e| e.to_string())?;
    }
    runtime.stop()
}
