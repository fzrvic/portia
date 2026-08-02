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

export interface InitProgress {
  phase: 'fetching_bundle' | 'downloading_worker' | 'downloading_wasm' | 'instantiating' | 'loading_dataset' | 'ready';
  loadedBytes: number;
  totalBytes: number;
  percentage: number;
  message: string;
}

let dbInstance: duckdb.AsyncDuckDB | null = null;
let connInstance: duckdb.AsyncDuckDBConnection | null = null;
let isInitializing = false;

async function fetchWithProgress(
  url: string,
  onProgress?: (loaded: number, total: number, pct: number) => void
): Promise<Uint8Array> {
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`Failed to fetch ${url}: HTTP ${response.status}`);
  }

  const contentLength = response.headers.get('content-length');
  const totalBytes = contentLength ? parseInt(contentLength, 10) : 0;
  let loadedBytes = 0;

  if (!response.body) {
    const arrayBuf = await response.arrayBuffer();
    if (onProgress) onProgress(arrayBuf.byteLength, arrayBuf.byteLength, 100);
    return new Uint8Array(arrayBuf);
  }

  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];

  while (true) {
    const { done, value } = await reader.read();
    if (done) break;
    if (value) {
      chunks.push(value);
      loadedBytes += value.length;
      if (onProgress) {
        const pct = totalBytes ? Math.min(100, Math.round((loadedBytes / totalBytes) * 100)) : 0;
        onProgress(loadedBytes, totalBytes, pct);
      }
    }
  }

  const combined = new Uint8Array(loadedBytes);
  let offset = 0;
  for (const chunk of chunks) {
    combined.set(chunk, offset);
    offset += chunk.length;
  }

  return combined;
}

export async function initDuckDB(
  onProgress?: (progress: InitProgress) => void
): Promise<duckdb.AsyncDuckDB> {
  if (dbInstance) return dbInstance;
  if (isInitializing) {
    while (isInitializing) {
      await new Promise((r) => setTimeout(r, 100));
    }
    if (dbInstance) return dbInstance;
  }

  isInitializing = true;
  try {
    if (onProgress) {
      onProgress({
        phase: 'fetching_bundle',
        loadedBytes: 0,
        totalBytes: 0,
        percentage: 5,
        message: 'Locating optimal DuckDB WASM bundle...',
      });
    }

    const DUCKDB_BUNDLES = await duckdb.getJsDelivrBundles();
    const bundle = await duckdb.selectBundle(DUCKDB_BUNDLES);

    // 1. Download Worker Script
    if (onProgress) {
      onProgress({
        phase: 'downloading_worker',
        loadedBytes: 0,
        totalBytes: 0,
        percentage: 15,
        message: 'Downloading DuckDB worker script...',
      });
    }

    let worker: Worker;
    if (bundle.mainWorker && (bundle.mainWorker.startsWith('http://') || bundle.mainWorker.startsWith('https://'))) {
      const workerBytes = await fetchWithProgress(bundle.mainWorker, (loaded, total, pct) => {
        if (onProgress) {
          onProgress({
            phase: 'downloading_worker',
            loadedBytes: loaded,
            totalBytes: total,
            percentage: 15 + Math.round(pct * 0.15),
            message: `Downloading worker script (${(loaded / (1024 * 1024)).toFixed(2)} MB)...`,
          });
        }
      });
      const blob = new Blob([workerBytes as any], { type: 'application/javascript' });
      worker = new Worker(URL.createObjectURL(blob));
    } else {
      worker = new Worker(bundle.mainWorker!);
    }

    // 2. Download WASM Module
    if (onProgress) {
      onProgress({
        phase: 'downloading_wasm',
        loadedBytes: 0,
        totalBytes: 0,
        percentage: 30,
        message: 'Downloading DuckDB WASM engine module (~25 MB)...',
      });
    }

    let mainModuleUrl = bundle.mainModule;
    if (bundle.mainModule && (bundle.mainModule.startsWith('http://') || bundle.mainModule.startsWith('https://'))) {
      const wasmBytes = await fetchWithProgress(bundle.mainModule, (loaded, total, pct) => {
        if (onProgress) {
          onProgress({
            phase: 'downloading_wasm',
            loadedBytes: loaded,
            totalBytes: total,
            percentage: 30 + Math.round(pct * 0.5), // 30% to 80%
            message: `Downloading WASM binary: ${(loaded / (1024 * 1024)).toFixed(1)} ${
              total ? `/ ${(total / (1024 * 1024)).toFixed(1)} MB` : 'MB'
            } (${pct}%)`,
          });
        }
      });

      const wasmBlob = new Blob([wasmBytes as any], { type: 'application/wasm' });
      mainModuleUrl = URL.createObjectURL(wasmBlob);
    }

    // 3. Instantiate Engine
    if (onProgress) {
      onProgress({
        phase: 'instantiating',
        loadedBytes: 0,
        totalBytes: 0,
        percentage: 85,
        message: 'Instantiating DuckDB WebAssembly engine...',
      });
    }

    const logger = new duckdb.ConsoleLogger(duckdb.LogLevel.WARNING);
    const db = new duckdb.AsyncDuckDB(logger, worker);
    await db.instantiate(mainModuleUrl, bundle.pthreadWorker);

    dbInstance = db;
    connInstance = await db.connect();

    if (onProgress) {
      onProgress({
        phase: 'ready',
        loadedBytes: 0,
        totalBytes: 0,
        percentage: 100,
        message: 'DuckDB Engine initialized successfully!',
      });
    }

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

export async function loadSQLiteBuffer(fileName: string, buffer: Uint8Array): Promise<string> {
  const db = await initDuckDB();
  const conn = await getConnection();

  await db.registerFileBuffer(fileName, buffer);

  try {
    await conn.query(`INSTALL sqlite; LOAD sqlite;`);
    const schemaName = fileName.replace(/[^a-zA-Z0-9_]/g, '_').replace(/^_/, '');
    
    try {
      await conn.query(`DETACH ${schemaName};`);
    } catch (_) {}

    await conn.query(`ATTACH '${fileName}' AS ${schemaName} (TYPE SQLITE);`);
    try {
      const tablesRes = await conn.query(`SELECT table_name FROM information_schema.tables WHERE table_schema = '${schemaName}'`);
      const tables = tablesRes.toArray().map((r: any) => r.toJSON().table_name);
      for (const t of tables) {
        if (t) {
          await conn.query(`CREATE OR REPLACE TABLE main."${t}" AS SELECT * FROM ${schemaName}."${t}";`);
        }
      }
      await conn.query(`USE main;`);
    } catch (_) {}
    return schemaName;
  } catch (attachErr) {
    console.warn('SQLite scanner attach failed, falling back to direct table copy:', attachErr);
    return 'main';
  }
}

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

export async function getSchema(): Promise<TableSchema[]> {
  try {
    const conn = await getConnection();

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

export async function getTableSample(tableName: string, limit: number = 20): Promise<QueryResult> {
  const safeName = tableName.replace(/"/g, '""');
  return executeQuery(`SELECT * FROM "${safeName}" LIMIT ${limit};`);
}
