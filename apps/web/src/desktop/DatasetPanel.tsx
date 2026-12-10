import { useEffect, useState } from 'react';
import type { CatalogStatus, DatasetMutation, LocalDataset, LocalEnvironment, LocalTask, WorkspaceClient } from './client';

export function DatasetPanel({ client, catalog, onTask, environmentId, onEnvironmentChange }: {
  client: WorkspaceClient; catalog: CatalogStatus | null; onTask: (task: LocalTask) => void;
  environmentId: string; onEnvironmentChange: (id: string) => void;
}) {
  const [datasets, setDatasets] = useState<LocalDataset[]>([]);
  const [environments, setEnvironments] = useState<LocalEnvironment[]>([]);
  const [datasetId, setDatasetId] = useState('');
  const [targetId, setTargetId] = useState('');
  const [datasetRevision, setDatasetRevision] = useState(0);
  const [environmentRevision, setEnvironmentRevision] = useState(0);
  const [name, setName] = useState('');
  const [environmentName, setEnvironmentName] = useState('');
  const [tables, setTables] = useState<string[]>([]);
  const [members, setMembers] = useState<string[]>([]);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const [datasets, environments] = await Promise.all([client.listDatasets(), client.listEnvironments()]);
        if (active) { setDatasets(datasets); setEnvironments(environments); }
      } catch (error) { if (active) setError(String(error)); }
      finally { if (active) timer = setTimeout(poll, 2000); }
    };
    void poll();
    return () => { active = false; clearTimeout(timer); };
  }, [client]);
  const selected = datasets.find((d) => d.id === datasetId);
  const target = environments.find((e) => e.id === targetId);
  const change = async (mutation: DatasetMutation) => {
    setBusy(true); setError('');
    try { onTask(await client.changeDataset(mutation)); }
    catch (error) { setError(String(error)); }
    finally { setBusy(false); }
  };
  const toggle = (items: string[], id: string) => items.includes(id) ? items.filter((v) => v !== id) : [...items, id];
  return <section aria-label="Datasets and environments">
    <h2>Datasets</h2>
    {error && <p role="alert">{error}</p>}
    <form onSubmit={(event) => { event.preventDefault(); void change(selected
      ? { type: 'update_dataset', id: selected.id, expected_revision: datasetRevision, table_ids: tables }
      : { type: 'create_dataset', id: crypto.randomUUID(), name: name.trim(), table_ids: tables }); }}>
      <select aria-label="Dataset to edit" value={datasetId} onChange={(event) => {
        const id = event.target.value; const dataset = datasets.find((d) => d.id === id);
        setDatasetId(id); setDatasetRevision(dataset?.revision ?? 0); setTables(dataset?.table_ids ?? []);
      }}><option value="">New dataset</option>{datasets.map((d) => <option key={d.id} value={d.id}>{d.name} · revision {d.revision}</option>)}</select>
      {!selected && <input aria-label="Dataset name" placeholder="Dataset schema name" value={name} maxLength={63} onChange={(e) => setName(e.target.value)} />}
      <fieldset><legend>Published tables</legend>{catalog?.publication?.tables.map((table) => <label key={table.id}>
        <input type="checkbox" checked={tables.includes(table.id)} onChange={() => setTables(toggle(tables, table.id))} />{table.schema.name}
      </label>)}</fieldset>
      <button disabled={busy || !catalog?.publication || (!selected && !name.trim())}>{selected ? 'Save dataset' : 'Create dataset'}</button>
      {selected && <button type="button" disabled={busy || environments.some((e) => e.dataset_ids.includes(selected.id))} onClick={() => { void change({ type: 'delete_dataset', id: selected.id, expected_revision: datasetRevision }); setDatasetId(''); setTables([]); }}>Delete dataset</button>}
    </form>
    <h2>Query environments</h2>
    <label>Query target<select aria-label="Query environment" value={environmentId} onChange={(e) => onEnvironmentChange(e.target.value)}>
      <option value="">Workspace working data</option>{environments.map((env) => <option key={env.id} value={env.id} disabled={env.state !== 'READY'}>{env.name} · {env.state.toLowerCase()}</option>)}
    </select></label>
    <form onSubmit={(event) => { event.preventDefault(); void change(target
      ? { type: 'update_environment', id: target.id, expected_revision: environmentRevision, dataset_ids: members }
      : { type: 'create_environment', id: crypto.randomUUID(), name: environmentName.trim(), dataset_ids: members }); }}>
      <select aria-label="Environment to edit" value={targetId} onChange={(event) => {
        const id = event.target.value; const env = environments.find((e) => e.id === id); setTargetId(id); setEnvironmentRevision(env?.revision ?? 0); setMembers(env?.dataset_ids ?? []);
      }}><option value="">New query environment</option>{environments.map((e) => <option key={e.id} value={e.id}>{e.name}</option>)}</select>
      {!target && <input aria-label="Environment name" placeholder="Environment name" value={environmentName} onChange={(e) => setEnvironmentName(e.target.value)} maxLength={255} />}
      <fieldset><legend>Included datasets</legend>{datasets.map((dataset) => <label key={dataset.id}>
        <input type="checkbox" checked={members.includes(dataset.id)} onChange={() => setMembers(toggle(members, dataset.id))} />{dataset.name}
      </label>)}</fieldset>
      <button disabled={busy || (!target && !environmentName.trim())}>{target ? 'Save environment' : 'Create environment'}</button>
    </form>
    {environments.map((environment) => <p key={environment.id}>{environment.name}: {environment.state.toLowerCase()}{environment.applied_source_revision !== null ? ` · source revision ${environment.applied_source_revision}` : ''}{environment.error ? ` · ${environment.error}` : ''}</p>)}
  </section>;
}
