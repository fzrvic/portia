import { ArrowLeft, Layers3, Database, HardDrive, Server, Sparkles, RefreshCw, Layers, Cpu } from 'lucide-react';
import type { DataEnvironment, LakeTable, RawAsset, WarehouseDataset, Workspace } from '../../services/api';

interface RepositoryHeaderProps {
  workspace: Workspace;
  activeEnvironment: DataEnvironment | null;
  rawAssets: RawAsset[];
  lakeTables: LakeTable[];
  warehouseDatasets: WarehouseDataset[];
  activeTab: 'all' | 'raw' | 'kaggle' | 'lake' | 'warehouse';
  onTabChange: (tab: 'all' | 'raw' | 'kaggle' | 'lake' | 'warehouse') => void;
  onBack: () => void;
  onRefresh: () => void;
  isRefreshing?: boolean;
}

export function RepositoryHeader({
  workspace,
  activeEnvironment,
  rawAssets,
  lakeTables,
  warehouseDatasets,
  activeTab,
  onTabChange,
  onBack,
  onRefresh,
  isRefreshing = false,
}: RepositoryHeaderProps) {
  const totalLakeRows = lakeTables.reduce((sum, t) => sum + t.row_count, 0);

  return (
    <div className="space-y-6">
      {/* Top Banner Header */}
      <header className="flex flex-col gap-4 border-b border-slate-800/80 pb-5 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-center gap-3.5">
          <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-cyan-500/10 text-cyan-400 ring-1 ring-cyan-500/30 shadow-lg shadow-cyan-500/5">
            <Layers3 className="h-6 w-6" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <span className="text-xs font-semibold uppercase tracking-wider text-cyan-400 font-mono">
                {workspace.name}
              </span>
              <span className="h-1 w-1 rounded-full bg-slate-600" />
              <span className="text-xs text-slate-400 font-mono">ELT/ETL Repository</span>
            </div>
            <h1 className="mt-0.5 text-2xl font-bold tracking-tight text-slate-100">Data Repository Management</h1>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onRefresh}
            disabled={isRefreshing}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-800 bg-slate-900/80 px-3 py-2 text-xs font-medium text-slate-300 hover:bg-slate-800 hover:text-slate-100 transition focus-visible:outline-2 focus-visible:outline-cyan-400 disabled:opacity-50"
            title="Refresh repository assets and lake state"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${isRefreshing ? 'animate-spin text-cyan-400' : 'text-slate-400'}`} />
            Refresh
          </button>
          <button
            type="button"
            onClick={onBack}
            className="inline-flex min-h-10 items-center justify-center gap-2 rounded-lg border border-slate-700 bg-slate-900 px-4 text-xs font-semibold text-slate-200 transition hover:bg-slate-800 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400"
          >
            <ArrowLeft className="h-4 w-4" /> Back to Workbench
          </button>
        </div>
      </header>

      {/* Repository Telemetry Overview Grid */}
      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        {/* Metric 1: Raw Assets */}
        <div className="rounded-xl border border-slate-800/80 bg-slate-900/40 p-4 transition hover:border-cyan-500/30">
          <div className="flex items-center justify-between text-slate-400">
            <span className="text-xs font-medium uppercase tracking-wider text-slate-400">Raw Storage</span>
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-cyan-500/10 text-cyan-400">
              <HardDrive className="h-3.5 w-3.5" />
            </div>
          </div>
          <div className="mt-2 flex items-baseline justify-between">
            <span className="text-2xl font-bold text-slate-100 font-mono">{rawAssets.length}</span>
            <span className="text-xs font-medium text-cyan-400/90 font-mono">Immutable Assets</span>
          </div>
          <p className="mt-1 text-[11px] text-slate-500 truncate">CSV, Parquet, SQLite & ZIP archives</p>
        </div>

        {/* Metric 2: DuckLake Tables */}
        <div className="rounded-xl border border-slate-800/80 bg-slate-900/40 p-4 transition hover:border-violet-500/30">
          <div className="flex items-center justify-between text-slate-400">
            <span className="text-xs font-medium uppercase tracking-wider text-slate-400">DuckLake Staging</span>
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-violet-500/10 text-violet-400">
              <Layers className="h-3.5 w-3.5" />
            </div>
          </div>
          <div className="mt-2 flex items-baseline justify-between">
            <span className="text-2xl font-bold text-slate-100 font-mono">{lakeTables.length}</span>
            <span className="text-xs font-medium text-violet-300 font-mono">{totalLakeRows.toLocaleString()} rows</span>
          </div>
          <p className="mt-1 text-[11px] text-slate-500 truncate">Parquet-backed query staging tables</p>
        </div>

        {/* Metric 3: Warehouse Datasets */}
        <div className="rounded-xl border border-slate-800/80 bg-slate-900/40 p-4 transition hover:border-emerald-500/30">
          <div className="flex items-center justify-between text-slate-400">
            <span className="text-xs font-medium uppercase tracking-wider text-slate-400">Warehouse Datasets</span>
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-emerald-500/10 text-emerald-400">
              <Database className="h-3.5 w-3.5" />
            </div>
          </div>
          <div className="mt-2 flex items-baseline justify-between">
            <span className="text-2xl font-bold text-slate-100 font-mono">{warehouseDatasets.length}</span>
            <span className="text-xs font-medium text-emerald-400/90 font-mono">Reusable Serving</span>
          </div>
          <p className="mt-1 text-[11px] text-slate-500 truncate">Pre-configured analytical database bundles</p>
        </div>

        {/* Metric 4: Active Remote Target Environment */}
        <div className="rounded-xl border border-slate-800/80 bg-slate-900/40 p-4 transition hover:border-amber-500/30">
          <div className="flex items-center justify-between text-slate-400">
            <span className="text-xs font-medium uppercase tracking-wider text-slate-400">Target Environment</span>
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-amber-500/10 text-amber-400">
              <Server className="h-3.5 w-3.5" />
            </div>
          </div>
          <div className="mt-2 flex items-baseline justify-between">
            <span className="text-sm font-semibold text-slate-200 truncate max-w-[140px]">
              {activeEnvironment ? activeEnvironment.name : 'None Selected'}
            </span>
            {activeEnvironment && (
              <span className="text-[10px] font-bold font-mono px-1.5 py-0.5 rounded border border-amber-500/30 bg-amber-950/30 text-amber-300">
                {activeEnvironment.provider_type}
              </span>
            )}
          </div>
          <p className="mt-1 text-[11px] text-slate-500 truncate">
            {activeEnvironment ? `Target for dataset loading` : 'Select environment in navbar before loading'}
          </p>
        </div>
      </div>

      {/* Interactive Pipeline Navigation Bar */}
      <nav className="flex flex-wrap items-center gap-1.5 border-b border-slate-800/80 pb-3" aria-label="Pipeline Navigation">
        <button
          type="button"
          onClick={() => onTabChange('all')}
          className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold transition ${
            activeTab === 'all'
              ? 'bg-cyan-500/15 text-cyan-300 border border-cyan-500/40'
              : 'text-slate-400 hover:bg-slate-900 hover:text-slate-200'
          }`}
        >
          <Sparkles className="h-3.5 w-3.5" />
          Full Pipeline View
        </button>
        <button
          type="button"
          onClick={() => onTabChange('raw')}
          className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold transition ${
            activeTab === 'raw'
              ? 'bg-cyan-500/15 text-cyan-300 border border-cyan-500/40'
              : 'text-slate-400 hover:bg-slate-900 hover:text-slate-200'
          }`}
        >
          <HardDrive className="h-3.5 w-3.5 text-cyan-400" />
          1. Raw Uploads ({rawAssets.length})
        </button>
        <button
          type="button"
          onClick={() => onTabChange('kaggle')}
          className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold transition ${
            activeTab === 'kaggle'
              ? 'bg-violet-500/15 text-violet-300 border border-violet-500/40'
              : 'text-slate-400 hover:bg-slate-900 hover:text-slate-200'
          }`}
        >
          <Cpu className="h-3.5 w-3.5 text-violet-400" />
          Kaggle Cloud Import
        </button>
        <button
          type="button"
          onClick={() => onTabChange('lake')}
          className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold transition ${
            activeTab === 'lake'
              ? 'bg-violet-500/15 text-violet-300 border border-violet-500/40'
              : 'text-slate-400 hover:bg-slate-900 hover:text-slate-200'
          }`}
        >
          <Layers className="h-3.5 w-3.5 text-violet-400" />
          2. DuckLake Imports ({lakeTables.length})
        </button>
        <button
          type="button"
          onClick={() => onTabChange('warehouse')}
          className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold transition ${
            activeTab === 'warehouse'
              ? 'bg-emerald-500/15 text-emerald-300 border border-emerald-500/40'
              : 'text-slate-400 hover:bg-slate-900 hover:text-slate-200'
          }`}
        >
          <Database className="h-3.5 w-3.5 text-emerald-400" />
          3. Warehouse Datasets ({warehouseDatasets.length})
        </button>
      </nav>
    </div>
  );
}
