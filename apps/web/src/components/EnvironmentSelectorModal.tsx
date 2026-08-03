import React, { useState } from 'react';
import { Cpu, Server, Check, Plus } from 'lucide-react';
import type { DataEnvironment } from '../services/api';

interface EnvironmentSelectorModalProps {
  isOpen: boolean;
  environments: DataEnvironment[];
  activeEnvironment: DataEnvironment | null;
  onSelectEnvironment: (env: DataEnvironment) => void;
  onCreateEnvironment: (name: string, providerType: 'DUCKDB' | 'SQLITE', datasetId?: string, dbPath?: string) => void;
  onClose: () => void;
}

export const EnvironmentSelectorModal: React.FC<EnvironmentSelectorModalProps> = ({
  isOpen,
  environments,
  activeEnvironment,
  onSelectEnvironment,
  onCreateEnvironment,
  onClose,
}) => {
  const [isCreatingSqlite, setIsCreatingSqlite] = useState(false);
  const [envName, setEnvName] = useState('');

  if (!isOpen) return null;

  const handleCreateSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (envName.trim()) {
      onCreateEnvironment(envName.trim(), 'SQLITE');
      setEnvName('');
      setIsCreatingSqlite(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-slate-900/40 backdrop-blur-xs flex items-center justify-center p-4 select-none animate-fade-in text-slate-900">
      <div className="bg-white border border-slate-300 rounded-2xl shadow-2xl w-full max-w-2xl overflow-hidden flex flex-col">
        {/* Header */}
        <div className="p-5 border-b border-slate-200 bg-slate-50 flex items-center justify-between">
          <div className="flex items-center gap-3">
            <div className="p-2 bg-gradient-to-tr from-cyan-600 to-blue-600 rounded-xl text-white shadow-md shadow-cyan-600/20">
              <Cpu className="w-5 h-5" />
            </div>
            <div>
              <h2 className="text-base font-bold text-slate-900 m-0">Select Data Environment Provider</h2>
              <p className="text-xs text-slate-500 m-0">Choose SQL engine and storage unit before opening SQL Editor</p>
            </div>
          </div>
        </div>

        {/* Content Body */}
        <div className="p-6 space-y-5 bg-white max-h-[75vh] overflow-y-auto">
          <div>
            <h3 className="text-xs font-semibold text-slate-500 uppercase tracking-wider mb-3">
              Available Workspace Environments
            </h3>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              {environments.map((env) => {
                const isSelected = activeEnvironment?.id === env.id;
                const isDuckDb = env.provider_type === 'DUCKDB';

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
                        <span className="text-sm font-bold text-slate-900">{env.name}</span>
                      </div>
                      {isSelected && <Check className="w-4 h-4 text-cyan-600" />}
                    </div>

                    <p className="text-xs text-slate-600 leading-relaxed">
                      {isDuckDb
                        ? `Remote DuckDB analytical processing engine. Data Repository UUID: ${env.config?.env_uuid || env.id}`
                        : `Remote SQLite transactional processing engine. Data Repository UUID: ${env.config?.env_uuid || env.id}`}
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

          {/* Add New Backend SQLite Environment Form */}
          <div className="pt-4 border-t border-slate-200">
            {isCreatingSqlite ? (
              <form onSubmit={handleCreateSubmit} className="bg-slate-50 p-4 rounded-xl border border-slate-200 space-y-3">
                <h4 className="text-xs font-bold text-slate-900 m-0">Add Backend SQLite Environment</h4>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <div className="sm:col-span-2">
                    <label className="text-[11px] text-slate-700 block mb-1">Environment Name</label>
                    <input
                      type="text"
                      placeholder="e.g. Analytics Data Repository (SQLite)"
                      value={envName}
                      onChange={(e) => setEnvName(e.target.value)}
                      className="w-full bg-white border border-slate-300 rounded-lg px-3 py-1.5 text-xs text-slate-900 focus:outline-none focus:border-cyan-500"
                      required
                    />
                    <p className="text-[10px] text-slate-500 mt-1">
                      Provisions a new isolated Data Repository root directory (`./data/env_storage/&lt;uuid&gt;/`) on the backend.
                    </p>
                  </div>
                </div>

                <div className="flex items-center justify-end gap-2 pt-2">
                  <button
                    type="button"
                    onClick={() => setIsCreatingSqlite(false)}
                    className="px-3 py-1.5 text-xs text-slate-600 hover:text-slate-900 rounded-lg transition cursor-pointer"
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    className="px-4 py-1.5 bg-emerald-600 hover:bg-emerald-500 text-white font-semibold text-xs rounded-lg transition shadow-xs cursor-pointer"
                  >
                    Create Environment
                  </button>
                </div>
              </form>
            ) : (
              <button
                type="button"
                onClick={() => setIsCreatingSqlite(true)}
                className="w-full py-3 bg-slate-50 hover:bg-slate-100 border border-slate-200 hover:border-slate-300 text-slate-700 hover:text-slate-900 rounded-xl text-xs font-semibold flex items-center justify-center gap-2 transition cursor-pointer"
              >
                <Plus className="w-4 h-4 text-cyan-600" />
                <span>Register New Backend SQLite Environment</span>
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
