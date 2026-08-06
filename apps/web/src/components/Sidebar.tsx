import React, { useState } from 'react';
import {
  Database,
  Table as TableIcon,
  ChevronRight,
  ChevronDown,
  Eye,
  Search,
  Code2
} from 'lucide-react';
import type { DataEnvironment, RepositoryDataset, TableSchema } from '../services/api';

interface SidebarProps {
  activeDatasetId: string;
  datasets: RepositoryDataset[];
  schemas: TableSchema[];
  providerType?: DataEnvironment['provider_type'];
  onSelectDataset: (dataset: RepositoryDataset) => Promise<void>;
  onPreviewTable: (tableName: string) => void;
  onInsertQuery: (query: string) => void;
  onOpenRepository?: () => void;
  onCreateEmptyDataset?: (name: string, description: string) => Promise<void>;
}

export const Sidebar: React.FC<SidebarProps> = ({
  activeDatasetId,
  datasets,
  schemas,
  providerType,
  onSelectDataset,
  onPreviewTable,
  onInsertQuery,
  onOpenRepository,
  onCreateEmptyDataset,
}) => {
  const [activeTab, setActiveTab] = useState<'sources' | 'schema'>('sources');
  const [expandedTables, setExpandedTables] = useState<Record<string, boolean>>({});
  const [searchTerm, setSearchTerm] = useState('');

  // Create empty dataset modal state
  const [isCreateModalOpen, setIsCreateModalOpen] = useState(false);
  const [datasetName, setDatasetName] = useState('');
  const [datasetDesc, setDatasetDesc] = useState('');
  const [isSubmittingDataset, setIsSubmittingDataset] = useState(false);

  const toggleTableExpand = (tableName: string) => {
    setExpandedTables((prev) => ({ ...prev, [tableName]: !prev[tableName] }));
  };

  const handleCreateDatasetSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!datasetName.trim() || !onCreateEmptyDataset) return;
    setIsSubmittingDataset(true);
    try {
      await onCreateEmptyDataset(datasetName.trim(), datasetDesc.trim());
      setDatasetName('');
      setDatasetDesc('');
      setIsCreateModalOpen(false);
    } finally {
      setIsSubmittingDataset(false);
    }
  };

  const getDatasetIcon = () => {
    return <Database className="w-4 h-4 text-cyan-600 shrink-0" />;
  };

  const activeDataset = datasets.find((dataset) => dataset.id === activeDatasetId);
  const datasetNamespace = activeDataset?.name
    .trim()
    .replace(/[^A-Za-z0-9_]/g, '_');
  const datasetSchemas = datasetNamespace
    ? schemas.filter((schema) =>
        providerType === 'SQLITE'
          ? schema.name.startsWith(`${datasetNamespace}__`)
          : schema.name.startsWith(`${datasetNamespace}.`)
      )
    : [];
  const filteredSchemas = datasetSchemas.filter(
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
          onClick={() => setActiveTab('sources')}
          className={`flex-1 py-2 px-3 text-xs font-semibold rounded-md flex items-center justify-center gap-2 transition cursor-pointer ${
            activeTab === 'sources'
              ? 'bg-white text-cyan-700 border border-slate-300 shadow-xs'
              : 'text-slate-600 hover:text-slate-900 hover:bg-slate-200/60'
          }`}
        >
          <Database className="w-3.5 h-3.5" />
          Dataset
        </button>
        <button
          type="button"
          onClick={() => setActiveTab('schema')}
          disabled={!activeDataset}
          className={`flex-1 py-2 px-3 text-xs font-semibold rounded-md flex items-center justify-center gap-2 transition cursor-pointer ${
            activeTab === 'schema'
              ? 'bg-white text-cyan-700 border border-slate-300 shadow-xs'
              : 'text-slate-600 hover:text-slate-900 hover:bg-slate-200/60 disabled:cursor-not-allowed disabled:opacity-50'
          }`}
        >
          <TableIcon className="w-3.5 h-3.5" />
          Table ({datasetSchemas.length})
        </button>
      </div>

      {/* TAB 1: SELECT DATASET */}
      {activeTab === 'sources' && (
        <div className="flex-1 overflow-y-auto p-3 space-y-4">
          <div>
            <div className="flex items-center justify-between mb-2">
              <h3 className="text-xs font-semibold text-slate-500 uppercase tracking-wider">
                Datasets
              </h3>
              {onCreateEmptyDataset && (
                <button
                  type="button"
                  onClick={() => setIsCreateModalOpen(true)}
                  className="text-xs font-semibold text-cyan-700 hover:text-cyan-800 hover:underline cursor-pointer flex items-center gap-1"
                >
                  + New Dataset
                </button>
              )}
            </div>
            <div className="space-y-2">
              {datasets.map((dataset) => {
                const isActive = activeDatasetId === dataset.id;
                return (
                  <button
                    type="button"
                    key={dataset.id}
                    onClick={async () => {
                      await onSelectDataset(dataset);
                      setActiveTab('schema');
                    }}
                    className={`p-3 rounded-lg border text-left transition ${
                      isActive
                        ? 'bg-cyan-50/60 border-cyan-400 shadow-xs'
                        : 'bg-white border-slate-200 hover:border-slate-300'
                    } w-full cursor-pointer focus:outline-none focus:ring-2 focus:ring-cyan-500`}
                  >
                    <div className="flex items-center justify-between mb-1">
                      <div className="flex items-center gap-2 min-w-0">
                        {getDatasetIcon()}
                        <span className="text-sm font-semibold text-slate-900 truncate">{dataset.name}</span>
                      </div>
                    </div>
                    {dataset.description && (
                      <p className="text-xs text-slate-600 leading-relaxed mb-2.5 line-clamp-2">
                        {dataset.description}
                      </p>
                    )}
                    <div className="flex items-center justify-between text-[11px] text-slate-500 pt-2 border-t border-slate-200">
                      <span className="font-mono">{dataset.table_ids.length} {dataset.table_ids.length === 1 ? 'Table' : 'Tables'}</span>
                      <span className="text-[11px] text-slate-500">Reconciled database</span>
                    </div>
                  </button>
                );
              })}
              {datasets.length === 0 && <p className="px-3 py-4 text-center text-xs text-slate-500">No datasets are available yet.</p>}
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

          {/* Modal Dialog: Create Empty Dataset */}
          {isCreateModalOpen && (
            <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4 backdrop-blur-xs">
              <form
                onSubmit={handleCreateDatasetSubmit}
                className="w-full max-w-md overflow-hidden rounded-2xl border border-slate-300 bg-white p-5 shadow-2xl space-y-4 text-slate-900"
              >
                <div className="flex items-center justify-between border-b border-slate-200 pb-3">
                  <div className="flex items-center gap-2 font-bold text-sm text-slate-900">
                    <Database className="h-4 w-4 text-cyan-600" />
                    <span>Create New Dataset</span>
                  </div>
                  <button
                    type="button"
                    onClick={() => setIsCreateModalOpen(false)}
                    className="text-slate-400 hover:text-slate-700 text-xs"
                  >
                    ✕
                  </button>
                </div>

                <div className="space-y-3">
                  <div>
                    <label className="block text-xs font-semibold uppercase tracking-wider text-slate-700 mb-1">
                      Dataset Name <span className="text-rose-600">*</span>
                    </label>
                    <input
                      type="text"
                      required
                      value={datasetName}
                      onChange={(e) => setDatasetName(e.target.value)}
                      placeholder="e.g. Sales Analytics Scratchpad"
                      className="w-full rounded-lg border border-slate-300 px-3 py-2 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-cyan-500"
                    />
                  </div>
                  <div>
                    <label className="block text-xs font-semibold uppercase tracking-wider text-slate-700 mb-1">
                      Description (Optional)
                    </label>
                    <textarea
                      rows={2}
                      value={datasetDesc}
                      onChange={(e) => setDatasetDesc(e.target.value)}
                      placeholder="e.g. Query tables and scratch data for sales analysis"
                      className="w-full resize-none rounded-lg border border-slate-300 px-3 py-2 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-cyan-500"
                    />
                  </div>
                </div>

                <div className="flex justify-end gap-2 border-t border-slate-200 pt-3">
                  <button
                    type="button"
                    onClick={() => setIsCreateModalOpen(false)}
                    className="px-3 py-1.5 text-xs font-medium text-slate-600 hover:text-slate-900"
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    disabled={!datasetName.trim() || isSubmittingDataset}
                    className="rounded-lg bg-cyan-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-cyan-500 disabled:opacity-50 cursor-pointer shadow-xs"
                  >
                    {isSubmittingDataset ? 'Creating…' : 'Create Dataset'}
                  </button>
                </div>
              </form>
            </div>
          )}
        </div>
      )}

      {/* TAB 2: DATASET SCHEMA TREE */}
      {activeTab === 'schema' && (
        <div className="flex-1 flex flex-col overflow-hidden">
          <div className="border-b border-slate-200 bg-white px-3 py-2.5">
            <p className="text-[10px] font-semibold uppercase tracking-wider text-slate-400">Selected dataset</p>
            <p className="mt-0.5 truncate text-xs font-semibold text-slate-800">{activeDataset?.name}</p>
          </div>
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
            {filteredSchemas.length === 0 ? (
              <div className="text-center p-6 text-slate-500 text-xs">
                {activeDataset ? 'No tables found in this dataset.' : 'Select a dataset first.'}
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
                          {providerType === 'SQLITE'
                            ? table.name.slice(`${datasetNamespace}__`.length)
                            : table.name.slice(`${datasetNamespace}.`.length)}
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
                          onClick={() => {
                            const sqlName = providerType === 'DUCKDB'
                              ? table.name.split('.').map((p) => `"${p.replaceAll('"', '""')}"`).join('.')
                              : `"${table.name.replaceAll('"', '""')}"`;
                            onInsertQuery(`SELECT * FROM ${sqlName} LIMIT 30;`);
                          }}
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
