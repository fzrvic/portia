import React from 'react';
import { Database, Cpu, Moon, Sun, HelpCircle, Upload, CheckCircle2, AlertCircle, RefreshCw, History } from 'lucide-react';
import type { InitProgress } from '../services/duckdb';
import type { Workspace, DataEnvironment } from '../services/api';
import { WorkspaceSelector } from './WorkspaceSelector';
import { Server } from 'lucide-react';

interface NavbarProps {
  currentDbName: string;
  isEngineReady: boolean;
  isInitializing: boolean;
  progress: InitProgress | null;
  workspaces: Workspace[];
  activeWorkspace: Workspace | null;
  activeEnvironment: DataEnvironment | null;
  onSelectWorkspace: (ws: Workspace) => void;
  onCreateWorkspace: (name: string, desc?: string) => void;
  onOpenEnvironmentSelector: () => void;
  onOpenHistory: () => void;
  theme: 'dark' | 'light';
  onToggleTheme: () => void;
  onOpenShortcuts: () => void;
  onFileUpload: (file: File) => void;
}

export const Navbar: React.FC<NavbarProps> = ({
  currentDbName,
  isEngineReady,
  isInitializing,
  progress,
  workspaces,
  activeWorkspace,
  activeEnvironment,
  onSelectWorkspace,
  onCreateWorkspace,
  onOpenEnvironmentSelector,
  onOpenHistory,
  theme,
  onToggleTheme,
  onOpenShortcuts,
  onFileUpload,
}) => {
  const fileInputRef = React.useRef<HTMLInputElement>(null);

  const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    if (e.target.files && e.target.files[0]) {
      onFileUpload(e.target.files[0]);
      e.target.value = '';
    }
  };

  return (
    <header className="h-14 border-b border-slate-800 bg-slate-900/90 backdrop-blur-md px-4 flex items-center justify-between shrink-0 select-none">
      {/* Brand logo, Workspace selector & Active Environment Badge */}
      <div className="flex items-center gap-3">
        <div className="flex items-center gap-3">
          <div className="w-9 h-9 rounded-lg bg-gradient-to-tr from-cyan-500 to-blue-600 flex items-center justify-center shadow-lg shadow-cyan-500/20">
            <Database className="w-5 h-5 text-white" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-base font-bold tracking-tight text-slate-100 m-0 leading-none">
                LearnSQL Workbench
              </h1>
              <span className="px-1.5 py-0.5 text-[10px] font-semibold bg-cyan-500/10 text-cyan-400 border border-cyan-500/20 rounded">
                DuckDB WASM
              </span>
            </div>
            <p className="text-xs text-slate-400 m-0">Interactive In-Browser SQL Engine</p>
          </div>
        </div>

        {/* Workspace Switcher */}
        <WorkspaceSelector
          workspaces={workspaces}
          activeWorkspace={activeWorkspace}
          onSelectWorkspace={onSelectWorkspace}
          onCreateWorkspace={onCreateWorkspace}
        />

        {/* Active Environment Selector Badge */}
        <button
          onClick={onOpenEnvironmentSelector}
          className="hidden md:flex items-center gap-1.5 px-2.5 py-1 bg-slate-800/80 hover:bg-slate-700 text-slate-200 rounded-lg border border-slate-700/60 transition text-xs font-semibold cursor-pointer"
          title="Switch Data Environment Provider"
        >
          {activeEnvironment?.provider_type === 'SQLITE' ? (
            <Server className="w-3.5 h-3.5 text-emerald-400" />
          ) : (
            <Cpu className="w-3.5 h-3.5 text-cyan-400" />
          )}
          <span className="text-slate-400">Env:</span>
          <span className="text-cyan-300 font-medium truncate max-w-[120px]">
            {activeEnvironment ? activeEnvironment.name : 'Select Env'}
          </span>
        </button>
      </div>

      {/* Active Database Badge & Quick Upload */}
      <div className="flex items-center gap-3">
        <div className="hidden sm:flex items-center gap-2 px-3 py-1.5 bg-slate-800/80 rounded-lg border border-slate-700/60 text-xs">
          <span className="text-slate-400">Active Dataset:</span>
          <span className="font-medium text-cyan-300 flex items-center gap-1.5">
            <Database className="w-3.5 h-3.5" />
            {currentDbName || 'None Selected'}
          </span>
        </div>

        <input
          type="file"
          ref={fileInputRef}
          onChange={handleFileChange}
          accept=".sqlite,.db,.sqlite3"
          className="hidden"
        />

        <button
          onClick={() => fileInputRef.current?.click()}
          className="px-3 py-1.5 bg-slate-800 hover:bg-slate-700 text-slate-200 hover:text-white rounded-lg border border-slate-700 transition flex items-center gap-1.5 text-xs font-medium cursor-pointer"
          title="Upload local .sqlite or .db file"
        >
          <Upload className="w-3.5 h-3.5 text-cyan-400" />
          <span className="hidden md:inline">Upload SQLite File</span>
        </button>
      </div>

      {/* Status Bar & Action Controls */}
      <div className="flex items-center gap-2">
        {/* Engine status indicator */}
        <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-slate-800/60 border border-slate-700/50 text-xs">
          <Cpu className="w-3.5 h-3.5 text-cyan-400" />
          {isInitializing ? (
            <span className="text-amber-400 flex items-center gap-1 font-mono font-medium">
              <RefreshCw className="w-3 h-3 animate-spin" />
              Loading WASM ({progress ? `${progress.percentage}%` : '...'})
            </span>
          ) : isEngineReady ? (
            <span className="text-emerald-400 flex items-center gap-1">
              <CheckCircle2 className="w-3 h-3 text-emerald-400" /> Engine Ready
            </span>
          ) : (
            <span className="text-rose-400 flex items-center gap-1">
              <AlertCircle className="w-3 h-3" /> Offline
            </span>
          )}
        </div>

        {/* History telemetry button */}
        <button
          onClick={onOpenHistory}
          className="p-2 rounded-lg bg-slate-800/80 hover:bg-slate-700 text-slate-300 hover:text-white border border-slate-700/60 transition cursor-pointer"
          title="Query Execution Telemetry History"
        >
          <History className="w-4 h-4 text-cyan-400" />
        </button>

        {/* Shortcuts guide button */}
        <button
          onClick={onOpenShortcuts}
          className="p-2 rounded-lg bg-slate-800/80 hover:bg-slate-700 text-slate-300 hover:text-white border border-slate-700/60 transition cursor-pointer"
          title="Keyboard Shortcuts"
        >
          <HelpCircle className="w-4 h-4" />
        </button>

        {/* Dark/Light theme toggle */}
        <button
          onClick={onToggleTheme}
          className="p-2 rounded-lg bg-slate-800/80 hover:bg-slate-700 text-slate-300 hover:text-white border border-slate-700/60 transition cursor-pointer"
          title={`Switch to ${theme === 'dark' ? 'Light' : 'Dark'} mode`}
        >
          {theme === 'dark' ? (
            <Sun className="w-4 h-4 text-amber-400" />
          ) : (
            <Moon className="w-4 h-4 text-slate-300" />
          )}
        </button>
      </div>
    </header>
  );
};
