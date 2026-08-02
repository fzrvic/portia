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
    <div className="fixed inset-0 z-50 bg-black/60 backdrop-blur-sm flex justify-end select-none animate-fade-in">
      <div className="w-full max-w-lg bg-slate-900 border-l border-slate-800 h-full flex flex-col shadow-2xl">
        {/* Header */}
        <div className="p-4 border-b border-slate-800 bg-slate-950/80 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <div className="p-1.5 bg-cyan-500/10 text-cyan-400 rounded-lg">
              <History className="w-4 h-4" />
            </div>
            <div>
              <h2 className="text-sm font-bold text-slate-100 m-0">Query Execution Telemetry History</h2>
              <p className="text-[11px] text-slate-400 m-0">Remote query job history with live updates</p>
            </div>
          </div>

          <button
            onClick={onClose}
            className="p-1.5 text-slate-400 hover:text-white rounded-lg hover:bg-slate-800 transition cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Execution List */}
        <div className="flex-1 overflow-y-auto p-4 space-y-3 bg-slate-950/40">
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
                  className="p-3 rounded-lg border border-slate-800 bg-slate-900/60 hover:bg-slate-900/90 transition space-y-2 group"
                >
                  {/* Top Bar: UUID & Status */}
                  <div className="flex items-center justify-between text-xs">
                    <div className="flex items-center gap-2">
                      <span className="font-mono text-[10px] px-2 py-0.5 rounded bg-slate-800 text-slate-300 border border-slate-700">
                        UUID: {exec.id.substring(0, 8)}...
                      </span>
                      {isCompleted ? (
                        <span className="flex items-center gap-1 text-[10px] text-emerald-400 font-semibold bg-emerald-500/10 px-2 py-0.5 rounded border border-emerald-500/20">
                          <CheckCircle2 className="w-3 h-3" /> COMPLETED
                        </span>
                      ) : isFailed ? (
                        <span className="flex items-center gap-1 text-[10px] text-rose-400 font-semibold bg-rose-500/10 px-2 py-0.5 rounded border border-rose-500/20">
                          <AlertTriangle className="w-3 h-3" /> FAILED
                        </span>
                      ) : isCancelled ? (
                        <span className="flex items-center gap-1 text-[10px] text-slate-400 font-semibold bg-slate-500/10 px-2 py-0.5 rounded border border-slate-500/20">
                          <XCircle className="w-3 h-3" /> CANCELLED
                        </span>
                      ) : isQueued ? (
                        <span className="flex items-center gap-1 text-[10px] text-amber-300 font-semibold bg-amber-500/10 px-2 py-0.5 rounded border border-amber-500/20">
                          <Clock className="w-3 h-3" /> QUEUED
                        </span>
                      ) : (
                        <span className="flex items-center gap-1 text-[10px] text-amber-400 font-semibold bg-amber-500/10 px-2 py-0.5 rounded border border-amber-500/20">
                          <Clock className="w-3 h-3 animate-spin" /> RUNNING
                        </span>
                      )}
                    </div>

                    <div className="flex items-center gap-1">
                      <button
                        onClick={() => navigator.clipboard.writeText(exec.sql_text)}
                        className="p-1 text-slate-400 hover:text-slate-200 transition rounded hover:bg-slate-800 cursor-pointer"
                        title="Copy SQL text"
                      >
                        <Copy className="w-3.5 h-3.5" />
                      </button>
                      <button
                        onClick={() => {
                          onLoadQuery(exec.sql_text);
                          onClose();
                        }}
                        className="p-1 text-slate-400 hover:text-cyan-300 transition rounded hover:bg-slate-800 cursor-pointer"
                        title="Load SQL into editor"
                      >
                        <Play className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>

                  {/* SQL Code Snippet */}
                  <pre className="font-mono text-[11px] text-slate-200 bg-slate-950 p-2.5 rounded border border-slate-800/80 overflow-x-auto whitespace-pre-wrap max-h-24">
                    {exec.sql_text}
                  </pre>

                  {/* Metrics Footer */}
                  <div className="flex items-center justify-between text-[11px] text-slate-400 pt-1 border-t border-slate-800/60 font-mono">
                    <div className="flex items-center gap-3">
                      <span className="flex items-center gap-1">
                        <Clock className="w-3 h-3 text-cyan-400" />
                        {exec.execution_time_ms ? `${exec.execution_time_ms} ms` : 'N/A'}
                      </span>
                      <span className="flex items-center gap-1">
                        <Database className="w-3 h-3 text-emerald-400" />
                        {exec.row_count !== undefined && exec.row_count !== null ? `${exec.row_count} rows` : '0 rows'}
                      </span>
                    </div>

                    <div className="flex items-center gap-1 text-[10px] text-slate-500">
                      <Cpu className="w-3 h-3 text-purple-400" />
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
