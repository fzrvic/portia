const API_BASE_URL = 'http://localhost:4000/api';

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

export interface QueryExecutionRecord {
  id: string;
  workspace_id: string;
  query_engine_id?: string;
  dataset_id?: string;
  sql_text: string;
  status: string;
  execution_time_ms?: number;
  row_count?: number;
  error_message?: string;
  executed_at: string;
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
