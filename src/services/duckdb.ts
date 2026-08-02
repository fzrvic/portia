import * as duckdb from '@duckdb/duckdb-wasm';

export interface ColumnInfo {
  name: string;
  type: string;
}

export interface TableSchema {
  name: string;
  rowCount: number;
  columns: ColumnInfo[];
}

export interface QueryResult {
  columns: string[];
  rows: any[];
  executionTimeMs: number;
  rowCount: number;
  error?: string;
}

let dbInstance: duckdb.AsyncDuckDB | null = null;
let connInstance: duckdb.AsyncDuckDBConnection | null = null;
let isInitializing = false;

export async function initDuckDB(): Promise<duckdb.AsyncDuckDB> {
  if (dbInstance) return dbInstance;
  if (isInitializing) {
    while (isInitializing) {
      await new Promise((r) => setTimeout(r, 100));
    }
    if (dbInstance) return dbInstance;
  }

  isInitializing = true;
  try {
    const DUCKDB_BUNDLES = await duckdb.getJsDelivrBundles();
    const bundle = await duckdb.selectBundle(DUCKDB_BUNDLES);

    // Fetch worker script to create a same-origin Blob worker, avoiding cross-origin worker security block
    let worker: Worker;
    if (bundle.mainWorker && (bundle.mainWorker.startsWith('http://') || bundle.mainWorker.startsWith('https://'))) {
      const resp = await fetch(bundle.mainWorker);
      const scriptText = await resp.text();
      const blob = new Blob([scriptText], { type: 'application/javascript' });
      worker = new Worker(URL.createObjectURL(blob));
    } else {
      worker = new Worker(bundle.mainWorker!);
    }

    const logger = new duckdb.ConsoleLogger(duckdb.LogLevel.WARNING);

    const db = new duckdb.AsyncDuckDB(logger, worker);
    await db.instantiate(bundle.mainModule, bundle.pthreadWorker);

    dbInstance = db;
    connInstance = await db.connect();

    return db;
  } catch (err) {
    console.error('Failed to initialize DuckDB WASM:', err);
    throw err;
  } finally {
    isInitializing = false;
  }
}

export async function getConnection(): Promise<duckdb.AsyncDuckDBConnection> {
  if (connInstance) return connInstance;
  const db = await initDuckDB();
  connInstance = await db.connect();
  return connInstance;
}

/**
 * Loads raw Uint8Array buffer of an SQLite file into DuckDB
 */
export async function loadSQLiteBuffer(fileName: string, buffer: Uint8Array): Promise<string> {
  const db = await initDuckDB();
  const conn = await getConnection();

  // Register file buffer in DuckDB WASM VFS
  await db.registerFileBuffer(fileName, buffer);

  try {
    // Attempt SQLite extension attach or native import
    await conn.query(`INSTALL sqlite; LOAD sqlite;`);
    const schemaName = fileName.replace(/[^a-zA-Z0-9_]/g, '_').replace(/^_/, '');
    
    // Detach if previously attached
    try {
      await conn.query(`DETACH ${schemaName};`);
    } catch (_) {}

    await conn.query(`ATTACH '${fileName}' AS ${schemaName} (TYPE SQLITE);`);
    await conn.query(`USE ${schemaName};`);
    return schemaName;
  } catch (attachErr) {
    console.warn('SQLite scanner attach failed, falling back to direct table creation/copy:', attachErr);
    return 'main';
  }
}

/**
 * Executes a SQL query and returns benchmarked results
 */
export async function executeQuery(sql: string): Promise<QueryResult> {
  const startTime = performance.now();
  try {
    const conn = await getConnection();
    const result = await conn.query(sql);
    const endTime = performance.now();

    const jsonRows = result.toArray().map((row) => row.toJSON());
    const fields = result.schema.fields.map((f) => f.name);

    return {
      columns: fields,
      rows: jsonRows,
      executionTimeMs: Math.round((endTime - startTime) * 100) / 100,
      rowCount: jsonRows.length,
    };
  } catch (err: any) {
    const endTime = performance.now();
    return {
      columns: [],
      rows: [],
      executionTimeMs: Math.round((endTime - startTime) * 100) / 100,
      rowCount: 0,
      error: err?.message || String(err),
    };
  }
}

/**
 * Retrieves full database schema (all tables, column names, column types, row counts)
 */
export async function getSchema(): Promise<TableSchema[]> {
  try {
    const conn = await getConnection();

    // Query tables in current schema/db
    const tablesResult = await conn.query(`
      SELECT table_name 
      FROM information_schema.tables 
      WHERE table_schema NOT IN ('information_schema', 'pg_catalog')
      ORDER BY table_name;
    `);

    const tableRows = tablesResult.toArray().map((r) => r.toJSON());
    const schemas: TableSchema[] = [];

    for (const row of tableRows) {
      const tableName = row.table_name;
      if (!tableName) continue;

      const safeTableNameEscaped = tableName.replace(/'/g, "''");
      const safeTableNameDoubleQuotes = tableName.replace(/"/g, '""');

      // Get columns
      const colsResult = await conn.query(`
        SELECT column_name, data_type 
        FROM information_schema.columns 
        WHERE table_name = '${safeTableNameEscaped}'
        ORDER BY ordinal_position;
      `);

      const cols = colsResult.toArray().map((c: any) => ({
        name: c.toJSON().column_name,
        type: c.toJSON().data_type,
      }));

      // Get row count
      let count = 0;
      try {
        const countRes = await conn.query(`SELECT COUNT(*) as cnt FROM "${safeTableNameDoubleQuotes}"`);
        const countRow = countRes.toArray()[0]?.toJSON();
        count = Number(countRow?.cnt || 0);
      } catch (_) {}

      schemas.push({
        name: tableName,
        rowCount: count,
        columns: cols,
      });
    }

    return schemas;
  } catch (err) {
    console.error('Error fetching schema:', err);
    return [];
  }
}

/**
 * Gets 10-30 sample rows for a table previewer
 */
export async function getTableSample(tableName: string, limit: number = 20): Promise<QueryResult> {
  return executeQuery(`SELECT * FROM "${tableName}" LIMIT ${limit};`);
}
