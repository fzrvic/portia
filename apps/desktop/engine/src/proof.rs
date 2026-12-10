//! The first delivery gate: a real SQLite -> DuckDB -> isolated dbt round trip.
use portia_engine::{
    sql_engine::{DuckDbDriver, SqlEngineDriver},
    sqlite_import::import_table,
};
use serde::Serialize;
use serde_json::json;
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Serialize)]
pub struct ProofResult {
    pub imported_rows: usize,
    pub total_amount: f64,
    pub dbt_total_amount: f64,
    pub run_directory: String,
}

pub fn run(
    fixture: &Path,
    root: &Path,
    runtime: &Path,
    cancelled: &AtomicBool,
) -> Result<ProofResult, String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Packaging proof cancelled".into());
    }
    let directory = root.join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let active = directory.join("active.duckdb");
    let imported_rows = {
        let connection = duckdb::Connection::open(&active).map_err(|e| e.to_string())?;
        import_table(fixture, "sales", &connection)?
    }; // Release every Rust connection before snapshotting. Python never opens active.
    let (_, rows, _) = DuckDbDriver.execute_query(
        &active.to_string_lossy(),
        "SELECT CAST(coalesce(sum(amount), 0) AS DOUBLE) AS total FROM sales",
        Box::new(|_| {}),
    )?;
    let total_amount = rows[0]["total"].as_f64().ok_or("Invalid SQL result")?;
    let active_bytes = std::fs::read(&active).map_err(|e| e.to_string())?;
    let private = directory.join("run.duckdb");
    std::fs::copy(&active, &private).map_err(|e| e.to_string())?;
    let request = directory.join("request.json");
    std::fs::write(
        &request,
        serde_json::to_vec(&json!({"database": private, "directory": directory}))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    crate::process::run_runtime(
        runtime,
        &request,
        &directory.join("runtime.log"),
        cancelled,
        Duration::from_secs(120),
    )?;
    let manifest = read_json(&directory.join("artifacts/manifest.json"))?;
    let results = read_json(&directory.join("artifacts/run_results.json"))?;
    let key = "model.portia_desktop_proof.sales_total";
    if manifest["nodes"][key]["resource_type"] != "model"
        || manifest["nodes"][key]["alias"] != "sales_total"
        || !results["results"].as_array().is_some_and(|items| {
            items
                .iter()
                .any(|item| item["unique_id"] == key && item["status"] == "success")
        })
    {
        return Err("Bundled dbt artifacts do not prove a successful sales_total build".into());
    }
    let (_, built, _) = DuckDbDriver.execute_query(
        &private.to_string_lossy(),
        "SELECT total FROM sales_total",
        Box::new(|_| {}),
    )?;
    if built.len() != 1 {
        return Err("dbt output must contain exactly one row".into());
    }
    let dbt_total_amount = built[0]["total"].as_f64().ok_or("Invalid dbt result")?;
    if (dbt_total_amount - total_amount).abs() > 1e-9 {
        return Err("dbt result differs from Rust SQL result".into());
    }
    if std::fs::read(&active).map_err(|e| e.to_string())? != active_bytes {
        return Err("dbt changed the active database".into());
    }
    // This proof validates private output only. Production promotion is a later gate.
    Ok(ProofResult {
        imported_rows,
        total_amount,
        dbt_total_amount,
        run_directory: directory.to_string_lossy().into_owned(),
    })
}
fn read_json(path: &Path) -> Result<serde_json::Value, String> {
    serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}
