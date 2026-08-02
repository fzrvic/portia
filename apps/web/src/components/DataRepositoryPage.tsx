import { useMemo, useState } from 'react';
import {
  AlertCircle,
  ArrowLeft,
  CheckCircle2,
  Database,
  FileUp,
  FolderDown,
  LoaderCircle,
  Pencil,
  Search,
  Trash2,
} from 'lucide-react';
import { SAMPLE_DATASETS, type SampleDataset } from '../services/sampleData';
import type { DataEnvironment, DatasetImportJob, DatasetRecord, KaggleSearchResult, Workspace } from '../services/api';
import { KaggleImportPanel } from './KaggleImportPanel';

interface DataRepositoryPageProps {
  workspace: Workspace;
  datasets: DatasetRecord[];
  activeEnvironment: DataEnvironment | null;
  onBack: () => void;
  onImport: (sample: SampleDataset) => Promise<void>;
  onUpload: (file: File, name: string, description: string) => Promise<void>;
  onUpdate: (dataset: DatasetRecord, name: string, description: string) => Promise<void>;
  onDelete: (dataset: DatasetRecord) => Promise<void>;
  onLoad: (dataset: DatasetRecord) => Promise<void>;
  onKaggleSearch: (title: string) => Promise<KaggleSearchResult[]>;
  onKaggleStart: (input: { datasetRef: string; fileName: string; name: string; description?: string; termsAcknowledged: boolean }) => Promise<DatasetImportJob>;
  onKaggleJob: (jobId: string) => Promise<DatasetImportJob>;
  onKaggleCompleted: () => Promise<void>;
}

