//! SQLite is an import source, never an interactive query provider.
use crate::sql_engine::quote_identifier;
use duckdb::{params_from_iter, types::Value, Connection};
use rusqlite::{types::ValueRef, OpenFlags};
use std::path::Path;

/// Import one source table atomically. The caller owns the target writer.
/// Unsupported SQLite affinities fail before changing the target database.
pub fn import_table(source: &Path, table: &str, target: &Connection) -> Result<usize, String> {
    import_table_cancellable(source, table, target, || false)
}

pub fn import_table_cancellable(
    source: &Path,
    table: &str,
    target: &Connection,
    cancelled: impl Fn() -> bool,
) -> Result<usize, String> {
    import_table_with_hook(source, table, target, cancelled, |_, _| Ok(()))
}

/// The hook participates in the data transaction; an error rolls back the import.
pub fn import_table_with_hook(
    source: &Path,
    table: &str,
    target: &Connection,
    cancelled: impl Fn() -> bool,
    before_commit: impl FnOnce(&Connection, usize) -> Result<(), String>,
) -> Result<usize, String> {
    if cancelled() {
        return Err("SQLite import cancelled".into());
    }
    let source = rusqlite::Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    source.execute_batch("BEGIN").map_err(|e| e.to_string())?;
    let name = quote_identifier(table);
    let mut info = source
        .prepare(&format!("PRAGMA table_info({name})"))
        .map_err(|e| e.to_string())?;
    let columns = info
        .query_map([], |row| {
            Ok((row.get::<_, String>(1)?, row.get::<_, String>(2)?))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if columns.is_empty() {
        return Err("Source table does not exist or has no columns".into());
    }
    let definitions = columns
        .iter()
        .map(|(name, kind)| {
            let kind = kind.to_uppercase();
            let mapped = if kind.contains("INT") {
                "BIGINT"
            } else if kind.contains("CHAR") || kind.contains("TEXT") || kind.contains("CLOB") {
                "VARCHAR"
            } else if kind.contains("REAL") || kind.contains("FLOA") || kind.contains("DOUB") {
                "DOUBLE"
            } else if kind == "BLOB" {
                "BLOB"
            } else {
                return Err(format!("Unsupported SQLite declared type: {kind}"));
            };
            Ok(format!("{} {mapped}", quote_identifier(name)))
        })
        .collect::<Result<Vec<_>, String>>()?;
    target
        .execute_batch("BEGIN TRANSACTION")
        .map_err(|e| e.to_string())?;
    let result = (|| {
        target
            .execute_batch(&format!("CREATE TABLE {name} ({})", definitions.join(",")))
            .map_err(|e| e.to_string())?;
        let placeholders = vec!["?"; columns.len()].join(",");
        let mut insert = target
            .prepare(&format!("INSERT INTO {name} VALUES ({placeholders})"))
            .map_err(|e| e.to_string())?;
        let mut select = source
            .prepare(&format!("SELECT * FROM {name}"))
            .map_err(|e| e.to_string())?;
        let mut rows = select.query([]).map_err(|e| e.to_string())?;
        let mut count = 0;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            if cancelled() {
                return Err("SQLite import cancelled".into());
            }
            let values = (0..columns.len())
                .map(|i| {
                    Ok(match row.get_ref(i).map_err(|e| e.to_string())? {
                        ValueRef::Null => Value::Null,
                        ValueRef::Integer(v) => Value::BigInt(v),
                        ValueRef::Real(v) => Value::Double(v),
                        ValueRef::Text(v) => {
                            Value::Text(String::from_utf8(v.to_vec()).map_err(|e| e.to_string())?)
                        }
                        ValueRef::Blob(v) => Value::Blob(v.to_vec()),
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            insert
                .execute(params_from_iter(values))
                .map_err(|e| e.to_string())?;
            count += 1;
        }
        if cancelled() {
            return Err("SQLite import cancelled".into());
        }
        before_commit(target, count)?;
        if cancelled() {
            return Err("SQLite import cancelled".into());
        }
        target.execute_batch("COMMIT").map_err(|e| e.to_string())?;
        Ok(count)
    })();
    if result.is_err() {
        let _ = target.execute_batch("ROLLBACK");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_quoted_names_and_values_and_preserves_source() {
        let path = std::env::temp_dir().join(format!("{}.sqlite", uuid::Uuid::new_v4()));
        let source = rusqlite::Connection::open(&path).unwrap();
        source.execute_batch("CREATE TABLE \"odd\"\"table\" (id INTEGER, label TEXT, payload BLOB, amount REAL); INSERT INTO \"odd\"\"table\" VALUES (1, 'café', X'0102', NULL);").unwrap();
        drop(source);
        let target = Connection::open_in_memory().unwrap();
        assert_eq!(import_table(&path, "odd\"table", &target).unwrap(), 1);
        assert_eq!(
            target
                .query_row("SELECT label FROM \"odd\"\"table\"", [], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            "café"
        );
        assert!(import_table(&path, "missing", &target).is_err());
        assert!(import_table(&path, "odd\"table", &target).is_err());
        assert_eq!(
            target
                .query_row("SELECT count(*) FROM \"odd\"\"table\"", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn failed_conversion_rolls_back_the_entire_table() {
        let path = std::env::temp_dir().join(format!("{}.sqlite", uuid::Uuid::new_v4()));
        let source = rusqlite::Connection::open(&path).unwrap();
        source
            .execute_batch(
                "CREATE TABLE items (id INTEGER); INSERT INTO items VALUES (1), ('invalid');",
            )
            .unwrap();
        drop(source);
        let target = Connection::open_in_memory().unwrap();
        assert!(import_table(&path, "items", &target).is_err());
        assert!(target.prepare("SELECT * FROM items").is_err());
        std::fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
mod cancellation_tests {
    #[test]
    fn cancellation_rolls_back_a_partially_imported_table() {
        let path = std::env::temp_dir().join(format!("{}.sqlite", uuid::Uuid::new_v4()));
        let source = rusqlite::Connection::open(&path).unwrap();
        source
            .execute_batch("CREATE TABLE items(id INTEGER); INSERT INTO items VALUES(1),(2),(3);")
            .unwrap();
        drop(source);
        let target = duckdb::Connection::open_in_memory().unwrap();
        let checks = std::cell::Cell::new(0);
        assert!(
            super::import_table_cancellable(&path, "items", &target, || {
                checks.set(checks.get() + 1);
                checks.get() >= 3
            })
            .is_err()
        );
        assert!(target.prepare("SELECT * FROM items").is_err());
        std::fs::remove_file(path).unwrap();
    }
}
