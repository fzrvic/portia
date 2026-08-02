import React, { useState } from 'react';
import {
  Database,
  Table as TableIcon,
  ChevronRight,
  ChevronDown,
  Eye,
  Music,
  ShoppingBag,
  BarChart2,
  RefreshCw,
  Search,
  Code2
} from 'lucide-react';
import type { DatasetRecord, TableSchema } from '../services/api';

interface SidebarProps {
  activeDatasetId: string;
  isLoadingDataset: boolean;
  datasets: DatasetRecord[];
  schemas: TableSchema[];
  onSelectDataset: (dataset: DatasetRecord) => Promise<void>;
  onPreviewTable: (tableName: string) => void;
  onInsertQuery: (query: string) => void;
}

export const Sidebar: React.FC<SidebarProps> = ({
  activeDatasetId,
  isLoadingDataset,
  datasets,
  schemas,
  onSelectDataset,
  onPreviewTable,
  onInsertQuery,
}) => {
  const [activeTab, setActiveTab] = useState<'sources' | 'schema'>('schema');
  const [expandedTables, setExpandedTables] = useState<Record<string, boolean>>({});
  const [searchTerm, setSearchTerm] = useState('');

  const toggleTableExpand = (tableName: string) => {
    setExpandedTables((prev) => ({ ...prev, [tableName]: !prev[tableName] }));
  };

  const getDatasetIcon = (dataset: DatasetRecord) => {
    if (dataset.uri_or_path === 'builtin:chinook') {
        return <Music className="w-4 h-4 text-cyan-400" />;
    }
    if (dataset.uri_or_path === 'builtin:northwind') {
        return <ShoppingBag className="w-4 h-4 text-emerald-400" />;
    }
    if (dataset.uri_or_path === 'builtin:ecommerce') {
        return <BarChart2 className="w-4 h-4 text-purple-400" />;
    }
    return <Database className="w-4 h-4 text-blue-400" />;
  };

  const filteredSchemas = schemas.filter(
    (s) =>
      s.name.toLowerCase().includes(searchTerm.toLowerCase()) ||
      s.columns.some((c) => c.name.toLowerCase().includes(searchTerm.toLowerCase()))
  );

  return (
    <aside className="w-80 h-full border-r border-slate-800 bg-slate-900/95 flex flex-col shrink-0 select-none overflow-hidden">
      {/* Sidebar Tabs */}
      <div className="flex border-b border-slate-800 bg-slate-950/60 p-1 gap-1">
        <button
          onClick={() => setActiveTab('schema')}
          className={`flex-1 py-2 px-3 text-xs font-semibold rounded-md flex items-center justify-center gap-2 transition cursor-pointer ${
            activeTab === 'schema'
              ? 'bg-slate-800 text-cyan-300 border border-slate-700/80 shadow-sm'
              : 'text-slate-400 hover:text-slate-200 hover:bg-slate-900/60'
          }`}
        >
          <TableIcon className="w-3.5 h-3.5" />
          Dataset Schema ({schemas.length})
        </button>
        <button
          onClick={() => setActiveTab('sources')}
          className={`flex-1 py-2 px-3 text-xs font-semibold rounded-md flex items-center justify-center gap-2 transition cursor-pointer ${
            activeTab === 'sources'
              ? 'bg-slate-800 text-cyan-300 border border-slate-700/80 shadow-sm'
              : 'text-slate-400 hover:text-slate-200 hover:bg-slate-900/60'
          }`}
        >
          <Database className="w-3.5 h-3.5" />
          Select Dataset
        </button>
      </div>

      {/* TAB 1: SELECT DATASET */}
      {activeTab === 'sources' && (
        <div className="flex-1 overflow-y-auto p-3 space-y-4">
          <div>
            <h3 className="text-xs font-semibold text-slate-400 uppercase tracking-wider mb-2">
              Remote Repository Datasets
            </h3>
            <div className="space-y-2">
              {datasets.map((dataset) => {
                const isActive = activeDatasetId === dataset.id;
                const kaggle = dataset.source_metadata?.provider === 'kaggle';
                const source = dataset.uri_or_path.startsWith('builtin:')
                  ? 'Bundled SQLite'
                  : kaggle
                    ? 'Kaggle SQLite'
                    : 'Uploaded SQLite';
                return (
                  <button
                    type="button"
                    key={dataset.id}
                    disabled={isLoadingDataset}
                    onClick={async () => {
                      try {
                        await onSelectDataset(dataset);
                        setActiveTab('schema');
                      } catch {
                        // The parent surfaces the load failure in the workbench results panel.
                      }
                    }}
                    className={`w-full p-3 rounded-lg border text-left transition cursor-pointer disabled:cursor-wait disabled:opacity-60 ${
                      isActive
                        ? 'bg-cyan-950/40 border-cyan-500/50 shadow-md shadow-cyan-950/30'
                        : 'bg-slate-800/40 border-slate-800 hover:border-slate-700 hover:bg-slate-800/80'
                    }`}
                  >
                    <div className="flex items-start justify-between mb-1">
                      <div className="flex items-center gap-2">
                        {getDatasetIcon(dataset)}
                        <span className="text-sm font-semibold text-slate-100">{dataset.name}</span>
                      </div>
                      {isActive && (
                        <span className="text-[10px] font-bold px-1.5 py-0.5 rounded bg-cyan-500/20 text-cyan-300 border border-cyan-500/30">
                          LOADED
                        </span>
                      )}
                    </div>
                    <p className="text-xs text-slate-400 leading-relaxed mb-2">{dataset.description || dataset.uri_or_path}</p>
                    <div className="flex items-center justify-between text-[11px] text-slate-400 pt-2 border-t border-slate-800/60 font-mono">
                      <span>{dataset.table_count} Tables</span>
                      <span>{source}</span>
                      <span className="text-cyan-400 font-semibold">Load</span>
                    </div>
                  </button>
                );
              })}
              {datasets.length === 0 && <p className="px-3 py-6 text-center text-xs text-slate-500">No repository datasets are available.</p>}
            </div>
          </div>

        </div>
      )}

      {/* TAB 2: DATASET SCHEMA TREE */}
      {activeTab === 'schema' && (
        <div className="flex-1 flex flex-col overflow-hidden">
          {/* Search box */}
          <div className="p-2 border-b border-slate-800/80 bg-slate-950/40">
            <div className="relative">
              <Search className="w-3.5 h-3.5 text-slate-400 absolute left-2.5 top-2.5" />
              <input
                type="text"
                placeholder="Search tables & columns..."
                value={searchTerm}
                onChange={(e) => setSearchTerm(e.target.value)}
                className="w-full bg-slate-900 border border-slate-700/70 rounded-md pl-8 pr-3 py-1.5 text-xs text-slate-200 placeholder-slate-500 focus:outline-none focus:border-cyan-500 transition"
              />
            </div>
          </div>

          {/* Tables List */}
          <div className="flex-1 overflow-y-auto p-2 space-y-1">
            {isLoadingDataset ? (
              <div className="flex flex-col items-center justify-center h-48 text-slate-400 text-xs gap-2">
                <RefreshCw className="w-5 h-5 text-cyan-400 animate-spin" />
                <span>Loading remote environment tables...</span>
              </div>
            ) : filteredSchemas.length === 0 ? (
              <div className="text-center p-6 text-slate-400 text-xs">
                No tables found in this dataset.
              </div>
            ) : (
              filteredSchemas.map((table) => {
                const isExpanded = !!expandedTables[table.name];
                return (
                  <div
                    key={table.name}
                    className="border border-slate-800/80 rounded-lg bg-slate-900/40 overflow-hidden"
                  >
                    {/* Table Header Row */}
                    <div className="flex items-center justify-between p-2 hover:bg-slate-800/60 transition group">
                      <div
                        onClick={() => toggleTableExpand(table.name)}
                        className="flex items-center gap-1.5 flex-1 cursor-pointer min-w-0"
                      >
                        {isExpanded ? (
                          <ChevronDown className="w-3.5 h-3.5 text-slate-400 shrink-0" />
                        ) : (
                          <ChevronRight className="w-3.5 h-3.5 text-slate-400 shrink-0" />
                        )}
                        <TableIcon className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
                        <span className="text-xs font-semibold text-slate-200 truncate">
                          {table.name}
                        </span>
                        <span className="text-[10px] text-slate-400 bg-slate-800 px-1.5 py-0.2 rounded-full shrink-0">
                          {table.rowCount} rows
                        </span>
                      </div>

                      {/* Quick Actions: Preview sample & Insert query */}
                      <div className="flex items-center gap-1">
                        <button
                          onClick={() => onPreviewTable(table.name)}
                          className="p-1 rounded hover:bg-slate-700/80 text-slate-400 hover:text-cyan-300 transition cursor-pointer"
                          title="Preview 20 sample rows"
                        >
                          <Eye className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={() => onInsertQuery(`SELECT * FROM "${table.name}" LIMIT 30;`)}
                          className="p-1 rounded hover:bg-slate-700/80 text-slate-400 hover:text-emerald-300 transition cursor-pointer"
                          title="Insert SELECT query into editor"
                        >
                          <Code2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>

                    {/* Columns List (Expanded) */}
                    {isExpanded && (
                      <div className="bg-slate-950/60 px-3 py-1.5 border-t border-slate-800/80 space-y-1">
                        {table.columns.map((col) => (
                          <div
                            key={col.name}
                            className="flex items-center justify-between text-[11px] py-0.5 text-slate-300 font-mono"
                          >
                            <span className="truncate">{col.name}</span>
                            <span className="text-[10px] text-slate-500 uppercase font-sans">
                              {col.type}
                            </span>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}
    </aside>
  );
};
