use std::{sync::Arc, time::Instant};

use crate::models::{ColumnSchema, QueryResult, TableSchema};

pub const MAX_RESULT_ROWS: usize = 1_000;

pub enum EngineInterrupt {
    DuckDb(Arc<duckdb::InterruptHandle>),
    Sqlite(rusqlite::InterruptHandle),
}

impl EngineInterrupt {
    pub fn interrupt(&self) {
        match self {
            Self::DuckDb(handle) => handle.interrupt(),
            Self::Sqlite(handle) => handle.interrupt(),
        }
    }
}

pub async fn schema(provider_type: String, db_path: String) -> Result<Vec<TableSchema>, String> {
    tokio::task::spawn_blocking(move || schema_sync(&provider_type, &db_path))
        .await
        .map_err(|error| error.to_string())?
}

pub async fn query<F>(
    provider_type: String,
    db_path: String,
    sql: String,
    register_interrupt: F,
) -> QueryResult
where
    F: FnOnce(EngineInterrupt) + Send + 'static,
{
    let started = Instant::now();
    let result = tokio::task::spawn_blocking(move || {
        query_sync(&provider_type, &db_path, &sql, register_interrupt)
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    let execution_time_ms = (started.elapsed().as_secs_f64() * 100_000.0).round() / 100.0;

    match result {
        Ok((columns, rows, truncated)) => QueryResult {
            row_count: rows.len(),
            columns,
            rows,
            execution_time_ms,
            truncated,
            error: None,
        },
        Err(error) => QueryResult {
            columns: Vec::new(),
            rows: Vec::new(),
            execution_time_ms,
            row_count: 0,
            truncated: false,
            error: Some(error),
        },
    }
}

fn schema_sync(provider_type: &str, db_path: &str) -> Result<Vec<TableSchema>, String> {
    match provider_type {
        "DUCKDB" => duckdb_schema(db_path),
        "SQLITE" => sqlite_schema(db_path),
        _ => Err(format!("Unsupported environment provider: {provider_type}")),
    }
}

fn query_sync<F>(
    provider_type: &str,
    db_path: &str,
    sql: &str,
    register_interrupt: F,
) -> Result<(Vec<String>, Vec<serde_json::Value>, bool), String>
where
    F: FnOnce(EngineInterrupt),
{
    match provider_type {
        "DUCKDB" => duckdb_query(db_path, sql, register_interrupt),
        "SQLITE" => sqlite_query(db_path, sql, register_interrupt),
        _ => Err(format!("Unsupported environment provider: {provider_type}")),
    }
}

fn quote_identifier(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

fn require_database_file(db_path: &str) -> Result<(), String> {
    if std::path::Path::new(db_path).is_file() {
        Ok(())
    } else {
        Err(format!("Environment database file not found: {db_path}"))
    }
}

fn open_duckdb_read_only(db_path: &str) -> Result<duckdb::Connection, String> {
    require_database_file(db_path)?;
    let config = duckdb::Config::default()
        .access_mode(duckdb::AccessMode::ReadOnly)
        .map_err(|error| error.to_string())?;
    duckdb::Connection::open_with_flags(db_path, config).map_err(|error| error.to_string())
}

fn duckdb_schema(db_path: &str) -> Result<Vec<TableSchema>, String> {
    let connection = open_duckdb_read_only(db_path)?;
    let mut statement = connection
        .prepare("SELECT table_name FROM information_schema.tables WHERE table_schema NOT IN ('information_schema', 'pg_catalog') ORDER BY table_name")
        .map_err(|error| error.to_string())?;
    let table_names = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;

    table_names
        .into_iter()
        .map(|table| {
            let row_count = connection
                .query_row(
                    &format!("SELECT COUNT(*) FROM {}", quote_identifier(&table)),
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())?;
            let escaped_table = table.replace('\'', "''");
            let mut columns = connection
                .prepare(&format!(
                    "SELECT column_name, data_type FROM information_schema.columns WHERE table_name = '{escaped_table}' ORDER BY ordinal_position"
                ))
                .map_err(|error| error.to_string())?;
            let columns = columns
                .query_map([], |row| {
                    Ok(ColumnSchema {
                        name: row.get(0)?,
                        type_name: row.get(1)?,
                        primary_key: false,
                    })
                })
                .map_err(|error| error.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| error.to_string())?;
            Ok(TableSchema {
                name: table,
                row_count,
                columns,
            })
        })
        .collect()
}

fn sqlite_schema(db_path: &str) -> Result<Vec<TableSchema>, String> {
    let connection = rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| format!("Failed to open SQLite database at '{db_path}': {error}"))?;
    let mut statement = connection
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .map_err(|error| error.to_string())?;
    let table_names = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;

    table_names
        .into_iter()
        .map(|table| {
            let row_count = connection
                .query_row(
                    &format!("SELECT COUNT(*) FROM {}", quote_identifier(&table)),
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())?;
            let mut columns = connection
                .prepare(&format!("PRAGMA table_info({})", quote_identifier(&table)))
                .map_err(|error| error.to_string())?;
            let columns = columns
                .query_map([], |row| {
                    Ok(ColumnSchema {
                        name: row.get(1)?,
                        type_name: row.get(2)?,
                        primary_key: row.get::<_, i32>(5)? > 0,
                    })
                })
                .map_err(|error| error.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| error.to_string())?;
            Ok(TableSchema {
                name: table,
                row_count,
                columns,
            })
        })
        .collect()
}

fn duckdb_query<F>(
    db_path: &str,
    sql: &str,
    register_interrupt: F,
) -> Result<(Vec<String>, Vec<serde_json::Value>, bool), String>
where
    F: FnOnce(EngineInterrupt),
{
    let connection = open_duckdb_read_only(db_path)?;
    register_interrupt(EngineInterrupt::DuckDb(connection.interrupt_handle()));
    let mut statement = connection.prepare(sql).map_err(|error| error.to_string())?;
    let mut rows = statement.query([]).map_err(|error| error.to_string())?;
    let column_count = rows.as_ref().map(|row| row.column_count()).unwrap_or(0);
    let columns = (0..column_count)
        .map(|index| {
            rows.as_ref()
                .and_then(|row| row.column_name(index).ok())
                .cloned()
                .unwrap_or_else(|| format!("col_{index}"))
        })
        .collect::<Vec<_>>();
    let mut result = Vec::new();

    while result.len() <= MAX_RESULT_ROWS {
        let Some(row) = rows.next().map_err(|error| error.to_string())? else {
            break;
        };
        let mut values = serde_json::Map::new();
        for (index, column) in columns.iter().enumerate() {
            let value = match row.get_ref(index).map_err(|error| error.to_string())? {
                duckdb::types::ValueRef::Null => serde_json::Value::Null,
                duckdb::types::ValueRef::Int(value) => serde_json::json!(value),
                duckdb::types::ValueRef::BigInt(value) => serde_json::json!(value),
                duckdb::types::ValueRef::Float(value) => serde_json::json!(value),
                duckdb::types::ValueRef::Double(value) => serde_json::json!(value),
                duckdb::types::ValueRef::Text(value) => {
                    serde_json::json!(String::from_utf8_lossy(value))
                }
                duckdb::types::ValueRef::Boolean(value) => serde_json::json!(value),
                _ => serde_json::Value::Null,
            };
            values.insert(column.clone(), value);
        }
        result.push(serde_json::Value::Object(values));
    }
    let truncated = result.len() > MAX_RESULT_ROWS;
    result.truncate(MAX_RESULT_ROWS);
    Ok((columns, result, truncated))
}

fn sqlite_query<F>(
    db_path: &str,
    sql: &str,
    register_interrupt: F,
) -> Result<(Vec<String>, Vec<serde_json::Value>, bool), String>
where
    F: FnOnce(EngineInterrupt),
{
    let connection = rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| format!("Failed to open backend SQLite file at '{db_path}': {error}"))?;
    register_interrupt(EngineInterrupt::Sqlite(connection.get_interrupt_handle()));
    let mut statement = connection.prepare(sql).map_err(|error| error.to_string())?;
    let columns = statement
        .column_names()
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    let mut rows = statement.query([]).map_err(|error| error.to_string())?;
    let mut result = Vec::new();

    while result.len() <= MAX_RESULT_ROWS {
        let Some(row) = rows.next().map_err(|error| error.to_string())? else {
            break;
        };
        let mut values = serde_json::Map::new();
        for (index, column) in columns.iter().enumerate() {
            let value = match row.get_ref(index).map_err(|error| error.to_string())? {
                rusqlite::types::ValueRef::Null => serde_json::Value::Null,
                rusqlite::types::ValueRef::Integer(value) => serde_json::json!(value),
                rusqlite::types::ValueRef::Real(value) => serde_json::json!(value),
                rusqlite::types::ValueRef::Text(value) => {
                    serde_json::json!(String::from_utf8_lossy(value))
                }
                rusqlite::types::ValueRef::Blob(value) => {
                    serde_json::json!(format!("<Blob {} bytes>", value.len()))
                }
            };
            values.insert(column.clone(), value);
        }
        result.push(serde_json::Value::Object(values));
    }
    let truncated = result.len() > MAX_RESULT_ROWS;
    result.truncate(MAX_RESULT_ROWS);
    Ok((columns, result, truncated))
}

#[cfg(test)]
mod tests {
    use super::{query_sync, schema_sync, MAX_RESULT_ROWS};

    #[test]
    fn queries_both_engines_read_only_with_capped_results() {
        let directory =
            std::env::temp_dir().join(format!("learnsql-engine-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let sqlite_path = directory.join("test.sqlite");
        let sqlite = rusqlite::Connection::open(&sqlite_path).unwrap();
        sqlite
            .execute_batch("CREATE TABLE items AS SELECT 1 AS id, 'one' AS name;")
            .unwrap();
        drop(sqlite);
        let duckdb_path = directory.join("test.duckdb");
        let duckdb = duckdb::Connection::open(&duckdb_path).unwrap();
        duckdb
            .execute_batch("CREATE TABLE items AS SELECT range AS id FROM range(0, 1002);")
            .unwrap();
        drop(duckdb);

        for (provider, path) in [("SQLITE", &sqlite_path), ("DUCKDB", &duckdb_path)] {
            let path = path.to_string_lossy();
            assert_eq!(schema_sync(provider, &path).unwrap()[0].name, "items");
            assert!(
                query_sync(provider, &path, "CREATE TABLE blocked (id INTEGER)", |_| {}).is_err()
            );
        }

        let (_, rows, truncated) = query_sync(
            "DUCKDB",
            &duckdb_path.to_string_lossy(),
            "SELECT * FROM items",
            |_| {},
        )
        .unwrap();
        assert_eq!(rows.len(), MAX_RESULT_ROWS);
        assert!(truncated);
        assert!(query_sync(
            "DUCKDB",
            &directory.join("missing.duckdb").to_string_lossy(),
            "SELECT 1",
            |_| {}
        )
        .is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }
}
