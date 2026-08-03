import { useEffect, useMemo, useState } from 'react';
import { AlertCircle, ArrowLeft, CheckCircle2, Database, FileUp, Layers3, LoaderCircle, Trash2 } from 'lucide-react';
import type { DataEnvironment, LakeTable, RawAsset, RawFile, WarehouseDataset, WarehouseLoad, Workspace } from '../services/api';
import { createWarehouseDataset, deleteLakeTable, deleteRawAsset, deleteWarehouseDataset, fetchLakeTables, fetchRawAssets, fetchRawFiles, fetchWarehouseDatasets, importLakeFiles, loadWarehouseDataset, uploadRawAsset } from '../services/api';

interface Props {
  workspace: Workspace;
  activeEnvironment: DataEnvironment | null;
  onBack: () => void;
  onWarehouseLoaded: (load: WarehouseLoad) => Promise<void>;
}

const formatBytes = (value: number) => value < 1024 * 1024 ? `${Math.ceil(value / 1024)} KB` : `${(value / 1024 / 1024).toFixed(1)} MB`;

export function DataRepositoryPage({ workspace, activeEnvironment, onBack, onWarehouseLoaded }: Props) {
  const [assets, setAssets] = useState<RawAsset[]>([]);
  const [files, setFiles] = useState<RawFile[]>([]);
  const [lakeTables, setLakeTables] = useState<LakeTable[]>([]);
  const [warehouseDatasets, setWarehouseDatasets] = useState<WarehouseDataset[]>([]);
  const [selectedAsset, setSelectedAsset] = useState<string | null>(null);
  const [selectedFiles, setSelectedFiles] = useState<string[]>([]);
  const [selectedTables, setSelectedTables] = useState<string[]>([]);
  const [file, setFile] = useState<File | null>(null);
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [warehouseName, setWarehouseName] = useState('');
  const [warehouseDescription, setWarehouseDescription] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = async () => {
    const [raw, lake, warehouse] = await Promise.all([fetchRawAssets(workspace.id), fetchLakeTables(workspace.id), fetchWarehouseDatasets(workspace.id)]);
    setAssets(raw); setLakeTables(lake); setWarehouseDatasets(warehouse);
  };
  useEffect(() => { refresh().catch((reason) => setError(String(reason))); }, [workspace.id]);
  useEffect(() => {
    if (!selectedAsset) { setFiles([]); setSelectedFiles([]); return; }
    fetchRawFiles(workspace.id, selectedAsset).then((value) => { setFiles(value); setSelectedFiles([]); }).catch((reason) => setError(String(reason)));
  }, [workspace.id, selectedAsset]);

  const run = async (action: string, work: () => Promise<void>, success: string) => {
    setBusy(action); setError(null); setMessage(null);
    try { await work(); setMessage(success); } catch (reason) { setError(reason instanceof Error ? reason.message : String(reason)); } finally { setBusy(null); }
  };
  const selectedFileSet = useMemo(() => new Set(selectedFiles), [selectedFiles]);
  const selectedTableSet = useMemo(() => new Set(selectedTables), [selectedTables]);
  const toggle = (id: string, selected: string[], setSelected: (next: string[]) => void) => setSelected(selected.includes(id) ? selected.filter((value) => value !== id) : [...selected, id]);

  return <main className="flex-1 min-w-0 overflow-y-auto bg-slate-950 p-4 sm:p-6 lg:p-8">
    <div className="mx-auto max-w-6xl space-y-6">
      <header className="flex flex-col gap-4 border-b border-slate-800 pb-5 sm:flex-row sm:items-start sm:justify-between">
        <div className="flex gap-3"><div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-cyan-500/10 text-cyan-300 ring-1 ring-cyan-500/30"><Layers3 className="h-5 w-5" /></div><div><p className="text-xs font-semibold uppercase tracking-wider text-cyan-400">{workspace.name}</p><h2 className="mt-1 text-xl font-bold text-slate-100">Data Repository</h2><p className="mt-1 text-sm text-slate-400">Raw files are immutable. Choose files for DuckLake, then save and load a reusable remote warehouse dataset.</p></div></div>
        <button type="button" onClick={onBack} className="inline-flex min-h-10 items-center justify-center gap-2 rounded-lg border border-slate-700 bg-slate-900 px-3 text-sm font-medium text-slate-200 hover:bg-slate-800 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400"><ArrowLeft className="h-4 w-4" /> Back to Workbench</button>
      </header>
      {(message || error) && <div className={`flex gap-2 rounded-lg border px-4 py-3 text-sm ${error ? 'border-rose-500/40 bg-rose-950/30 text-rose-200' : 'border-emerald-500/40 bg-emerald-950/30 text-emerald-200'}`} role={error ? 'alert' : 'status'}>{error ? <AlertCircle className="h-4 w-4 shrink-0" /> : <CheckCircle2 className="h-4 w-4 shrink-0" />}<span>{error || message}</span></div>}

      <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 sm:p-5">
        <div className="mb-4 flex items-center gap-2"><span className="flex h-6 w-6 items-center justify-center rounded-full bg-cyan-500/15 text-xs font-bold text-cyan-300">1</span><div><h3 className="text-sm font-semibold text-slate-100">Raw</h3><p className="text-xs text-slate-400">Upload CSV, JSONL, Parquet, SQLite, or ZIP. ZIP originals and extracted files are retained.</p></div></div>
        <form onSubmit={(event) => { event.preventDefault(); if (!file) return setError('Choose a raw data file or ZIP archive.'); run('upload', async () => { await uploadRawAsset(workspace.id, file, name.trim() || file.name, description.trim()); setFile(null); setName(''); setDescription(''); await refresh(); }, 'Raw asset stored and inspected.'); }} className="grid gap-3 rounded-lg border border-slate-800 bg-slate-950/50 p-3 sm:grid-cols-[1.2fr_1fr_1fr_auto]">
          <label className="text-xs font-medium text-slate-300">File<input type="file" accept=".csv,.jsonl,.ndjson,.parquet,.sqlite,.sqlite3,.db,.zip" onChange={(event) => setFile(event.target.files?.[0] || null)} className="mt-1.5 block w-full text-xs text-slate-300 file:mr-3 file:rounded file:border-0 file:bg-slate-800 file:px-2 file:py-1 file:text-cyan-300" /></label>
          <label className="text-xs font-medium text-slate-300">Display name<input value={name} onChange={(event) => setName(event.target.value)} placeholder={file?.name || 'Optional'} className="mt-1.5 w-full rounded-md border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-200" /></label>
          <label className="text-xs font-medium text-slate-300">Description<input value={description} onChange={(event) => setDescription(event.target.value)} placeholder="Optional" className="mt-1.5 w-full rounded-md border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-200" /></label>
          <button disabled={!file || busy !== null} className="mt-5 inline-flex min-h-10 items-center justify-center gap-2 rounded-md bg-cyan-600 px-3 text-sm font-semibold text-white hover:bg-cyan-500 disabled:opacity-50">{busy === 'upload' ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <FileUp className="h-4 w-4" />} Store raw</button>
        </form>
        <div className="mt-4 grid gap-2 sm:grid-cols-2 lg:grid-cols-3">{assets.map((asset) => <article key={asset.id} className={`rounded-lg border p-3 ${selectedAsset === asset.id ? 'border-cyan-500/60 bg-cyan-500/5' : 'border-slate-800 bg-slate-950/40'}`}><button type="button" onClick={() => setSelectedAsset(asset.id)} className="w-full text-left focus-visible:outline-2 focus-visible:outline-cyan-400"><p className="font-medium text-slate-200">{asset.name}</p><p className="mt-1 truncate text-xs text-slate-500">{asset.source_type} · {asset.description || 'No description'}</p></button><div className="mt-3 flex justify-between gap-2"><button type="button" onClick={() => setSelectedAsset(asset.id)} className="min-h-9 text-xs font-semibold text-cyan-300">Choose files</button><button type="button" aria-label={`Delete ${asset.name}`} disabled={busy !== null} onClick={() => { if (window.confirm(`Delete raw asset ${asset.name}?`)) run(`raw-${asset.id}`, async () => { await deleteRawAsset(workspace.id, asset.id); if (selectedAsset === asset.id) setSelectedAsset(null); await refresh(); }, 'Raw asset deleted.'); }} className="inline-flex min-h-9 items-center text-rose-300 disabled:opacity-50"><Trash2 className="h-4 w-4" /></button></div></article>)}{assets.length === 0 && <p className="col-span-full py-4 text-sm text-slate-500">No raw assets yet.</p>}</div>
      </section>

      <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 sm:p-5">
        <div className="mb-4 flex items-center gap-2"><span className="flex h-6 w-6 items-center justify-center rounded-full bg-violet-500/15 text-xs font-bold text-violet-200">2</span><div><h3 className="text-sm font-semibold text-slate-100">Lake</h3><p className="text-xs text-slate-400">Select supported files from one raw asset. Each file creates one DuckLake table; SQLite imports all user tables.</p></div></div>
        {selectedAsset ? <><div className="divide-y divide-slate-800 rounded-lg border border-slate-800 bg-slate-950/40">{files.map((raw) => <label key={raw.id} className="flex min-h-11 cursor-pointer items-center gap-3 px-3 text-sm text-slate-200 hover:bg-slate-800/60"><input type="checkbox" checked={selectedFileSet.has(raw.id)} onChange={() => toggle(raw.id, selectedFiles, setSelectedFiles)} className="h-4 w-4 accent-cyan-500" /><span className="min-w-0 flex-1 truncate font-mono text-xs">{raw.relative_path}</span><span className="rounded border border-violet-500/30 px-2 py-0.5 text-[11px] text-violet-200">{raw.format}</span><span className="text-xs text-slate-500">{formatBytes(raw.size_bytes)}</span></label>)}{files.length === 0 && <p className="p-4 text-sm text-slate-500">No supported files were found in this raw asset.</p>}</div><button type="button" disabled={selectedFiles.length === 0 || busy !== null} onClick={() => run('lake', async () => { await importLakeFiles(workspace.id, selectedFiles); await refresh(); setSelectedFiles([]); }, 'Lake tables created.')} className="mt-3 inline-flex min-h-10 items-center gap-2 rounded-md bg-violet-600 px-4 text-sm font-semibold text-white hover:bg-violet-500 disabled:opacity-50">{busy === 'lake' && <LoaderCircle className="h-4 w-4 animate-spin" />} Import selected files to lake</button></> : <p className="rounded-lg border border-dashed border-slate-700 p-4 text-sm text-slate-500">Choose a raw asset above to inspect its extracted files.</p>}
        <div className="mt-5 grid gap-2 sm:grid-cols-2 lg:grid-cols-3">{lakeTables.map((table) => <article key={table.id} className="rounded-lg border border-slate-800 bg-slate-950/40 p-3"><label className="flex cursor-pointer items-start gap-2"><input type="checkbox" checked={selectedTableSet.has(table.id)} onChange={() => toggle(table.id, selectedTables, setSelectedTables)} className="mt-1 h-4 w-4 accent-cyan-500" /><span><p className="font-medium text-slate-200">{table.name}</p><p className="mt-1 text-xs text-slate-500">{table.row_count.toLocaleString()} rows · {table.schema_json.length} columns</p></span></label><button type="button" onClick={() => { if (window.confirm(`Delete lake table ${table.name}?`)) run(`lake-${table.id}`, async () => { await deleteLakeTable(workspace.id, table.id); setSelectedTables((values) => values.filter((id) => id !== table.id)); await refresh(); }, 'Lake table deleted.'); }} className="mt-2 inline-flex min-h-8 items-center gap-1 text-xs text-rose-300"><Trash2 className="h-3.5 w-3.5" /> Delete</button></article>)}</div>
      </section>

      <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 sm:p-5">
        <div className="mb-4 flex items-center gap-2"><span className="flex h-6 w-6 items-center justify-center rounded-full bg-emerald-500/15 text-xs font-bold text-emerald-300">3</span><div><h3 className="text-sm font-semibold text-slate-100">Warehouse datasets</h3><p className="text-xs text-slate-400">Save the checked lake tables as a reusable dataset, then load it into any remote environment.</p></div></div>
        <form onSubmit={(event) => { event.preventDefault(); if (!warehouseName.trim()) return setError('Warehouse dataset name is required.'); run('warehouse-create', async () => { await createWarehouseDataset(workspace.id, warehouseName, selectedTables, warehouseDescription); setWarehouseName(''); setWarehouseDescription(''); setSelectedTables([]); await refresh(); }, 'Warehouse dataset created.'); }} className="grid gap-3 rounded-lg border border-slate-800 bg-slate-950/40 p-3 sm:grid-cols-[1fr_1fr_auto]">
          <label className="text-xs font-medium text-slate-300">Dataset name<input required value={warehouseName} onChange={(event) => setWarehouseName(event.target.value)} placeholder="e.g. Sales analytics" className="mt-1.5 w-full rounded-md border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-200" /></label>
          <label className="text-xs font-medium text-slate-300">Description<input value={warehouseDescription} onChange={(event) => setWarehouseDescription(event.target.value)} placeholder="Optional" className="mt-1.5 w-full rounded-md border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-200" /></label>
          <button disabled={selectedTables.length === 0 || busy !== null} className="mt-5 inline-flex min-h-10 items-center gap-2 rounded-md bg-emerald-600 px-4 text-sm font-semibold text-white hover:bg-emerald-500 disabled:opacity-50">{busy === 'warehouse-create' && <LoaderCircle className="h-4 w-4 animate-spin" />} Create dataset ({selectedTables.length})</button>
        </form>
        <div className="mt-4 grid gap-2 sm:grid-cols-2">{warehouseDatasets.map((dataset) => <article key={dataset.id} className="rounded-lg border border-slate-800 bg-slate-950/40 p-3"><p className="font-medium text-slate-200">{dataset.name}</p><p className="mt-1 text-xs text-slate-500">{dataset.table_ids.length} lake tables · {dataset.description || 'No description'}</p><div className="mt-3 flex flex-wrap gap-2"><button type="button" disabled={!activeEnvironment || busy !== null} onClick={() => activeEnvironment && run(`warehouse-load-${dataset.id}`, async () => { const load = await loadWarehouseDataset(workspace.id, activeEnvironment.id, dataset.id); await onWarehouseLoaded(load); }, `${dataset.name} loaded into ${activeEnvironment?.name}.`)} className="inline-flex min-h-9 items-center gap-1.5 rounded-md bg-cyan-600 px-3 text-xs font-semibold text-white hover:bg-cyan-500 disabled:opacity-50"><Database className="h-3.5 w-3.5" /> Load into {activeEnvironment?.provider_type || 'environment'}</button><button type="button" aria-label={`Delete ${dataset.name}`} disabled={busy !== null} onClick={() => { if (window.confirm(`Delete warehouse dataset ${dataset.name}? Its generated environment files will be removed.`)) run(`warehouse-delete-${dataset.id}`, async () => { await deleteWarehouseDataset(workspace.id, dataset.id); await refresh(); }, 'Warehouse dataset deleted.'); }} className="inline-flex min-h-9 items-center rounded-md border border-rose-500/40 px-2 text-rose-300 hover:bg-rose-950/60"><Trash2 className="h-3.5 w-3.5" /></button></div></article>)}{warehouseDatasets.length === 0 && <p className="py-4 text-sm text-slate-500">Select lake tables above and create the first warehouse dataset.</p>}</div>
        {!activeEnvironment && <p className="mt-2 text-sm text-amber-300">Select a remote environment before loading a dataset.</p>}
      </section>
    </div>
  </main>;
}
