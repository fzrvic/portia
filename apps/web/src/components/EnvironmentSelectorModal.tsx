import React, { useState } from 'react';
import { Cpu, Server, Check, Plus, Folder } from 'lucide-react';
import type { DataEnvironment } from '../services/api';

interface EnvironmentSelectorModalProps {
  isOpen: boolean;
  environments: DataEnvironment[];
  activeEnvironment: DataEnvironment | null;
  onSelectEnvironment: (env: DataEnvironment) => void;
  onCreateEnvironment: (name: string, providerType: 'LOCAL' | 'SQLITE', datasetId?: string, dbPath?: string) => void;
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
  const [selectedDataset, setSelectedDataset] = useState('chinook');
  const [dbPath, setDbPath] = useState('');

  if (!isOpen) return null;

  const handleCreateSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (envName.trim()) {
      onCreateEnvironment(envName.trim(), 'SQLITE', selectedDataset, dbPath.trim());
      setEnvName('');
      setIsCreatingSqlite(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/75 backdrop-blur-md flex items-center justify-center p-4 select-none animate-fade-in">
      <div className="bg-slate-900 border border-slate-700/80 rounded-2xl shadow-2xl w-full max-w-2xl overflow-hidden flex flex-col">
        {/* Header */}
        <div className="p-5 border-b border-slate-800 bg-slate-950/80 flex items-center justify-between">
          <div className="flex items-center gap-3">
            <div className="p-2 bg-gradient-to-tr from-cyan-500 to-blue-600 rounded-xl text-white shadow-lg shadow-cyan-500/20">
              <Cpu className="w-5 h-5" />
            </div>
            <div>
              <h2 className="text-base font-bold text-slate-100 m-0">Select Data Environment Provider</h2>
              <p className="text-xs text-slate-400 m-0">Choose SQL engine and storage unit before opening SQL Editor</p>
            </div>
          </div>
        </div>

        {/* Content Body */}
        <div className="p-6 space-y-5 bg-slate-950/50 max-h-[75vh] overflow-y-auto">
          <div>
            <h3 className="text-xs font-semibold text-slate-400 uppercase tracking-wider mb-3">
              Available Workspace Environments
            </h3>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              {/* Preset Local DuckDB WASM option if list empty */}
              {environments.length === 0 && (
                <div
                  onClick={() => {
                    onSelectEnvironment({
                      id: 'local-default',
                      workspace_id: 'default',
                      name: 'Local DuckDB WASM Environment',
                      provider_type: 'LOCAL',
                      engine_type: 'DUCKDB_WASM',
                      storage_type: 'LOCAL_VFS',
                      config: {},
                      created_at: new Date().toISOString(),
                    });
                    onClose();
                  }}
                  className="p-4 rounded-xl border border-cyan-500/40 bg-cyan-950/30 hover:bg-cyan-900/30 transition cursor-pointer space-y-2 group"
                >
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2">
                      <Cpu className="w-4 h-4 text-cyan-400" />
                      <span className="text-sm font-bold text-slate-100">Local DuckDB WASM</span>
                    </div>
                    <span className="text-[10px] font-bold px-2 py-0.5 rounded bg-cyan-500/20 text-cyan-300 border border-cyan-500/30">
                      CLIENT
                    </span>
                  </div>
                  <p className="text-xs text-slate-400 leading-relaxed">
                    Client-side DuckDB WASM engine + In-Browser VFS storage. Zero backend execution required.
                  </p>
                </div>
              )}

              {environments.map((env) => {
                const isSelected = activeEnvironment?.id === env.id;
                const isLocal = env.provider_type === 'LOCAL';

                return (
                  <div
                    key={env.id}
                    onClick={() => {
                      onSelectEnvironment(env);
                      onClose();
                    }}
                    className={`p-4 rounded-xl border transition cursor-pointer space-y-2 relative group ${
                      isSelected
                        ? 'bg-cyan-950/40 border-cyan-500/60 shadow-lg shadow-cyan-950/40'
                        : 'bg-slate-900/80 border-slate-800 hover:border-slate-700 hover:bg-slate-800/80'
                    }`}
                  >
                    <div className="flex items-center justify-between">
                      <div className="flex items-center gap-2">
                        {isLocal ? (
                          <Cpu className="w-4 h-4 text-cyan-400" />
                        ) : (
                          <Server className="w-4 h-4 text-emerald-400" />
                        )}
                        <span className="text-sm font-bold text-slate-100">{env.name}</span>
                      </div>
                      {isSelected && <Check className="w-4 h-4 text-cyan-400" />}
                    </div>

                    <p className="text-xs text-slate-400 leading-relaxed">
                      {isLocal
                        ? 'Client-side DuckDB WASM processing engine & In-Browser VFS storage.'
                        : `Backend SQLite execution engine querying file path: ${env.config?.db_path || './data/sample.sqlite'}`}
                    </p>

                    <div className="flex items-center justify-between text-[10px] text-slate-400 pt-2 border-t border-slate-800/60 font-mono">
                      <span>Engine: {env.engine_type}</span>
                      <span>Storage: {env.storage_type}</span>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Add New Backend SQLite Environment Form */}
          <div className="pt-4 border-t border-slate-800">
            {isCreatingSqlite ? (
              <form onSubmit={handleCreateSubmit} className="bg-slate-900 p-4 rounded-xl border border-slate-800 space-y-3">
                <h4 className="text-xs font-bold text-slate-200 m-0">Add Backend SQLite Environment</h4>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <div>
                    <label className="text-[11px] text-slate-400 block mb-1">Environment Name</label>
                    <input
                      type="text"
                      placeholder="e.g. Chinook SQLite DB"
                      value={envName}
                      onChange={(e) => setEnvName(e.target.value)}
                      className="w-full bg-slate-950 border border-slate-700 rounded-lg px-3 py-1.5 text-xs text-slate-200 focus:outline-none focus:border-cyan-500"
                      required
                    />
                  </div>
                  <div>
                    <label className="text-[11px] text-slate-400 block mb-1">Dataset Template</label>
                    <select
                      value={selectedDataset}
                      onChange={(e) => setSelectedDataset(e.target.value)}
                      className="w-full bg-slate-950 border border-slate-700 rounded-lg px-3 py-1.5 text-xs text-slate-200 focus:outline-none focus:border-cyan-500 cursor-pointer"
                    >
                      <option value="chinook">Chinook Music Store</option>
                      <option value="northwind">Northwind Traders</option>
                      <option value="ecommerce">Global E-Commerce Analytics</option>
                      <option value="custom">Empty / Custom Upload</option>
                    </select>
                  </div>
                  <div>
                    <label className="text-[11px] text-slate-400 block mb-1">Custom File Path (Optional)</label>
                    <div className="relative">
                      <Folder className="w-3.5 h-3.5 text-slate-500 absolute left-2.5 top-2.5" />
                      <input
                        type="text"
                        placeholder="Auto-generated in UUID folder"
                        value={dbPath}
                        onChange={(e) => setDbPath(e.target.value)}
                        className="w-full bg-slate-950 border border-slate-700 rounded-lg pl-8 pr-3 py-1.5 text-xs text-slate-200 font-mono focus:outline-none focus:border-cyan-500"
                      />
                    </div>
                  </div>
                </div>

                <div className="flex items-center justify-end gap-2 pt-2">
                  <button
                    type="button"
                    onClick={() => setIsCreatingSqlite(false)}
                    className="px-3 py-1.5 text-xs text-slate-400 hover:text-white rounded-lg transition"
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    className="px-4 py-1.5 bg-emerald-600 hover:bg-emerald-500 text-white font-semibold text-xs rounded-lg transition shadow-md"
                  >
                    Create Environment
                  </button>
                </div>
              </form>
            ) : (
              <button
                onClick={() => setIsCreatingSqlite(true)}
                className="w-full py-3 bg-slate-900 hover:bg-slate-800 border border-slate-800 hover:border-slate-700 text-slate-300 hover:text-white rounded-xl text-xs font-semibold flex items-center justify-center gap-2 transition cursor-pointer"
              >
                <Plus className="w-4 h-4 text-cyan-400" />
                <span>Register New Backend SQLite Environment</span>
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
