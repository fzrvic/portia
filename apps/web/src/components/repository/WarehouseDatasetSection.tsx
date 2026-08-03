import { useState } from 'react';
import { Database, LoaderCircle, Trash2, Server, CheckCircle2, AlertCircle, Plus, Layers } from 'lucide-react';
import type { DataEnvironment, LakeTable, WarehouseDataset } from '../../services/api';

interface WarehouseDatasetSectionProps {
  warehouseDatasets: WarehouseDataset[];
  lakeTables: LakeTable[];
  selectedTables: string[];
  activeEnvironment: DataEnvironment | null;
  busy: string | null;
  onCreateDataset: (name: string, description: string) => Promise<void>;
  onDeleteDataset: (datasetId: string, name: string) => void;
  onLoadDatasetIntoEnvironment: (dataset: WarehouseDataset) => Promise<void>;
}

export function WarehouseDatasetSection({
  warehouseDatasets,
  lakeTables,
  selectedTables,
  activeEnvironment,
  busy,
  onCreateDataset,
  onDeleteDataset,
  onLoadDatasetIntoEnvironment,
}: WarehouseDatasetSectionProps) {
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');

  const selectedLakeTables = lakeTables.filter((t) => selectedTables.includes(t.id));

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim() || selectedTables.length === 0) return;
    await onCreateDataset(name.trim(), description.trim());
    setName('');
    setDescription('');
  };

  // Check if a dataset is currently loaded into the active environment
  const activeLoadedDatasetId = activeEnvironment?.config?.active_warehouse_dataset_id;

  return (
    <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 sm:p-6 space-y-6">
      {/* Section Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 border-b border-slate-800/80 pb-4">
        <div className="flex items-center gap-3">
          <span className="flex h-7 w-7 items-center justify-center rounded-full bg-emerald-500/15 text-xs font-bold text-emerald-300 ring-1 ring-emerald-500/30">
            3
          </span>
          <div>
            <h2 className="text-base font-bold text-slate-100 flex items-center gap-2">
              Warehouse Datasets & Remote Serving
              <span className="rounded bg-emerald-500/10 px-2 py-0.5 text-[11px] font-mono text-emerald-400 font-medium">
                Serving Layer
              </span>
            </h2>
            <p className="text-xs text-slate-400">
              Synthesize checked DuckLake staging tables into reusable analytical warehouse datasets, then load into DuckDB or SQLite environments.
            </p>
          </div>
        </div>
      </div>

      {/* Dataset Builder Creation Form */}
      <form onSubmit={handleSubmit} className="rounded-xl border border-slate-800 bg-slate-950/60 p-4 space-y-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-300">
            <Plus className="h-4 w-4 text-emerald-400" />
            Synthesize New Dataset Bundle
          </div>
          <span className="text-xs text-slate-400 font-mono">
            {selectedTables.length} Lake Table{selectedTables.length === 1 ? '' : 's'} Selected
          </span>
        </div>

        {/* Selected Table Chips */}
        {selectedLakeTables.length > 0 ? (
          <div className="flex flex-wrap gap-1.5 p-2 rounded-lg border border-slate-800 bg-slate-900/80">
            {selectedLakeTables.map((t) => (
              <span key={t.id} className="inline-flex items-center gap-1 rounded bg-violet-950/40 border border-violet-500/30 px-2 py-0.5 text-xs font-mono text-violet-300">
                <Layers className="h-3 w-3 text-violet-400" />
                {t.name}
              </span>
            ))}
          </div>
        ) : (
          <div className="rounded-lg border border-dashed border-slate-800 p-3 text-center text-xs text-slate-500">
            Check one or more lake tables in Stage 2 above to select them for this dataset.
          </div>
        )}

        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="block text-xs font-semibold uppercase tracking-wider text-slate-300">
              Dataset Name <span className="text-rose-400">*</span>
            </label>
            <input
              type="text"
              required
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Sales Analytics 2026"
              className="mt-1.5 w-full rounded-lg border border-slate-700 bg-slate-950 px-3.5 py-2 text-xs text-slate-200 placeholder:text-slate-600 focus:outline-none focus:ring-2 focus:ring-emerald-500/60"
            />
          </div>
          <div>
            <label className="block text-xs font-semibold uppercase tracking-wider text-slate-300">
              Description (Optional)
            </label>
            <input
              type="text"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="e.g. Cleansed orders, customers, and fulfillment tables"
              className="mt-1.5 w-full rounded-lg border border-slate-700 bg-slate-950 px-3.5 py-2 text-xs text-slate-200 placeholder:text-slate-600 focus:outline-none focus:ring-2 focus:ring-emerald-500/60"
            />
          </div>
        </div>

        <div className="flex justify-end">
          <button
            type="submit"
            disabled={selectedTables.length === 0 || !name.trim() || busy === 'warehouse-create'}
            className="inline-flex min-h-10 items-center gap-2 rounded-lg bg-emerald-600 px-5 text-xs font-semibold text-white transition hover:bg-emerald-500 disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-400"
          >
            {busy === 'warehouse-create' ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Database className="h-4 w-4" />}
            Create Warehouse Dataset ({selectedTables.length})
          </button>
        </div>
      </form>

      {/* Warehouse Datasets Catalog */}
      <div className="space-y-3">
        <div className="flex items-center gap-2">
          <Database className="h-4 w-4 text-emerald-400" />
          <h3 className="text-sm font-semibold text-slate-200">Created Warehouse Datasets</h3>
          <span className="rounded-full bg-slate-800 px-2 py-0.5 text-xs font-mono text-slate-400">
            {warehouseDatasets.length}
          </span>
        </div>

        {!activeEnvironment && (
          <div className="flex items-center gap-2 rounded-xl border border-amber-500/30 bg-amber-950/20 p-3 text-xs text-amber-200">
            <AlertCircle className="h-4 w-4 shrink-0 text-amber-400" />
            <span>Select a remote environment in the navbar before loading a dataset.</span>
          </div>
        )}

        <div className="grid gap-4 sm:grid-cols-2">
          {warehouseDatasets.map((dataset) => {
            const isLoadedInActive = activeLoadedDatasetId === dataset.id;
            const isBusyThisDataset = busy === `warehouse-load-${dataset.id}`;
            return (
              <article
                key={dataset.id}
                className={`flex flex-col justify-between rounded-xl border p-4 transition ${
                  isLoadedInActive
                    ? 'border-emerald-500/60 bg-emerald-950/20 ring-1 ring-emerald-500/40 shadow-lg shadow-emerald-500/5'
                    : 'border-slate-800 bg-slate-950/40 hover:border-slate-700'
                }`}
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2 min-w-0">
                      <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-emerald-500/10 text-emerald-400 ring-1 ring-emerald-500/30">
                        <Database className="h-4.5 w-4.5" />
                      </div>
                      <div className="min-w-0">
                        <h4 className="font-semibold text-xs text-slate-100 font-mono truncate">{dataset.name}</h4>
                        <p className="text-[11px] text-slate-400 font-mono mt-0.5">
                          {dataset.table_ids.length} lake tables included
                        </p>
                      </div>
                    </div>

                    {isLoadedInActive && (
                      <span className="inline-flex items-center gap-1 rounded-full border border-emerald-500/40 bg-emerald-500/10 px-2 py-0.5 text-[10px] font-bold text-emerald-300">
                        <CheckCircle2 className="h-3 w-3" /> Active Loaded
                      </span>
                    )}
                  </div>

                  <p className="mt-3 text-xs text-slate-400 line-clamp-2">
                    {dataset.description || 'No description provided.'}
                  </p>
                </div>

                <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-slate-800/60 pt-3 text-xs">
                  <button
                    type="button"
                    disabled={!activeEnvironment || busy !== null || isLoadedInActive}
                    onClick={() => onLoadDatasetIntoEnvironment(dataset)}
                    className={`inline-flex min-h-9 items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                      isLoadedInActive
                        ? 'bg-emerald-950/60 text-emerald-300 border border-emerald-500/40 cursor-default'
                        : 'bg-cyan-600 text-white hover:bg-cyan-500 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400 disabled:opacity-50'
                    }`}
                  >
                    {isBusyThisDataset ? (
                      <LoaderCircle className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <Server className="h-3.5 w-3.5" />
                    )}
                    {isLoadedInActive
                      ? 'Loaded in ' + activeEnvironment?.name
                      : `Load into ${activeEnvironment ? activeEnvironment.name : 'Environment'}`}
                  </button>

                  <button
                    type="button"
                    aria-label={`Delete warehouse dataset ${dataset.name}`}
                    disabled={busy !== null}
                    onClick={() => onDeleteDataset(dataset.id, dataset.name)}
                    className="inline-flex min-h-9 items-center rounded-lg border border-slate-800 px-2.5 text-slate-400 hover:border-rose-500/40 hover:bg-rose-950/40 hover:text-rose-300 transition disabled:opacity-50"
                    title="Delete Warehouse Dataset"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </article>
            );
          })}

          {warehouseDatasets.length === 0 && (
            <div className="col-span-full rounded-xl border border-dashed border-slate-800 p-8 text-center">
              <Database className="mx-auto h-8 w-8 text-slate-600" />
              <p className="mt-2 text-xs text-slate-400">No warehouse datasets created yet.</p>
              <p className="text-[11px] text-slate-500 mt-0.5">
                Check lake tables in Stage 2, enter a dataset name above, and click &quot;Create Warehouse Dataset&quot;.
              </p>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
