import React, { useState, useMemo } from 'react';
import {
  CheckCircle2,
  AlertTriangle,
  Clock,
  Download,
  Search,
  ChevronLeft,
  ChevronRight,
  ArrowUpDown,
  ArrowUp,
  ArrowDown,
  Table as TableIcon,
  XCircle,
  Code2,
  X,
  Layers,
  LoaderCircle,
} from 'lucide-react';
import type { QueryResult, RepositoryDataset } from '../services/api';

interface ResultsViewerProps {
  result: QueryResult | null;
  isExecuting: boolean;
  onCancel?: () => void;
  // Docked Sample Preview props
  previewTableName?: string | null;
  previewSampleData?: QueryResult | null;
  isLoadingPreview?: boolean;
  onClosePreview?: () => void;
  onInsertQuery?: (query: string) => void;
  sourceExecutionId?: string;
  datasets?: RepositoryDataset[];
  activeDatasetId?: string;
  onCreateTableFromQuery?: (tableName: string, targetDatasetId: string, executionId: string) => Promise<void>;
}

export const ResultsViewer: React.FC<ResultsViewerProps> = ({
  result,
  isExecuting,
  onCancel,
  previewTableName,
  previewSampleData,
  isLoadingPreview,
  onClosePreview,
  onInsertQuery,
  sourceExecutionId,
  datasets = [],
  activeDatasetId = '',
  onCreateTableFromQuery,
}) => {
  const [searchTerm, setSearchTerm] = useState('');
  const [sortColumn, setSortColumn] = useState<string | null>(null);
  const [sortDirection, setSortDirection] = useState<'asc' | 'desc'>('asc');
  const [currentPage, setCurrentPage] = useState(1);
  const pageSize = 25;

  // Save table modal state
  const [isSaveModalOpen, setIsSaveModalOpen] = useState(false);
  const [tableNameInput, setTableNameInput] = useState('');
  const [selectedTargetDatasetId, setSelectedTargetDatasetId] = useState('');
  const [isSavingTable, setIsSavingTable] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  // If preview mode is active, use sample preview data; otherwise use standard query result
  const activeResult = previewTableName ? previewSampleData : result;
  const isPreviewMode = !!previewTableName;

  const handleSort = (col: string) => {
    if (sortColumn === col) {
      if (sortDirection === 'asc') setSortDirection('desc');
      else {
        setSortColumn(null);
        setSortDirection('asc');
      }
    } else {
      setSortColumn(col);
      setSortDirection('asc');
    }
  };

  const filteredAndSortedRows = useMemo(() => {
    if (!activeResult || !activeResult.rows) return [];
    let rows = [...activeResult.rows];

    // Filter by search term
    if (searchTerm.trim()) {
      const term = searchTerm.toLowerCase();
      rows = rows.filter((r) =>
        Object.values(r).some((val) => String(val).toLowerCase().includes(term))
      );
    }

    // Sort rows
    if (sortColumn) {
      rows.sort((a, b) => {
        const valA = a[sortColumn];
        const valB = b[sortColumn];

        if (valA === valB) return 0;
        if (valA === null || valA === undefined) return 1;
        if (valB === null || valB === undefined) return -1;

        if (typeof valA === 'number' && typeof valB === 'number') {
          return sortDirection === 'asc' ? valA - valB : valB - valA;
        }

        return sortDirection === 'asc'
          ? String(valA).localeCompare(String(valB))
          : String(valB).localeCompare(String(valA));
      });
    }

    return rows;
  }, [activeResult, searchTerm, sortColumn, sortDirection]);

  // Pagination bounds
  const totalPages = Math.ceil(filteredAndSortedRows.length / pageSize) || 1;
  const paginatedRows = useMemo(() => {
    const start = (currentPage - 1) * pageSize;
    return filteredAndSortedRows.slice(start, start + pageSize);
  }, [filteredAndSortedRows, currentPage]);

  const exportCSV = () => {
    if (!activeResult || !activeResult.columns || activeResult.rows.length === 0) return;
    const header = activeResult.columns.join(',');
    const csvLines = activeResult.rows.map((row) =>
      activeResult.columns
        .map((col) => {
          const val = row[col];
          if (val === null || val === undefined) return '""';
          const escaped = String(val).replace(/"/g, '""');
          return `"${escaped}"`;
        })
        .join(',')
    );

    const blob = new Blob([[header, ...csvLines].join('\n')], { type: 'text/csv' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `${isPreviewMode ? previewTableName : 'query'}_results_${Date.now()}.csv`;
    a.click();
    URL.revokeObjectURL(url);
  };

  // State 1: Docked Preview Loading State
  if (isLoadingPreview) {
    return (
      <div className="h-full bg-white flex flex-col items-center justify-center text-slate-600 text-xs gap-3">
        <div className="w-6 h-6 border-2 border-cyan-500 border-t-transparent rounded-full animate-spin"></div>
        <span>Loading sample 25 rows for table <strong className="font-mono text-cyan-700 font-semibold">{previewTableName}</strong>...</span>
      </div>
    );
  }

  // State 2: Executing Query State
  if (isExecuting) {
    return (
      <div className="h-full bg-white flex flex-col items-center justify-center text-slate-600 text-xs gap-3">
        <div className="w-6 h-6 border-2 border-cyan-500 border-t-transparent rounded-full animate-spin"></div>
        <span>Query queued or executing in the remote environment...</span>
        {onCancel && (
          <button
            type="button"
            onClick={onCancel}
            className="px-3 py-1.5 rounded border border-rose-300 bg-rose-50 text-rose-700 hover:bg-rose-100 flex items-center gap-1.5 cursor-pointer text-xs font-semibold"
          >
            <XCircle className="w-3.5 h-3.5" /> Cancel query
          </button>
        )}
      </div>
    );
  }

  // State 3: Empty State (No query or preview active)
  if (!activeResult) {
    return (
      <div className="h-full bg-slate-50 flex flex-col items-center justify-center text-slate-500 text-xs gap-2 select-none">
        <TableIcon className="w-8 h-8 text-slate-400" />
        <span>No query execution results yet. Write SQL and click &quot;Run Query&quot; or preview a table in the sidebar.</span>
      </div>
    );
  }

  // State 4: Error State
  if (activeResult.error) {
    return (
      <div className="h-full bg-white p-4 flex flex-col justify-start overflow-y-auto">
        <div className="p-4 rounded-lg bg-rose-50 border border-rose-200 text-rose-900">
          <div className="flex items-center justify-between mb-2">
            <div className="flex items-center gap-2 text-rose-700 font-semibold text-sm">
              <AlertTriangle className="w-5 h-5" />
              <span>{isPreviewMode ? `Preview Failed for ${previewTableName}` : 'SQL Query Execution Error'}</span>
            </div>
            {isPreviewMode && onClosePreview && (
              <button
                type="button"
                onClick={onClosePreview}
                className="p-1 rounded text-rose-700 hover:bg-rose-100 transition cursor-pointer"
                title="Close preview"
              >
                <X className="w-4 h-4" />
              </button>
            )}
          </div>
          <pre className="font-mono text-xs whitespace-pre-wrap bg-white p-3 rounded border border-rose-200 text-rose-800">
            {activeResult.error}
          </pre>
          <div className="mt-3 text-xs text-rose-700/80 flex items-center gap-1.5">
            <Clock className="w-3.5 h-3.5" />
            <span>Failed after {activeResult.executionTimeMs} ms</span>
          </div>
        </div>
      </div>
    );
  }

  // State 5: Active Results / Docked Table Sample Preview
  return (
    <div className="h-full bg-white flex flex-col overflow-hidden">
      {/* Header Metric & Controls Bar */}
      <div className="h-10 border-b border-slate-200 bg-slate-100 px-3 flex items-center justify-between shrink-0 select-none">
        <div className="flex items-center gap-3 text-xs">
          {isPreviewMode ? (
            <div className="flex items-center gap-2">
              <span className="flex items-center gap-1.5 font-semibold text-cyan-800 bg-cyan-100 border border-cyan-300 px-2.5 py-0.5 rounded">
                <TableIcon className="w-3.5 h-3.5 text-cyan-600" />
                Sample Preview: <strong className="font-mono">{previewTableName}</strong>
              </span>
              <span className="text-slate-600 font-mono">
                {activeResult.rowCount} rows
              </span>
            </div>
          ) : (
            <div className="flex items-center gap-3">
              <span className="flex items-center gap-1 text-emerald-700 font-semibold">
                <CheckCircle2 className="w-3.5 h-3.5 text-emerald-600" />
                Success
              </span>
              <span className="text-slate-600 flex items-center gap-1">
                <Clock className="w-3.5 h-3.5 text-cyan-600" />
                {activeResult.executionTimeMs} ms
              </span>
              <span className="text-slate-800 font-mono bg-slate-200 px-2 py-0.5 rounded">
                {activeResult.rowCount} rows returned
              </span>
              {activeResult.truncated && (
                <span className="text-amber-800 bg-amber-100 border border-amber-300 px-2 py-0.5 rounded">
                  Showing first 1,000 rows
                </span>
              )}
            </div>
          )}
        </div>

        <div className="flex items-center gap-2.5">
          {/* If Docked Sample Preview mode, show Insert SELECT into Editor button */}
          {isPreviewMode && previewTableName && onInsertQuery && (
            <button
              type="button"
              onClick={() => onInsertQuery(`SELECT * FROM "${previewTableName}" LIMIT 30;`)}
              className="px-2.5 py-1 bg-emerald-600 hover:bg-emerald-500 text-white rounded border border-emerald-500/40 transition flex items-center gap-1.5 text-xs font-semibold cursor-pointer shadow-xs"
              title="Insert SELECT query for this table into Monaco Editor"
            >
              <Code2 className="w-3.5 h-3.5" />
              <span>Insert SELECT into Editor</span>
            </button>
          )}

          {/* Quick Search */}
          <div className="relative">
            <Search className="w-3 h-3 text-slate-400 absolute left-2 top-2" />
            <input
              type="text"
              placeholder="Filter results..."
              value={searchTerm}
              onChange={(e) => {
                setSearchTerm(e.target.value);
                setCurrentPage(1);
              }}
              className="bg-white border border-slate-300 rounded pl-7 pr-2 py-0.5 text-xs text-slate-900 placeholder-slate-400 focus:outline-none focus:border-cyan-500 w-36 sm:w-44"
            />
          </div>

          {/* Save Query Result as Lake Table */}
          {!isPreviewMode && onCreateTableFromQuery && sourceExecutionId && (
            <button
              type="button"
              onClick={() => {
                setTableNameInput(`query_table_${Date.now().toString().slice(-4)}`);
                setSelectedTargetDatasetId(activeDatasetId || (datasets[0]?.id || ''));
                setSaveError(null);
                setIsSaveModalOpen(true);
              }}
              className="px-2.5 py-1 bg-violet-600 hover:bg-violet-500 text-white rounded border border-violet-500/40 transition flex items-center gap-1.5 text-xs font-semibold cursor-pointer shadow-xs"
              title="Save this query result as a new Parquet Lake table and reconcile into active dataset"
            >
              <Layers className="w-3.5 h-3.5" />
              <span className="hidden sm:inline">Save as Lake Table</span>
            </button>
          )}

          {/* Export CSV */}
          <button
            type="button"
            onClick={exportCSV}
            className="px-2.5 py-1 bg-white hover:bg-slate-100 text-slate-800 rounded border border-slate-300 transition flex items-center gap-1 text-xs cursor-pointer"
            title="Download CSV"
          >
            <Download className="w-3.5 h-3.5 text-cyan-600" />
            <span className="hidden sm:inline">Export</span>
          </button>

          {/* Close preview button if preview mode */}
          {isPreviewMode && onClosePreview && (
            <button
              type="button"
              onClick={onClosePreview}
              className="p-1 rounded text-slate-500 hover:text-slate-900 hover:bg-slate-200 transition cursor-pointer"
              title="Close sample preview panel"
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>
      </div>

      {/* Modal Dialog: Save Query Result as Lake Table */}
      {isSaveModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4 backdrop-blur-xs">
          <form
            onSubmit={async (e) => {
              e.preventDefault();
              if (!tableNameInput.trim() || !onCreateTableFromQuery || !sourceExecutionId) return;
              setIsSavingTable(true);
              setSaveError(null);
              try {
                await onCreateTableFromQuery(tableNameInput.trim(), selectedTargetDatasetId, sourceExecutionId);
                setIsSaveModalOpen(false);
              } catch (err: unknown) {
                console.error('Failed to save query as lake table:', err);
                setSaveError(err instanceof Error ? err.message : String(err));
              } finally {
                setIsSavingTable(false);
              }
            }}
            className="w-full max-w-md overflow-hidden rounded-2xl border border-slate-300 bg-white p-5 shadow-2xl space-y-4 text-slate-900"
          >
            <div className="flex items-center justify-between border-b border-slate-200 pb-3">
              <div className="flex items-center gap-2 font-bold text-sm text-slate-900">
                <Layers className="h-4 w-4 text-violet-600" />
                <span>Save SQL Query as Lake Table</span>
              </div>
              <button
                type="button"
                onClick={() => setIsSaveModalOpen(false)}
                className="text-slate-400 hover:text-slate-700 text-xs cursor-pointer"
              >
                ✕
              </button>
            </div>

            {saveError && (
              <div className="p-3 rounded-lg bg-rose-50 border border-rose-200 text-rose-800 text-xs flex items-start gap-2">
                <AlertTriangle className="w-4 h-4 text-rose-600 shrink-0 mt-0.5" />
                <span className="font-mono">{saveError}</span>
              </div>
            )}

            <div className="space-y-3">
              <div>
                <label className="block text-xs font-semibold uppercase tracking-wider text-slate-700 mb-1">
                  Table Name <span className="text-rose-600">*</span>
                </label>
                <input
                  type="text"
                  required
                  value={tableNameInput}
                  onChange={(e) => setTableNameInput(e.target.value)}
                  placeholder="e.g. sales_summary_q3"
                  className="w-full rounded-lg border border-slate-300 px-3 py-2 text-xs font-mono text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-violet-500"
                />
              </div>

              <div>
                <label className="block text-xs font-semibold uppercase tracking-wider text-slate-700 mb-1">
                  Target Warehouse Dataset
                </label>
                <select
                  value={selectedTargetDatasetId}
                  onChange={(e) => setSelectedTargetDatasetId(e.target.value)}
                  className="w-full rounded-lg border border-slate-300 px-3 py-2 text-xs text-slate-900 focus:outline-none focus:ring-2 focus:ring-violet-500"
                >
                  <option value="">None (DuckLake table only)</option>
                  {datasets.map((ds) => (
                    <option key={ds.id} value={ds.id}>
                      {ds.name} ({ds.table_ids.length} tables)
                    </option>
                  ))}
                </select>
                <p className="text-[11px] text-slate-500 mt-1">
                  Table is added to Parquet Lake, appended to dataset, and reconciled to environment files.
                </p>
              </div>
            </div>

            <div className="flex justify-end gap-2 border-t border-slate-200 pt-3">
              <button
                type="button"
                onClick={() => setIsSaveModalOpen(false)}
                className="px-3 py-1.5 text-xs font-medium text-slate-600 hover:text-slate-900 cursor-pointer"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={!tableNameInput.trim() || isSavingTable}
                className="inline-flex items-center gap-1.5 rounded-lg bg-violet-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-violet-500 disabled:opacity-50 cursor-pointer shadow-xs"
              >
                {isSavingTable && <LoaderCircle className="h-3.5 w-3.5 animate-spin" />}
                {isSavingTable ? 'Saving & Reconciling…' : 'Create & Reconcile'}
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Main Table Grid View */}
      <div className="flex-1 overflow-auto bg-white">
        <table className="w-full text-left border-collapse text-xs font-mono">
          <thead className="bg-slate-100 sticky top-0 z-10 border-b border-slate-200 backdrop-blur-sm">
            <tr>
              <th className="py-2 px-3 text-[11px] font-semibold text-slate-600 border-r border-slate-200 w-12 text-center select-none">
                #
              </th>
              {activeResult.columns.map((col) => {
                const isSorted = sortColumn === col;
                return (
                  <th
                    key={col}
                    onClick={() => handleSort(col)}
                    className="py-2 px-3 text-xs font-semibold text-slate-800 border-r border-slate-200 hover:bg-slate-200/60 transition cursor-pointer select-none"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate">{col}</span>
                      <span className="text-slate-400 shrink-0">
                        {isSorted ? (
                          sortDirection === 'asc' ? (
                            <ArrowUp className="w-3 h-3 text-cyan-600" />
                          ) : (
                            <ArrowDown className="w-3 h-3 text-cyan-600" />
                          )
                        ) : (
                          <ArrowUpDown className="w-3 h-3 opacity-40 hover:opacity-100" />
                        )}
                      </span>
                    </div>
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-200 bg-white">
            {paginatedRows.map((row, rowIdx) => {
              const globalIdx = (currentPage - 1) * pageSize + rowIdx + 1;
              return (
                <tr key={rowIdx} className="hover:bg-slate-50 transition">
                  <td className="py-1.5 px-3 text-[11px] text-slate-500 border-r border-slate-200 text-center font-sans select-none bg-slate-50">
                    {globalIdx}
                  </td>
                  {activeResult.columns.map((col) => {
                    const val = row[col];
                    const isNull = val === null || val === undefined;
                    return (
                      <td
                        key={col}
                        className="py-1.5 px-3 border-r border-slate-200 text-slate-800 whitespace-nowrap max-w-xs truncate"
                        title={String(val)}
                      >
                        {isNull ? (
                          <span className="text-slate-400 italic text-[11px] font-sans">NULL</span>
                        ) : typeof val === 'object' ? (
                          JSON.stringify(val)
                        ) : (
                          String(val)
                        )}
                      </td>
                    );
                  })}
                </tr>
              );
            })}

            {paginatedRows.length === 0 && (
              <tr>
                <td
                  colSpan={activeResult.columns.length + 1}
                  className="py-8 text-center text-slate-500 text-xs font-sans"
                >
                  {searchTerm ? 'No rows match your filter.' : 'Empty result set.'}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>

      {/* Pagination Footer Bar */}
      <div className="h-9 border-t border-slate-200 bg-slate-100 px-3 flex items-center justify-between shrink-0 text-xs text-slate-600 select-none">
        <div>
          Showing {filteredAndSortedRows.length > 0 ? (currentPage - 1) * pageSize + 1 : 0} to{' '}
          {Math.min(currentPage * pageSize, filteredAndSortedRows.length)} of{' '}
          {filteredAndSortedRows.length} entries
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={currentPage === 1}
            onClick={() => setCurrentPage((p) => Math.max(1, p - 1))}
            className="p-1 rounded bg-white hover:bg-slate-200 disabled:opacity-40 disabled:cursor-not-allowed border border-slate-300 text-slate-700 cursor-pointer"
          >
            <ChevronLeft className="w-3.5 h-3.5" />
          </button>
          <span className="font-mono text-slate-800">
            Page {currentPage} of {totalPages}
          </span>
          <button
            type="button"
            disabled={currentPage === totalPages}
            onClick={() => setCurrentPage((p) => Math.min(totalPages, p + 1))}
            className="p-1 rounded bg-white hover:bg-slate-200 disabled:opacity-40 disabled:cursor-not-allowed border border-slate-300 text-slate-700 cursor-pointer"
          >
            <ChevronRight className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
};
