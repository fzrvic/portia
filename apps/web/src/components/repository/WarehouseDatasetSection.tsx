import { useState } from 'react';
import { Database, LoaderCircle, Trash2, CheckCircle2, AlertCircle, Plus, Layers, X } from 'lucide-react';
import type { DataEnvironment, LakeTable, WarehouseDataset } from '../../services/api';
import { TableSelectionModal } from './TableSelectionModal';

interface WarehouseDatasetSectionProps {
  warehouseDatasets: WarehouseDataset[];
  lakeTables: LakeTable[];
  activeEnvironment: DataEnvironment | null;
  busy: string | null;
  onCreateDataset: (name: string, description: string, tableIds: string[]) => Promise<void>;
  onDeleteDataset: (datasetId: string, name: string) => void;
}

export function WarehouseDatasetSection({
  warehouseDatasets,
  lakeTables,
  activeEnvironment,
  busy,
  onCreateDataset,
  onDeleteDataset,
}: WarehouseDatasetSectionProps) {
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [selectedTableIds, setSelectedTableIds] = useState<string[]>([]);
  const [isPickerOpen, setIsPickerOpen] = useState(false);

  const selectedLakeTables = lakeTables.filter((t) => selectedTableIds.includes(t.id));

  const handleRemoveTable = (id: string) => {
    setSelectedTableIds((prev) => prev.filter((tableId) => tableId !== id));
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim() || selectedTableIds.length === 0) return;
    await onCreateDataset(name.trim(), description.trim(), selectedTableIds);
    setName('');
    setDescription('');
    setSelectedTableIds([]);
  };

  // Check if a dataset is currently loaded into the active environment
  const activeLoadedDatasetId = activeEnvironment?.config?.active_warehouse_dataset_id;

  return (
    <section className="rounded-xl border border-slate-200 bg-white p-4 sm:p-6 space-y-6 text-slate-900">
      {/* Section Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 border-b border-slate-200 pb-4">
        <div className="flex items-center gap-3">
          <span className="flex h-7 w-7 items-center justify-center rounded-full bg-emerald-100 text-xs font-bold text-emerald-700 ring-1 ring-emerald-300">
            3
          </span>
          <div>
            <h2 className="text-base font-bold text-slate-900">Warehouse Datasets</h2>
            <p className="text-xs text-slate-500">
              Synthesize DuckLake staging tables into reusable analytical warehouse datasets, then select and query datasets in the Workbench.
            </p>
          </div>
        </div>
      </div>

      {/* Dataset Builder Creation Form */}
      <form onSubmit={handleSubmit} className="rounded-xl border border-slate-200 bg-slate-50 p-4 space-y-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-700">
            <Plus className="h-4 w-4 text-emerald-600" />
            Synthesize New Dataset Bundle
          </div>

          <button
            type="button"
            onClick={() => setIsPickerOpen(true)}
            className="inline-flex items-center gap-1.5 rounded-lg border border-violet-300 bg-violet-50 hover:bg-violet-100 px-3 py-1.5 text-xs font-semibold text-violet-700 transition cursor-pointer shadow-xs"
          >
            <Layers className="h-3.5 w-3.5 text-violet-600" />
            <span>Select Staging Tables ({selectedTableIds.length})</span>
          </button>
        </div>

        {/* Selected Table Pill Tags */}
        {selectedLakeTables.length > 0 ? (
          <div className="flex flex-wrap gap-1.5 p-2.5 rounded-lg border border-slate-200 bg-white">
            {selectedLakeTables.map((t) => (
              <span key={t.id} className="inline-flex items-center gap-1.5 rounded-md bg-violet-50 border border-violet-200 px-2.5 py-1 text-xs font-mono text-violet-700">
                <Layers className="h-3 w-3 text-violet-600" />
                <span>{t.name}</span>
                <button
                  type="button"
                  onClick={() => handleRemoveTable(t.id)}
                  className="rounded hover:bg-violet-200/60 p-0.5 text-violet-500 hover:text-violet-900 transition cursor-pointer"
                  title={`Remove ${t.name}`}
                >
                  <X className="h-3 w-3" />
                </button>
              </span>
            ))}
          </div>
        ) : (
          <div
            onClick={() => setIsPickerOpen(true)}
            className="rounded-lg border border-dashed border-slate-300 p-4 text-center text-xs text-slate-500 bg-white hover:border-violet-300 hover:bg-violet-50/40 transition cursor-pointer"
          >
            Click <strong className="text-violet-700 font-semibold">&quot;Select Staging Tables&quot;</strong> above to pick DuckLake tables for this dataset bundle.
          </div>
        )}

        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="block text-xs font-semibold uppercase tracking-wider text-slate-700">
              Dataset Name <span className="text-rose-600">*</span>
            </label>
            <input
              type="text"
              required
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Sales Analytics 2026"
              className="mt-1.5 w-full rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-emerald-500"
            />
          </div>
          <div>
            <label className="block text-xs font-semibold uppercase tracking-wider text-slate-700">
              Description (Optional)
            </label>
            <input
              type="text"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="e.g. Cleansed orders, customers, and fulfillment tables"
              className="mt-1.5 w-full rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-emerald-500"
            />
          </div>
        </div>

        <div className="flex justify-end">
          <button
            type="submit"
            disabled={selectedTableIds.length === 0 || !name.trim() || busy === 'warehouse-create'}
            className="inline-flex min-h-10 items-center gap-2 rounded-lg bg-emerald-600 px-5 text-xs font-semibold text-white transition hover:bg-emerald-500 disabled:opacity-50 cursor-pointer shadow-xs"
          >
            {busy === 'warehouse-create' ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Database className="h-4 w-4" />}
            Create Warehouse Dataset ({selectedTableIds.length})
          </button>
        </div>
      </form>

      {/* Table Selection Modal Dialog */}
      <TableSelectionModal
        isOpen={isPickerOpen}
        lakeTables={lakeTables}
        selectedTableIds={selectedTableIds}
        onApply={(ids) => setSelectedTableIds(ids)}
        onClose={() => setIsPickerOpen(false)}
      />

      {/* Warehouse Datasets Catalog */}
      <div className="space-y-3">
        <div className="flex items-center gap-2">
          <Database className="h-4 w-4 text-emerald-600" />
          <h3 className="text-sm font-semibold text-slate-900">Created Warehouse Datasets</h3>
          <span className="rounded-full bg-slate-100 px-2 py-0.5 text-xs font-mono text-slate-600 border border-slate-200">
            {warehouseDatasets.length}
          </span>
        </div>

        {!activeEnvironment && (
          <div className="flex items-center gap-2 rounded-xl border border-amber-300 bg-amber-50 p-3 text-xs text-amber-900">
            <AlertCircle className="h-4 w-4 shrink-0 text-amber-600" />
            <span>Select a remote environment in the navbar before loading a dataset.</span>
          </div>
        )}

        <div className="grid gap-4 sm:grid-cols-2">
          {warehouseDatasets.map((dataset) => {
            const isLoadedInActive = activeLoadedDatasetId === dataset.id;
            return (
              <article
                key={dataset.id}
                className={`flex flex-col justify-between rounded-xl border p-4 transition ${
                  isLoadedInActive
                    ? 'border-emerald-400 bg-emerald-50/50 ring-1 ring-emerald-300 shadow-md shadow-emerald-500/5'
                    : 'border-slate-200 bg-white hover:border-slate-300 hover:bg-slate-50'
                }`}
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2 min-w-0">
                      <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-emerald-100 text-emerald-700 ring-1 ring-emerald-300">
                        <Database className="h-4.5 w-4.5" />
                      </div>
                      <div className="min-w-0">
                        <h4 className="font-semibold text-xs text-slate-900 font-mono truncate">{dataset.name}</h4>
                        <p className="text-[11px] text-slate-500 font-mono mt-0.5">
                          {dataset.table_ids.length} lake tables included
                        </p>
                      </div>
                    </div>

                    {isLoadedInActive && (
                      <span className="inline-flex items-center gap-1 rounded-full border border-emerald-300 bg-emerald-100 px-2 py-0.5 text-[10px] font-bold text-emerald-800">
                        <CheckCircle2 className="h-3 w-3 text-emerald-600" /> Active Loaded
                      </span>
                    )}
                  </div>

                  <p className="mt-3 text-xs text-slate-500 line-clamp-2">
                    {dataset.description || 'No description provided.'}
                  </p>
                </div>

                <div className="mt-4 flex items-center justify-between border-t border-slate-200 pt-3 text-xs">
                  <span className="text-[11px] text-slate-500 font-mono">
                    Select & Load in Workbench Sidebar
                  </span>

                  <button
                    type="button"
                    aria-label={`Delete warehouse dataset ${dataset.name}`}
                    disabled={busy !== null}
                    onClick={() => onDeleteDataset(dataset.id, dataset.name)}
                    className="inline-flex min-h-9 items-center rounded-lg border border-slate-300 px-2.5 text-slate-500 hover:border-rose-300 hover:bg-rose-100 hover:text-rose-600 transition disabled:opacity-50 cursor-pointer"
                    title="Delete Warehouse Dataset"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </article>
            );
          })}

          {warehouseDatasets.length === 0 && (
            <div className="col-span-full rounded-xl border border-dashed border-slate-300 p-8 text-center bg-slate-50">
              <Database className="mx-auto h-8 w-8 text-slate-400" />
              <p className="mt-2 text-xs text-slate-600">No warehouse datasets created yet.</p>
              <p className="text-[11px] text-slate-500 mt-0.5">
                Click &quot;Select Staging Tables&quot;, enter a dataset name above, and click &quot;Create Warehouse Dataset&quot;.
              </p>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
