import { useState, useMemo } from 'react';
import { Layers, Trash2, TableProperties, Search, Database } from 'lucide-react';
import type { LakeTable } from '../../services/api';

interface LakeStagingSectionProps {
  lakeTables: LakeTable[];
  busy: string | null;
  onDeleteTable: (tableId: string, name: string) => void;
}

export function LakeStagingSection({
  lakeTables,
  busy,
  onDeleteTable,
}: LakeStagingSectionProps) {
  const [searchFilter, setSearchFilter] = useState('');
  const [selectedTableId, setSelectedTableId] = useState<string | null>(
    lakeTables.length > 0 ? lakeTables[0].id : null
  );

  const filteredTables = useMemo(() => {
    if (!searchFilter.trim()) return lakeTables;
    const query = searchFilter.toLowerCase();
    return lakeTables.filter(
      (t) => t.name.toLowerCase().includes(query) || (t.source_table_name || '').toLowerCase().includes(query)
    );
  }, [lakeTables, searchFilter]);

  const selectedTable = useMemo(
    () => lakeTables.find((t) => t.id === selectedTableId) || filteredTables[0] || null,
    [lakeTables, selectedTableId, filteredTables]
  );

  return (
    <section className="rounded-xl border border-slate-200 bg-white p-4 sm:p-6 space-y-6 text-slate-900 shadow-xs">
      {/* Section Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 border-b border-slate-200 pb-4">
        <div className="flex items-center gap-3">
          <span className="flex h-7 w-7 items-center justify-center rounded-full bg-violet-100 text-xs font-bold text-violet-700 ring-1 ring-violet-300">
            2
          </span>
          <div>
            <h2 className="text-base font-bold text-slate-900 flex items-center gap-2">
              Parquet Lake Tables
              <span className="rounded bg-violet-100 px-2 py-0.5 text-[11px] font-mono text-violet-700 font-medium">
                DuckLake
              </span>
            </h2>
            <p className="text-xs text-slate-500">
              Tables imported from your files. Select a table from the tree sidebar to inspect schema column definitions or manage stored data.
            </p>
          </div>
        </div>
      </div>

      {/* Split Pane: Left Tree Sidebar + Right Main Schema Preview Pane */}
      <div className="flex flex-col lg:flex-row gap-6 min-h-[450px]">
        {/* Left Column: Table Navigation Sidebar */}
        <aside className="w-full lg:w-80 shrink-0 border border-slate-200 rounded-xl bg-slate-50/70 p-3.5 flex flex-col space-y-3">
          <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wider text-slate-500 px-1">
            <span>Lake Tables Tree</span>
            <span className="font-mono text-[10px] bg-violet-100 text-violet-700 px-1.5 py-0.2 rounded-full font-bold">
              {filteredTables.length}
            </span>
          </div>

          {/* Search Filter Input */}
          <div className="relative">
            <Search className="pointer-events-none absolute left-2.5 top-2.5 h-3.5 w-3.5 text-slate-400" />
            <input
              type="text"
              value={searchFilter}
              onChange={(e) => setSearchFilter(e.target.value)}
              placeholder="Search tables..."
              className="w-full rounded-md border border-slate-300 bg-white py-1.5 pl-8 pr-3 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-1 focus:ring-violet-500"
            />
          </div>

          {/* Table List Tree */}
          <div className="flex-1 overflow-y-auto space-y-1 max-h-[380px] pr-1">
            {filteredTables.map((table) => {
              const isSelected = (selectedTable?.id === table.id);
              return (
                <div
                  key={table.id}
                  onClick={() => setSelectedTableId(table.id)}
                  className={`flex items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-xs font-mono transition cursor-pointer ${
                    isSelected
                      ? 'bg-violet-100/80 text-violet-950 font-semibold ring-1 ring-violet-300'
                      : 'text-slate-700 hover:bg-slate-200/60 hover:text-slate-900'
                  }`}
                >
                  <div className="flex items-center gap-2 min-w-0 flex-1">
                    <Layers className="h-4 w-4 text-violet-600 shrink-0" />
                    <span className="truncate">{table.name}</span>
                  </div>
                  <span className="text-[10px] text-slate-500 bg-slate-200 px-1.5 py-0.2 rounded shrink-0">
                    {table.row_count.toLocaleString()} rows
                  </span>
                </div>
              );
            })}

            {filteredTables.length === 0 && (
              <div className="p-4 text-center text-xs text-slate-500 bg-white rounded-lg border border-dashed border-slate-300">
                No lake tables found.
              </div>
            )}
          </div>
        </aside>

        {/* Right Column: Main Schema & Table Preview Pane */}
        <main className="flex-1 border border-slate-200 rounded-xl bg-white p-5 flex flex-col justify-between space-y-5">
          {selectedTable ? (
            <div className="space-y-5">
              {/* Header */}
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 border-b border-slate-200 pb-3">
                <div className="flex items-center gap-3">
                  <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-violet-100 text-violet-700 ring-1 ring-violet-300">
                    <Layers className="h-5 w-5" />
                  </div>
                  <div>
                    <h3 className="text-sm font-bold text-slate-900 font-mono">{selectedTable.name}</h3>
                    <p className="text-xs text-slate-500 mt-0.5">
                      Source: <span className="font-mono text-slate-700">{selectedTable.source_table_name || 'Imported File'}</span>
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-2 text-xs">
                  <span className="rounded-md border border-slate-200 bg-slate-100 px-2.5 py-1 text-slate-700 font-mono">
                    {selectedTable.row_count.toLocaleString()} rows
                  </span>
                  <span className="rounded-md border border-violet-200 bg-violet-50 px-2.5 py-1 text-violet-700 font-mono font-semibold">
                    {selectedTable.schema_json.length} columns
                  </span>
                </div>
              </div>

              {/* Column Schema Table Inspector */}
              <div className="space-y-2">
                <div className="flex items-center gap-2 text-xs font-semibold text-slate-800">
                  <TableProperties className="h-4 w-4 text-violet-600" />
                  <span>Column Definitions & Schema Types</span>
                </div>

                <div className="rounded-xl border border-slate-200 bg-slate-50 overflow-hidden shadow-xs">
                  <div className="grid grid-cols-2 bg-slate-100 px-4 py-2 text-[11px] font-semibold text-slate-600 uppercase tracking-wider border-b border-slate-200">
                    <span>Column Name</span>
                    <span>Data Type</span>
                  </div>
                  <div className="divide-y divide-slate-200 max-h-64 overflow-y-auto">
                    {selectedTable.schema_json.map((col, idx) => (
                      <div key={idx} className="grid grid-cols-2 px-4 py-2 text-xs font-mono text-slate-800 hover:bg-slate-100/60 transition">
                        <span className="truncate pr-2">{col.name}</span>
                        <span className="text-[11px] text-violet-700 font-semibold">{col.type}</span>
                      </div>
                    ))}
                  </div>
                </div>
              </div>
            </div>
          ) : (
            <div className="rounded-xl border border-dashed border-slate-300 p-8 text-center bg-slate-50 my-auto">
              <Database className="mx-auto h-8 w-8 text-slate-400" />
              <p className="mt-2 text-xs font-semibold text-slate-700">No Lake Tables Yet</p>
              <p className="text-[11px] text-slate-500 mt-0.5">
                Import files from Stage 1 to generate Parquet Lake tables.
              </p>
            </div>
          )}

          {/* Footer Actions */}
          {selectedTable && (
            <div className="flex items-center justify-between border-t border-slate-200 pt-3 mt-auto">
              <span className="text-xs text-slate-500 font-mono">
                Table ID: {selectedTable.id}
              </span>

              <button
                type="button"
                aria-label={`Delete table ${selectedTable.name}`}
                disabled={busy !== null}
                onClick={() => onDeleteTable(selectedTable.id, selectedTable.name)}
                className="inline-flex min-h-9 items-center gap-1.5 rounded-lg border border-rose-300 bg-rose-50 px-3 text-xs font-semibold text-rose-700 hover:bg-rose-100 transition disabled:opacity-50 cursor-pointer"
              >
                <Trash2 className="h-3.5 w-3.5" />
                Delete Table
              </button>
            </div>
          )}
        </main>
      </div>
    </section>
  );
}
