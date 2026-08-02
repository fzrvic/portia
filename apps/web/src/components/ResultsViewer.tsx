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
} from 'lucide-react';
import type { QueryResult } from '../services/api';

interface ResultsViewerProps {
  result: QueryResult | null;
  isExecuting: boolean;
  onCancel?: () => void;
}

export const ResultsViewer: React.FC<ResultsViewerProps> = ({ result, isExecuting, onCancel }) => {
  const [searchTerm, setSearchTerm] = useState('');
  const [sortColumn, setSortColumn] = useState<string | null>(null);
  const [sortDirection, setSortDirection] = useState<'asc' | 'desc'>('asc');
  const [currentPage, setCurrentPage] = useState(1);
  const pageSize = 25;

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
    if (!result || !result.rows) return [];
    let rows = [...result.rows];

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
  }, [result, searchTerm, sortColumn, sortDirection]);

  // Pagination bounds
  const totalPages = Math.ceil(filteredAndSortedRows.length / pageSize) || 1;
  const paginatedRows = useMemo(() => {
    const start = (currentPage - 1) * pageSize;
    return filteredAndSortedRows.slice(start, start + pageSize);
  }, [filteredAndSortedRows, currentPage]);

  const exportCSV = () => {
    if (!result || !result.columns || result.rows.length === 0) return;
    const header = result.columns.join(',');
    const csvLines = result.rows.map((row) =>
      result.columns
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
    a.download = `query_results_${Date.now()}.csv`;
    a.click();
    URL.revokeObjectURL(url);
  };

  if (isExecuting) {
    return (
      <div className="h-full bg-slate-950 flex flex-col items-center justify-center text-slate-400 text-xs gap-3">
        <div className="w-6 h-6 border-2 border-cyan-400 border-t-transparent rounded-full animate-spin"></div>
        <span>Query queued or executing in the remote environment...</span>
        {onCancel && (
          <button
            onClick={onCancel}
            className="px-3 py-1.5 rounded border border-rose-700 bg-rose-950/40 text-rose-300 hover:bg-rose-900/50 flex items-center gap-1.5 cursor-pointer"
          >
            <XCircle className="w-3.5 h-3.5" /> Cancel query
          </button>
        )}
      </div>
    );
  }

  if (!result) {
    return (
      <div className="h-full bg-slate-950/90 flex flex-col items-center justify-center text-slate-500 text-xs gap-2 select-none">
        <TableIcon className="w-8 h-8 text-slate-700" />
        <span>No query execution results yet. Write SQL and click "Run Query".</span>
      </div>
    );
  }

  if (result.error) {
    return (
      <div className="h-full bg-slate-950 p-4 flex flex-col justify-start overflow-y-auto">
        <div className="p-4 rounded-lg bg-rose-950/40 border border-rose-800/80 text-rose-200">
          <div className="flex items-center gap-2 text-rose-400 font-semibold text-sm mb-2">
            <AlertTriangle className="w-5 h-5" />
            <span>SQL Query Execution Error</span>
          </div>
          <pre className="font-mono text-xs whitespace-pre-wrap bg-slate-950/80 p-3 rounded border border-rose-900/50 text-rose-300">
            {result.error}
          </pre>
          <div className="mt-3 text-xs text-rose-400/80 flex items-center gap-1.5">
            <Clock className="w-3.5 h-3.5" />
            <span>Failed after {result.executionTimeMs} ms</span>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="h-full bg-slate-950 flex flex-col overflow-hidden">
      {/* Header Metric & Controls Bar */}
      <div className="h-10 border-b border-slate-800 bg-slate-900/80 px-3 flex items-center justify-between shrink-0 select-none">
        <div className="flex items-center gap-3 text-xs">
          <span className="flex items-center gap-1 text-emerald-400 font-semibold">
            <CheckCircle2 className="w-3.5 h-3.5" />
            Success
          </span>
          <span className="text-slate-400 flex items-center gap-1">
            <Clock className="w-3.5 h-3.5 text-cyan-400" />
            {result.executionTimeMs} ms
          </span>
          <span className="text-slate-300 font-mono bg-slate-800 px-2 py-0.5 rounded">
            {result.rowCount} rows returned
          </span>
          {result.truncated && (
            <span className="text-amber-300 bg-amber-500/10 border border-amber-500/20 px-2 py-0.5 rounded">
              Showing first 1,000 rows
            </span>
          )}
        </div>

        <div className="flex items-center gap-3">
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
            onClick={exportCSV}
            className="px-2.5 py-1 bg-slate-800 hover:bg-slate-700 text-slate-200 rounded border border-slate-700 transition flex items-center gap-1 text-xs cursor-pointer"
            title="Download CSV"
          >
            <Download className="w-3.5 h-3.5 text-cyan-400" />
            <span className="hidden sm:inline">Export CSV</span>
          </button>
        </div>
      </div>

      {/* Results Table */}
      <div className="flex-1 overflow-auto relative">
        {result.columns.length === 0 ? (
          <div className="p-8 text-center text-slate-400 text-xs">
            Query executed successfully. No rows or columns returned.
          </div>
        ) : (
          <table className="w-full text-left text-xs font-mono border-collapse">
            <thead className="sticky top-0 bg-slate-900 text-slate-300 border-b border-slate-800 shadow-sm z-10">
              <tr>
                <th className="w-10 px-3 py-2 text-center text-slate-500 border-r border-slate-800 font-sans">
                  #
                </th>
                {result.columns.map((col) => (
                  <th
                    key={col}
                    onClick={() => handleSort(col)}
                    className="px-3 py-2 font-semibold text-slate-200 border-r border-slate-800 cursor-pointer hover:bg-slate-800 transition select-none"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span>{col}</span>
                      {sortColumn === col ? (
                        sortDirection === 'asc' ? (
                          <ArrowUp className="w-3 h-3 text-cyan-400" />
                        ) : (
                          <ArrowDown className="w-3 h-3 text-cyan-400" />
                        )
                      ) : (
                        <ArrowUpDown className="w-3 h-3 text-slate-600 opacity-0 group-hover:opacity-100" />
                      )}
                    </div>
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {paginatedRows.map((row, idx) => {
                const rowNum = (currentPage - 1) * pageSize + idx + 1;
                return (
                  <tr
                    key={idx}
                    className="border-b border-slate-800/60 hover:bg-slate-800/40 transition"
                  >
                    <td className="px-3 py-1.5 text-center text-slate-500 border-r border-slate-800/60 font-sans">
                      {rowNum}
                    </td>
                    {result.columns.map((col) => {
                      const val = row[col];
                      const isNull = val === null || val === undefined;
                      return (
                        <td
                          key={col}
                          className="px-3 py-1.5 border-r border-slate-800/60 text-slate-200 max-w-xs truncate"
                        >
                          {isNull ? (
                            <span className="text-slate-600 italic">NULL</span>
                          ) : typeof val === 'boolean' ? (
                            <span className={val ? 'text-emerald-400' : 'text-rose-400'}>
                              {String(val)}
                            </span>
                          ) : (
                            String(val)
                          )}
                        </td>
                      );
                    })}
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>

      {/* Pagination Footer */}
      {result.columns.length > 0 && (
        <div className="h-9 border-t border-slate-800 bg-slate-900/90 px-3 flex items-center justify-between shrink-0 text-xs text-slate-400 select-none">
          <div>
            Showing {(currentPage - 1) * pageSize + 1} -{' '}
            {Math.min(currentPage * pageSize, filteredAndSortedRows.length)} of{' '}
            {filteredAndSortedRows.length} rows
          </div>
          <div className="flex items-center gap-2">
            <button
              disabled={currentPage === 1}
              onClick={() => setCurrentPage((p) => Math.max(1, p - 1))}
              className="p-1 rounded bg-slate-800 hover:bg-slate-700 text-slate-300 disabled:opacity-40 disabled:hover:bg-slate-800 cursor-pointer"
            >
              <ChevronLeft className="w-4 h-4" />
            </button>
            <span className="text-slate-300 font-medium">
              Page {currentPage} of {totalPages}
            </span>
            <button
              disabled={currentPage >= totalPages}
              onClick={() => setCurrentPage((p) => Math.min(totalPages, p + 1))}
              className="p-1 rounded bg-slate-800 hover:bg-slate-700 text-slate-300 disabled:opacity-40 disabled:hover:bg-slate-800 cursor-pointer"
            >
              <ChevronRight className="w-4 h-4" />
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
