import React from 'react';
import { Database, Cpu, HelpCircle, CheckCircle2, AlertCircle, History, HardDrive, Server } from 'lucide-react';
import type { Workspace, DataEnvironment } from '../services/api';
import { WorkspaceSelector } from './WorkspaceSelector';

interface NavbarProps {
  currentDbName: string;
  workspaces: Workspace[];
  activeWorkspace: Workspace | null;
  activeEnvironment: DataEnvironment | null;
  onSelectWorkspace: (ws: Workspace) => void;
  onCreateWorkspace: (name: string, desc?: string) => void;
  onDeleteWorkspace: (ws: Workspace) => Promise<void>;
  onOpenEnvironmentSelector: () => void;
  onOpenHistory: () => void;
  onOpenRepository: () => void;
  onOpenShortcuts: () => void;
}

export const Navbar: React.FC<NavbarProps> = ({
  currentDbName,
  workspaces,
  activeWorkspace,
  activeEnvironment,
  onSelectWorkspace,
  onCreateWorkspace,
  onDeleteWorkspace,
  onOpenEnvironmentSelector,
  onOpenHistory,
  onOpenRepository,
  onOpenShortcuts,
}) => {
  return (
    <header className="relative z-30 h-14 border-b border-slate-200 bg-white/95 backdrop-blur-md px-4 flex items-center justify-between shrink-0 select-none shadow-xs">
      {/* Brand logo, Workspace selector & Active Environment Badge */}
      <div className="flex items-center gap-3">
        <div className="flex items-center gap-3">
          <div className="w-9 h-9 rounded-lg bg-gradient-to-tr from-cyan-600 to-blue-600 flex items-center justify-center shadow-md shadow-cyan-600/20">
            <Database className="w-5 h-5 text-white" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-base font-bold tracking-tight text-slate-900 m-0 leading-none">
                LearnSQL Workbench
              </h1>
              <span className="px-1.5 py-0.5 text-[10px] font-semibold bg-cyan-50 text-cyan-700 border border-cyan-200 rounded">
                Unified Remote Engine
              </span>
            </div>
            <p className="text-xs text-slate-500 m-0">Interactive SQL Workbench</p>
          </div>
        </div>

        {/* Workspace Switcher */}
        <WorkspaceSelector
          workspaces={workspaces}
          activeWorkspace={activeWorkspace}
          onSelectWorkspace={onSelectWorkspace}
          onCreateWorkspace={onCreateWorkspace}
          onDeleteWorkspace={onDeleteWorkspace}
        />

        {/* Active Environment Selector Badge */}
        <button
          type="button"
          onClick={onOpenEnvironmentSelector}
          className="hidden md:flex items-center gap-1.5 px-2.5 py-1 bg-slate-100 hover:bg-slate-200 text-slate-800 rounded-lg border border-slate-300 transition text-xs font-semibold cursor-pointer"
          title="Switch Data Environment Provider"
        >
          {activeEnvironment?.provider_type === 'SQLITE' ? (
            <Server className="w-3.5 h-3.5 text-emerald-600" />
          ) : (
            <Cpu className="w-3.5 h-3.5 text-cyan-600" />
          )}
          <span className="text-slate-500">Env:</span>
          <span className="text-cyan-700 font-medium truncate max-w-[120px]">
            {activeEnvironment ? activeEnvironment.name : 'Select Env'}
          </span>
        </button>
      </div>

      {/* Active Dataset Badge */}
      <div className="flex items-center gap-3">
        <div className="hidden sm:flex items-center gap-2 px-3 py-1.5 bg-slate-100 rounded-lg border border-slate-300 text-xs">
          <span className="text-slate-500">Active Dataset:</span>
          <span className="font-medium text-cyan-700 flex items-center gap-1.5">
            <Database className="w-3.5 h-3.5" />
            {currentDbName || 'None Selected'}
          </span>
        </div>
      </div>

      {/* Status Bar & Action Controls */}
      <div className="flex items-center gap-2">
        {/* Engine status indicator */}
        <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-slate-100 border border-slate-300 text-xs">
          <Cpu className="w-3.5 h-3.5 text-cyan-600" />
          {activeEnvironment ? (
            <span className="text-emerald-700 flex items-center gap-1 font-medium">
              <CheckCircle2 className="w-3 h-3 text-emerald-600" /> Remote Ready
            </span>
          ) : (
            <span className="text-rose-600 flex items-center gap-1 font-medium">
              <AlertCircle className="w-3 h-3" /> Select Environment
            </span>
          )}
        </div>

        {/* History telemetry button */}
        <button
          type="button"
          onClick={onOpenHistory}
          className="p-2 rounded-lg bg-slate-100 hover:bg-slate-200 text-slate-700 hover:text-slate-900 border border-slate-300 transition cursor-pointer"
          title="Query Execution Telemetry History"
        >
          <History className="w-4 h-4 text-cyan-600" />
        </button>

        <button
          type="button"
          onClick={onOpenRepository}
          className="inline-flex items-center gap-1.5 px-3 py-1.5 bg-cyan-50 hover:bg-cyan-100 text-cyan-700 hover:text-cyan-900 rounded-lg border border-cyan-300 transition text-xs font-semibold cursor-pointer shadow-xs"
          title="Open Data Repository Management"
          aria-label="Open Data Repository"
        >
          <HardDrive className="w-4 h-4 text-cyan-600" />
          <span>Data Repository</span>
        </button>

        {/* Shortcuts guide button */}
        <button
          type="button"
          onClick={onOpenShortcuts}
          className="p-2 rounded-lg bg-slate-100 hover:bg-slate-200 text-slate-700 hover:text-slate-900 border border-slate-300 transition cursor-pointer"
          title="Keyboard Shortcuts"
        >
          <HelpCircle className="w-4 h-4" />
        </button>
      </div>
    </header>
  );
};
