import { invokeLocal } from './native.ts';
import type { QueryResult } from '../services/api.ts';

export interface LocalWorkspace {
  id: string; name: string; state: 'PROVISIONING' | 'READY' | 'FAILED'; error: string | null; created_at: number;
}
export interface DbtTest { type: 'not_null' | 'unique' | 'accepted_values'; column: string; values?: string[] }
export interface DbtProject { id: string; workspace_id: string; name: string; latest_revision_id: string | null }
export interface DbtModel { id: string; name: string; sql: string; tests: DbtTest[] }
export interface DbtRevision { id: string; project_id: string; models: DbtModel[] }
export interface DbtBuildResult { relation: string; row_count: number; revision_id: string; model_id: string; project_id: string }
export type DbtArtifact = 'manifest' | 'run_results' | 'logs' | 'runtime_log';
export interface PublishedTable { id: string; schema: { name: string; row_count: number; columns: { name: string; data_type: string }[] } }
export interface CatalogStatus {
  publication: { workspace_id: string; source_revision: number; snapshot_id: number; tables: PublishedTable[] } | null;
  pending: boolean; error: string | null;
}
export interface LocalDataset { id: string; workspace_id: string; name: string; revision: number; table_ids: string[] }
export interface LocalEnvironment { id: string; workspace_id: string; name: string; revision: number; dataset_ids: string[]; state: 'PENDING' | 'READY' | 'FAILED'; applied_source_revision: number | null; applied_snapshot_id: number | null; error: string | null }
export type DatasetMutation =
  | { type: 'create_dataset'; id: string; name: string; table_ids: string[] }
  | { type: 'update_dataset'; id: string; expected_revision: number; table_ids: string[] }
  | { type: 'delete_dataset'; id: string; expected_revision: number }
  | { type: 'create_environment'; id: string; name: string; dataset_ids: string[] }
  | { type: 'update_environment'; id: string; expected_revision: number; dataset_ids: string[] };
export interface LocalTask {
  id: string; workspace_id: string; kind: string; payload: Record<string, unknown>;
  status: 'QUEUED' | 'PROCESSING' | 'COMPLETED' | 'FAILED' | 'CANCELLED';
  checkpoint: Record<string, unknown>; result: QueryResult | { imported_rows: number; table: string } | DbtBuildResult | null;
  error: string | null; cancel_requested: boolean; attempts: number; revision: number;
}
export type LocalTransport = <T>(request: Record<string, unknown>) => Promise<T>;
export interface WorkspaceClient {
  readonly key: string;
  readonly workspaceId: string;
  getCatalog(): Promise<CatalogStatus>;
  listTasks(): Promise<LocalTask[]>;
  submitQuery(sql: string, environmentId?: string): Promise<LocalTask>;
  listDatasets(): Promise<LocalDataset[]>;
  listEnvironments(): Promise<LocalEnvironment[]>;
  changeDataset(change: DatasetMutation): Promise<LocalTask>;
  refreshCatalog(): Promise<LocalTask>;
  importSqlite(source: string, table: string): Promise<LocalTask>;
  cancel(taskId: string): Promise<LocalTask>;
  listDbtProjects(): Promise<DbtProject[]>;
  createDbtProject(name: string): Promise<DbtProject>;
  getDbtRevision(projectId: string, revisionId?: string): Promise<DbtRevision>;
  saveDbtModel(projectId: string, revisionId: string | null, name: string, sql: string, tests: DbtTest[]): Promise<DbtRevision>;
  buildDbt(projectId: string, revisionId: string, modelId: string): Promise<LocalTask>;
  getDbtArtifact(taskId: string, kind: DbtArtifact): Promise<{ content: string; truncated: boolean }>;
  subscribe(onTasks: (tasks: LocalTask[]) => void, onError: (error: unknown) => void): () => void;
}

/** Each instance permanently owns one workspace scope. No shared request/cache state. */
export class LocalWorkspaceClient implements WorkspaceClient {
  readonly key: string;
  readonly workspaceId: string;
  private readonly transport: LocalTransport;
  constructor(workspaceId: string, transport: LocalTransport = invokeLocal) {
    this.workspaceId = workspaceId; this.key = `local:${workspaceId}`; this.transport = transport;
  }
  private request<T>(operation: string, input: Record<string, unknown> = {}): Promise<T> {
    return this.transport<T>({ ...input, operation, workspace_id: this.workspaceId });
  }
  getCatalog(): Promise<CatalogStatus> { return this.request('get_catalog'); }
  listTasks(): Promise<LocalTask[]> { return this.request('list_tasks'); }
  submitQuery(sql: string, environmentId?: string): Promise<LocalTask> { return this.request('submit_query', { sql, ...(environmentId ? { environment_id: environmentId } : {}) }); }
  listDatasets(): Promise<LocalDataset[]> { return this.request('list_datasets'); }
  listEnvironments(): Promise<LocalEnvironment[]> { return this.request('list_environments'); }
  changeDataset(change: DatasetMutation): Promise<LocalTask> { return this.request('change_dataset', { change }); }
  refreshCatalog(): Promise<LocalTask> { return this.request('refresh_catalog'); }
  importSqlite(source: string, table: string): Promise<LocalTask> { return this.request('import_sqlite', { source, table }); }
  cancel(taskId: string): Promise<LocalTask> { return this.request('cancel_task', { task_id: taskId }); }
  listDbtProjects(): Promise<DbtProject[]> { return this.request('list_dbt_projects'); }
  createDbtProject(name: string): Promise<DbtProject> { return this.request('create_dbt_project', { name }); }
  getDbtRevision(projectId: string, revisionId?: string): Promise<DbtRevision> { return this.request('get_dbt_revision', { project_id: projectId, revision_id: revisionId ?? null }); }
  saveDbtModel(projectId: string, revisionId: string | null, name: string, sql: string, tests: DbtTest[]): Promise<DbtRevision> { return this.request('save_dbt_model', { project_id: projectId, expected_revision_id: revisionId, name, sql, tests }); }
  buildDbt(projectId: string, revisionId: string, modelId: string): Promise<LocalTask> { return this.request('build_dbt', { project_id: projectId, revision_id: revisionId, model_id: modelId }); }
  getDbtArtifact(taskId: string, kind: DbtArtifact): Promise<{ content: string; truncated: boolean }> { return this.request('get_dbt_artifact', { task_id: taskId, kind }); }
  subscribe(onTasks: (tasks: LocalTask[]) => void, onError: (error: unknown) => void): () => void {
    let active = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const poll = async () => {
      try { const tasks = await this.listTasks(); if (active) onTasks(tasks); }
      catch (error) { if (active) onError(error); }
      finally { if (active) timer = setTimeout(poll, 500); }
    };
    void poll();
    return () => { active = false; if (timer !== undefined) clearTimeout(timer); };
  }
}
export const listLocalWorkspaces = (transport: LocalTransport = invokeLocal) =>
  transport<LocalWorkspace[]>({ operation: 'list_workspaces' });
export const createLocalWorkspace = (name: string, transport: LocalTransport = invokeLocal) =>
  transport<LocalWorkspace>({ operation: 'create_workspace', name });
