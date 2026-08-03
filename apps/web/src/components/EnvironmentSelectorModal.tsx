import React from 'react';
import { Cpu, Server, Check, X } from 'lucide-react';
import type { DataEnvironment } from '../services/api';

interface EnvironmentSelectorModalProps {
  isOpen: boolean;
  environments: DataEnvironment[];
  activeEnvironment: DataEnvironment | null;
  onSelectEnvironment: (env: DataEnvironment) => void;
  onClose: () => void;
}

export const EnvironmentSelectorModal: React.FC<EnvironmentSelectorModalProps> = ({
  isOpen,
  environments,
  activeEnvironment,
  onSelectEnvironment,
  onClose,
}) => {
  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-50 bg-slate-900/40 backdrop-blur-xs flex items-center justify-center p-4 select-none animate-fade-in text-slate-900">
      <div className="bg-white border border-slate-300 rounded-2xl shadow-2xl w-full max-w-xl overflow-hidden flex flex-col">
        {/* Header */}
        <div className="p-5 border-b border-slate-200 bg-slate-50 flex items-center justify-between">
          <div className="flex items-center gap-3">
            <div className="p-2 bg-gradient-to-tr from-cyan-600 to-blue-600 rounded-xl text-white shadow-md shadow-cyan-600/20">
              <Cpu className="w-5 h-5" />
            </div>
            <div>
              <h2 className="text-base font-bold text-slate-900 m-0">Select Engine</h2>
              <p className="text-xs text-slate-500 m-0">Choose SQL execution engine for query processing</p>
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

        {/* Content Body */}
        <div className="p-6 space-y-4 bg-white max-h-[75vh] overflow-y-auto">
          <h3 className="text-xs font-semibold text-slate-500 uppercase tracking-wider mb-2">
            Available Engines
          </h3>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            {environments.map((env) => {
              const isSelected = activeEnvironment?.id === env.id;
              const isDuckDb = env.provider_type === 'DUCKDB';

              // Clean display name without redundant 'Environment' suffix
              const displayName = env.name.replace(/\s*Environment\s*/gi, '').trim() || env.provider_type;

              return (
                <div
                  key={env.id}
                  onClick={() => {
                    onSelectEnvironment(env);
                    onClose();
                  }}
                  className={`p-4 rounded-xl border transition cursor-pointer space-y-2 relative group ${
                    isSelected
                      ? 'bg-cyan-50 border-cyan-400 shadow-md shadow-cyan-500/10 font-semibold'
                      : 'bg-white border-slate-200 hover:border-slate-300 hover:bg-slate-50'
                  }`}
                >
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2">
                      {isDuckDb ? (
                        <Cpu className="w-4 h-4 text-cyan-600" />
                      ) : (
                        <Server className="w-4 h-4 text-emerald-600" />
                      )}
                      <span className="text-sm font-bold text-slate-900">{displayName}</span>
                    </div>
                    {isSelected && <Check className="w-4 h-4 text-cyan-600" />}
                  </div>

                  <p className="text-xs text-slate-600 leading-relaxed">
                    {isDuckDb
                      ? 'High-performance column-store engine optimized for analytical queries.'
                      : 'Lightweight row-oriented engine optimized for transactional queries.'}
                  </p>

                  <div className="flex items-center justify-between text-[10px] text-slate-500 pt-2 border-t border-slate-200 font-mono">
                    <span>Engine: {env.engine_type}</span>
                    <span>Storage: {env.storage_type}</span>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
};
