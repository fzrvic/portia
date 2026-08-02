export const API_BASE_URL = 'http://localhost:4000/api';

export interface User {
  id: string;
  email: string;
  name: string;
  created_at: string;
}

export interface Workspace {
  id: string;
  user_id: string;
  name: string;
  slug: string;
  description?: string;
  created_at: string;
}

export interface QueryEngine {
  id: string;
  workspace_id: string;
  name: string;
  engine_type: string;
  config: any;
  created_at: string;
}

export interface Storage {
  id: string;
  workspace_id: string;
  engine_id?: string;
  name: string;
  storage_type: string;
  config: any;
  created_at: string;
}

export interface DatasetRecord {
  id: string;
  workspace_id: string;
  storage_id?: string;
  name: string;
  source_type: string;
  uri_or_path: string;
  table_count: number;
  created_at: string;
}

export interface DataEnvironment {
  id: string;
  workspace_id: string;
  name: string;
  provider_type: 'DUCKDB' | 'SQLITE';
  engine_type: string;
  storage_type: string;
  config: { db_path?: string; [key: string]: any };
  created_at: string;
}

export interface TableSchema {
  name: string;
  rowCount: number;
  columns: Array<{ name: string; type: string; primaryKey?: boolean }>;
}

export interface QueryResult {
  columns: string[];
  rows: Record<string, unknown>[];
  executionTimeMs: number;
  rowCount: number;
  truncated: boolean;
  error?: string;
}

export interface QueryExecutionRecord {
  id: string;
  workspace_id: string;
  environment_id?: string;
  query_engine_id?: string;
  dataset_id?: string;
  sql_text: string;
  purpose: 'EDITOR' | 'PREVIEW';
  status: string;
  execution_time_ms?: number;
  row_count?: number;
  error_message?: string;
  cancel_requested: boolean;
  executed_at: string;
  started_at?: string;
  completed_at?: string;
}

export async function fetchMe(): Promise<{ user: User; workspaces: Workspace[] } | null> {
  try {
    const res = await fetch(`${API_BASE_URL}/auth/me`);
    if (!res.ok) return null;
    return await res.json();
  } catch (err) {
    console.warn('Backend API offline or unreachable:', err);
    return null;
  }
}

export async function fetchWorkspaceDetails(workspaceId: string): Promise<{
  workspace: Workspace;
  engines: QueryEngine[];
  storages: Storage[];
  datasets: DatasetRecord[];
} | null> {
  try {
    const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}`);
    if (!res.ok) return null;
    return await res.json();
  } catch (err) {
    console.warn('Failed to fetch workspace details:', err);
    return null;
  }
}

export async function createWorkspace(name: string, description?: string): Promise<Workspace | null> {
  try {
    const res = await fetch(`${API_BASE_URL}/workspaces`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ name, description }),
    });
    if (!res.ok) return null;
    return await res.json();
  } catch (err) {
    console.error('Failed to create workspace:', err);
    return null;
  }
}

export async function fetchDataEnvironments(workspaceId: string): Promise<DataEnvironment[]> {
  try {
    const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/environments`);
    if (!res.ok) return [];
    return await res.json();
  } catch (err) {
    console.warn('Failed to fetch data environments:', err);
    return [];
  }
}

export async function fetchEnvironmentSchema(
  workspaceId: string,
  envId: string
): Promise<TableSchema[]> {
  try {
    const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/environments/${envId}/schema`);
    if (!res.ok) return [];
    return await res.json();
  } catch (err) {
    console.warn('Failed to fetch environment schema:', err);
    return [];
  }
}

export async function createDataEnvironment(
  workspaceId: string,
  name: string,
  providerType: 'DUCKDB' | 'SQLITE',
  datasetId?: string,
  dbPath?: string
): Promise<DataEnvironment | null> {
  try {
    const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/environments`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        name,
        provider_type: providerType,
        config: { dataset_id: datasetId || 'chinook', db_path: dbPath },
      }),
    });
    if (!res.ok) return null;
    return await res.json();
  } catch (err) {
    console.error('Failed to create data environment:', err);
    return null;
  }
}

export async function submitQueryJob(
  workspaceId: string,
  envId: string,
  sqlText: string,
  purpose: 'EDITOR' | 'PREVIEW'
): Promise<QueryExecutionRecord> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/environments/${envId}/query`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ sql_text: sqlText, purpose }),
  });
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
}

export async function fetchQueryExecution(
  workspaceId: string,
  jobId: string
): Promise<QueryExecutionRecord> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/executions/${jobId}`);
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
}

export async function fetchQueryResult(workspaceId: string, jobId: string): Promise<QueryResult> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/executions/${jobId}/result`);
  if (!res.ok) {
    const payload = await res.json().catch(() => ({ error: `Result request failed with ${res.status}` }));
    throw new Error(payload.error || payload.status || `Result request failed with ${res.status}`);
  }
  return await res.json();
}

export async function cancelQueryJob(
  workspaceId: string,
  jobId: string
): Promise<QueryExecutionRecord> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/executions/${jobId}/cancel`, {
    method: 'POST',
  });
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
}

export async function downloadDatasetFile(datasetId: string): Promise<ArrayBuffer | null> {
  try {
    const res = await fetch(`${API_BASE_URL}/datasets/${datasetId}/download`);
    if (!res.ok) return null;
    return await res.arrayBuffer();
  } catch (err) {
    console.warn(`Failed to download dataset '${datasetId}':`, err);
    return null;
  }
}

export async function loadDatasetIntoEnvironment(
  workspaceId: string,
  envId: string,
  datasetId: string
): Promise<{ success: boolean; dataset_id: string; db_path: string } | null> {
  try {
    const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/environments/${envId}/load-dataset`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ dataset_id: datasetId }),
    });
    if (!res.ok) return null;
    return await res.json();
  } catch (err) {
    console.error(`Failed to load dataset '${datasetId}' into environment:`, err);
    return null;
  }
}

export async function fetchQueryExecutions(workspaceId: string): Promise<QueryExecutionRecord[]> {
  try {
    const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/executions`);
    if (!res.ok) return [];
    return await res.json();
  } catch (err) {
    console.warn('Failed to fetch query executions:', err);
    return [];
  }
}
