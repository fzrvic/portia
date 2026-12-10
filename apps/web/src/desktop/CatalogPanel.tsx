import { useEffect, useState } from 'react';
import { DatasetPanel } from './DatasetPanel';
import type { CatalogStatus, LocalTask, WorkspaceClient } from './client';

export function CatalogPanel({ client, onSqlChange, onTask, environmentId, onEnvironmentChange }: {
  client: WorkspaceClient; onSqlChange: (sql: string) => void; onTask: (task: LocalTask) => void;
  environmentId: string; onEnvironmentChange: (id: string) => void;
}) {
  const [status, setStatus] = useState<CatalogStatus | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const next = await client.getCatalog();
        if (active) { setStatus(next); setError(''); }
      } catch (error) { if (active) setError(String(error)); }
      finally { if (active) timer = setTimeout(poll, 2000); }
    };
    void poll();
    return () => { active = false; clearTimeout(timer); };
  }, [client]);
  return <section aria-label="Local catalog">
    <h2>Lake catalog</h2>
    {error && <p role="alert">{error}</p>}
    {status?.pending && <p role="status">Publication pending{status.error ? `: ${status.error}` : '…'}</p>}
    {status?.publication && <>
      <p>Source revision {status.publication.source_revision} · snapshot {status.publication.snapshot_id}</p>
      {!status.publication.tables.length && <p>Import a table or build a dbt model to publish data.</p>}
      <ul>{status.publication.tables.map((table) => <li key={table.id}>
        <details><summary>{table.schema.name} · {table.schema.row_count} rows</summary>
          <ul>{table.schema.columns.map((column) => <li key={column.name}>{column.name}: {column.data_type}</li>)}</ul>
          <button onClick={() => onSqlChange(`SELECT * FROM main."${table.schema.name.replaceAll('"', '""')}" LIMIT 100;`)}>Open query</button>
        </details>
      </li>)}</ul>
    </>}
    <button onClick={() => { void client.refreshCatalog().then(onTask).catch((error) => setError(String(error))); }}>Refresh and reconcile</button>
    <DatasetPanel client={client} catalog={status} onTask={onTask} environmentId={environmentId} onEnvironmentChange={onEnvironmentChange} />
  </section>;
}
