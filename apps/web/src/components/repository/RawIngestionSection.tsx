import { useState, useMemo } from 'react';
import {
  FileUp,
  HardDrive,
  Trash2,
  LoaderCircle,
  Search,
  CloudDownload,
  FileSpreadsheet,
  CheckCircle2,
  ChevronRight,
  Layers,
  Sparkles,
} from 'lucide-react';
import type { DatasetImportJob, KaggleSearchResult, RawAsset, RawFile, Workspace } from '../../services/api';
import { KaggleImportPanel } from '../KaggleImportPanel';

interface RawIngestionSectionProps {
  workspace: Workspace;
  assets: RawAsset[];
  selectedAssetId: string | null;
  files: RawFile[];
  selectedFiles: string[];
  busy: string | null;
  onSelectAsset: (assetId: string) => void;
  onUpload: (file: File, name: string, description: string) => Promise<void>;
  onDeleteAsset: (assetId: string, assetName: string) => void;
  onToggleFile: (fileId: string) => void;
  onSelectAllFiles: () => void;
  onDeselectAllFiles: () => void;
  onImportToLake: (tableCustomNames: Record<string, string>) => Promise<void>;
  // Kaggle handlers
  onKaggleSearch: (title: string) => Promise<KaggleSearchResult[]>;
  onKaggleStartJob: (input: {
    datasetRef: string;
    fileName: string;
    name: string;
    description?: string;
    termsAcknowledged: boolean;
  }) => Promise<DatasetImportJob>;
  onKaggleGetJob: (jobId: string) => Promise<DatasetImportJob>;
  onKaggleCompleted: () => Promise<void>;
  activeSubTab?: 'upload' | 'kaggle';
  onSubTabChange?: (tab: 'upload' | 'kaggle') => void;
}

const formatBytes = (value: number) =>
  value < 1024 * 1024 ? `${Math.ceil(value / 1024)} KB` : `${(value / 1024 / 1024).toFixed(1)} MB`;

