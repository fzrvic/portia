//! Embedded DuckLake publication adapter. The workspace worker is the sole writer.
//! A complete inventory receipt shares the same Lake transaction as all table changes.
use crate::{
    lake::local::{
        model::{Publication, PublishedTable},
        publication::LocalCatalogPublisher,
    },
    local_runtime::cancellation::Cancellation,
    schema::{RelationColumn, RelationSchema},
    sql_engine::{extensions::BundledExtensions, local_changes, quote_identifier, EngineInterrupt},
    workspaces::provisioning::WorkspaceFiles,
};
use duckdb::{params, Connection};
use std::{path::Path, sync::Arc};
use uuid::Uuid;
pub struct DuckLakePublisher {
    files: Arc<WorkspaceFiles>,
    extensions: BundledExtensions,
}
impl DuckLakePublisher {
    pub fn new(files: Arc<WorkspaceFiles>, extensions: BundledExtensions) -> Self {
        Self { files, extensions }
    }
    pub fn connect(&self, workspace: Uuid) -> Result<Connection, String> {
        let c = Connection::open_in_memory().map_err(|e| e.to_string())?;
        self.attach(&c, workspace)?;
        Ok(c)
    }
    pub fn attach(&self, c: &Connection, workspace: Uuid) -> Result<(), String> {
        let directory = self.files.capability_directory(workspace, "lake")?;
        let data = directory.join("data");
        std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
        if data.canonicalize().map_err(|e| e.to_string())? != data {
            return Err("Lake data directory must not be a symbolic link".into());
        }
        let catalog = directory.join("catalog.ducklake");
        if catalog.exists() && catalog.canonicalize().map_err(|e| e.to_string())? != catalog {
            return Err("Lake catalog must not be a symbolic link".into());
        }
        c.execute_batch("SET threads=2; SET memory_limit='512MB'")
            .map_err(|e| e.to_string())?;
        self.extensions.load_ducklake(c)?;
        c.execute_batch(&format!(
            "ATTACH 'ducklake:{}' AS lake (DATA_PATH '{}', DATA_INLINING_ROW_LIMIT 0)",
            literal(&catalog),
            literal(&data)
        ))
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}
fn literal(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}
fn receipt(c: &Connection, workspace: Uuid) -> Result<Option<Publication>, String> {
    let exists:bool=c.query_row("SELECT count(*)>0 FROM information_schema.tables WHERE table_catalog='lake' AND table_schema='_portia' AND table_name='publication'",[],|r|r.get(0)).map_err(|e|e.to_string())?;
    if !exists {
        return Ok(None);
    }
    let json: String = c
        .query_row("SELECT receipt FROM lake._portia.publication", [], |r| {
            r.get(0)
        })
        .map_err(|e| e.to_string())?;
    let mut publication: Publication = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    if publication.workspace_id != workspace {
        return Err("Lake receipt belongs to another workspace".into());
    }
    publication.snapshot_id = c
        .query_row("FROM lake.current_snapshot()", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    Ok(Some(publication))
}
impl LocalCatalogPublisher for DuckLakePublisher {
    fn publish(&self, workspace: Uuid, cancellation: &Cancellation) -> Result<Publication, String> {
        if cancellation.is_cancelled() {
            return Err("Lake publication cancelled".into());
        }
        let source = self.files.database(workspace)?;
        let revision = {
            let c = Connection::open(&source).map_err(|e| e.to_string())?;
            local_changes::revision(&c)?
        };
        let c = self.connect(workspace)?;
        cancellation.register(EngineInterrupt::DuckDb(c.interrupt_handle()));
        let previous = receipt(&c, workspace)?;
        if let Some(previous) = &previous {
            if previous.source_revision == revision {
                return Ok(previous.clone());
            }
            if previous.source_revision > revision {
                return Err("Active database is older than its published Lake revision".into());
            }
        }
        c.execute_batch(&format!(
            "ATTACH '{}' AS source (READ_ONLY)",
            literal(&source)
        ))
        .map_err(|e| e.to_string())?;
        let names = {
            let mut statement=c.prepare("SELECT table_name FROM information_schema.tables WHERE table_catalog='source' AND table_schema='main' AND table_type='BASE TABLE' ORDER BY table_name").map_err(|e|e.to_string())?;
            let rows = statement
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            rows
        };
        c.execute_batch("BEGIN").map_err(|e| e.to_string())?;
        let result = (|| {
            c.execute_batch("CREATE SCHEMA IF NOT EXISTS lake._portia; CREATE TABLE IF NOT EXISTS lake._portia.publication(receipt VARCHAR NOT NULL)").map_err(|e|e.to_string())?;
            if let Some(previous) = &previous {
                for table in &previous.tables {
                    if !names.contains(&table.schema.name) {
                        c.execute_batch(&format!(
                            "DROP TABLE lake.main.{}",
                            quote_identifier(&table.schema.name)
                        ))
                        .map_err(|e| e.to_string())?;
                    }
                }
            }
            let mut tables = vec![];
            for name in names {
                if cancellation.is_cancelled() {
                    return Err("Lake publication cancelled".into());
                }
                let quoted = quote_identifier(&name);
                c.execute_batch(&format!("CREATE OR REPLACE TABLE lake.main.{quoted} AS SELECT * FROM source.main.{quoted}")).map_err(|e|e.to_string())?;
                let count: i64 = c
                    .query_row(
                        &format!("SELECT count(*) FROM source.main.{quoted}"),
                        [],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                let mut columns=c.prepare("SELECT column_name,data_type FROM information_schema.columns WHERE table_catalog='source' AND table_schema='main' AND table_name=?1 ORDER BY ordinal_position").map_err(|e|e.to_string())?;
                let columns = columns
                    .query_map([&name], |r| {
                        Ok(RelationColumn {
                            name: r.get(0)?,
                            data_type: r.get(1)?,
                            primary_key: false,
                        })
                    })
                    .map_err(|e| e.to_string())?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?;
                let id = previous
                    .as_ref()
                    .and_then(|p| p.tables.iter().find(|t| t.schema.name == name))
                    .map(|t| t.id)
                    .unwrap_or_else(Uuid::new_v4);
                tables.push(PublishedTable {
                    id,
                    schema: RelationSchema::new(name, count, columns)?,
                });
            }
            let publication = Publication {
                workspace_id: workspace,
                source_revision: revision,
                snapshot_id: 0,
                tables,
            };
            c.execute_batch("DELETE FROM lake._portia.publication")
                .map_err(|e| e.to_string())?;
            c.execute(
                "INSERT INTO lake._portia.publication VALUES(?1)",
                params![serde_json::to_string(&publication).map_err(|e| e.to_string())?],
            )
            .map_err(|e| e.to_string())?;
            if cancellation.is_cancelled() {
                return Err("Lake publication cancelled".into());
            }
            c.execute_batch("COMMIT").map_err(|e| e.to_string())?;
            Ok(())
        })();
        if let Err(error) = result {
            let _ = c.execute_batch("ROLLBACK");
            return Err(error);
        }
        receipt(&c, workspace)?
            .ok_or_else(|| "Committed Lake publication receipt is missing".into())
    }
}
