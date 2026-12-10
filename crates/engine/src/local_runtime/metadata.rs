use rusqlite::Connection;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone)]
pub struct Metadata {
    path: PathBuf,
}
impl Metadata {
    pub fn open(path: PathBuf, version: i64, schema: &str) -> Result<Self, String> {
        let store = Self { path };
        let mut connection = store.connect()?;
        connection
            .pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| e.to_string())?;
        let transaction = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let current: i64 = transaction
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(|e| e.to_string())?;
        if current > version {
            return Err("Local metadata was created by a newer application".into());
        }
        if current == 0 {
            transaction
                .execute_batch(schema)
                .map_err(|e| e.to_string())?;
            transaction
                .pragma_update(None, "user_version", version)
                .map_err(|e| e.to_string())?;
        } else if current != version {
            return Err("Missing local metadata migration".into());
        }
        transaction.commit().map_err(|e| e.to_string())?;
        Ok(store)
    }
    pub fn open_versioned(path: PathBuf, migrations: &[&str]) -> Result<Self, String> {
        let store = Self { path };
        let mut connection = store.connect()?;
        connection
            .pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| e.to_string())?;
        let tx = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let current: i64 = tx
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if current < 0 || current as usize > migrations.len() {
            return Err("Local metadata was created by a newer application".into());
        }
        for (index, migration) in migrations.iter().enumerate().skip(current as usize) {
            tx.execute_batch(migration).map_err(|e| e.to_string())?;
            tx.pragma_update(None, "user_version", index as i64 + 1)
                .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(store)
    }
    pub fn connect(&self) -> Result<Connection, String> {
        let connection = Connection::open(&self.path).map_err(|e| e.to_string())?;
        connection
            .busy_timeout(Duration::from_secs(5))
            .map_err(|e| e.to_string())?;
        connection
            .execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
            .map_err(|e| e.to_string())?;
        Ok(connection)
    }
}

/// SQLite's OS locks are released by the operating system after a crash.
/// This dedicated database holds no metadata, so task transactions remain short.
pub struct RuntimeLease {
    _connection: Connection,
}
impl RuntimeLease {
    pub fn acquire(root: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
        let connection =
            Connection::open(root.join("runtime.lock.sqlite")).map_err(|e| e.to_string())?;
        connection
            .busy_timeout(Duration::ZERO)
            .map_err(|e| e.to_string())?;
        connection
            .execute_batch("BEGIN EXCLUSIVE; CREATE TABLE IF NOT EXISTS lease (id INTEGER);")
            .map_err(|_| "This local runtime is already open in another process".to_string())?;
        Ok(Self {
            _connection: connection,
        })
    }
}

pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lease_is_exclusive_and_released_on_drop() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let first = RuntimeLease::acquire(&root).unwrap();
        assert!(RuntimeLease::acquire(&root).is_err());
        drop(first);
        drop(RuntimeLease::acquire(&root).unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn migrations_rollback_and_reject_a_future_version() {
        let path = std::env::temp_dir().join(format!("{}.sqlite", uuid::Uuid::new_v4()));
        assert!(Metadata::open(
            path.clone(),
            1,
            "CREATE TABLE one(id INTEGER); INVALID SQL;"
        )
        .is_err());
        let metadata = Metadata::open(path.clone(), 1, "CREATE TABLE one(id INTEGER);").unwrap();
        metadata
            .connect()
            .unwrap()
            .pragma_update(None, "user_version", 2)
            .unwrap();
        assert!(Metadata::open(path.clone(), 1, "").is_err());
        drop(metadata);
        std::fs::remove_file(path).unwrap();
    }
}