export function RawIngestionSection({
  workspace,
  assets,
  selectedAssetId,
  files,
  selectedFiles,
  busy,
  onSelectAsset,
  onUpload,
  onDeleteAsset,
  onToggleFile,
  onSelectAllFiles,
  onDeselectAllFiles,
  onImportToLake,
  onKaggleSearch,
  onKaggleStartJob,
  onKaggleGetJob,
  onKaggleCompleted,
  activeSubTab = 'upload',
  onSubTabChange,
}: RawIngestionSectionProps) {
  const [internalSubTab, setInternalSubTab] = useState<'upload' | 'kaggle'>('upload');
  const subTab = onSubTabChange ? activeSubTab : internalSubTab;
  const setSubTab = (tab: 'upload' | 'kaggle') => {
    if (onSubTabChange) onSubTabChange(tab);
    else setInternalSubTab(tab);
  };

  const [file, setFile] = useState<File | null>(null);
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [isDragging, setIsDragging] = useState(false);
  const [tableCustomNames, setTableCustomNames] = useState<Record<string, string>>({});
  const [searchFilter, setSearchFilter] = useState('');

  const handleFileDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setIsDragging(false);
    if (e.dataTransfer.files && e.dataTransfer.files[0]) {
      const dropped = e.dataTransfer.files[0];
      setFile(dropped);
      if (!name) setName(dropped.name.replace(/\.[^/.]+$/, ''));
    }
  };

  const handleFileSelect = (e: React.ChangeEvent<HTMLInputElement>) => {
    if (e.target.files && e.target.files[0]) {
      const selected = e.target.files[0];
      setFile(selected);
      if (!name) setName(selected.name.replace(/\.[^/.]+$/, ''));
    }
  };

  const handleSubmitUpload = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!file) return;
    await onUpload(file, name.trim() || file.name, description.trim());
    setFile(null);
    setName('');
    setDescription('');
  };

  const filteredAssets = useMemo(() => {
    if (!searchFilter.trim()) return assets;
    const query = searchFilter.toLowerCase();
    return assets.filter(
      (a) => a.name.toLowerCase().includes(query) || (a.description || '').toLowerCase().includes(query) || a.source_type.toLowerCase().includes(query)
    );
  }, [assets, searchFilter]);

  const selectedFileSet = useMemo(() => new Set(selectedFiles), [selectedFiles]);

  const getFormatIcon = (format: string) => {
    switch (format.toUpperCase()) {
      case 'PARQUET':
        return <HardDrive className="h-4 w-4 text-cyan-600" />;
      case 'CSV':
      case 'JSONL':
        return <FileSpreadsheet className="h-4 w-4 text-emerald-600" />;
      case 'SQLITE':
      case 'DB':
        return <Layers className="h-4 w-4 text-violet-600" />;
      default:
        return <HardDrive className="h-4 w-4 text-cyan-600" />;
    }
  };

  return (
    <section className="rounded-xl border border-slate-200 bg-white p-4 sm:p-6 space-y-6 text-slate-900">
      {/* Section Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 border-b border-slate-200 pb-4">
        <div className="flex items-center gap-3">
          <span className="flex h-7 w-7 items-center justify-center rounded-full bg-cyan-100 text-xs font-bold text-cyan-700 ring-1 ring-cyan-300">
            1
          </span>
          <div>
            <h2 className="text-base font-bold text-slate-900 flex items-center gap-2">
              Raw Data Storage & Ingestion
              <span className="rounded bg-cyan-100 px-2 py-0.5 text-[11px] font-mono text-cyan-700 font-medium">Immutable</span>
            </h2>
            <p className="text-xs text-slate-500">
              Upload local CSV, Parquet, SQLite, JSONL, or ZIP archives for <strong className="text-slate-700 font-mono">{workspace.name}</strong>, or search and import directly from Kaggle.
            </p>
          </div>
        </div>

        {/* Sub-tab toggle */}
        <div className="flex items-center rounded-lg border border-slate-200 bg-slate-100 p-1 self-start sm:self-auto">
          <button
            type="button"
            onClick={() => setSubTab('upload')}
            className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-semibold transition cursor-pointer ${
              subTab === 'upload' ? 'bg-cyan-600 text-white shadow-xs' : 'text-slate-600 hover:text-slate-900'
            }`}
          >
            <FileUp className="h-3.5 w-3.5" />
            Local Drag & Drop
          </button>
          <button
            type="button"
            onClick={() => setSubTab('kaggle')}
            className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-semibold transition cursor-pointer ${
              subTab === 'kaggle' ? 'bg-violet-600 text-white shadow-xs' : 'text-slate-600 hover:text-slate-900'
            }`}
          >
            <CloudDownload className="h-3.5 w-3.5" />
            Kaggle Import
          </button>
        </div>
      </div>

      {/* Sub-tab Content 1: Upload Form */}
      {subTab === 'upload' && (
        <form onSubmit={handleSubmitUpload} className="space-y-4">
          <div
            onDragOver={(e) => {
              e.preventDefault();
              setIsDragging(true);
            }}
            onDragLeave={() => setIsDragging(false)}
            onDrop={handleFileDrop}
            className={`relative flex flex-col items-center justify-center rounded-xl border-2 border-dashed p-6 transition text-center ${
              isDragging
                ? 'border-cyan-500 bg-cyan-50 text-cyan-800'
                : file
                ? 'border-emerald-500 bg-emerald-50 text-emerald-800'
                : 'border-slate-300 bg-slate-50 hover:border-slate-400 hover:bg-slate-100 text-slate-600'
            }`}
          >
            <input
              type="file"
              accept=".csv,.jsonl,.ndjson,.parquet,.sqlite,.sqlite3,.db,.zip"
              onChange={handleFileSelect}
              className="absolute inset-0 z-10 opacity-0 cursor-pointer"
            />
            {file ? (
              <div className="flex flex-col items-center gap-2">
                <div className="flex h-12 w-12 items-center justify-center rounded-xl bg-emerald-100 text-emerald-700 ring-1 ring-emerald-300">
                  <CheckCircle2 className="h-6 w-6" />
                </div>
                <div>
                  <p className="text-sm font-semibold text-slate-900 font-mono">{file.name}</p>
                  <p className="text-xs text-emerald-700 font-mono mt-0.5">{formatBytes(file.size)}</p>
                </div>
                <span className="text-[11px] text-slate-500">Click or drag another file to replace</span>
              </div>
            ) : (
              <div className="flex flex-col items-center gap-2">
                <div className="flex h-12 w-12 items-center justify-center rounded-xl bg-cyan-100 text-cyan-700 ring-1 ring-cyan-300">
                  <FileUp className="h-6 w-6" />
                </div>
                <div>
                  <p className="text-sm font-semibold text-slate-800">
                    Drag & Drop your raw data file here, or <span className="text-cyan-600 underline">browse</span>
                  </p>
                  <p className="text-xs text-slate-500 mt-1">
                    Supports <strong className="text-slate-700 font-mono">.csv, .parquet, .jsonl, .sqlite, .db, .zip</strong>
                  </p>
                </div>
              </div>
            )}
          </div>

          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label className="block text-xs font-semibold uppercase tracking-wider text-slate-700">
                Asset Display Name
              </label>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={file?.name || 'e.g. Q3 Sales Report'}
                className="mt-1.5 w-full rounded-lg border border-slate-300 bg-slate-50 px-3.5 py-2 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-cyan-500"
              />
            </div>
            <div>
              <label className="block text-xs font-semibold uppercase tracking-wider text-slate-700">
                Description (Optional)
              </label>
              <input
                type="text"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="e.g. Raw transactions exported from production"
                className="mt-1.5 w-full rounded-lg border border-slate-300 bg-slate-50 px-3.5 py-2 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-cyan-500"
              />
            </div>
          </div>

          <div className="flex justify-end">
            <button
              type="submit"
              disabled={!file || busy === 'upload'}
              className="inline-flex min-h-10 items-center gap-2 rounded-lg bg-cyan-600 px-5 text-xs font-semibold text-white transition hover:bg-cyan-500 disabled:opacity-50 cursor-pointer shadow-xs"
            >
              {busy === 'upload' ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <FileUp className="h-4 w-4" />}
              Store Raw Asset
            </button>
          </div>
        </form>
      )}

      {/* Sub-tab Content 2: Kaggle Panel */}
      {subTab === 'kaggle' && (
        <KaggleImportPanel
          onSearch={onKaggleSearch}
          onStart={onKaggleStartJob}
          onGetJob={onKaggleGetJob}
          onCompleted={onKaggleCompleted}
        />
      )}

      {/* Raw Assets Catalog Header */}
      <div className="space-y-3 pt-4 border-t border-slate-200">
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <HardDrive className="h-4 w-4 text-cyan-600" />
            <h3 className="text-sm font-semibold text-slate-900">Raw Assets Catalog</h3>
            <span className="rounded-full bg-slate-100 px-2 py-0.5 text-xs font-mono text-slate-600 border border-slate-200">
              {filteredAssets.length}
            </span>
          </div>

          {/* Search filter for raw assets */}
          <div className="relative w-full sm:w-64">
            <Search className="pointer-events-none absolute left-2.5 top-2.5 h-3.5 w-3.5 text-slate-400" />
            <input
              type="text"
              value={searchFilter}
              onChange={(e) => setSearchFilter(e.target.value)}
              placeholder="Filter raw assets..."
              className="w-full rounded-md border border-slate-300 bg-white py-1.5 pl-8 pr-3 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-1 focus:ring-cyan-500"
            />
          </div>
        </div>

        {/* Raw Asset Cards Grid */}
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
          {filteredAssets.map((asset) => {
            const isSelected = selectedAssetId === asset.id;
            return (
              <article
                key={asset.id}
                className={`flex flex-col justify-between rounded-xl border p-4 transition ${
                  isSelected
                    ? 'border-cyan-400 bg-cyan-50/50 shadow-md shadow-cyan-500/5 ring-1 ring-cyan-300'
                    : 'border-slate-200 bg-white hover:border-slate-300 hover:bg-slate-50'
                }`}
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2.5 min-w-0">
                      <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-slate-100 text-slate-700">
                        {getFormatIcon(asset.source_type)}
                      </div>
                      <div className="min-w-0">
                        <h4 className="font-semibold text-xs text-slate-900 truncate">{asset.name}</h4>
                        <span className="inline-block rounded border border-slate-200 bg-slate-100 px-1.5 py-0.2 text-[10px] font-mono text-slate-600 uppercase mt-0.5">
                          {asset.source_type}
                        </span>
                      </div>
                    </div>
                  </div>

                  <p className="mt-2.5 text-xs text-slate-500 line-clamp-2">
                    {asset.description || 'No description provided.'}
                  </p>
                </div>

                <div className="mt-4 flex items-center justify-between border-t border-slate-200 pt-3 text-xs">
                  <button
                    type="button"
                    onClick={() => onSelectAsset(asset.id)}
                    className={`inline-flex items-center gap-1 font-semibold transition cursor-pointer ${
                      isSelected ? 'text-cyan-700' : 'text-slate-600 hover:text-cyan-600'
                    }`}
                  >
                    <span>{isSelected ? 'Extracted Files Active' : 'Inspect Extracted Files'}</span>
                    <ChevronRight className={`h-3.5 w-3.5 transition-transform ${isSelected ? 'rotate-90 text-cyan-600' : ''}`} />
                  </button>

                  <button
                    type="button"
                    aria-label={`Delete ${asset.name}`}
                    disabled={busy !== null}
                    onClick={() => onDeleteAsset(asset.id, asset.name)}
                    className="rounded p-1 text-slate-400 hover:bg-rose-100 hover:text-rose-600 transition disabled:opacity-50 cursor-pointer"
                    title="Delete Raw Asset"
                  >
                    <Trash2 className="h-4 w-4" />
                  </button>
                </div>
              </article>
            );
          })}

          {filteredAssets.length === 0 && (
            <div className="col-span-full rounded-xl border border-dashed border-slate-300 p-8 text-center bg-slate-50">
              <HardDrive className="mx-auto h-8 w-8 text-slate-400" />
              <p className="mt-2 text-xs text-slate-600">No raw assets match your search.</p>
              <p className="text-[11px] text-slate-500 mt-0.5">Upload a file or import from Kaggle above to get started.</p>
            </div>
          )}
        </div>
      </div>

      {/* Extracted Files Inspector Drawer/Panel for Selected Asset */}
      {selectedAssetId && (
        <div className="rounded-xl border border-cyan-300 bg-cyan-50/40 p-4 sm:p-5 space-y-4 animate-fade-in">
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 border-b border-cyan-200 pb-3">
            <div>
              <div className="flex items-center gap-2">
                <Sparkles className="h-4 w-4 text-cyan-600" />
                <h3 className="text-sm font-semibold text-slate-900">
                  Extracted Files Inspector & DuckLake Staging Options
                </h3>
              </div>
              <p className="text-xs text-slate-600 mt-0.5">
                Select extracted files to convert into DuckLake staging tables. You can customize target table names below.
              </p>
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={onSelectAllFiles}
                className="rounded border border-slate-300 bg-white px-2.5 py-1 text-xs text-slate-700 hover:bg-slate-100 transition cursor-pointer"
              >
                Select All
              </button>
              <button
                type="button"
                onClick={onDeselectAllFiles}
                className="rounded border border-slate-300 bg-white px-2.5 py-1 text-xs text-slate-600 hover:bg-slate-100 transition cursor-pointer"
              >
                Deselect All
              </button>
            </div>
          </div>

          <div className="divide-y divide-slate-200 rounded-xl border border-slate-200 bg-white overflow-hidden shadow-xs">
            {files.map((raw) => {
              const isChecked = selectedFileSet.has(raw.id);
              const customName = tableCustomNames[raw.id] || '';
              return (
                <div
                  key={raw.id}
                  className={`flex flex-col sm:flex-row sm:items-center justify-between gap-3 p-3 text-xs transition ${
                    isChecked ? 'bg-cyan-50' : 'hover:bg-slate-50'
                  }`}
                >
                  <label className="flex items-center gap-3 cursor-pointer min-w-0 flex-1">
                    <input
                      type="checkbox"
                      checked={isChecked}
                      onChange={() => onToggleFile(raw.id)}
                      className="h-4 w-4 rounded accent-cyan-500 focus:ring-cyan-400 cursor-pointer"
                    />
                    <div className="min-w-0 flex-1">
                      <p className="font-mono text-slate-900 truncate">{raw.relative_path}</p>
                      <div className="flex items-center gap-2 mt-0.5">
                        <span className="rounded border border-violet-200 bg-violet-50 px-1.5 py-0.2 text-[10px] text-violet-700 font-mono">
                          {raw.format}
                        </span>
                        <span className="text-[11px] text-slate-500 font-mono">{formatBytes(raw.size_bytes)}</span>
                      </div>
                    </div>
                  </label>

                  {/* Target DuckLake Table Custom Name Input */}
                  <div className="flex items-center gap-2 self-end sm:self-auto w-full sm:w-auto">
                    <span className="text-[11px] text-slate-500 whitespace-nowrap hidden sm:inline">Target Table:</span>
                    <input
                      type="text"
                      value={customName}
                      onChange={(e) => setTableCustomNames((prev) => ({ ...prev, [raw.id]: e.target.value }))}
                      placeholder={raw.relative_path.split('/').pop()?.replace(/\.[^/.]+$/, '').toLowerCase().replace(/[^a-z0-9_]/g, '_') || 'table_name'}
                      className="w-full sm:w-48 rounded border border-slate-300 bg-white px-2.5 py-1 text-xs font-mono text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-1 focus:ring-cyan-500"
                    />
                  </div>
                </div>
              );
            })}

            {files.length === 0 && (
              <p className="p-4 text-center text-xs text-slate-500">
                No supported raw files were found in this asset.
              </p>
            )}
          </div>

          <div className="flex items-center justify-between border-t border-cyan-200 pt-3">
            <span className="text-xs text-slate-600 font-mono">
              {selectedFiles.length} file{selectedFiles.length === 1 ? '' : 's'} selected for lake staging
            </span>

            <button
              type="button"
              disabled={selectedFiles.length === 0 || busy === 'lake'}
              onClick={() => onImportToLake(tableCustomNames)}
              className="inline-flex min-h-10 items-center gap-2 rounded-lg bg-violet-600 px-5 text-xs font-semibold text-white transition hover:bg-violet-500 disabled:opacity-50 cursor-pointer shadow-xs"
            >
              {busy === 'lake' ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Layers className="h-4 w-4" />}
              Import Selected to DuckLake Staging ({selectedFiles.length})
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
