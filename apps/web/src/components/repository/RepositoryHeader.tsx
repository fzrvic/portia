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
      <header className="flex flex-col gap-4 border-b border-slate-200 pb-5 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-center gap-3.5">
          <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-cyan-50 text-cyan-600 ring-1 ring-cyan-200 shadow-md shadow-cyan-500/10">
            <Layers3 className="h-6 w-6" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <span className="text-xs font-semibold uppercase tracking-wider text-cyan-700 font-mono">
                {workspace.name}
              </span>
              <span className="h-1 w-1 rounded-full bg-slate-400" />
              <span className="text-xs text-slate-500 font-mono">ELT/ETL Repository</span>
            </div>
            <h1 className="mt-0.5 text-2xl font-bold tracking-tight text-slate-900">Data Repository Management</h1>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onRefresh}
            disabled={isRefreshing}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100 hover:text-slate-900 transition disabled:opacity-50 cursor-pointer"
            title="Refresh repository assets and lake state"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${isRefreshing ? 'animate-spin text-cyan-600' : 'text-slate-400'}`} />
            Refresh
          </button>
          <button
            type="button"
            onClick={onBack}
            className="inline-flex min-h-10 items-center justify-center gap-2 rounded-lg border border-slate-300 bg-white px-4 text-xs font-semibold text-slate-800 transition hover:bg-slate-100 cursor-pointer"
          >
            <ArrowLeft className="h-4 w-4" /> Back to Workbench
          </button>
        </div>
      </header>

      {/* Repository Telemetry Overview Grid */}
      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        {/* Metric 1: Raw Assets */}
        <div className="rounded-xl border border-slate-200 bg-white p-4 transition hover:border-cyan-400 shadow-xs">
          <div className="flex items-center justify-between text-slate-500">
            <span className="text-xs font-medium uppercase tracking-wider">Raw Storage</span>
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-cyan-50 text-cyan-600">
              <HardDrive className="h-3.5 w-3.5" />
            </div>
          </div>
          <div className="mt-2 flex items-baseline justify-between">
            <span className="text-2xl font-bold text-slate-900 font-mono">{rawAssets.length}</span>
            <span className="text-xs font-medium text-cyan-700 font-mono">Immutable Assets</span>
          </div>
          <p className="mt-1 text-[11px] text-slate-500 truncate">CSV, Parquet, SQLite & ZIP archives</p>
        </div>

        {/* Metric 2: DuckLake Tables */}
        <div className="rounded-xl border border-slate-200 bg-white p-4 transition hover:border-violet-400 shadow-xs">
          <div className="flex items-center justify-between text-slate-500">
            <span className="text-xs font-medium uppercase tracking-wider">DuckLake Staging</span>
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-violet-50 text-violet-600">
              <Layers className="h-3.5 w-3.5" />
            </div>
          </div>
          <div className="mt-2 flex items-baseline justify-between">
            <span className="text-2xl font-bold text-slate-900 font-mono">{lakeTables.length}</span>
            <span className="text-xs font-medium text-violet-700 font-mono">{totalLakeRows.toLocaleString()} rows</span>
          </div>
          <p className="mt-1 text-[11px] text-slate-500 truncate">Parquet-backed query staging tables</p>
        </div>

        {/* Metric 3: Warehouse Datasets */}
        <div className="rounded-xl border border-slate-200 bg-white p-4 transition hover:border-emerald-400 shadow-xs">
          <div className="flex items-center justify-between text-slate-500">
            <span className="text-xs font-medium uppercase tracking-wider">Warehouse Datasets</span>
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-emerald-50 text-emerald-600">
              <Database className="h-3.5 w-3.5" />
            </div>
          </div>
          <div className="mt-2 flex items-baseline justify-between">
            <span className="text-2xl font-bold text-slate-900 font-mono">{warehouseDatasets.length}</span>
            <span className="text-xs font-medium text-emerald-700 font-mono">Reusable Serving</span>
          </div>
          <p className="mt-1 text-[11px] text-slate-500 truncate">Pre-configured analytical database bundles</p>
        </div>

        {/* Metric 4: Active Remote Target Environment */}
        <div className="rounded-xl border border-slate-200 bg-white p-4 transition hover:border-amber-400 shadow-xs">
          <div className="flex items-center justify-between text-slate-500">
            <span className="text-xs font-medium uppercase tracking-wider">Target Environment</span>
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-amber-50 text-amber-600">
              <Server className="h-3.5 w-3.5" />
            </div>
          </div>
          <div className="mt-2 flex items-baseline justify-between">
            <span className="text-sm font-semibold text-slate-900 truncate max-w-[140px]">
              {activeEnvironment ? activeEnvironment.name : 'None Selected'}
            </span>
            {activeEnvironment && (
              <span className="text-[10px] font-bold font-mono px-1.5 py-0.5 rounded border border-amber-300 bg-amber-50 text-amber-800">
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
      <nav className="flex flex-wrap items-center gap-1.5 border-b border-slate-200 pb-3" aria-label="Pipeline Navigation">
        <button
          type="button"
          onClick={() => onTabChange('all')}
          className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold transition cursor-pointer ${
            activeTab === 'all'
              ? 'bg-cyan-100 text-cyan-800 border border-cyan-300'
              : 'text-slate-600 hover:bg-slate-200/60 hover:text-slate-900'
          }`}
        >
          <Sparkles className="h-3.5 w-3.5 text-cyan-600" />
          Full Pipeline View
        </button>
        <button
          type="button"
          onClick={() => onTabChange('raw')}
          className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold transition cursor-pointer ${
            activeTab === 'raw'
              ? 'bg-cyan-100 text-cyan-800 border border-cyan-300'
              : 'text-slate-600 hover:bg-slate-200/60 hover:text-slate-900'
          }`}
        >
          <HardDrive className="h-3.5 w-3.5 text-cyan-600" />
          1. Raw Uploads ({rawAssets.length})
        </button>
        <button
          type="button"
          onClick={() => onTabChange('kaggle')}
          className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold transition cursor-pointer ${
            activeTab === 'kaggle'
              ? 'bg-violet-100 text-violet-800 border border-violet-300'
              : 'text-slate-600 hover:bg-slate-200/60 hover:text-slate-900'
          }`}
        >
          <Cpu className="h-3.5 w-3.5 text-violet-600" />
          Kaggle Cloud Import
        </button>
        <button
          type="button"
          onClick={() => onTabChange('lake')}
          className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold transition cursor-pointer ${
            activeTab === 'lake'
              ? 'bg-violet-100 text-violet-800 border border-violet-300'
              : 'text-slate-600 hover:bg-slate-200/60 hover:text-slate-900'
          }`}
        >
          <Layers className="h-3.5 w-3.5 text-violet-600" />
          2. DuckLake Imports ({lakeTables.length})
        </button>
        <button
          type="button"
          onClick={() => onTabChange('warehouse')}
          className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold transition cursor-pointer ${
            activeTab === 'warehouse'
              ? 'bg-emerald-100 text-emerald-800 border border-emerald-300'
              : 'text-slate-600 hover:bg-slate-200/60 hover:text-slate-900'
          }`}
        >
          <Database className="h-3.5 w-3.5 text-emerald-600" />
          3. Warehouse Datasets ({warehouseDatasets.length})
        </button>
      </nav>
    </div>
  );
}
