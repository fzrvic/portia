import { useEffect, useRef, useState } from 'react';
import type { WorkspaceClient, DbtProject, DbtRevision, DbtTest, LocalTask } from './client';

export function DbtPanel({ client, sql, onSqlChange, onTask }: {
  client: WorkspaceClient; sql: string; onSqlChange: (sql: string) => void; onTask: (task: LocalTask) => void;
}) {
  const [projects, setProjects] = useState<DbtProject[]>([]);
  const [projectId, setProjectId] = useState('');
  const [projectName, setProjectName] = useState('');
  const [revision, setRevision] = useState<DbtRevision | null>(null);
  const [modelName, setModelName] = useState('');
  const [tests, setTests] = useState('[]');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const live = useRef(true);
  const generation = useRef(0);
  useEffect(() => {
    live.current = true;
    let active = true;
    client.listDbtProjects().then((items) => { if (active) { setProjects(items); setProjectId(items[0]?.id ?? ''); } })
      .catch((error) => { if (active) setError(String(error)); });
    return () => { active = false; live.current = false; generation.current += 1; };
  }, [client]);
  useEffect(() => {
    const ticket = ++generation.current;
    setRevision(null); setModelName(''); setTests('[]'); setError('');
    if (!projectId) return;
    client.listDbtProjects().then(async (items) => {
      const project = items.find((item) => item.id === projectId);
      if (!project?.latest_revision_id) return null;
      return client.getDbtRevision(projectId, project.latest_revision_id);
    }).then((saved) => {
      if (live.current && ticket === generation.current) setRevision(saved);
    }).catch((error) => { if (live.current && ticket === generation.current) setError(String(error)); });
  }, [client, projectId]);
  const perform = async (action: () => Promise<void>) => {
    if (busy) return;
    setBusy(true); setError('');
    try { await action(); }
    catch (error) { if (live.current) setError(String(error)); }
    finally { if (live.current) setBusy(false); }
  };
  const create = () => perform(async () => {
    const project = await client.createDbtProject(projectName);
    if (!live.current) return;
    setProjects((items) => [...items, project]); setProjectId(project.id); setProjectName('');
  });
  const save = () => perform(async () => {
    const definitions: DbtTest[] = JSON.parse(tests);
    if (!Array.isArray(definitions)) throw new Error('Tests must be a JSON array');
    const saved = await client.saveDbtModel(projectId, revision?.id ?? null, modelName, sql, definitions);
    if (!live.current) return;
    // Keep the project list stable here so its selection effect cannot clear the
    // model just saved. The returned immutable revision is the build selection.
    setRevision(saved);
    setProjects((items) => items.map((item) => item.id === projectId ? { ...item, latest_revision_id: saved.id } : item));
  });
  const model = revision?.models.find((item) => item.name === modelName);
  const build = () => perform(async () => {
    if (!revision || !model) return;
    const task = await client.buildDbt(projectId, revision.id, model.id);
    if (live.current) onTask(task);
  });
  return <section className="desktop-dbt" aria-label="dbt transformations">
    <h2>dbt transformations</h2>
    <form onSubmit={(event) => { event.preventDefault(); void create(); }}>
      <label>New dbt project<input value={projectName} onChange={(event) => setProjectName(event.target.value)} /></label>
      <button disabled={busy || !projectName.trim()}>Create project</button>
    </form>
    {projects.length > 0 && <>
      <label>Project<select aria-label="dbt project" value={projectId} disabled={busy} onChange={(event) => setProjectId(event.target.value)}>
        {projects.map((project) => <option key={project.id} value={project.id}>{project.name}</option>)}
      </select></label>
      {revision && <label>Saved model<select aria-label="Saved dbt model" value={model?.id ?? ''} disabled={busy} onChange={(event) => {
        const selected = revision.models.find((item) => item.id === event.target.value);
        if (selected) { setModelName(selected.name); setTests(JSON.stringify(selected.tests, null, 2)); onSqlChange(selected.sql); } else { setModelName(''); setTests('[]'); }
      }}><option value="">New model</option>{revision.models.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}</select></label>}
      <label>Model name<input value={modelName} disabled={busy} onChange={(event) => setModelName(event.target.value)} /></label>
      <label>Tests (JSON)<textarea rows={3} value={tests} disabled={busy} onChange={(event) => setTests(event.target.value)} /></label>
      <p>Save the SQL from the editor as a model revision.</p>
      <button onClick={() => { void save(); }} disabled={busy || !modelName.trim()}>Save model revision</button>
      <button onClick={() => { void build(); }} disabled={busy || !model}>Build saved revision</button>
      {revision && <small>Saved revision {revision.id.slice(0, 8)}</small>}
    </>}
    {error && <p role="alert">{error}</p>}
  </section>;
}
