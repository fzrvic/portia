use super::{
    quote_identifier, require_database_file, EngineInterrupt, QueryRows, SqlEngineDriver,
    MAX_RESULT_ROWS,
};
use crate::schema::{RelationColumn, RelationSchema};

#[derive(Debug, Default, Clone, Copy)]
pub struct DuckDbDriver;

impl DuckDbDriver {
    pub fn new() -> Self {
        Self
    }
}

fn open_read_only(db_path: &str, external_access: bool) -> Result<::duckdb::Connection, String> {
    require_database_file(db_path)?;
    let config = ::duckdb::Config::default()
        .access_mode(::duckdb::AccessMode::ReadOnly)
        .map_err(|error| error.to_string())?;
    let config = if external_access {
        config
    } else {
        config
            .enable_external_access(false)
            .and_then(|c| c.enable_autoload_extension(false))
            .and_then(|c| c.with("lock_configuration", "true"))
            .and_then(|c| c.max_memory("512MB"))
            .and_then(|c| c.threads(2))
            .map_err(|e| e.to_string())?
    };
    ::duckdb::Connection::open_with_flags(db_path, config).map_err(|error| error.to_string())
}

/// Local queries cannot install extensions, change configuration or write external files.
#[derive(Debug, Default, Clone, Copy)]
pub struct OfflineDuckDbDriver;
impl SqlEngineDriver for DuckDbDriver {
    fn inspect_schema(&self, db_path: &str) -> Result<Vec<RelationSchema>, String> {
        inspect_schema(db_path, true)
    }
    fn execute_query(
        &self,
        db_path: &str,
        sql: &str,
        register_interrupt: Box<dyn FnOnce(EngineInterrupt) + Send>,
    ) -> Result<QueryRows, String> {
        execute_query(db_path, sql, register_interrupt, true)
    }
}
impl SqlEngineDriver for OfflineDuckDbDriver {
    fn inspect_schema(&self, db_path: &str) -> Result<Vec<RelationSchema>, String> {
        inspect_schema(db_path, false)
    }
    fn execute_query(
        &self,
        db_path: &str,
        sql: &str,
        register_interrupt: Box<dyn FnOnce(EngineInterrupt) + Send>,
    ) -> Result<QueryRows, String> {
        execute_query(db_path, sql, register_interrupt, false)
    }
}
fn inspect_schema(db_path: &str, external_access: bool) -> Result<Vec<RelationSchema>, String> {
    let connection = open_read_only(db_path, external_access)?;
    let mut statement = connection
            .prepare("SELECT table_schema, table_name FROM information_schema.tables WHERE table_schema NOT IN ('information_schema', 'pg_catalog') ORDER BY table_schema, table_name")
            .map_err(|error| error.to_string())?;
    let table_names = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;

    table_names
            .into_iter()
            .map(|(schema, table)| {
                let qualified =
                    format!("{}.{}", quote_identifier(&schema), quote_identifier(&table));
                let row_count = connection
                    .query_row(
                        &format!("SELECT COUNT(*) FROM {qualified}"),
                        [],
                        |row| row.get(0),
                    )
                    .map_err(|error| error.to_string())?;
                let escaped_table = table.replace('\'', "''");
                let escaped_schema = schema.replace('\'', "''");
                let mut columns = connection
                    .prepare(&format!(
                        "SELECT column_name, data_type FROM information_schema.columns WHERE table_schema = '{escaped_schema}' AND table_name = '{escaped_table}' ORDER BY ordinal_position"
                    ))
                    .map_err(|error| error.to_string())?;
                let columns = columns
                    .query_map([], |row| {
                        Ok(RelationColumn {
                            name: row.get(0)?,
                            data_type: row.get(1)?,
                            primary_key: false,
                        })
                    })
                    .map_err(|error| error.to_string())?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| error.to_string())?;
                Ok(RelationSchema {
                    name: format!("{schema}.{table}"),
                    row_count,
                    columns,
                })
            })
            .collect()
}
fn execute_query(
    db_path: &str,
    sql: &str,
    register_interrupt: Box<dyn FnOnce(EngineInterrupt) + Send>,
    external_access: bool,
) -> Result<QueryRows, String> {
    let connection = open_read_only(db_path, external_access)?;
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
                ::duckdb::types::ValueRef::Null => serde_json::Value::Null,
                ::duckdb::types::ValueRef::Int(value) => serde_json::json!(value),
                ::duckdb::types::ValueRef::BigInt(value) => serde_json::json!(value),
                ::duckdb::types::ValueRef::Float(value) => serde_json::json!(value),
                ::duckdb::types::ValueRef::Double(value) => serde_json::json!(value),
                ::duckdb::types::ValueRef::Text(value) => {
                    serde_json::json!(String::from_utf8_lossy(value))
                }
                ::duckdb::types::ValueRef::Boolean(value) => serde_json::json!(value),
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
