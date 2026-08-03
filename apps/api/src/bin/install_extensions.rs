fn main() {
    let connection = duckdb::Connection::open_in_memory().expect("open DuckDB");
    connection
        .execute_batch("INSTALL ducklake; INSTALL sqlite; LOAD ducklake; LOAD sqlite;")
        .expect("download version-matched DuckLake and SQLite extensions");
}
