import { Table, X, Hash, Type, Code } from 'lucide-react';
import type { LakeTable } from '../../services/api';

interface SchemaModalProps {
  table: LakeTable | null;
  onClose: () => void;
}

export function SchemaModal({ table, onClose }: SchemaModalProps) {
  if (!table) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-slate-950/80 backdrop-blur-sm animate-fade-in" role="dialog" aria-modal="true">
      <div className="w-full max-w-lg overflow-hidden rounded-xl border border-slate-800 bg-slate-900 shadow-2xl">
        <div className="flex items-center justify-between border-b border-slate-800 px-5 py-4 bg-slate-950/40">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-lg bg-violet-500/10 text-violet-400 ring-1 ring-violet-500/30">
              <Table className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-base font-semibold text-slate-100 font-mono">{table.name}</h3>
              <p className="text-xs text-slate-400 font-mono">
                {table.row_count.toLocaleString()} rows · {table.schema_json.length} columns
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-200 transition"
            aria-label="Close schema inspector"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="max-h-[60vh] overflow-y-auto p-5 space-y-3">
          <div className="flex items-center justify-between text-xs text-slate-400 px-2 font-semibold uppercase tracking-wider">
            <span>Column Name</span>
            <span>Data Type</span>
          </div>

          <div className="divide-y divide-slate-800/80 rounded-lg border border-slate-800 bg-slate-950/60 overflow-hidden">
            {table.schema_json.map((col, idx) => (
              <div key={idx} className="flex items-center justify-between px-3 py-2.5 text-xs hover:bg-slate-900/60 transition">
                <div className="flex items-center gap-2 font-mono text-slate-200 font-medium">
                  <Hash className="h-3.5 w-3.5 text-slate-500" />
                  <span>{col.name}</span>
                </div>
                <div className="flex items-center gap-1.5 font-mono text-[11px] px-2 py-0.5 rounded border border-violet-500/30 bg-violet-950/30 text-violet-300">
                  <Type className="h-3 w-3" />
                  <span>{col.type}</span>
                </div>
              </div>
            ))}
          </div>

          {table.source_table_name && (
            <div className="mt-3 flex items-center gap-2 rounded-lg border border-slate-800/80 bg-slate-950/40 p-3 text-xs text-slate-400">
              <Code className="h-4 w-4 text-cyan-400 shrink-0" />
              <span>Extracted from source table: <strong className="text-slate-200 font-mono">{table.source_table_name}</strong></span>
            </div>
          )}
        </div>

        <div className="flex justify-end border-t border-slate-800 bg-slate-950/40 px-5 py-3">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg bg-slate-800 px-4 py-2 text-xs font-semibold text-slate-200 hover:bg-slate-700 transition focus-visible:outline-2 focus-visible:outline-cyan-400"
          >
            Close Inspector
          </button>
        </div>
      </div>
    </div>
  );
}
