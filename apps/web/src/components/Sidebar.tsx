import React, { useState } from 'react';
import {
  Database,
  Table as TableIcon,
  ChevronRight,
  ChevronDown,
  Eye,
  RefreshCw,
  Search,
  Code2
} from 'lucide-react';
import type { TableSchema, WarehouseDataset } from '../services/api';

interface SidebarProps {
  activeDatasetId: string;
  isLoadingDataset: boolean;
  datasets: WarehouseDataset[];
  schemas: TableSchema[];
  onSelectDataset: (dataset: WarehouseDataset) => Promise<void>;
  onPreviewTable: (tableName: string) => void;
  onInsertQuery: (query: string) => void;
  onOpenRepository?: () => void;
}

export const Sidebar: React.FC<SidebarProps> = ({
  activeDatasetId,
  isLoadingDataset,
  datasets,
  schemas,
  onSelectDataset,
  onPreviewTable,
  onInsertQuery,
  onOpenRepository,
}) => {
  const [activeTab, setActiveTab] = useState<'sources' | 'schema'>('schema');
  const [expandedTables, setExpandedTables] = useState<Record<string, boolean>>({});
  const [searchTerm, setSearchTerm] = useState('');

  const toggleTableExpand = (tableName: string) => {
    setExpandedTables((prev) => ({ ...prev, [tableName]: !prev[tableName] }));
  };

  const getDatasetIcon = () => {
    return <Database className="w-4 h-4 text-cyan-600 shrink-0" />;
  };

  const filteredSchemas = schemas.filter(
    (s) =>
      s.name.toLowerCase().includes(searchTerm.toLowerCase()) ||
      s.columns.some((c) => c.name.toLowerCase().includes(searchTerm.toLowerCase()))
  );

  return (
    <aside className="w-80 h-full border-r border-slate-200 bg-slate-50 flex flex-col shrink-0 select-none overflow-hidden text-slate-900">
      {/* Sidebar Tabs */}
      <div className="flex border-b border-slate-200 bg-slate-100 p-1 gap-1">
        <button
          type="button"
          onClick={() => setActiveTab('schema')}
          className={`flex-1 py-2 px-3 text-xs font-semibold rounded-md flex items-center justify-center gap-2 transition cursor-pointer ${
            activeTab === 'schema'
              ? 'bg-white text-cyan-700 border border-slate-300 shadow-xs'
              : 'text-slate-600 hover:text-slate-900 hover:bg-slate-200/60'
          }`}
        >
          <TableIcon className="w-3.5 h-3.5" />
          Dataset Schema ({schemas.length})
        </button>
        <button
          type="button"
          onClick={() => setActiveTab('sources')}
          className={`flex-1 py-2 px-3 text-xs font-semibold rounded-md flex items-center justify-center gap-2 transition cursor-pointer ${
            activeTab === 'sources'
              ? 'bg-white text-cyan-700 border border-slate-300 shadow-xs'
              : 'text-slate-600 hover:text-slate-900 hover:bg-slate-200/60'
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
            <h3 className="text-xs font-semibold text-slate-500 uppercase tracking-wider mb-2">
              Warehouse Datasets
            </h3>
            <div className="space-y-2">
              {datasets.map((dataset) => {
                const isActive = activeDatasetId === dataset.id;
                return (
                  <div
                    key={dataset.id}
                    className={`p-3 rounded-lg border text-left transition ${
                      isActive
                        ? 'bg-cyan-50/60 border-cyan-400 shadow-xs'
                        : 'bg-white border-slate-200 hover:border-slate-300'
                    }`}
                  >
                    <div className="flex items-center justify-between mb-1">
                      <div className="flex items-center gap-2 min-w-0">
                        {getDatasetIcon()}
                        <span className="text-sm font-semibold text-slate-900 truncate">{dataset.name}</span>
                      </div>
                      {isActive && (
                        <span className="text-[10px] font-bold px-1.5 py-0.5 rounded bg-cyan-100 text-cyan-700 border border-cyan-300 shrink-0">
                          LOADED
                        </span>
                      )}
                    </div>
                    {dataset.description && (
                      <p className="text-xs text-slate-600 leading-relaxed mb-2.5 line-clamp-2">
                        {dataset.description}
                      </p>
                    )}
                    <div className="flex items-center justify-between text-[11px] text-slate-500 pt-2 border-t border-slate-200">
                      <span className="font-mono">{dataset.table_ids.length} {dataset.table_ids.length === 1 ? 'Table' : 'Tables'}</span>
                      <button
                        type="button"
                        disabled={isLoadingDataset || isActive}
                        onClick={async (e) => {
                          e.stopPropagation();
                          try {
                            await onSelectDataset(dataset);
                            setActiveTab('schema');
                          } catch {
                            // Handled in parent
                          }
                        }}
                        className={`px-3 py-1 text-xs font-semibold rounded-md transition cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed ${
                          isActive
                            ? 'bg-cyan-100 text-cyan-800 border border-cyan-300 cursor-default'
                            : 'bg-cyan-600 hover:bg-cyan-500 text-white shadow-xs'
                        }`}
                      >
                        {isActive ? 'Loaded' : 'Load'}
                      </button>
                    </div>
                  </div>
                );
              })}
              {datasets.length === 0 && <p className="px-3 py-4 text-center text-xs text-slate-500">No warehouse datasets are available yet.</p>}
            </div>

            {onOpenRepository && (
              <button
                type="button"
                onClick={onOpenRepository}
                className="mt-3 w-full py-2.5 px-3 rounded-lg border border-cyan-300 bg-cyan-50 hover:bg-cyan-100 text-cyan-700 text-xs font-semibold flex items-center justify-center gap-2 transition cursor-pointer"
              >
                Open Data Repository Hub &rarr;
              </button>
            )}
          </div>
        </div>
      )}

      {/* TAB 2: DATASET SCHEMA TREE */}
      {activeTab === 'schema' && (
        <div className="flex-1 flex flex-col overflow-hidden">
          {/* Search box */}
          <div className="p-2 border-b border-slate-200 bg-white">
            <div className="relative">
              <Search className="w-3.5 h-3.5 text-slate-400 absolute left-2.5 top-2.5" />
              <input
                type="text"
                placeholder="Search tables & columns..."
                value={searchTerm}
                onChange={(e) => setSearchTerm(e.target.value)}
                className="w-full bg-slate-100 border border-slate-300 rounded-md pl-8 pr-3 py-1.5 text-xs text-slate-900 placeholder-slate-400 focus:outline-none focus:border-cyan-500 transition"
              />
            </div>
          </div>

          {/* Tables List */}
          <div className="flex-1 overflow-y-auto p-2 space-y-1">
            {isLoadingDataset ? (
              <div className="flex flex-col items-center justify-center h-48 text-slate-500 text-xs gap-2">
                <RefreshCw className="w-5 h-5 text-cyan-500 animate-spin" />
                <span>Loading remote environment tables...</span>
              </div>
            ) : filteredSchemas.length === 0 ? (
              <div className="text-center p-6 text-slate-500 text-xs">
                No tables found in this dataset.
              </div>
            ) : (
              filteredSchemas.map((table) => {
                const isExpanded = !!expandedTables[table.name];
                return (
                  <div
                    key={table.name}
                    className="border border-slate-200 rounded-lg bg-white overflow-hidden"
                  >
                    {/* Table Header Row */}
                    <div className="flex items-center justify-between p-2 hover:bg-slate-100 transition group">
                      <div
                        onClick={() => toggleTableExpand(table.name)}
                        className="flex items-center gap-1.5 flex-1 cursor-pointer min-w-0"
                      >
                        {isExpanded ? (
                          <ChevronDown className="w-3.5 h-3.5 text-slate-400 shrink-0" />
                        ) : (
                          <ChevronRight className="w-3.5 h-3.5 text-slate-400 shrink-0" />
                        )}
                        <TableIcon className="w-3.5 h-3.5 text-cyan-600 shrink-0" />
                        <span className="text-xs font-semibold text-slate-900 truncate">
                          {table.name}
                        </span>
                        <span className="text-[10px] text-slate-500 bg-slate-100 px-1.5 py-0.2 rounded-full shrink-0 border border-slate-200">
                          {table.rowCount} rows
                        </span>
                      </div>

                      {/* Quick Actions: Preview sample & Insert query */}
                      <div className="flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => onPreviewTable(table.name)}
                          className="p-1 rounded hover:bg-slate-200 text-slate-500 hover:text-cyan-600 transition cursor-pointer"
                          title="Preview 20 sample rows"
                        >
                          <Eye className="w-3.5 h-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => onInsertQuery(`SELECT * FROM "${table.name}" LIMIT 30;`)}
                          className="p-1 rounded hover:bg-slate-200 text-slate-500 hover:text-emerald-600 transition cursor-pointer"
                          title="Insert SELECT query into editor"
                        >
                          <Code2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>

                    {/* Columns List (Expanded) */}
                    {isExpanded && (
                      <div className="bg-slate-50 px-3 py-1.5 border-t border-slate-200 space-y-1">
                        {table.columns.map((col) => (
                          <div
                            key={col.name}
                            className="flex items-center justify-between text-[11px] py-0.5 text-slate-700 font-mono"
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
