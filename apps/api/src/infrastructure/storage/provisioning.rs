use std::path::Path;

pub fn provision_environment_database(
    provider_type: &str,
    template_path: Option<&Path>,
    target_path: &Path,
) -> Result<(), String> {
    if let Some(parent) = target_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }

    match provider_type {
        "DUCKDB" => provision_duckdb(template_path, target_path),
        "SQLITE" => provision_sqlite(template_path, target_path),
        _ => Err(format!("Unsupported environment provider: {provider_type}")),
    }
}

fn provision_sqlite(template_path: Option<&Path>, target_path: &Path) -> Result<(), String> {
    if let Some(template_path) = template_path.filter(|path| path.exists()) {
        std::fs::copy(template_path, target_path).map_err(|error| error.to_string())?;
    } else {
        rusqlite::Connection::open(target_path).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn provision_duckdb(template_path: Option<&Path>, target_path: &Path) -> Result<(), String> {
    let temporary_path = target_path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let result = provision_duckdb_file(template_path, &temporary_path);
    match result {
        Ok(()) => std::fs::rename(&temporary_path, target_path).map_err(|error| error.to_string()),
        Err(error) => {
            let _ = std::fs::remove_file(&temporary_path);
            Err(error)
        }
    }
}

fn provision_duckdb_file(template_path: Option<&Path>, target_path: &Path) -> Result<(), String> {
    let target = duckdb::Connection::open(target_path).map_err(|error| error.to_string())?;
    let Some(template_path) = template_path.filter(|path| path.exists()) else {
        return Ok(());
    };

    let source = rusqlite::Connection::open_with_flags(
        template_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|error| error.to_string())?;

    let mut tables = source
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .map_err(|error| error.to_string())?;
    let table_names = tables
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;

    for table_name in table_names {
        let quoted_table = quote_identifier(&table_name);
        let mut columns = source
            .prepare(&format!("PRAGMA table_info({quoted_table})"))
            .map_err(|error| error.to_string())?;
        let column_defs = columns
            .query_map([], |row| {
                Ok((row.get::<_, String>(1)?, row.get::<_, String>(2)?))
            })
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;

        let definition = column_defs
            .iter()
            .map(|(name, type_name)| {
                format!(
                    "{} {}",
                    quote_identifier(name),
                    if type_name.is_empty() {
                        "VARCHAR"
                    } else {
                        type_name
                    }
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        target
            .execute_batch(&format!("CREATE TABLE {quoted_table} ({definition})"))
            .map_err(|error| error.to_string())?;

        let mut select = source
            .prepare(&format!("SELECT * FROM {quoted_table}"))
            .map_err(|error| error.to_string())?;
        let mut rows = select.query([]).map_err(|error| error.to_string())?;
        while let Some(row) = rows.next().map_err(|error| error.to_string())? {
            let values = (0..column_defs.len())
                .map(|index| {
                    sqlite_value_to_sql(row.get_ref(index).map_err(|error| error.to_string())?)
                })
                .collect::<Result<Vec<_>, _>>()?;
            target
                .execute_batch(&format!(
                    "INSERT INTO {quoted_table} VALUES ({})",
                    values.join(", ")
                ))
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn quote_identifier(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

fn sqlite_value_to_sql(value: rusqlite::types::ValueRef<'_>) -> Result<String, String> {
    Ok(match value {
        rusqlite::types::ValueRef::Null => "NULL".to_string(),
        rusqlite::types::ValueRef::Integer(value) => value.to_string(),
        rusqlite::types::ValueRef::Real(value) => value.to_string(),
        rusqlite::types::ValueRef::Text(value) => {
            format!("'{}'", String::from_utf8_lossy(value).replace('\'', "''"))
        }
        rusqlite::types::ValueRef::Blob(value) => format!(
            "X'{}'",
            value
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<String>()
        ),
    })
}

// #[cfg(test)]
// mod tests {
//     use super::provision_environment_database;

//     #[test]
//     fn provisions_a_native_duckdb_database_from_a_sqlite_template() {
//         let directory =
//             std::env::temp_dir().join(format!("learnsql-storage-{}", uuid::Uuid::new_v4()));
//         std::fs::create_dir_all(&directory).unwrap();
//         let source_path = directory.join("source.sqlite");
//         let target_path = directory.join("target.duckdb");
//         let source = rusqlite::Connection::open(&source_path).unwrap();
//         source.execute_batch("CREATE TABLE artists (id INTEGER, name TEXT); INSERT INTO artists VALUES (1, 'AC/DC');").unwrap();

//         provision_environment_database("DUCKDB", Some(&source_path), &target_path).unwrap();
//         provision_environment_database("DUCKDB", Some(&source_path), &target_path).unwrap();

//         let target = duckdb::Connection::open(&target_path).unwrap();
//         let artist: String = target
//             .query_row("SELECT name FROM artists WHERE id = 1", [], |row| {
//                 row.get(0)
//             })
//             .unwrap();
//         assert_eq!(artist, "AC/DC");
//         std::fs::remove_dir_all(directory).unwrap();
//     }
// }