export function DataRepositoryPage({
  workspace,
  datasets,
  activeEnvironment,
  onBack,
  onImport,
  onUpload,
  onUpdate,
  onDelete,
  onLoad,
  onKaggleSearch,
  onKaggleStart,
  onKaggleJob,
  onKaggleCompleted,
}: DataRepositoryPageProps) {
  const [search, setSearch] = useState('');
  const [file, setFile] = useState<File | null>(null);
  const [uploadName, setUploadName] = useState('');
  const [uploadDescription, setUploadDescription] = useState('');
  const [editing, setEditing] = useState<DatasetRecord | null>(null);
  const [editName, setEditName] = useState('');
  const [editDescription, setEditDescription] = useState('');
  const [pendingAction, setPendingAction] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const filteredDatasets = useMemo(() => {
    const term = search.trim().toLowerCase();
    if (!term) return datasets;
    return datasets.filter((dataset) =>
      [dataset.name, dataset.description, dataset.source_type]
        .filter(Boolean)
        .some((value) => value!.toLowerCase().includes(term))
    );
  }, [datasets, search]);

  const bundledImported = new Set(
    datasets
      .map((dataset) => dataset.uri_or_path.startsWith('builtin:') ? dataset.uri_or_path.slice(8) : null)
      .filter(Boolean)
  );

  const run = async (action: string, work: () => Promise<void>, success: string) => {
    setPendingAction(action);
    setError(null);
    setMessage(null);
    try {
      await work();
      setMessage(success);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setPendingAction(null);
    }
  };

  const handleUpload = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!file) {
      setError('Choose a SQLite database file to upload.');
      return;
    }
    await run('upload', async () => {
      await onUpload(file, uploadName.trim() || file.name.replace(/\.(sqlite|sqlite3|db)$/i, ''), uploadDescription.trim());
      setFile(null);
      setUploadName('');
      setUploadDescription('');
      const input = document.getElementById('dataset-upload') as HTMLInputElement | null;
      if (input) input.value = '';
    }, 'SQLite dataset uploaded to the remote repository.');
  };

  const openEdit = (dataset: DatasetRecord) => {
    setEditing(dataset);
    setEditName(dataset.name);
    setEditDescription(dataset.description || '');
    setError(null);
  };

  return (
    <main className="flex-1 min-w-0 overflow-y-auto bg-slate-950 p-4 sm:p-6 lg:p-8">
      <div className="mx-auto max-w-6xl space-y-6">
        <header className="flex flex-col gap-4 border-b border-slate-800 pb-5 sm:flex-row sm:items-start sm:justify-between">
          <div className="flex gap-3">
            <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-cyan-500/10 text-cyan-300 ring-1 ring-cyan-500/30">
              <Database className="h-5 w-5" aria-hidden="true" />
            </div>
            <div>
              <p className="text-xs font-semibold uppercase tracking-wider text-cyan-400">{workspace.name}</p>
              <h2 className="mt-1 text-xl font-bold text-slate-100">Data Repository</h2>
              <p className="mt-1 text-sm text-slate-400">Manage remote SQLite sources, then load an isolated copy into an environment.</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onBack}
            className="inline-flex min-h-10 items-center justify-center gap-2 rounded-lg border border-slate-700 bg-slate-900 px-3 text-sm font-medium text-slate-200 transition hover:border-slate-600 hover:bg-slate-800 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400"
          >
            <ArrowLeft className="h-4 w-4" aria-hidden="true" /> Back to Workbench
          </button>
        </header>

        {(message || error) && (
          <div className={`flex items-start gap-2 rounded-lg border px-4 py-3 text-sm ${error ? 'border-rose-500/40 bg-rose-950/30 text-rose-200' : 'border-emerald-500/40 bg-emerald-950/30 text-emerald-200'}`} role={error ? 'alert' : 'status'}>
            {error ? <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" /> : <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />}
            <span>{error || message}</span>
          </div>
        )}

        <section className="grid gap-4 lg:grid-cols-[1.15fr_0.85fr]">
          <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 sm:p-5">
            <div className="mb-4 flex items-center gap-2">
              <FolderDown className="h-4 w-4 text-cyan-400" aria-hidden="true" />
              <div>
                <h3 className="text-sm font-semibold text-slate-100">Import bundled samples</h3>
                <p className="text-xs text-slate-400">Register a versioned sample source in this workspace.</p>
              </div>
            </div>
            <div className="grid gap-3 sm:grid-cols-3">
              {SAMPLE_DATASETS.map((sample) => {
                const imported = bundledImported.has(sample.id);
                const action = `import-${sample.id}`;
                return (
                  <article key={sample.id} className="flex flex-col rounded-lg border border-slate-800 bg-slate-950/50 p-3">
                    <h4 className="text-sm font-semibold text-slate-200">{sample.name}</h4>
                    <p className="mt-1 flex-1 text-xs leading-relaxed text-slate-400">{sample.description}</p>
                    <p className="mt-3 text-[11px] font-mono text-slate-500">{sample.tableCount} tables · ~{sample.estimatedRows} rows</p>
                    <button
                      type="button"
                      disabled={imported || pendingAction !== null}
                      onClick={() => run(action, () => onImport(sample), `${sample.name} imported into this repository.`)}
                      className="mt-3 inline-flex min-h-9 items-center justify-center gap-2 rounded-md bg-cyan-600 px-3 text-xs font-semibold text-white transition hover:bg-cyan-500 disabled:cursor-not-allowed disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400"
                    >
                      {pendingAction === action ? <LoaderCircle className="h-3.5 w-3.5 animate-spin" aria-hidden="true" /> : <FolderDown className="h-3.5 w-3.5" aria-hidden="true" />}
                      {imported ? 'Imported' : 'Import'}
                    </button>
                  </article>
                );
              })}
            </div>
          </div>

          <form onSubmit={handleUpload} className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 sm:p-5">
            <div className="mb-4 flex items-center gap-2">
              <FileUp className="h-4 w-4 text-emerald-400" aria-hidden="true" />
              <div>
                <h3 className="text-sm font-semibold text-slate-100">Upload SQLite</h3>
                <p className="text-xs text-slate-400">SQLite files only, up to 50 MB. The browser never executes the file.</p>
              </div>
            </div>
            <div className="space-y-3">
              <label className="block text-xs font-medium text-slate-300">
                Database file
                <input id="dataset-upload" type="file" accept=".db,.sqlite,.sqlite3,application/x-sqlite3" onChange={(event) => setFile(event.target.files?.[0] || null)} className="mt-1.5 block w-full rounded-md border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-300 file:mr-3 file:rounded file:border-0 file:bg-slate-800 file:px-2 file:py-1 file:text-xs file:font-semibold file:text-cyan-300 hover:file:bg-slate-700 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400" />
              </label>
              <label className="block text-xs font-medium text-slate-300">
                Display name
                <input value={uploadName} onChange={(event) => setUploadName(event.target.value)} placeholder={file?.name || 'e.g. Product analytics'} className="mt-1.5 w-full rounded-md border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-200 placeholder:text-slate-600 focus:outline-none focus:ring-2 focus:ring-cyan-500/60" />
              </label>
              <label className="block text-xs font-medium text-slate-300">
                Description
                <textarea value={uploadDescription} onChange={(event) => setUploadDescription(event.target.value)} placeholder="Optional context for your team" rows={2} className="mt-1.5 w-full resize-y rounded-md border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-200 placeholder:text-slate-600 focus:outline-none focus:ring-2 focus:ring-cyan-500/60" />
              </label>
              <button type="submit" disabled={!file || pendingAction !== null} className="inline-flex min-h-10 w-full items-center justify-center gap-2 rounded-md bg-emerald-600 px-3 text-sm font-semibold text-white transition hover:bg-emerald-500 disabled:cursor-not-allowed disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-400">
                {pendingAction === 'upload' ? <LoaderCircle className="h-4 w-4 animate-spin" aria-hidden="true" /> : <FileUp className="h-4 w-4" aria-hidden="true" />}
                Upload to remote repository
              </button>
            </div>
          </form>
        </section>

        <KaggleImportPanel onSearch={onKaggleSearch} onStart={onKaggleStart} onGetJob={onKaggleJob} onCompleted={onKaggleCompleted} />

        <section className="overflow-hidden rounded-xl border border-slate-800 bg-slate-900/60">
          <div className="flex flex-col gap-3 border-b border-slate-800 p-4 sm:flex-row sm:items-center sm:justify-between">
            <div>
              <h3 className="text-sm font-semibold text-slate-100">Workspace datasets <span className="text-slate-500">({datasets.length})</span></h3>
              <p className="text-xs text-slate-400">Deleting a source never removes copies already loaded into environments.</p>
            </div>
            <label className="relative block sm:w-64">
              <Search className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-slate-500" aria-hidden="true" />
              <input value={search} onChange={(event) => setSearch(event.target.value)} placeholder="Search datasets" className="w-full rounded-md border border-slate-700 bg-slate-950 py-2 pl-9 pr-3 text-sm text-slate-200 placeholder:text-slate-600 focus:outline-none focus:ring-2 focus:ring-cyan-500/60" />
            </label>
          </div>
          <div className="overflow-x-auto">
            <table className="w-full min-w-[720px] text-left text-sm">
              <thead className="bg-slate-950/60 text-xs uppercase tracking-wider text-slate-500">
                <tr><th className="px-4 py-3 font-semibold">Dataset</th><th className="px-4 py-3 font-semibold">Source</th><th className="px-4 py-3 font-semibold">Tables</th><th className="px-4 py-3 font-semibold">Created</th><th className="px-4 py-3 text-right font-semibold">Actions</th></tr>
              </thead>
              <tbody className="divide-y divide-slate-800">
                {filteredDatasets.map((dataset) => {
                  const action = `load-${dataset.id}`;
                  const bundled = dataset.uri_or_path.startsWith('builtin:');
                  const kaggle = dataset.source_metadata?.provider === 'kaggle';
                  return <tr key={dataset.id} className="bg-slate-900/20 hover:bg-slate-800/40">
                    <td className="px-4 py-3"><p className="font-medium text-slate-200">{dataset.name}</p><p className="mt-0.5 max-w-sm truncate text-xs text-slate-500">{dataset.description || 'No description'}</p></td>
                    <td className="px-4 py-3"><span className={`rounded border px-2 py-1 text-[11px] font-semibold ${bundled ? 'border-cyan-500/30 bg-cyan-500/10 text-cyan-300' : kaggle ? 'border-violet-500/30 bg-violet-500/10 text-violet-200' : 'border-emerald-500/30 bg-emerald-500/10 text-emerald-300'}`}>{bundled ? 'Bundled SQLite' : kaggle ? 'Kaggle SQLite' : 'Uploaded SQLite'}</span></td>
                    <td className="px-4 py-3 font-mono text-slate-300">{dataset.table_count}</td>
                    <td className="px-4 py-3 text-xs text-slate-400">{new Date(dataset.created_at).toLocaleDateString()}</td>
                    <td className="px-4 py-3"><div className="flex items-center justify-end gap-2">
                      <button type="button" disabled={!activeEnvironment || pendingAction !== null} onClick={() => run(action, () => onLoad(dataset), `${dataset.name} loaded into ${activeEnvironment?.name}.`)} title={activeEnvironment ? `Load into ${activeEnvironment.name}` : 'Select an environment first'} className="inline-flex min-h-9 items-center gap-1.5 rounded-md bg-cyan-600 px-2.5 text-xs font-semibold text-white hover:bg-cyan-500 disabled:cursor-not-allowed disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400">
                        {pendingAction === action ? <LoaderCircle className="h-3.5 w-3.5 animate-spin" aria-hidden="true" /> : <Database className="h-3.5 w-3.5" aria-hidden="true" />} Load
                      </button>
                      <button type="button" onClick={() => openEdit(dataset)} disabled={pendingAction !== null} className="inline-flex min-h-9 items-center justify-center rounded-md border border-slate-700 px-2 text-slate-300 hover:bg-slate-700 disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400" aria-label={`Edit ${dataset.name}`}><Pencil className="h-3.5 w-3.5" aria-hidden="true" /></button>
                      <button type="button" onClick={() => { if (window.confirm(`Delete ${dataset.name} from this repository? Loaded environment copies will remain.`)) run(`delete-${dataset.id}`, () => onDelete(dataset), `${dataset.name} deleted from the repository.`); }} disabled={pendingAction !== null} className="inline-flex min-h-9 items-center justify-center rounded-md border border-rose-500/40 px-2 text-rose-300 hover:bg-rose-950/60 disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-rose-400" aria-label={`Delete ${dataset.name}`}><Trash2 className="h-3.5 w-3.5" aria-hidden="true" /></button>
                    </div></td>
                  </tr>;
                })}
                {filteredDatasets.length === 0 && <tr><td colSpan={5} className="px-4 py-10 text-center text-sm text-slate-500">No datasets match this search. Import a sample or upload SQLite to begin.</td></tr>}
              </tbody>
            </table>
          </div>
        </section>
      </div>

      {editing && <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/70 p-4 backdrop-blur-sm" role="dialog" aria-modal="true" aria-labelledby="edit-dataset-title">
        <form onSubmit={(event) => { event.preventDefault(); run(`edit-${editing.id}`, async () => { await onUpdate(editing, editName, editDescription); setEditing(null); }, `${editName.trim()} updated.`); }} className="w-full max-w-md rounded-xl border border-slate-700 bg-slate-900 p-5 shadow-2xl">
          <h3 id="edit-dataset-title" className="text-base font-semibold text-slate-100">Edit dataset details</h3>
          <p className="mt-1 text-xs text-slate-400">Source files and table counts are managed by the remote repository.</p>
          <label className="mt-4 block text-xs font-medium text-slate-300">Display name<input required value={editName} onChange={(event) => setEditName(event.target.value)} className="mt-1.5 w-full rounded-md border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-200 focus:outline-none focus:ring-2 focus:ring-cyan-500/60" /></label>
          <label className="mt-3 block text-xs font-medium text-slate-300">Description<textarea value={editDescription} onChange={(event) => setEditDescription(event.target.value)} rows={3} className="mt-1.5 w-full resize-y rounded-md border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-200 focus:outline-none focus:ring-2 focus:ring-cyan-500/60" /></label>
          <div className="mt-5 flex justify-end gap-2"><button type="button" onClick={() => setEditing(null)} className="min-h-10 rounded-md px-3 text-sm text-slate-300 hover:bg-slate-800 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400">Cancel</button><button type="submit" disabled={pendingAction !== null} className="min-h-10 rounded-md bg-cyan-600 px-3 text-sm font-semibold text-white hover:bg-cyan-500 disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400">Save changes</button></div>
        </form>
      </div>}
    </main>
  );
}
