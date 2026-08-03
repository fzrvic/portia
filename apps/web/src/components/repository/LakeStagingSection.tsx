import { useState, useMemo } from 'react';
import { Layers, Trash2, Search, Eye, CheckSquare, Square, Database } from 'lucide-react';
import type { LakeTable } from '../../services/api';

interface LakeStagingSectionProps {
  lakeTables: LakeTable[];
  selectedTables: string[];
  busy: string | null;
  onToggleTable: (tableId: string) => void;
  onSelectAllTables: () => void;
  onDeselectAllTables: () => void;
  onDeleteTable: (tableId: string, tableName: string) => void;
  onDeleteSelectedTables: () => void;
  onInspectSchema?: (table: LakeTable) => void;
  onNavigateToWarehouse?: () => void;
}

export function LakeStagingSection({
  lakeTables,
  selectedTables,
  busy,
  onToggleTable,
  onSelectAllTables,
  onDeselectAllTables,
  onDeleteTable,
  onDeleteSelectedTables,
  onNavigateToWarehouse,
}: LakeStagingSectionProps) {
  const [searchFilter, setSearchFilter] = useState('');
  const [expandedSchemas, setExpandedSchemas] = useState<Record<string, boolean>>({});

  const toggleSchema = (tableId: string) => {
    setExpandedSchemas((prev) => ({ ...prev, [tableId]: !prev[tableId] }));
  };

  const filteredTables = useMemo(() => {
    if (!searchFilter.trim()) return lakeTables;
    const query = searchFilter.toLowerCase();
    return lakeTables.filter((t) => t.name.toLowerCase().includes(query) || (t.source_table_name || '').toLowerCase().includes(query));
  }, [lakeTables, searchFilter]);

  const selectedTableSet = useMemo(() => new Set(selectedTables), [selectedTables]);
  const isAllSelected = filteredTables.length > 0 && filteredTables.every((t) => selectedTableSet.has(t.id));

  return (
    <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 sm:p-6 space-y-6">
      {/* Section Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 border-b border-slate-800/80 pb-4">
        <div className="flex items-center gap-3">
          <span className="flex h-7 w-7 items-center justify-center rounded-full bg-violet-500/15 text-xs font-bold text-violet-300 ring-1 ring-violet-500/30">
            2
          </span>
          <div>
            <h2 className="text-base font-bold text-slate-100 flex items-center gap-2">
              DuckLake Staging Tables
              <span className="rounded bg-violet-500/10 px-2 py-0.5 text-[11px] font-mono text-violet-300 font-medium">
                Parquet Lake
              </span>
            </h2>
            <p className="text-xs text-slate-400">
              Extracted raw files imported into Parquet-backed DuckLake tables. Check tables below to bundle into a Warehouse Dataset.
            </p>
          </div>
        </div>

        {/* Selected Counter Badge */}
        {selectedTables.length > 0 && (
          <div className="flex items-center gap-2 rounded-lg border border-emerald-500/40 bg-emerald-950/30 px-3 py-1.5 text-xs text-emerald-200">
            <Database className="h-4 w-4 text-emerald-400" />
            <span><strong className="font-mono">{selectedTables.length}</strong> lake table{selectedTables.length === 1 ? '' : 's'} checked for dataset creation</span>
            {onNavigateToWarehouse && (
              <button
                type="button"
                onClick={onNavigateToWarehouse}
                className="ml-2 underline font-semibold hover:text-emerald-100 transition"
              >
                Proceed to Stage 3 &rarr;
              </button>
            )}
          </div>
        )}
      </div>

      {/* Filter and Bulk Actions Bar */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={isAllSelected ? onDeselectAllTables : onSelectAllTables}
            disabled={lakeTables.length === 0}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-800 bg-slate-950 px-3 py-1.5 text-xs font-semibold text-slate-300 hover:bg-slate-900 transition disabled:opacity-50"
          >
            {isAllSelected ? <CheckSquare className="h-3.5 w-3.5 text-cyan-400" /> : <Square className="h-3.5 w-3.5 text-slate-500" />}
            {isAllSelected ? 'Deselect All' : 'Select All Filtered'}
          </button>

          {selectedTables.length > 0 && (
            <button
              type="button"
              onClick={onDeleteSelectedTables}
              disabled={busy !== null}
              className="inline-flex items-center gap-1.5 rounded-lg border border-rose-500/30 bg-rose-950/20 px-3 py-1.5 text-xs font-semibold text-rose-300 hover:bg-rose-950/40 transition disabled:opacity-50"
            >
              <Trash2 className="h-3.5 w-3.5" />
              Delete Selected ({selectedTables.length})
            </button>
          )}
        </div>

        {/* Search input */}
        <div className="relative w-full sm:w-64">
          <Search className="pointer-events-none absolute left-2.5 top-2.5 h-3.5 w-3.5 text-slate-500" />
          <input
            type="text"
            value={searchFilter}
            onChange={(e) => setSearchFilter(e.target.value)}
            placeholder="Search lake tables..."
            className="w-full rounded-md border border-slate-800 bg-slate-950 py-1.5 pl-8 pr-3 text-xs text-slate-200 placeholder:text-slate-600 focus:outline-none focus:ring-1 focus:ring-violet-500/50"
          />
        </div>
      </div>

      {/* Lake Tables Grid */}
      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {filteredTables.map((table) => {
          const isChecked = selectedTableSet.has(table.id);
          const isSchemaExpanded = !!expandedSchemas[table.id];
          return (
            <article
              key={table.id}
              className={`flex flex-col justify-between rounded-xl border p-4 transition ${
                isChecked
                  ? 'border-violet-500/60 bg-violet-950/30 ring-1 ring-violet-500/40 shadow-lg shadow-violet-500/5'
                  : 'border-slate-800/90 bg-slate-950/40 hover:border-slate-700 hover:bg-slate-950/70'
              }`}
            >
              <div>
                <div className="flex items-start justify-between gap-2">
                  <label className="flex items-center gap-2.5 min-w-0 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={isChecked}
                      onChange={() => onToggleTable(table.id)}
                      className="h-4 w-4 rounded accent-cyan-500 focus:ring-cyan-400 mt-0.5 shrink-0"
                    />
                    <div className="min-w-0">
                      <h4 className="font-semibold text-xs text-slate-100 font-mono truncate">{table.name}</h4>
                      <p className="text-[11px] text-slate-400 font-mono mt-0.5">
                        {table.row_count.toLocaleString()} rows · {table.schema_json.length} columns
                      </p>
                    </div>
                  </label>
                </div>

                {table.source_table_name && (
                  <p className="mt-2 text-[11px] text-slate-500 truncate">
                    Source: <span className="font-mono text-slate-400">{table.source_table_name}</span>
                  </p>
                )}

                {/* Inline Expandable Schema Table */}
                {isSchemaExpanded && (
                  <div className="mt-3 rounded-lg border border-slate-800 bg-slate-950/90 p-2.5 space-y-1.5 animate-fade-in max-h-48 overflow-y-auto">
                    <div className="flex justify-between text-[10px] font-semibold text-slate-400 uppercase tracking-wider px-1">
                      <span>Column</span>
                      <span>Type</span>
                    </div>
                    <div className="divide-y divide-slate-800/60">
                      {table.schema_json.map((col, idx) => (
                        <div key={idx} className="flex justify-between items-center py-1 text-xs font-mono text-slate-300">
                          <span className="truncate pr-2">{col.name}</span>
                          <span className="text-[10px] text-violet-300 bg-violet-950/50 border border-violet-500/30 px-1.5 py-0.2 rounded shrink-0">
                            {col.type}
                          </span>
                        </div>
                      ))}
                    </div>
                  </div>
                )}
              </div>

              <div className="mt-4 flex items-center justify-between border-t border-slate-800/60 pt-3 text-xs">
                <button
                  type="button"
                  onClick={() => toggleSchema(table.id)}
                  className={`inline-flex items-center gap-1.5 font-semibold transition ${
                    isSchemaExpanded ? 'text-violet-300' : 'text-slate-400 hover:text-violet-300'
                  }`}
                >
                  <Eye className="h-3.5 w-3.5 text-violet-400" />
                  {isSchemaExpanded ? 'Hide Schema' : 'Inspect Schema'}
                </button>

                <button
                  type="button"
                  aria-label={`Delete lake table ${table.name}`}
                  disabled={busy !== null}
                  onClick={() => onDeleteTable(table.id, table.name)}
                  className="rounded p-1 text-slate-500 hover:bg-rose-950/40 hover:text-rose-400 transition disabled:opacity-50"
                  title="Delete Lake Table"
                >
                  <Trash2 className="h-4 w-4" />
                </button>
              </div>
            </article>
          );
        })}

        {filteredTables.length === 0 && (
          <div className="col-span-full rounded-xl border border-dashed border-slate-800 p-8 text-center">
            <Layers className="mx-auto h-8 w-8 text-slate-600" />
            <p className="mt-2 text-xs text-slate-400">No DuckLake staging tables found.</p>
            <p className="text-[11px] text-slate-500 mt-0.5">
              Select extracted files from Stage 1 above and click &quot;Import Selected to DuckLake Staging&quot;.
            </p>
          </div>
        )}
      </div>
    </section>
  );
}
