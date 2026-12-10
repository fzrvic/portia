//! DuckDB promotion adapter. Relation replacement, ownership and receipt commit together.
use crate::{
    dbt::local::promotion::{LocalDbtPromotion, PromotionIdentity},
    local_runtime::{cancellation::Cancellation, metadata::now_millis},
    sql_engine::{quote_identifier, EngineInterrupt},
};
use duckdb::{params, Connection, OptionalExt};
use serde_json::{json, Value};
use std::path::Path;
#[derive(Default)]
pub struct DuckDbLocalPromotion;
fn receipt(connection: &Connection, identity: &PromotionIdentity) -> Result<Option<Value>, String> {
    let present:i64=connection.query_row("SELECT count(*) FROM information_schema.tables WHERE table_schema='_portia_local' AND table_name='dbt_promotions'",[],|r|r.get(0)).map_err(|e|e.to_string())?;
    if present == 0 {
        return Ok(None);
    }
    let value: Option<String> = connection
        .query_row(
            "SELECT result FROM _portia_local.dbt_promotions WHERE task_id=?1",
            [identity.task_id.to_string()],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(value) = value else {
        return Ok(None);
    };
    let value: Value = serde_json::from_str(&value).map_err(|e| e.to_string())?;
    if value["task_id"] != identity.task_id.to_string()
        || value["model_id"] != identity.model_id.to_string()
        || value["revision_id"] != identity.revision_id.to_string()
        || value["project_id"] != identity.project_id.to_string()
        || value["relation"] != format!("main.{}", identity.model_name)
    {
        return Err("Promotion receipt does not match the persisted dbt build".into());
    }
    Ok(Some(value))
}
impl LocalDbtPromotion for DuckDbLocalPromotion {
    fn receipt(
        &self,
        active: &Path,
        identity: &PromotionIdentity,
    ) -> Result<Option<Value>, String> {
        if !active.is_file() {
            return Err("Active workspace database is missing during reconciliation".into());
        }
        receipt(
            &Connection::open(active).map_err(|e| e.to_string())?,
            identity,
        )
    }
    fn promote(
        &self,
        active: &Path,
        staged: &Path,
        identity: &PromotionIdentity,
        cancellation: &Cancellation,
    ) -> Result<Value, String> {
        let connection = Connection::open(active).map_err(|e| e.to_string())?;
        if let Some(receipt) = receipt(&connection, identity)? {
            return Ok(receipt);
        }
        if cancellation.is_cancelled() {
            return Err("dbt promotion cancelled".into());
        }
        cancellation.register(EngineInterrupt::DuckDb(connection.interrupt_handle()));
        connection
            .execute_batch(&format!(
                "ATTACH '{}' AS staged (READ_ONLY)",
                staged.to_string_lossy().replace('\'', "''")
            ))
            .map_err(|e| e.to_string())?;
        connection
            .execute_batch("BEGIN TRANSACTION")
            .map_err(|e| e.to_string())?;
        let result = (|| {
            connection.execute_batch("CREATE SCHEMA IF NOT EXISTS _portia_local; CREATE TABLE IF NOT EXISTS _portia_local.dbt_owners(relation_name VARCHAR PRIMARY KEY,model_id VARCHAR UNIQUE,task_id VARCHAR NOT NULL,revision_id VARCHAR NOT NULL); CREATE TABLE IF NOT EXISTS _portia_local.dbt_promotions(task_id VARCHAR PRIMARY KEY,result VARCHAR NOT NULL,promoted_at BIGINT NOT NULL);").map_err(|e|e.to_string())?;
            let owner:Option<String>=connection.query_row("SELECT model_id FROM _portia_local.dbt_owners WHERE lower(relation_name)=lower(?1)",[&identity.model_name],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
            let exists:i64=connection.query_row("SELECT count(*) FROM information_schema.tables WHERE table_catalog=current_database() AND table_schema='main' AND lower(table_name)=lower(?1)",[&identity.model_name],|r|r.get(0)).map_err(|e|e.to_string())?;
            if owner
                .as_deref()
                .is_some_and(|owner| owner != identity.model_id.to_string())
                || (exists > 0 && owner.is_none())
            {
                return Err(
                    "dbt promotion cannot replace a relation owned by an import or another model"
                        .into(),
                );
            }
            let name = quote_identifier(&identity.model_name);
            connection
                .execute_batch(&format!(
                    "CREATE OR REPLACE TABLE main.{name} AS SELECT * FROM staged.dbt_output.{name}"
                ))
                .map_err(|e| e.to_string())?;
            let count: i64 = connection
                .query_row(&format!("SELECT count(*) FROM main.{name}"), [], |r| {
                    r.get(0)
                })
                .map_err(|e| e.to_string())?;
            let result = json!({"task_id":identity.task_id,"project_id":identity.project_id,"revision_id":identity.revision_id,"model_id":identity.model_id,"relation":format!("main.{}",identity.model_name),"row_count":count});
            connection.execute("INSERT INTO _portia_local.dbt_owners VALUES(?1,?2,?3,?4) ON CONFLICT(relation_name) DO UPDATE SET model_id=excluded.model_id,task_id=excluded.task_id,revision_id=excluded.revision_id",params![identity.model_name,identity.model_id.to_string(),identity.task_id.to_string(),identity.revision_id.to_string()]).map_err(|e|e.to_string())?;
            crate::sql_engine::local_changes::append(
                &connection,
                identity.task_id,
                &identity.model_name,
                "dbt_build",
                &result,
            )?;
            connection
                .execute(
                    "INSERT INTO _portia_local.dbt_promotions VALUES(?1,?2,?3)",
                    params![
                        identity.task_id.to_string(),
                        result.to_string(),
                        now_millis()
                    ],
                )
                .map_err(|e| e.to_string())?;
            if cancellation.is_cancelled() {
                return Err("dbt promotion cancelled before commit".into());
            }
            connection
                .execute_batch("COMMIT")
                .map_err(|e| e.to_string())?;
            Ok(result)
        })();
        if result.is_err() {
            let _ = connection.execute_batch("ROLLBACK");
        }
        result
    }
}

#[derive(Default)]
pub struct DuckDbLocalSnapshot;
impl crate::dbt::local::execution::LocalDbtSnapshot for DuckDbLocalSnapshot {
    fn stage(
        &self,
        active: &Path,
        snapshot: &Path,
        cancellation: &Cancellation,
    ) -> Result<(), String> {
        use std::io::{Read, Write};
        if cancellation.is_cancelled() {
            return Err("dbt snapshot cancelled".into());
        }
        {
            let connection = Connection::open(active).map_err(|e| e.to_string())?;
            cancellation.register(EngineInterrupt::DuckDb(connection.interrupt_handle()));
            connection
                .execute_batch("CHECKPOINT")
                .map_err(|e| e.to_string())?;
        }
        let mut source = std::fs::File::open(active).map_err(|e| e.to_string())?;
        let mut target = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(snapshot)
            .map_err(|e| e.to_string())?;
        let mut buffer = vec![0_u8; 64 * 1024];
        loop {
            if cancellation.is_cancelled() {
                return Err("dbt snapshot cancelled".into());
            }
            let size = source.read(&mut buffer).map_err(|e| e.to_string())?;
            if size == 0 {
                break;
            }
            target
                .write_all(&buffer[..size])
                .map_err(|e| e.to_string())?;
        }
        target.sync_all().map_err(|e| e.to_string())
    }
}
