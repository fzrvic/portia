export const API_BASE_URL = '/api';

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
  description?: string;
  source_type: string;
  uri_or_path: string;
  table_count: number;
  source_metadata: Record<string, unknown>;
  created_at: string;
}

export interface RawAsset {
  id: string;
  workspace_id: string;
  name: string;
  description?: string;
  source_type: string;
  original_path: string;
  metadata: Record<string, unknown>;
  created_at: string;
}

export interface RawFile {
  id: string;
  raw_asset_id: string;
  relative_path: string;
  format: 'CSV' | 'JSONL' | 'PARQUET' | 'SQLITE';
  size_bytes: number;
  created_at: string;
}

export interface LakeTable {
  id: string;
  workspace_id: string;
  raw_file_id: string;
  source_table_name?: string;
  name: string;
  row_count: number;
  schema_json: Array<{ name: string; type: string }>;
  status: string;
  created_at: string;
}

export interface WarehouseDataset {
  id: string;
  workspace_id: string;
  name: string;
  description?: string;
  table_ids: string[];
  created_at: string;
}

export interface WarehouseLoad {
  id: string;
  warehouse_dataset_id: string;
  environment_id: string;
  provider_type: 'DUCKDB' | 'SQLITE';
  file_path: string;
  created_at: string;
}

export type BackgroundJobStatus = 'QUEUED' | 'RUNNING' | 'COMPLETED' | 'FAILED' | 'CANCELLED';

export interface LakeImportJob {
  id: string;
  workspace_id: string;
  workflow_id: string;
  raw_file_ids: string[];
  table_names: Record<string, string>;
  created_table_ids: string[];
  status: BackgroundJobStatus;
  error_message?: string;
  created_at: string;
  started_at?: string;
  completed_at?: string;
}

export interface WarehouseLoadJob {
  id: string;
  workspace_id: string;
  environment_id: string;
  warehouse_dataset_id: string;
  workflow_id: string;
  status: BackgroundJobStatus;
  load_id?: string;
  error_message?: string;
  created_at: string;
  started_at?: string;
  completed_at?: string;
}

export interface KaggleFile {
  name: string;
  sizeBytes?: number;
}

export interface KaggleSearchResult {
  datasetRef: string;
  title: string;
  subtitle?: string;
  url: string;
  licenseName?: string;
  version?: string;
  files: KaggleFile[];
}

export interface DatasetImportJob {
  id: string;
  workspace_id: string;
  dataset_id?: string;
  status: 'QUEUED' | 'RUNNING' | 'COMPLETED' | 'FAILED';
  dataset_ref: string;
  file_name: string;
  display_name: string;
  description?: string;
  source_metadata: Record<string, unknown>;
  bytes_downloaded: number;
  max_bytes: number;
  terms_acknowledged_at: string;
  error_message?: string;
  created_at: string;
  started_at?: string;
  completed_at?: string;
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

export async function deleteWorkspace(workspaceId: string): Promise<void> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}`, { method: 'DELETE' });
  if (!res.ok) throw new Error(await res.text());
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

export async function fetchDatasets(workspaceId: string): Promise<DatasetRecord[]> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/datasets`);
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
}

export async function fetchRawAssets(workspaceId: string): Promise<RawAsset[]> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/raw`);
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

export async function uploadRawAsset(workspaceId: string, file: File, name: string, description?: string): Promise<RawAsset> {
  const body = new FormData();
  body.append('file', file);
  body.append('name', name);
  body.append('description', description || '');
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/raw`, { method: 'POST', body });
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

export async function deleteRawAsset(workspaceId: string, assetId: string): Promise<void> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/raw/${assetId}`, { method: 'DELETE' });
  if (!res.ok) throw new Error(await res.text());
}

export async function fetchRawFiles(workspaceId: string, assetId: string): Promise<RawFile[]> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/raw/${assetId}/files`);
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

export async function fetchLakeTables(workspaceId: string): Promise<LakeTable[]> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/lake/tables`);
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

export async function importLakeFiles(workspaceId: string, rawFileIds: string[], tableNames: Record<string, string> = {}): Promise<LakeImportJob> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/lake/imports`, {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ raw_file_ids: rawFileIds, table_names: tableNames }),
  });
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

export async function fetchLakeImportJob(workspaceId: string, jobId: string): Promise<LakeImportJob> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/lake/imports/${jobId}`);
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

export async function deleteLakeTable(workspaceId: string, tableId: string): Promise<void> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/lake/tables/${tableId}`, { method: 'DELETE' });
  if (!res.ok) throw new Error(await res.text());
}

