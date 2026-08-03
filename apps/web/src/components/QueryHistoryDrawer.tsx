import React from 'react';
import { X, History, Clock, CheckCircle2, AlertTriangle, Play, Copy, Database, Cpu, XCircle } from 'lucide-react';
import type { QueryExecutionRecord } from '../services/api';

interface QueryHistoryDrawerProps {
  isOpen: boolean;
  executions: QueryExecutionRecord[];
  onClose: () => void;
  onLoadQuery: (sql: string) => void;
}

export const QueryHistoryDrawer: React.FC<QueryHistoryDrawerProps> = ({
  isOpen,
  executions,
  onClose,
  onLoadQuery,
}) => {
  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-50 bg-slate-900/40 backdrop-blur-xs flex justify-end select-none animate-fade-in text-slate-900">
      <div className="w-full max-w-lg bg-white border-l border-slate-200 h-full flex flex-col shadow-2xl">
        {/* Header */}
        <div className="p-4 border-b border-slate-200 bg-slate-50 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <div className="p-1.5 bg-cyan-100 text-cyan-700 rounded-lg">
              <History className="w-4 h-4" />
            </div>
            <div>
              <h2 className="text-sm font-bold text-slate-900 m-0">Query Execution Telemetry History</h2>
              <p className="text-[11px] text-slate-500 m-0">Remote query job history with live updates</p>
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

        {/* Execution List */}
        <div className="flex-1 overflow-y-auto p-4 space-y-3 bg-slate-50">
          {executions.length === 0 ? (
            <div className="text-center p-8 text-slate-500 text-xs">
              No query executions logged yet. Run SQL in the editor to create a remote query job.
            </div>
          ) : (
            executions.map((exec) => {
              const isCompleted = exec.status === 'COMPLETED';
              const isFailed = exec.status === 'FAILED';
              const isCancelled = exec.status === 'CANCELLED';
              const isQueued = exec.status === 'QUEUED';

              return (
                <div
                  key={exec.id}
                  className="p-3 rounded-lg border border-slate-200 bg-white hover:border-slate-300 transition space-y-2 group shadow-xs"
                >
                  {/* Top Bar: UUID & Status */}
                  <div className="flex items-center justify-between text-xs">
                    <div className="flex items-center gap-2">
                      <span className="font-mono text-[10px] px-2 py-0.5 rounded bg-slate-100 text-slate-700 border border-slate-200">
                        UUID: {exec.id.substring(0, 8)}...
                      </span>
                      {isCompleted ? (
                        <span className="flex items-center gap-1 text-[10px] text-emerald-800 font-semibold bg-emerald-50 px-2 py-0.5 rounded border border-emerald-200">
                          <CheckCircle2 className="w-3 h-3 text-emerald-600" /> COMPLETED
                        </span>
                      ) : isFailed ? (
                        <span className="flex items-center gap-1 text-[10px] text-rose-800 font-semibold bg-rose-50 px-2 py-0.5 rounded border border-rose-200">
                          <AlertTriangle className="w-3 h-3 text-rose-600" /> FAILED
                        </span>
                      ) : isCancelled ? (
                        <span className="flex items-center gap-1 text-[10px] text-slate-700 font-semibold bg-slate-100 px-2 py-0.5 rounded border border-slate-200">
                          <XCircle className="w-3 h-3 text-slate-500" /> CANCELLED
                        </span>
                      ) : isQueued ? (
                        <span className="flex items-center gap-1 text-[10px] text-amber-800 font-semibold bg-amber-50 px-2 py-0.5 rounded border border-amber-200">
                          <Clock className="w-3 h-3 text-amber-600" /> QUEUED
                        </span>
                      ) : (
                        <span className="flex items-center gap-1 text-[10px] text-amber-800 font-semibold bg-amber-50 px-2 py-0.5 rounded border border-amber-200">
                          <Clock className="w-3 h-3 animate-spin text-amber-600" /> RUNNING
                        </span>
                      )}
                    </div>

                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => navigator.clipboard.writeText(exec.sql_text)}
                        className="p-1 text-slate-500 hover:text-slate-900 transition rounded hover:bg-slate-100 cursor-pointer"
                        title="Copy SQL text"
                      >
                        <Copy className="w-3.5 h-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          onLoadQuery(exec.sql_text);
                          onClose();
                        }}
                        className="p-1 text-slate-500 hover:text-cyan-700 transition rounded hover:bg-slate-100 cursor-pointer"
                        title="Load SQL into editor"
                      >
                        <Play className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>

                  {/* SQL Code Snippet */}
                  <pre className="font-mono text-[11px] text-slate-800 bg-slate-50 p-2.5 rounded border border-slate-200 overflow-x-auto whitespace-pre-wrap max-h-24">
                    {exec.sql_text}
                  </pre>

                  {/* Metrics Footer */}
                  <div className="flex items-center justify-between text-[11px] text-slate-500 pt-1 border-t border-slate-200 font-mono">
                    <div className="flex items-center gap-3">
                      <span className="flex items-center gap-1">
                        <Clock className="w-3 h-3 text-cyan-600" />
                        {exec.execution_time_ms ? `${exec.execution_time_ms} ms` : 'N/A'}
                      </span>
                      <span className="flex items-center gap-1">
                        <Database className="w-3 h-3 text-emerald-600" />
                        {exec.row_count !== undefined && exec.row_count !== null ? `${exec.row_count} rows` : '0 rows'}
                      </span>
                    </div>

                    <div className="flex items-center gap-1 text-[10px] text-slate-500">
                      <Cpu className="w-3 h-3 text-violet-600" />
                      Remote Environment
                    </div>
                  </div>
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
};
