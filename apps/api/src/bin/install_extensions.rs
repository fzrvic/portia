fn main() {
    let connection = duckdb::Connection::open_in_memory().expect("open DuckDB");
    connection
        .execute_batch("INSTALL ducklake; INSTALL httpfs; INSTALL sqlite; LOAD ducklake; LOAD httpfs; LOAD sqlite;")
        .expect("download version-matched DuckLake and SQLite extensions");
}
