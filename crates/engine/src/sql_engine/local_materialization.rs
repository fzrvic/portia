//! Refreshes one query environment in a single transaction. A durable receipt
//! makes retries safe after COMMIT even when SQLite projection updates failed.
use crate::{
    datasets::local::{
        materialization::LocalEnvironmentMaterializer,
        model::{dataset_name, LocalDataset, LocalEnvironment},
    },
    lake::local::model::Publication,
    local_runtime::cancellation::Cancellation,
    sql_engine::{local_lake::DuckLakePublisher, quote_identifier, EngineInterrupt},
    workspaces::provisioning::WorkspaceFiles,
};
use duckdb::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;
#[derive(Serialize, Deserialize)]
struct Applied {
    fingerprint: String,
    schemas: Vec<String>,
}
pub struct DuckDbEnvironmentMaterializer {
    files: Arc<WorkspaceFiles>,
    lake: Arc<DuckLakePublisher>,
}
impl DuckDbEnvironmentMaterializer {
    pub fn new(files: Arc<WorkspaceFiles>, lake: Arc<DuckLakePublisher>) -> Self {
        Self { files, lake }
    }
}
fn receipt(c: &Connection) -> Result<Option<Applied>, String> {
    let exists:bool=c.query_row("SELECT count(*)>0 FROM information_schema.tables WHERE table_catalog=current_database() AND table_schema='_portia_local' AND table_name='environment_applied'",[],|r|r.get(0)).map_err(|e|e.to_string())?;
    if !exists {
        return Ok(None);
    }
    let raw: String = c
        .query_row(
            "SELECT receipt FROM _portia_local.environment_applied",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&raw)
        .map(Some)
        .map_err(|e| e.to_string())
}
impl LocalEnvironmentMaterializer for DuckDbEnvironmentMaterializer {
    fn apply(
        &self,
        publication: &Publication,
        environment: &LocalEnvironment,
        datasets: &[LocalDataset],
        cancellation: &Cancellation,
    ) -> Result<(), String> {
        if environment.workspace_id != publication.workspace_id
            || datasets
                .iter()
                .any(|d| d.workspace_id != publication.workspace_id)
        {
            return Err("Cross-workspace materialization is forbidden".into());
        }
        if cancellation.is_cancelled() {
            return Err("Environment materialization cancelled".into());
        }
        let bytes = serde_json::to_vec(&(
            environment.id,
            environment.revision,
            publication.source_revision,
            publication.snapshot_id,
            datasets,
        ))
        .map_err(|e| e.to_string())?;
        let fingerprint = format!("{:x}", Sha256::digest(&bytes));
        let path =
            self.files
                .environment_database(publication.workspace_id, environment.id, true)?;
        let c = Connection::open(&path).map_err(|e| e.to_string())?;
        let previous = receipt(&c)?;
        if previous
            .as_ref()
            .is_some_and(|p| p.fingerprint == fingerprint)
        {
            return Ok(());
        }
        self.lake.attach(&c, publication.workspace_id)?;
        cancellation.register(EngineInterrupt::DuckDb(c.interrupt_handle()));
        c.execute_batch("BEGIN TRANSACTION")
            .map_err(|e| e.to_string())?;
        let result = (|| {
            // Only schemas recorded as feature-owned in the prior receipt can be dropped.
            if let Some(previous) = &previous {
                for schema in &previous.schemas {
                    dataset_name(schema)?;
                    c.execute_batch(&format!(
                        "DROP SCHEMA IF EXISTS {} CASCADE",
                        quote_identifier(schema)
                    ))
                    .map_err(|e| e.to_string())?;
                }
            }
            let mut schemas = vec![];
            for dataset in datasets {
                dataset_name(&dataset.name)?;
                let schema = quote_identifier(&dataset.name);
                c.execute_batch(&format!("CREATE SCHEMA {schema}"))
                    .map_err(|e| e.to_string())?;
                for id in &dataset.table_ids {
                    if cancellation.is_cancelled() {
                        return Err("Environment materialization cancelled".into());
                    }
                    let table = publication
                        .tables
                        .iter()
                        .find(|t| t.id == *id)
                        .ok_or("Dataset refers to a missing published table")?;
                    let name = quote_identifier(&table.schema.name);
                    c.execute_batch(&format!("CREATE TABLE {schema}.{name} AS SELECT * FROM lake.main.{name} AT (VERSION => {})",publication.snapshot_id)).map_err(|e|e.to_string())?;
                }
                schemas.push(dataset.name.clone());
            }
            c.execute_batch("CREATE SCHEMA IF NOT EXISTS _portia_local; CREATE TABLE IF NOT EXISTS _portia_local.environment_applied(receipt VARCHAR NOT NULL); DELETE FROM _portia_local.environment_applied").map_err(|e|e.to_string())?;
            c.execute(
                "INSERT INTO _portia_local.environment_applied VALUES(?1)",
                [serde_json::to_string(&Applied {
                    fingerprint,
                    schemas,
                })
                .map_err(|e| e.to_string())?],
            )
            .map_err(|e| e.to_string())?;
            if cancellation.is_cancelled() {
                return Err("Environment materialization cancelled".into());
            }
            c.execute_batch("COMMIT").map_err(|e| e.to_string())?;
            Ok(())
        })();
        if result.is_err() {
            let _ = c.execute_batch("ROLLBACK");
        }
        result
    }
}
