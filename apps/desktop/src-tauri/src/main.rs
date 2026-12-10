#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod sidecar;
use std::{path::PathBuf, sync::Arc};
use tauri::Manager;

struct Runtime {
    engine: Arc<sidecar::Sidecar>,
    fixture: PathBuf,
}
#[tauri::command]
async fn run_packaging_proof(
    state: tauri::State<'_, Runtime>,
) -> Result<serde_json::Value, String> {
    let engine = state.engine.clone();
    let fixture = state.fixture.clone();
    tauri::async_runtime::spawn_blocking(move || engine.proof(&fixture))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn local_workspace_request(
    state: tauri::State<'_, Runtime>,
    request: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let engine = state.engine.clone();
    tauri::async_runtime::spawn_blocking(move || engine.local(request))
        .await
        .map_err(|e| e.to_string())?
}
fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let binary_directory = std::env::current_exe()?
                .parent()
                .ok_or("Missing executable directory")?
                .to_owned();
            let suffix = std::env::consts::EXE_SUFFIX;
            let root = app.path().app_local_data_dir()?.join("local-runtime");
            let fixture = app.path().resource_dir()?.join("proof.sqlite");
            let engine = sidecar::Sidecar::start_with_extensions(
                &binary_directory.join(format!("portia-desktop-engine{suffix}")),
                &root,
                &app.path()
                    .resource_dir()?
                    .join("runtime")
                    .join(format!("portia-dbt-runtime{suffix}")),
                Some(&app.path().resource_dir()?.join("extensions")),
            )?;
            app.manage(Runtime {
                engine: Arc::new(engine),
                fixture,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            run_packaging_proof,
            local_workspace_request
        ])
        .build(tauri::generate_context!())
        .expect("Cannot start Portia desktop")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app.try_state::<Runtime>() {
                    state.engine.shutdown();
                }
            }
        });
}
