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
} from 'lucide-react';
import type { QueryResult } from '../services/api';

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
}) => {
  const [searchTerm, setSearchTerm] = useState('');
  const [sortColumn, setSortColumn] = useState<string | null>(null);
  const [sortDirection, setSortDirection] = useState<'asc' | 'desc'>('asc');
  const [currentPage, setCurrentPage] = useState(1);
  const pageSize = 25;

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
      <div className="h-full bg-slate-950 flex flex-col items-center justify-center text-slate-400 text-xs gap-3">
        <div className="w-6 h-6 border-2 border-cyan-400 border-t-transparent rounded-full animate-spin"></div>
        <span>Loading sample 25 rows for table <strong className="font-mono text-cyan-300 font-semibold">{previewTableName}</strong>...</span>
      </div>
    );
  }

  // State 2: Executing Query State
  if (isExecuting) {
    return (
      <div className="h-full bg-slate-950 flex flex-col items-center justify-center text-slate-400 text-xs gap-3">
        <div className="w-6 h-6 border-2 border-cyan-400 border-t-transparent rounded-full animate-spin"></div>
        <span>Query queued or executing in the remote environment...</span>
        {onCancel && (
          <button
            type="button"
            onClick={onCancel}
            className="px-3 py-1.5 rounded border border-rose-700 bg-rose-950/40 text-rose-300 hover:bg-rose-900/50 flex items-center gap-1.5 cursor-pointer text-xs font-semibold"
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
      <div className="h-full bg-slate-950/90 flex flex-col items-center justify-center text-slate-500 text-xs gap-2 select-none">
        <TableIcon className="w-8 h-8 text-slate-700" />
        <span>No query execution results yet. Write SQL and click &quot;Run Query&quot; or preview a table in the sidebar.</span>
      </div>
    );
  }

  // State 4: Error State
  if (activeResult.error) {
    return (
      <div className="h-full bg-slate-950 p-4 flex flex-col justify-start overflow-y-auto">
        <div className="p-4 rounded-lg bg-rose-950/40 border border-rose-800/80 text-rose-200">
          <div className="flex items-center justify-between mb-2">
            <div className="flex items-center gap-2 text-rose-400 font-semibold text-sm">
              <AlertTriangle className="w-5 h-5" />
              <span>{isPreviewMode ? `Preview Failed for ${previewTableName}` : 'SQL Query Execution Error'}</span>
            </div>
            {isPreviewMode && onClosePreview && (
              <button
                type="button"
                onClick={onClosePreview}
                className="p-1 rounded text-rose-400 hover:bg-rose-900/50 transition cursor-pointer"
                title="Close preview"
              >
                <X className="w-4 h-4" />
              </button>
            )}
          </div>
          <pre className="font-mono text-xs whitespace-pre-wrap bg-slate-950/80 p-3 rounded border border-rose-900/50 text-rose-300">
            {activeResult.error}
          </pre>
          <div className="mt-3 text-xs text-rose-400/80 flex items-center gap-1.5">
            <Clock className="w-3.5 h-3.5" />
            <span>Failed after {activeResult.executionTimeMs} ms</span>
          </div>
        </div>
      </div>
    );
  }

  // State 5: Active Results / Docked Table Sample Preview
  return (
    <div className="h-full bg-slate-950 flex flex-col overflow-hidden">
      {/* Header Metric & Controls Bar */}
      <div className="h-10 border-b border-slate-800 bg-slate-900/80 px-3 flex items-center justify-between shrink-0 select-none">
        <div className="flex items-center gap-3 text-xs">
          {isPreviewMode ? (
            <div className="flex items-center gap-2">
              <span className="flex items-center gap-1.5 font-semibold text-cyan-300 bg-cyan-950/60 border border-cyan-500/30 px-2.5 py-0.5 rounded">
                <TableIcon className="w-3.5 h-3.5 text-cyan-400" />
                Sample Preview: <strong className="font-mono">{previewTableName}</strong>
              </span>
              <span className="text-slate-400 font-mono">
                {activeResult.rowCount} rows
              </span>
            </div>
          ) : (
            <div className="flex items-center gap-3">
              <span className="flex items-center gap-1 text-emerald-400 font-semibold">
                <CheckCircle2 className="w-3.5 h-3.5" />
                Success
              </span>
              <span className="text-slate-400 flex items-center gap-1">
                <Clock className="w-3.5 h-3.5 text-cyan-400" />
                {activeResult.executionTimeMs} ms
              </span>
              <span className="text-slate-300 font-mono bg-slate-800 px-2 py-0.5 rounded">
                {activeResult.rowCount} rows returned
              </span>
              {activeResult.truncated && (
                <span className="text-amber-300 bg-amber-500/10 border border-amber-500/20 px-2 py-0.5 rounded">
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
              className="px-2.5 py-1 bg-emerald-600 hover:bg-emerald-500 text-white rounded border border-emerald-500/40 transition flex items-center gap-1.5 text-xs font-semibold cursor-pointer"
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
              className="bg-slate-950 border border-slate-700/80 rounded pl-7 pr-2 py-0.5 text-xs text-slate-200 placeholder-slate-500 focus:outline-none focus:border-cyan-500 w-36 sm:w-44"
            />
          </div>

          {/* Export CSV */}
          <button
            type="button"
            onClick={exportCSV}
            className="px-2.5 py-1 bg-slate-800 hover:bg-slate-700 text-slate-200 rounded border border-slate-700 transition flex items-center gap-1 text-xs cursor-pointer"
            title="Download CSV"
          >
            <Download className="w-3.5 h-3.5 text-cyan-400" />
            <span className="hidden sm:inline">Export</span>
          </button>

          {/* Close preview button if preview mode */}
          {isPreviewMode && onClosePreview && (
            <button
              type="button"
              onClick={onClosePreview}
              className="p-1 rounded text-slate-400 hover:text-white hover:bg-slate-800 transition cursor-pointer"
              title="Close sample preview panel"
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>
      </div>

      {/* Main Table Grid View */}
      <div className="flex-1 overflow-auto bg-slate-950">
        <table className="w-full text-left border-collapse text-xs font-mono">
          <thead className="bg-slate-900/90 sticky top-0 z-10 border-b border-slate-800 backdrop-blur-sm">
            <tr>
              <th className="py-2 px-3 text-[11px] font-semibold text-slate-400 border-r border-slate-800/80 w-12 text-center select-none">
                #
              </th>
              {activeResult.columns.map((col) => {
                const isSorted = sortColumn === col;
                return (
                  <th
                    key={col}
                    onClick={() => handleSort(col)}
                    className="py-2 px-3 text-xs font-semibold text-slate-200 border-r border-slate-800/80 hover:bg-slate-800/80 transition cursor-pointer select-none"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate">{col}</span>
                      <span className="text-slate-500 shrink-0">
                        {isSorted ? (
                          sortDirection === 'asc' ? (
                            <ArrowUp className="w-3 h-3 text-cyan-400" />
                          ) : (
                            <ArrowDown className="w-3 h-3 text-cyan-400" />
                          )
                        ) : (
                          <ArrowUpDown className="w-3 h-3 opacity-30 hover:opacity-100" />
                        )}
                      </span>
                    </div>
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-800/60 bg-slate-950/40">
            {paginatedRows.map((row, rowIdx) => {
              const globalIdx = (currentPage - 1) * pageSize + rowIdx + 1;
              return (
                <tr key={rowIdx} className="hover:bg-slate-900/60 transition">
                  <td className="py-1.5 px-3 text-[11px] text-slate-500 border-r border-slate-800/60 text-center font-sans select-none bg-slate-900/30">
                    {globalIdx}
                  </td>
                  {activeResult.columns.map((col) => {
                    const val = row[col];
                    const isNull = val === null || val === undefined;
                    return (
                      <td
                        key={col}
                        className="py-1.5 px-3 border-r border-slate-800/60 text-slate-300 whitespace-nowrap max-w-xs truncate"
                        title={String(val)}
                      >
                        {isNull ? (
                          <span className="text-slate-600 italic text-[11px] font-sans">NULL</span>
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
      <div className="h-9 border-t border-slate-800 bg-slate-900/90 px-3 flex items-center justify-between shrink-0 text-xs text-slate-400 select-none">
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
            className="p-1 rounded bg-slate-800 hover:bg-slate-700 disabled:opacity-40 disabled:cursor-not-allowed border border-slate-700 text-slate-300 cursor-pointer"
          >
            <ChevronLeft className="w-3.5 h-3.5" />
          </button>
          <span className="font-mono text-slate-300">
            Page {currentPage} of {totalPages}
          </span>
          <button
            type="button"
            disabled={currentPage === totalPages}
            onClick={() => setCurrentPage((p) => Math.min(totalPages, p + 1))}
            className="p-1 rounded bg-slate-800 hover:bg-slate-700 disabled:opacity-40 disabled:cursor-not-allowed border border-slate-700 text-slate-300 cursor-pointer"
          >
            <ChevronRight className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
};
