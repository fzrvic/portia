use super::{
    quote_identifier, require_database_file, EngineInterrupt, QueryRows, SqlEngineDriver,
    MAX_RESULT_ROWS,
};
use crate::domain::data_schema::{RelationColumn, RelationSchema};

#[derive(Debug, Default, Clone, Copy)]
pub struct SqliteDriver;

impl SqliteDriver {
    pub fn new() -> Self {
        Self
    }
}

fn open_read_only(db_path: &str) -> Result<rusqlite::Connection, String> {
    require_database_file(db_path)?;
    rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| format!("Failed to open SQLite database at '{db_path}': {error}"))
}

impl SqlEngineDriver for SqliteDriver {
    fn inspect_schema(&self, db_path: &str) -> Result<Vec<RelationSchema>, String> {
        let connection = open_read_only(db_path)?;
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
                        Ok(RelationColumn {
                            name: row.get(1)?,
                            data_type: row.get(2)?,
                            primary_key: row.get::<_, i32>(5)? > 0,
                        })
                    })
                    .map_err(|error| error.to_string())?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| error.to_string())?;
                Ok(RelationSchema {
                    name: table,
                    row_count,
                    columns,
                })
            })
            .collect()
    }

    fn execute_query(
        &self,
        db_path: &str,
        sql: &str,
        register_interrupt: Box<dyn FnOnce(EngineInterrupt) + Send>,
    ) -> Result<QueryRows, String> {
        let connection = open_read_only(db_path)?;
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
}
