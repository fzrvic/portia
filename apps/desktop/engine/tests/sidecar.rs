//! Compile the native process adapter without requiring a GUI on the test host.
#[path = "../../src-tauri/src/sidecar.rs"]
mod sidecar;

#[test]
fn shell_adapter_surfaces_source_errors_and_shuts_down_cleanly() {
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let engine = sidecar::Sidecar::start(
        std::path::Path::new(env!("CARGO_BIN_EXE_portia-desktop-engine")),
        &root,
        std::path::Path::new("unused"),
    )
    .unwrap();
    assert!(engine.proof(&root.join("missing.sqlite")).is_err());
    // A feature failure must leave the engine available to handle another request.
    assert!(engine.proof(&root.join("missing.sqlite")).is_err());
    let workspace = engine
        .local(serde_json::json!({"operation":"create_workspace","name":"Adapter test"}))
        .unwrap();
    assert_eq!(workspace["state"], "READY");
    assert_eq!(
        engine
            .local(serde_json::json!({"operation":"list_workspaces"}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    engine.shutdown();
    assert!(engine
        .proof(&root.join("missing.sqlite"))
        .unwrap_err()
        .contains("shutting down"));
    std::fs::remove_dir_all(root).unwrap();
}