export async function fetchWarehouseDatasets(workspaceId: string): Promise<WarehouseDataset[]> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/warehouse/datasets`);
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

export async function createWarehouseDataset(workspaceId: string, name: string, lakeTableIds: string[], description?: string): Promise<WarehouseDataset> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/warehouse/datasets`, {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name, description: description || null, lake_table_ids: lakeTableIds }),
  });
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

export async function deleteWarehouseDataset(workspaceId: string, datasetId: string): Promise<void> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/repository/warehouse/datasets/${datasetId}`, { method: 'DELETE' });
  if (!res.ok) throw new Error(await res.text());
}

export async function loadWarehouseDataset(workspaceId: string, environmentId: string, datasetId: string): Promise<WarehouseLoadJob> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/environments/${environmentId}/warehouse-datasets/${datasetId}/load`, { method: 'POST' });
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

export async function fetchWarehouseLoadJob(workspaceId: string, environmentId: string, jobId: string): Promise<WarehouseLoadJob> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/environments/${environmentId}/warehouse-load-jobs/${jobId}`);
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

async function waitForBackgroundJob<T extends { status: BackgroundJobStatus; error_message?: string }>(fetchJob: () => Promise<T>): Promise<T> {
  for (let attempt = 0; attempt < 900; attempt += 1) {
    const job = await fetchJob();
    if (job.status === 'COMPLETED') return job;
    if (job.status === 'FAILED' || job.status === 'CANCELLED') throw new Error(job.error_message || `Job ${job.status.toLowerCase()}`);
    await new Promise((resolve) => window.setTimeout(resolve, 1000));
  }
  throw new Error('Background job did not finish within 15 minutes');
}

export const waitForLakeImportJob = (workspaceId: string, jobId: string) =>
  waitForBackgroundJob(() => fetchLakeImportJob(workspaceId, jobId));

export const waitForWarehouseLoadJob = (workspaceId: string, environmentId: string, jobId: string) =>
  waitForBackgroundJob(() => fetchWarehouseLoadJob(workspaceId, environmentId, jobId));

export async function importBundledDataset(
  workspaceId: string,
  templateId: string,
  name: string,
  description?: string
): Promise<DatasetRecord> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/datasets/import`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ template_id: templateId, name, description: description || null }),
  });
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
}

export async function uploadDataset(
  workspaceId: string,
  file: File,
  name: string,
  description?: string
): Promise<DatasetRecord> {
  const body = new FormData();
  body.append('file', file);
  body.append('name', name);
  body.append('description', description || '');
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/datasets/upload`, {
    method: 'POST',
    body,
  });
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
}

export async function searchKaggleDatasets(
  workspaceId: string,
  title: string
): Promise<KaggleSearchResult[]> {
  const params = new URLSearchParams({ title });
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/datasets/kaggle/search?${params}`);
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
}

export async function createKaggleImportJob(
  workspaceId: string,
  input: {
    datasetRef: string;
    fileName: string;
    name?: string;
    description?: string;
    termsAcknowledged: boolean;
  }
): Promise<DatasetImportJob> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/datasets/kaggle/import-jobs`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      dataset_ref: input.datasetRef,
      file_name: input.fileName,
      name: input.name || null,
      description: input.description || null,
      terms_acknowledged: input.termsAcknowledged,
    }),
  });
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
}

export async function fetchKaggleImportJob(
  workspaceId: string,
  jobId: string
): Promise<DatasetImportJob> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/datasets/kaggle/import-jobs/${jobId}`);
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
}

export async function updateDataset(
  workspaceId: string,
  datasetId: string,
  name: string,
  description?: string
): Promise<DatasetRecord> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/datasets/${datasetId}`, {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name, description: description || null }),
  });
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
}

export async function deleteDataset(workspaceId: string, datasetId: string): Promise<void> {
  const res = await fetch(`${API_BASE_URL}/workspaces/${workspaceId}/datasets/${datasetId}`, {
    method: 'DELETE',
  });
  if (!res.ok) throw new Error(await res.text());
}

export async function loadManagedDataset(
  workspaceId: string,
  datasetId: string,
  environmentId: string
): Promise<{ success: boolean; dataset_id: string; dataset_name: string; db_path: string }> {
  const res = await fetch(
    `${API_BASE_URL}/workspaces/${workspaceId}/datasets/${datasetId}/load-into/${environmentId}`,
    { method: 'POST' }
  );
  if (!res.ok) throw new Error(await res.text());
  return await res.json();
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
