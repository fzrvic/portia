import { useState, useMemo } from 'react';
import { Database, LoaderCircle, Pencil, Trash2, Plus, Layers, X, Search, CheckCircle2 } from 'lucide-react';
import type { DataEnvironment, LakeTable, RepositoryDataset } from '../../services/api';
import { TableSelectionModal } from './TableSelectionModal';

interface WarehouseDatasetSectionProps {
  warehouseDatasets: RepositoryDataset[];
  lakeTables: LakeTable[];
  activeEnvironment: DataEnvironment | null;
  busy: string | null;
  error: string | null;
  onCreateDataset: (name: string, description: string, tableIds: string[]) => Promise<void>;
  onEditDataset: (datasetId: string, name: string, description: string, tableIds: string[]) => Promise<boolean>;
  onDeleteDataset: (datasetId: string, name: string) => void;
}

export function WarehouseDatasetSection({
  warehouseDatasets,
  lakeTables,
  activeEnvironment: _activeEnvironment,
  busy,
  error,
  onCreateDataset,
  onEditDataset,
  onDeleteDataset,
}: WarehouseDatasetSectionProps) {
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [selectedTableIds, setSelectedTableIds] = useState<string[]>([]);
  const [isPickerOpen, setIsPickerOpen] = useState(false);

  const [searchFilter, setSearchFilter] = useState('');
  const [selectedDatasetId, setSelectedDatasetId] = useState<string | null>(
    warehouseDatasets.length > 0 ? warehouseDatasets[0].id : null
  );

  const [editingDataset, setEditingDataset] = useState<RepositoryDataset | null>(null);
  const [editDescription, setEditDescription] = useState('');
  const [editTableIds, setEditTableIds] = useState<string[]>([]);
  const [isEditPickerOpen, setIsEditPickerOpen] = useState(false);
  const [editFailed, setEditFailed] = useState(false);

  const filteredDatasets = useMemo(() => {
    if (!searchFilter.trim()) return warehouseDatasets;
    const query = searchFilter.toLowerCase();
    return warehouseDatasets.filter(
      (d) => d.name.toLowerCase().includes(query) || (d.description || '').toLowerCase().includes(query)
    );
  }, [warehouseDatasets, searchFilter]);

  const selectedDataset = useMemo(
    () => warehouseDatasets.find((d) => d.id === selectedDatasetId) || filteredDatasets[0] || null,
    [warehouseDatasets, selectedDatasetId, filteredDatasets]
  );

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

  const openEditor = (dataset: RepositoryDataset) => {
    setEditingDataset(dataset);
    setEditDescription(dataset.description || '');
    setEditTableIds(dataset.table_ids);
    setEditFailed(false);
  };

  const closeEditor = () => {
    if (editingDataset && busy === `warehouse-edit-${editingDataset.id}`) return;
    setIsEditPickerOpen(false);
    setEditingDataset(null);
  };

  const handleEditSubmit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!editingDataset || editTableIds.length === 0) return;
    const succeeded = await onEditDataset(
      editingDataset.id,
      editingDataset.name,
      editDescription.trim(),
      editTableIds,
    );
    if (succeeded) {
      setIsEditPickerOpen(false);
      setEditingDataset(null);
    } else {
      setEditFailed(true);
    }
  };

  const hasEditChanges = !!editingDataset && (
    editDescription.trim() !== (editingDataset.description || '') ||
    editTableIds.length !== editingDataset.table_ids.length ||
    editTableIds.some((id) => !editingDataset.table_ids.includes(id))
  );
  const isEditingBusy = !!editingDataset && busy === `warehouse-edit-${editingDataset.id}`;

  return (
    <section className="rounded-xl border border-slate-200 bg-white p-4 sm:p-6 space-y-6 text-slate-900 shadow-xs">
      {/* Section Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 border-b border-slate-200 pb-4">
        <div className="flex items-center gap-3">
          <span className="flex h-7 w-7 items-center justify-center rounded-full bg-emerald-100 text-xs font-bold text-emerald-700 ring-1 ring-emerald-300">
            3
          </span>
          <div>
            <h2 className="text-base font-bold text-slate-900">Warehouse Datasets</h2>
            <p className="text-xs text-slate-500">
              Bundle Parquet Lake tables into reusable datasets. Datasets are automatically reconciled into all database environments.
            </p>
          </div>
        </div>
      </div>

      {/* Dataset Builder Creation Form */}
      <form onSubmit={handleSubmit} className="rounded-xl border border-slate-200 bg-slate-50 p-4 space-y-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-700">
            <Plus className="h-4 w-4 text-emerald-600" />
            New Dataset Builder
          </div>

          <button
            type="button"
            onClick={() => setIsPickerOpen(true)}
            className="inline-flex items-center gap-1.5 rounded-lg border border-violet-300 bg-violet-50 hover:bg-violet-100 px-3 py-1.5 text-xs font-semibold text-violet-700 transition cursor-pointer shadow-xs"
          >
            <Layers className="h-3.5 w-3.5 text-violet-600" />
            <span>Select Tables ({selectedTableIds.length})</span>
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
            className="rounded-lg border border-dashed border-slate-300 p-3.5 text-center text-xs text-slate-500 bg-white hover:border-violet-300 hover:bg-violet-50/40 transition cursor-pointer"
          >
            Click <strong className="text-violet-700 font-semibold">&quot;Select Tables&quot;</strong> above to choose tables for this dataset.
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
            Create Dataset
          </button>
        </div>
      </form>

      {/* Split Pane: Left Datasets Navigation Tree + Right Details Pane */}
      <div className="flex flex-col lg:flex-row gap-6 min-h-[400px]">
        {/* Left Column: Datasets Tree Sidebar */}
        <aside className="w-full lg:w-80 shrink-0 border border-slate-200 rounded-xl bg-slate-50/70 p-3.5 flex flex-col space-y-3">
          <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wider text-slate-500 px-1">
            <span>Datasets Tree</span>
            <span className="font-mono text-[10px] bg-emerald-100 text-emerald-700 px-1.5 py-0.2 rounded-full font-bold">
              {filteredDatasets.length}
            </span>
          </div>

          {/* Search Filter Input */}
          <div className="relative">
            <Search className="pointer-events-none absolute left-2.5 top-2.5 h-3.5 w-3.5 text-slate-400" />
            <input
              type="text"
              value={searchFilter}
              onChange={(e) => setSearchFilter(e.target.value)}
              placeholder="Search datasets..."
              className="w-full rounded-md border border-slate-300 bg-white py-1.5 pl-8 pr-3 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-1 focus:ring-emerald-500"
            />
          </div>

          {/* Datasets Tree Item List */}
          <div className="flex-1 overflow-y-auto space-y-1 max-h-[320px] pr-1">
            {filteredDatasets.map((dataset) => {
              const isSelected = selectedDataset?.id === dataset.id;
              return (
                <div
                  key={dataset.id}
                  onClick={() => setSelectedDatasetId(dataset.id)}
                  className={`flex items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-xs font-mono transition cursor-pointer ${
                    isSelected
                      ? 'bg-emerald-100/80 text-emerald-950 font-semibold ring-1 ring-emerald-300'
                      : 'text-slate-700 hover:bg-slate-200/60 hover:text-slate-900'
                  }`}
                >
                  <div className="flex items-center gap-2 min-w-0 flex-1">
                    <Database className="h-4 w-4 text-emerald-600 shrink-0" />
                    <span className="truncate">{dataset.name}</span>
                  </div>
                  <span className="text-[10px] text-slate-500 bg-slate-200 px-1.5 py-0.2 rounded shrink-0">
                    {dataset.table_ids.length} tables
                  </span>
                </div>
              );
            })}

            {filteredDatasets.length === 0 && (
              <div className="p-4 text-center text-xs text-slate-500 bg-white rounded-lg border border-dashed border-slate-300">
                No datasets created yet.
              </div>
            )}
          </div>
        </aside>

        {/* Right Column: Selected Dataset Details Pane */}
        <main className="flex-1 border border-slate-200 rounded-xl bg-white p-5 flex flex-col justify-between space-y-5">
          {selectedDataset ? (
            <div className="space-y-5">
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 border-b border-slate-200 pb-3">
                <div className="flex items-center gap-3">
                  <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-emerald-100 text-emerald-700 ring-1 ring-emerald-300">
                    <Database className="h-5 w-5" />
                  </div>
                  <div>
                    <h3 className="text-sm font-bold text-slate-900 font-mono">{selectedDataset.name}</h3>
                    <p className="text-xs text-slate-500 mt-0.5">
                      {selectedDataset.description || 'No description provided.'}
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  <span className="inline-flex items-center gap-1 text-xs text-emerald-700 bg-emerald-50 border border-emerald-200 px-2.5 py-1 rounded-md font-medium">
                    <CheckCircle2 className="h-3.5 w-3.5 text-emerald-600" />
                    Reconciled & Ready
                  </span>
                </div>
              </div>

              {/* Included Tables List */}
              <div className="space-y-2">
                <div className="flex items-center justify-between text-xs font-semibold text-slate-800">
                  <div className="flex items-center gap-2">
                    <Layers className="h-4 w-4 text-violet-600" />
                    <span>Included Parquet Lake Tables ({selectedDataset.table_ids.length})</span>
                  </div>
                </div>

                <div className="rounded-xl border border-slate-200 bg-slate-50 p-3 flex flex-wrap gap-2 max-h-48 overflow-y-auto">
                  {lakeTables
                    .filter((table) => selectedDataset.table_ids.includes(table.id))
                    .map((table) => (
                      <span
                        key={table.id}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-violet-200 bg-white px-3 py-1.5 text-xs font-mono text-violet-800 shadow-xs"
                      >
                        <Layers className="h-3.5 w-3.5 text-violet-600" />
                        <span>{table.name}</span>
                        <span className="text-[10px] text-slate-500">({table.row_count.toLocaleString()} rows)</span>
                      </span>
                    ))}
                </div>
              </div>
            </div>
          ) : (
            <div className="rounded-xl border border-dashed border-slate-300 p-8 text-center bg-slate-50 my-auto">
              <Database className="mx-auto h-8 w-8 text-slate-400" />
              <p className="mt-2 text-xs font-semibold text-slate-700">No Datasets Created</p>
              <p className="text-[11px] text-slate-500 mt-0.5">
                Use the New Dataset Builder above to package Lake tables into datasets.
              </p>
            </div>
          )}

          {/* Footer Actions */}
          {selectedDataset && (
            <div className="flex items-center justify-between border-t border-slate-200 pt-3 mt-auto">
              <span className="text-xs text-slate-500 font-mono">
                Dataset ID: {selectedDataset.id}
              </span>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={busy !== null}
                  onClick={() => openEditor(selectedDataset)}
                  className="inline-flex min-h-9 items-center gap-1.5 rounded-lg border border-slate-300 px-3 text-xs font-semibold text-slate-700 transition hover:border-emerald-300 hover:bg-emerald-50 hover:text-emerald-800 disabled:opacity-50 cursor-pointer"
                >
                  {busy === `warehouse-edit-${selectedDataset.id}` ? <LoaderCircle className="h-3.5 w-3.5 animate-spin" /> : <Pencil className="h-3.5 w-3.5" />}
                  Edit Included Tables
                </button>
                <button
                  type="button"
                  aria-label={`Delete dataset ${selectedDataset.name}`}
                  disabled={busy !== null}
                  onClick={() => onDeleteDataset(selectedDataset.id, selectedDataset.name)}
                  className="inline-flex min-h-9 items-center gap-1.5 rounded-lg border border-rose-300 bg-rose-50 px-3 text-xs font-semibold text-rose-700 hover:bg-rose-100 transition disabled:opacity-50 cursor-pointer"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  Delete Dataset
                </button>
              </div>
            </div>
          )}
        </main>
      </div>

      {/* Table Selection Modals */}
      <TableSelectionModal
        isOpen={isPickerOpen}
        lakeTables={lakeTables}
        selectedTableIds={selectedTableIds}
        onApply={(ids) => setSelectedTableIds(ids)}
        onClose={() => setIsPickerOpen(false)}
      />

      <TableSelectionModal
        isOpen={isEditPickerOpen}
        lakeTables={lakeTables}
        selectedTableIds={editTableIds}
        onApply={setEditTableIds}
        onClose={() => setIsEditPickerOpen(false)}
      />

      {/* Dataset Editor Modal */}
      {editingDataset && (
        <div className="fixed inset-0 z-40 flex items-center justify-center bg-slate-900/40 p-4 backdrop-blur-xs">
          <form
            role="dialog"
            aria-modal="true"
            aria-labelledby="edit-dataset-title"
            onSubmit={handleEditSubmit}
            className="w-full max-w-xl overflow-hidden rounded-2xl border border-slate-300 bg-white shadow-2xl"
          >
            <div className="flex items-start justify-between border-b border-slate-200 bg-slate-50 p-5">
              <div className="flex items-center gap-3">
                <div className="rounded-xl bg-emerald-100 p-2 text-emerald-700 ring-1 ring-emerald-300">
                  <Pencil className="h-5 w-5" />
                </div>
                <div>
                  <h2 id="edit-dataset-title" className="text-base font-bold text-slate-900">Edit {editingDataset.name}</h2>
                  <p className="mt-0.5 text-xs text-slate-500">Changes are reconciled into every environment database.</p>
                </div>
              </div>
              <button type="button" aria-label="Close dataset editor" disabled={isEditingBusy} onClick={closeEditor} className="rounded-lg p-1.5 text-slate-500 transition hover:bg-slate-200 hover:text-slate-900 disabled:opacity-50">
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="space-y-5 p-5">
              {editFailed && error && (
                <div role="alert" className="rounded-lg border border-rose-300 bg-rose-50 px-3 py-2 text-xs text-rose-800">{error}</div>
              )}
              <div>
                <label htmlFor="edit-dataset-description" className="text-xs font-semibold uppercase tracking-wider text-slate-700">Description</label>
                <textarea
                  id="edit-dataset-description"
                  rows={3}
                  value={editDescription}
                  disabled={isEditingBusy}
                  onChange={(event) => setEditDescription(event.target.value)}
                  className="mt-1.5 w-full resize-none rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs text-slate-900 focus:outline-none focus:ring-2 focus:ring-emerald-500 disabled:bg-slate-100"
                />
              </div>

              <div className="rounded-xl border border-slate-200 bg-slate-50 p-4">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <p className="text-xs font-semibold text-slate-800">Included tables</p>
                    <p className="mt-0.5 text-[11px] text-slate-500">At least one table is required.</p>
                  </div>
                  <button type="button" disabled={isEditingBusy} onClick={() => setIsEditPickerOpen(true)} className="inline-flex min-h-9 items-center gap-1.5 rounded-lg border border-violet-300 bg-violet-50 px-3 text-xs font-semibold text-violet-700 transition hover:bg-violet-100 disabled:opacity-50">
                    <Layers className="h-3.5 w-3.5" /> Change Tables ({editTableIds.length})
                  </button>
                </div>
                <div className="mt-3 flex max-h-28 flex-wrap gap-1.5 overflow-y-auto">
                  {lakeTables.filter((table) => editTableIds.includes(table.id)).map((table) => (
                    <span key={table.id} className="inline-flex items-center gap-1 rounded-md border border-violet-200 bg-white px-2 py-1 font-mono text-[11px] text-violet-700">
                      {table.name}
                      <button type="button" aria-label={`Remove ${table.name}`} disabled={isEditingBusy || editTableIds.length === 1} onClick={() => setEditTableIds((ids) => ids.filter((id) => id !== table.id))} className="rounded p-0.5 text-violet-500 hover:bg-violet-100 hover:text-violet-900 disabled:opacity-40">
                        <X className="h-3 w-3" />
                      </button>
                    </span>
                  ))}
                </div>
              </div>
            </div>

            <div className="flex items-center justify-between border-t border-slate-200 bg-slate-50 p-4">
              <span className="text-[11px] text-slate-500">The current dataset stays available while reconciliation runs.</span>
              <div className="flex items-center gap-2">
                <button type="button" disabled={isEditingBusy} onClick={closeEditor} className="px-4 py-2 text-xs font-semibold text-slate-600 transition hover:text-slate-900 disabled:opacity-50">Cancel</button>
                <button type="submit" disabled={!hasEditChanges || editTableIds.length === 0 || isEditingBusy} className="inline-flex min-h-9 items-center gap-2 rounded-lg bg-emerald-600 px-4 text-xs font-semibold text-white transition hover:bg-emerald-500 disabled:cursor-not-allowed disabled:opacity-50">
                  {isEditingBusy && <LoaderCircle className="h-4 w-4 animate-spin" />}
                  {isEditingBusy ? 'Reconciling…' : 'Save Changes'}
                </button>
              </div>
            </div>
          </form>
        </div>
      )}
    </section>
  );
}
