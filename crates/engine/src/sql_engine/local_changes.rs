//! Persistence adapter for the active database's transactional publication journal.
//! Call append only inside the feature's data transaction. No second writer is opened.
use duckdb::{params, Connection, OptionalExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;
#[derive(Debug, Serialize, Deserialize)]
pub struct CommittedChange {
    pub revision: i64,
    pub relation: String,
    pub kind: String,
    pub result: Value,
}
fn exists(connection: &Connection) -> Result<bool, String> {
    connection.query_row("SELECT count(*)>0 FROM information_schema.tables WHERE table_catalog=current_database() AND table_schema='_portia_local' AND table_name='changes'", [], |r| r.get(0)).map_err(|e|e.to_string())
}
pub fn revision(connection: &Connection) -> Result<i64, String> {
    if !exists(connection)? {
        return Ok(0);
    }
    connection
        .query_row(
            "SELECT coalesce(max(revision),0) FROM _portia_local.changes",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())
}
pub fn receipt(connection: &Connection, task: Uuid) -> Result<Option<CommittedChange>, String> {
    if !exists(connection)? {
        return Ok(None);
    }
    let row:Option<(i64,String,String,String)>=connection.query_row("SELECT revision,relation_name,kind,result FROM _portia_local.changes WHERE task_id=?1", [task.to_string()], |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional().map_err(|e|e.to_string())?;
    row.map(|(revision, relation, kind, result)| {
        Ok(CommittedChange {
            revision,
            relation,
            kind,
            result: serde_json::from_str(&result).map_err(|e| e.to_string())?,
        })
    })
    .transpose()
}
pub fn append(
    connection: &Connection,
    task: Uuid,
    relation: &str,
    kind: &str,
    result: &Value,
) -> Result<i64, String> {
    connection.execute_batch("CREATE SCHEMA IF NOT EXISTS _portia_local; CREATE TABLE IF NOT EXISTS _portia_local.changes(revision BIGINT PRIMARY KEY,task_id VARCHAR UNIQUE NOT NULL,relation_name VARCHAR NOT NULL,kind VARCHAR NOT NULL,result VARCHAR NOT NULL)").map_err(|e|e.to_string())?;
    if let Some(existing) = receipt(connection, task)? {
        if existing.relation != relation || existing.kind != kind || existing.result != *result {
            return Err("Conflicting change receipt".into());
        }
        return Ok(existing.revision);
    }
    let next = revision(connection)?
        .checked_add(1)
        .ok_or("Local revision limit exceeded")?;
    connection
        .execute(
            "INSERT INTO _portia_local.changes VALUES(?1,?2,?3,?4,?5)",
            params![next, task.to_string(), relation, kind, result.to_string()],
        )
        .map_err(|e| e.to_string())?;
    Ok(next)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changes_commit_and_rollback_with_the_data_and_receipts_are_idempotent() {
        let c = Connection::open_in_memory().unwrap();
        let id = Uuid::new_v4();
        let result = serde_json::json!({"rows":3});
        assert_eq!(revision(&c).unwrap(), 0);
        c.execute_batch("BEGIN; CREATE TABLE items(id INT)")
            .unwrap();
        assert_eq!(append(&c, id, "items", "import", &result).unwrap(), 1);
        c.execute_batch("ROLLBACK").unwrap();
        assert_eq!(revision(&c).unwrap(), 0);
        assert!(c.prepare("FROM items").is_err());
        c.execute_batch("BEGIN; CREATE TABLE items(id INT)")
            .unwrap();
        append(&c, id, "items", "import", &result).unwrap();
        c.execute_batch("COMMIT").unwrap();
        assert_eq!(receipt(&c, id).unwrap().unwrap().result, result);
        assert_eq!(append(&c, id, "items", "import", &result).unwrap(), 1);
        assert!(append(&c, id, "other", "import", &result).is_err());
        assert_eq!(
            append(&c, Uuid::new_v4(), "items", "dbt", &result).unwrap(),
            2
        );
    }
}
