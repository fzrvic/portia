import { useState, useMemo, useEffect } from 'react';
import { Search, X, Layers, Check, Database } from 'lucide-react';
import type { LakeTable } from '../../services/api';

interface TableSelectionModalProps {
  isOpen: boolean;
  lakeTables: LakeTable[];
  selectedTableIds: string[];
  onApply: (selectedIds: string[]) => void;
  onClose: () => void;
}

export function TableSelectionModal({
  isOpen,
  lakeTables,
  selectedTableIds,
  onApply,
  onClose,
}: TableSelectionModalProps) {
  const [tempSelectedIds, setTempSelectedIds] = useState<string[]>(selectedTableIds);
  const [searchQuery, setSearchQuery] = useState('');

  // Sync tempSelectedIds when modal opens
  useEffect(() => {
    if (isOpen) {
      setTempSelectedIds(selectedTableIds);
    }
  }, [isOpen, selectedTableIds]);

  const filteredTables = useMemo(() => {
    if (!searchQuery.trim()) return lakeTables;
    const q = searchQuery.toLowerCase();
    return lakeTables.filter(
      (t) => t.name.toLowerCase().includes(q) || (t.source_table_name || '').toLowerCase().includes(q)
    );
  }, [lakeTables, searchQuery]);

  if (!isOpen) return null;

  const selectedSet = new Set(tempSelectedIds);

  const toggleTable = (id: string) => {
    setTempSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id]
    );
  };

  const handleSelectAllFiltered = () => {
    const filteredIds = filteredTables.map((t) => t.id);
    const combined = Array.from(new Set([...tempSelectedIds, ...filteredIds]));
    setTempSelectedIds(combined);
  };

  const handleClearAll = () => {
    setTempSelectedIds([]);
  };

  const handleApply = () => {
    onApply(tempSelectedIds);
    onClose();
  };

  return (
    <div className="fixed inset-0 z-50 bg-slate-900/40 backdrop-blur-xs flex items-center justify-center p-4 select-none animate-fade-in text-slate-900">
      <div className="bg-white border border-slate-300 rounded-2xl shadow-2xl w-full max-w-2xl overflow-hidden flex flex-col max-h-[85vh]">
        {/* Header */}
        <div className="p-5 border-b border-slate-200 bg-slate-50 flex items-center justify-between">
          <div className="flex items-center gap-3">
            <div className="p-2 bg-violet-100 text-violet-700 rounded-xl ring-1 ring-violet-300">
              <Layers className="w-5 h-5" />
            </div>
            <div>
              <h2 className="text-base font-bold text-slate-900 m-0">Select Staging Tables</h2>
              <p className="text-xs text-slate-500 m-0">Choose DuckLake tables to bundle into this dataset</p>
            </div>
          </div>

          <button
            type="button"
            onClick={onClose}
            className="p-1.5 text-slate-500 hover:text-slate-900 rounded-lg hover:bg-slate-200/60 transition cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Search & Selection Controls Bar */}
        <div className="p-4 border-b border-slate-200 bg-white flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div className="relative flex-1">
            <Search className="w-4 h-4 text-slate-400 absolute left-3 top-2.5" />
            <input
              type="text"
              placeholder="Search staging tables..."
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              className="w-full bg-slate-50 border border-slate-300 rounded-lg pl-9 pr-3 py-1.5 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-violet-500"
            />
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={handleSelectAllFiltered}
              disabled={filteredTables.length === 0}
              className="px-2.5 py-1.5 rounded-lg border border-slate-300 text-xs font-semibold text-slate-700 hover:bg-slate-100 transition disabled:opacity-50 cursor-pointer"
            >
              Select All ({filteredTables.length})
            </button>
            <button
              type="button"
              onClick={handleClearAll}
              disabled={tempSelectedIds.length === 0}
              className="px-2.5 py-1.5 rounded-lg border border-slate-300 text-xs font-semibold text-slate-500 hover:text-rose-600 hover:border-rose-300 hover:bg-rose-50 transition disabled:opacity-50 cursor-pointer"
            >
              Clear
            </button>
          </div>
        </div>

        {/* Table Selection Grid */}
        <div className="p-4 space-y-2 overflow-y-auto flex-1 bg-slate-50">
          {filteredTables.map((table) => {
            const isChecked = selectedSet.has(table.id);
            return (
              <div
                key={table.id}
                onClick={() => toggleTable(table.id)}
                className={`p-3 rounded-xl border transition cursor-pointer flex items-center justify-between ${
                  isChecked
                    ? 'bg-violet-50 border-violet-400 ring-1 ring-violet-300 shadow-xs'
                    : 'bg-white border-slate-200 hover:border-slate-300 hover:bg-slate-100/60'
                }`}
              >
                <div className="flex items-center gap-3 min-w-0">
                  <div
                    className={`flex h-5 w-5 shrink-0 items-center justify-center rounded border transition ${
                      isChecked ? 'bg-violet-600 border-violet-600 text-white' : 'border-slate-300 bg-white'
                    }`}
                  >
                    {isChecked && <Check className="w-3.5 h-3.5" />}
                  </div>

                  <div className="min-w-0">
                    <h4 className="text-xs font-bold text-slate-900 font-mono truncate">{table.name}</h4>
                    <p className="text-[11px] text-slate-500 font-mono mt-0.5 truncate">
                      Source: {table.source_table_name || 'Raw Import'}
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-2 shrink-0 text-xs font-mono text-slate-500">
                  <span className="rounded bg-slate-100 px-2 py-0.5 border border-slate-200">
                    {table.row_count !== undefined ? `${table.row_count} rows` : 'Staged Table'}
                  </span>
                </div>
              </div>
            );
          })}

          {filteredTables.length === 0 && (
            <div className="p-8 text-center text-xs text-slate-500 bg-white border border-dashed border-slate-300 rounded-xl">
              <Database className="mx-auto h-6 w-6 text-slate-400 mb-2" />
              <span>No DuckLake staging tables found.</span>
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="p-4 border-t border-slate-200 bg-slate-50 flex items-center justify-between">
          <span className="text-xs text-slate-600 font-mono">
            <strong>{tempSelectedIds.length}</strong> table{tempSelectedIds.length === 1 ? '' : 's'} selected
          </span>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              className="px-4 py-2 text-xs font-semibold text-slate-600 hover:text-slate-900 transition cursor-pointer"
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={handleApply}
              className="px-5 py-2 bg-violet-600 hover:bg-violet-500 text-white text-xs font-semibold rounded-lg transition shadow-xs cursor-pointer"
            >
              Apply Selection ({tempSelectedIds.length})
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
