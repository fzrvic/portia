import React, { useState } from 'react';
import { Layers, ChevronDown, Plus, Check, Trash2 } from 'lucide-react';
import type { Workspace } from '../services/api';

interface WorkspaceSelectorProps {
  workspaces: Workspace[];
  activeWorkspace: Workspace | null;
  onSelectWorkspace: (ws: Workspace) => void;
  onCreateWorkspace: (name: string, desc?: string) => void;
  onDeleteWorkspace: (ws: Workspace) => Promise<void>;
}

export const WorkspaceSelector: React.FC<WorkspaceSelectorProps> = ({
  workspaces,
  activeWorkspace,
  onSelectWorkspace,
  onCreateWorkspace,
  onDeleteWorkspace,
}) => {
  const [isOpen, setIsOpen] = useState(false);
  const [isCreating, setIsCreating] = useState(false);
  const [newWsName, setNewWsName] = useState('');

  const handleCreateSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (newWsName.trim()) {
      onCreateWorkspace(newWsName.trim());
      setNewWsName('');
      setIsCreating(false);
      setIsOpen(false);
    }
  };

  return (
    <div className="relative z-40 select-none">
      <button
        type="button"
        onClick={() => setIsOpen(!isOpen)}
        className="px-3 py-1.5 bg-slate-100 hover:bg-slate-200 text-slate-800 rounded-lg border border-slate-300 transition flex items-center gap-2 text-xs font-semibold cursor-pointer shadow-xs"
      >
        <Layers className="w-3.5 h-3.5 text-cyan-600" />
        <span className="truncate max-w-[130px]">
          {activeWorkspace ? activeWorkspace.name : 'Default Workspace'}
        </span>
        <ChevronDown className="w-3 h-3 text-slate-500" />
      </button>

      {isOpen && (
        <div className="absolute left-0 z-50 mt-1.5 w-64 bg-white border border-slate-300 rounded-xl shadow-xl p-2 space-y-2 animate-fade-in text-slate-900">
          <div className="text-[10px] font-bold text-slate-500 uppercase tracking-wider px-2 py-1">
            Workspaces ({workspaces.length})
          </div>

          <div className="space-y-1 max-h-48 overflow-y-auto">
            {workspaces.map((ws) => {
              const isSelected = activeWorkspace?.id === ws.id;
              return (
                <div key={ws.id} className={`flex items-center rounded-lg ${isSelected ? 'bg-cyan-50 text-cyan-800 border border-cyan-200 font-semibold' : 'text-slate-700'}`}>
                  <button type="button" onClick={() => { onSelectWorkspace(ws); setIsOpen(false); }} className="min-w-0 flex-1 p-2 text-left text-xs hover:bg-slate-100 focus-visible:outline-2 focus-visible:outline-cyan-500 cursor-pointer">
                    <span className="truncate">{ws.name}</span>
                  </button>
                  {isSelected && <Check className="h-3.5 w-3.5 shrink-0 text-cyan-600 mr-2" />}
                  <button
                    type="button"
                    aria-label={`Delete ${ws.name}`}
                    title={`Delete ${ws.name}`}
                    onClick={async () => {
                      if (window.confirm(`Delete workspace "${ws.name}" and all of its data? This cannot be undone.`)) {
                        await onDeleteWorkspace(ws);
                        setIsOpen(false);
                      }
                    }}
                    className="mx-1 rounded p-1 text-slate-400 hover:bg-rose-100 hover:text-rose-600 focus-visible:outline-2 focus-visible:outline-cyan-500 cursor-pointer"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              );
            })}
          </div>

          {/* Create New Workspace Button / Form */}
          <div className="pt-2 border-t border-slate-200">
            {isCreating ? (
              <form onSubmit={handleCreateSubmit} className="space-y-2 p-1">
                <input
                  type="text"
                  placeholder="Workspace name..."
                  value={newWsName}
                  onChange={(e) => setNewWsName(e.target.value)}
                  className="w-full bg-slate-50 border border-slate-300 rounded px-2.5 py-1 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:border-cyan-500"
                  autoFocus
                />
                <div className="flex items-center gap-1.5 justify-end">
                  <button
                    type="button"
                    onClick={() => setIsCreating(false)}
                    className="px-2 py-1 text-[11px] text-slate-600 hover:text-slate-900 rounded cursor-pointer"
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    className="px-2.5 py-1 bg-cyan-600 hover:bg-cyan-500 text-white font-semibold text-[11px] rounded transition cursor-pointer"
                  >
                    Create
                  </button>
                </div>
              </form>
            ) : (
              <button
                type="button"
                onClick={() => setIsCreating(true)}
                className="w-full p-2 rounded-lg bg-slate-100 hover:bg-slate-200 text-cyan-700 flex items-center justify-center gap-1.5 text-xs font-semibold transition cursor-pointer border border-slate-300"
              >
                <Plus className="w-3.5 h-3.5" />
                <span>New Workspace</span>
              </button>
            )}
          </div>
        </div>
      )}
    </div>
  );
};
