import React from 'react';
import { Database, Cpu, HelpCircle, History, HardDrive, Server } from 'lucide-react';
import type { Workspace, DataEnvironment } from '../services/api';
import { WorkspaceSelector } from './WorkspaceSelector';

interface NavbarProps {
  inspectedDatasetName: string;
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
  inspectedDatasetName,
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
      {/* LEFT SIDE: Brand Identity & Data Repository Navigation */}
      <div className="flex items-center gap-3">
        <div className="flex items-center gap-3">
          <div className="w-9 h-9 rounded-lg bg-gradient-to-tr from-cyan-600 to-blue-600 flex items-center justify-center shadow-md shadow-cyan-600/20">
            <Database className="w-5 h-5 text-white" />
          </div>
          <div>
            <h1 className="text-base font-bold tracking-tight text-slate-900 m-0 leading-none">
              LearnSQL Workbench
            </h1>
            <p className="text-xs text-slate-500 m-0 mt-0.5">Interactive SQL Workbench</p>
          </div>
        </div>

        {/* Data Repository button on the left */}
        <button
          type="button"
          onClick={onOpenRepository}
          className="inline-flex items-center gap-1.5 px-3 py-1.5 bg-cyan-50 hover:bg-cyan-100 text-cyan-700 hover:text-cyan-900 rounded-lg border border-cyan-300 transition text-xs font-semibold cursor-pointer shadow-xs ml-2"
          title="Open Data Repository Management"
          aria-label="Open Data Repository"
        >
          <HardDrive className="w-4 h-4 text-cyan-600" />
          <span>Data Repository</span>
        </button>
      </div>

      {/* CENTER: Dataset inspection badge */}
      <div className="flex items-center gap-3">
        <div className="hidden sm:flex items-center gap-2 px-3 py-1.5 bg-slate-100 rounded-lg border border-slate-300 text-xs">
          <span className="text-slate-500">Inspecting:</span>
          <span className="font-medium text-cyan-700 flex items-center gap-1.5">
            <Database className="w-3.5 h-3.5" />
            {inspectedDatasetName}
          </span>
        </div>
      </div>

      {/* RIGHT SIDE: Workspace Selector, Environment Selector & History Utilities */}
      <div className="flex items-center gap-2">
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
          className="hidden md:flex items-center gap-1.5 px-2.5 py-1.5 bg-slate-100 hover:bg-slate-200 text-slate-800 rounded-lg border border-slate-300 transition text-xs font-semibold cursor-pointer"
          title="Switch Data Environment Provider"
        >
          {activeEnvironment?.provider_type === 'SQLITE' ? (
            <Server className="w-3.5 h-3.5 text-emerald-600" />
          ) : (
            <Cpu className="w-3.5 h-3.5 text-cyan-600" />
          )}
          <span className="text-slate-500">Engine:</span>
          <span className="text-cyan-700 font-medium truncate max-w-[120px]">
            {activeEnvironment ? activeEnvironment.name.replace(/\s*Environment\s*/gi, '').trim() : 'Select Engine'}
          </span>
        </button>

        {/* History button */}
        <button
          type="button"
          onClick={onOpenHistory}
          className="inline-flex items-center gap-1.5 px-3 py-1.5 bg-slate-100 hover:bg-slate-200 text-slate-700 hover:text-slate-900 rounded-lg border border-slate-300 transition text-xs font-semibold cursor-pointer"
          title="Open Query Execution History"
        >
          <History className="w-4 h-4 text-cyan-600" />
          <span className="hidden sm:inline">History</span>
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
