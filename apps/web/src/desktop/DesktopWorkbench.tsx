import { useEffect, useMemo, useRef, useState } from 'react';
import { SqlEditor } from '../components/SqlEditor';
import { ResultsViewer } from '../components/ResultsViewer';
import type { QueryResult } from '../services/api';
import { createLocalWorkspace, listLocalWorkspaces, LocalWorkspaceClient } from './client';
import type { LocalTask, LocalWorkspace } from './client';
import PackagingProof from './PackagingProof';
import { CatalogPanel } from './CatalogPanel';
import { DbtPanel } from './DbtPanel';
import { DbtArtifacts } from './DbtArtifacts';
import './DesktopWorkbench.css';
import './monaco';

const isActive = (task?: LocalTask) => task?.status === 'QUEUED' || task?.status === 'PROCESSING';
export default function DesktopWorkbench() {
  const [workspaces, setWorkspaces] = useState<LocalWorkspace[]>([]);
  const [workspaceId, setWorkspaceId] = useState('');
  const scope = useRef(workspaceId); scope.current = workspaceId;
  const [name, setName] = useState('');
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const sql = drafts[workspaceId] ?? 'SELECT 42 AS answer;';
  const setSql = (value: string) => setDrafts((previous) => ({ ...previous, [workspaceId]: value }));
  const [source, setSource] = useState('');
  const [table, setTable] = useState('');
  const [tasks, setTasks] = useState<LocalTask[]>([]);
  const [environment, setEnvironment] = useState({ workspaceId: '', id: '' });
  const environmentId = environment.workspaceId === workspaceId ? environment.id : '';
  const [selectedTask, setSelectedTask] = useState('');
  const [error, setError] = useState('');
  const [connectionError, setConnectionError] = useState('');
  const [creating, setCreating] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const client = useMemo(() => workspaceId ? new LocalWorkspaceClient(workspaceId) : null, [workspaceId]);
  useEffect(() => {
    let active = true;
    listLocalWorkspaces().then((items) => {
      if (!active) return;
      setWorkspaces(items);
      setWorkspaceId(items.find((item) => item.state === 'READY')?.id ?? '');
    }).catch((error) => { if (active) setError(String(error)); });
    return () => { active = false; };
  }, []);
  useEffect(() => {
    setTasks([]); setSelectedTask(''); setError(''); setConnectionError(''); setSubmitting(false);
    if (!client) return;
    return client.subscribe((items) => {
      if (scope.current === client.workspaceId) { setTasks(items); setConnectionError(''); }
    }, (error) => { if (scope.current === client.workspaceId) setConnectionError(String(error)); });
  }, [client]);
  const create = async () => {
    setCreating(true); setError('');
    try {
      const workspace = await createLocalWorkspace(name);
      setWorkspaces((items) => [...items, workspace]); setWorkspaceId(workspace.id); setName('');
    } catch (error) { setError(String(error)); }
    finally { setCreating(false); }
  };
  const submit = async (kind: 'query' | 'import', query = sql) => {
    if (!client || submitting) return;
    setSubmitting(true); setError('');
    try {
      const task = kind === 'query' ? await client.submitQuery(query, environmentId || undefined) : await client.importSqlite(source, table);
      if (scope.current !== client.workspaceId) return;
      setTasks((items) => [task, ...items.filter((item) => item.id !== task.id)]); setSelectedTask(task.id);
    } catch (error) { if (scope.current === client.workspaceId) setError(String(error)); }
    finally { if (scope.current === client.workspaceId) setSubmitting(false); }
  };
  const scopedTasks = tasks.filter((task) => task.workspace_id === workspaceId);
  const selected = scopedTasks.find((item) => item.id === selectedTask);
  let result: QueryResult | null = null;
  if (selected?.kind === 'query' && selected.status === 'COMPLETED') result = selected.result as QueryResult;
  if (selected?.status === 'FAILED' || selected?.status === 'CANCELLED') result = {
    columns: [], rows: [], rowCount: 0, executionTimeMs: 0, truncated: false,
    error: selected.error ?? selected.status,
  };
  const cancel = async () => {
    if (!client || !selected) return;
    try { await client.cancel(selected.id); }
    catch (error) { if (scope.current === client.workspaceId) setError(String(error)); }
  };
  return <main className="desktop-workbench">
    <header>
      <strong>Portia</strong><span>Mini Personal Data Warehouse · Local workspaces</span>
      <select aria-label="Local workspace" value={workspaceId} onChange={(event) => setWorkspaceId(event.target.value)}>
        <option value="" disabled>Select a workspace</option>
        {workspaces.map((workspace) => <option key={workspace.id} value={workspace.id} disabled={workspace.state !== 'READY'}>
          {workspace.name}{workspace.state !== 'READY' ? ` (${workspace.state.toLowerCase()})` : ''}
        </option>)}
      </select>
      <form onSubmit={(event) => { event.preventDefault(); void create(); }}>
        <input aria-label="New workspace name" placeholder="New workspace name" value={name} maxLength={255} onChange={(event) => setName(event.target.value)} />
        <button disabled={creating || !name.trim()}>{creating ? 'Creating…' : 'Create local workspace'}</button>
      </form>
    </header>
    {(error || connectionError) && <p className="desktop-error" role="alert">{error || connectionError}</p>}
    <div className="desktop-content">
      <aside>
        <h2>Import SQLite table</h2>
        <form onSubmit={(event) => { event.preventDefault(); void submit('import'); }}>
          <label>SQLite file path<input value={source} onChange={(event) => setSource(event.target.value)} placeholder="Path to your .sqlite file" /></label>
          <label>Source table<input value={table} onChange={(event) => setTable(event.target.value)} placeholder="sales" /></label>
          <button disabled={!client || submitting || !source.trim() || !table.trim()}>Import table</button>
        </form>
        {workspaces.filter((workspace) => workspace.state === 'FAILED').map((workspace) => <p key={workspace.id} role="status">{workspace.name}: {workspace.error}</p>)}
        {client && <DbtPanel key={client.key} client={client} sql={sql} onSqlChange={setSql} onTask={(task) => {
          if (scope.current !== client.workspaceId) return;
          setTasks((items) => [task, ...items.filter((item) => item.id !== task.id)]); setSelectedTask(task.id);
        }} />}
        {client && <CatalogPanel key={client.key} client={client} onSqlChange={setSql} environmentId={environmentId}
          onEnvironmentChange={(id) => setEnvironment({ workspaceId, id })} onTask={(task) => {
            if (scope.current !== client.workspaceId) return;
            setTasks((items) => [task, ...items.filter((item) => item.id !== task.id)]); setSelectedTask(task.id);
          }} />}
        <h2>Jobs</h2>
        {!scopedTasks.length && <p>No jobs in this workspace yet.</p>}
        <ul>{scopedTasks.map((task) => <li key={task.id}>
          <button className={selectedTask === task.id ? 'selected' : ''} onClick={() => setSelectedTask(task.id)}>
            {task.kind === 'query' ? String(task.payload.sql).slice(0, 75) : task.kind === 'dbt_build' ? `dbt: ${task.payload.model_name}` : task.kind === 'reconcile_catalog' ? 'Reconcile lake and environments' : task.kind === 'dataset_change' ? `Dataset: ${task.payload.type}` : `Import ${task.payload.table}`}<br />
            <small>{task.status.toLowerCase()}{task.attempts > 1 ? ` · attempt ${task.attempts}` : ''}</small>
          </button>
          {task.error && <p>{task.error}</p>}
          {task.kind === 'sqlite_import' && task.status === 'COMPLETED' && task.result && 'imported_rows' in task.result && <p>{task.result.imported_rows} rows imported.</p>}
          {task.kind === 'dbt_build' && task.status === 'COMPLETED' && task.result && 'relation' in task.result && <p>{task.result.row_count} rows promoted to {task.result.relation}.</p>}
        </li>)}</ul>
        <details><summary>Packaging diagnostics</summary><PackagingProof /></details>
      </aside>
      <section className="desktop-editor" aria-label="SQL workbench">
        {!client ? <p>Create a local workspace to start querying. Your data stays on this computer.</p> : <>
          <div className="desktop-sql"><SqlEditor key={client.key} value={sql} onChange={setSql} onExecute={(query) => { void submit('query', query); }} schemas={[]} /></div>
          {selected?.kind === 'dbt_build' && <DbtArtifacts key={client.key + selected.id} client={client} taskId={selected.id} />}
          <div className="desktop-results"><ResultsViewer key={client.key + selectedTask} result={result} isExecuting={isActive(selected)} onCancel={() => { void cancel(); }} /></div>
        </>}
      </section>
    </div>
  </main>;
}
