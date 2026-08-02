import React from 'react';
import { Database, Cpu, RefreshCw, AlertTriangle, RotateCcw, CheckCircle2 } from 'lucide-react';
import type { InitProgress } from '../services/duckdb';

interface LoadingProgressOverlayProps {
  progress: InitProgress | null;
  error: string | null;
  retryCount: number;
  onRetry: () => void;
}

export const LoadingProgressOverlay: React.FC<LoadingProgressOverlayProps> = ({
  progress,
  error,
  retryCount,
  onRetry,
}) => {
  if (!progress && !error) return null;

  const isComplete = progress?.phase === 'ready';
  if (isComplete && !error) return null;

  const pct = progress ? progress.percentage : 0;
  const loadedMB = progress ? (progress.loadedBytes / (1024 * 1024)).toFixed(1) : '0';
  const totalMB = progress && progress.totalBytes ? (progress.totalBytes / (1024 * 1024)).toFixed(1) : null;

  return (
    <div className="fixed inset-0 z-50 bg-slate-950/90 backdrop-blur-md flex flex-col items-center justify-center p-6 select-none animate-fade-in">
      <div className="w-full max-w-md bg-slate-900 border border-slate-800 rounded-2xl p-6 shadow-2xl space-y-6">
        {/* Header Icon & Title */}
        <div className="flex items-center gap-3">
          <div className="w-12 h-12 rounded-xl bg-gradient-to-tr from-cyan-500 to-blue-600 flex items-center justify-center shadow-lg shadow-cyan-500/20 shrink-0">
            <Database className="w-6 h-6 text-white" />
          </div>
          <div>
            <h2 className="text-base font-bold text-slate-100 m-0">Initializing LearnSQL Engine</h2>
            <p className="text-xs text-slate-400 m-0 flex items-center gap-1.5 mt-0.5">
              <Cpu className="w-3.5 h-3.5 text-cyan-400" /> DuckDB WebAssembly Runtime
            </p>
          </div>
        </div>

        {/* Error State */}
        {error ? (
          <div className="p-4 rounded-xl bg-rose-950/40 border border-rose-800/80 space-y-3">
            <div className="flex items-center gap-2 text-rose-400 font-semibold text-xs">
              <AlertTriangle className="w-4 h-4 shrink-0" />
              <span>Failed to download DuckDB WASM engine</span>
            </div>
            <p className="text-xs text-rose-300/90 font-mono bg-slate-950/80 p-2.5 rounded border border-rose-900/60 leading-relaxed">
              {error}
            </p>
            <div className="flex items-center justify-between pt-1">
              <span className="text-[11px] text-slate-400">
                Attempts made: <strong className="text-slate-200">{retryCount}</strong>
              </span>
              <button
                onClick={onRetry}
                className="px-3.5 py-1.5 bg-rose-600 hover:bg-rose-500 text-white font-semibold text-xs rounded-lg transition flex items-center gap-1.5 cursor-pointer shadow-md"
              >
                <RotateCcw className="w-3.5 h-3.5" />
                <span>Retry Loading Engine</span>
              </button>
            </div>
          </div>
        ) : (
          /* Normal Loading Progress State */
          <div className="space-y-4">
            {/* Progress Label & Percentage */}
            <div className="flex items-center justify-between text-xs">
              <span className="text-slate-300 font-medium flex items-center gap-2">
                <RefreshCw className="w-3.5 h-3.5 text-cyan-400 animate-spin" />
                {progress?.message || 'Preparing WASM download...'}
              </span>
              <span className="font-mono font-bold text-cyan-300">{pct}%</span>
            </div>

            {/* Progress Bar Container */}
            <div className="w-full h-2.5 bg-slate-950 rounded-full overflow-hidden border border-slate-800 p-0.5 relative">
              <div
                className="h-full bg-gradient-to-r from-cyan-500 via-blue-500 to-teal-400 rounded-full transition-all duration-300 shadow-sm shadow-cyan-500/50"
                style={{ width: `${pct}%` }}
              ></div>
            </div>

            {/* Bytes indicator */}
            <div className="flex items-center justify-between text-[11px] text-slate-400 font-mono">
              <span>Downloaded:</span>
              <span className="text-slate-300 font-semibold">
                {loadedMB} {totalMB ? `/ ${totalMB} MB` : 'MB'}
              </span>
            </div>
          </div>
        )}

        {/* Steps Checklist */}
        <div className="border-t border-slate-800/80 pt-4 space-y-2 text-xs">
          <div className="flex items-center justify-between text-slate-400">
            <span className="flex items-center gap-2">
              <CheckCircle2
                className={`w-3.5 h-3.5 ${
                  pct >= 15 ? 'text-emerald-400' : 'text-slate-600'
                }`}
              />
              Worker Script Setup
            </span>
            <span className="text-[10px] text-slate-500 font-mono">{pct >= 15 ? 'Done' : 'Pending'}</span>
          </div>

          <div className="flex items-center justify-between text-slate-400">
            <span className="flex items-center gap-2">
              <CheckCircle2
                className={`w-3.5 h-3.5 ${
                  pct >= 80 ? 'text-emerald-400' : pct >= 30 ? 'text-cyan-400 animate-pulse' : 'text-slate-600'
                }`}
              />
              WASM Binary Download (~25 MB)
            </span>
            <span className="text-[10px] text-slate-500 font-mono">{pct >= 80 ? 'Done' : pct >= 30 ? 'Downloading...' : 'Pending'}</span>
          </div>

          <div className="flex items-center justify-between text-slate-400">
            <span className="flex items-center gap-2">
              <CheckCircle2
                className={`w-3.5 h-3.5 ${
                  pct >= 100 ? 'text-emerald-400' : pct >= 85 ? 'text-cyan-400 animate-pulse' : 'text-slate-600'
                }`}
              />
              Engine Instantiation & Dataset Load
            </span>
            <span className="text-[10px] text-slate-500 font-mono">{pct >= 100 ? 'Done' : 'Pending'}</span>
          </div>
        </div>
      </div>
    </div>
  );
};
