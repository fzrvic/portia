import { useState, useMemo, useEffect } from 'react';
import {
  FileUp,
  HardDrive,
  LoaderCircle,
  CheckCircle2,
  Layers,
  Sparkles,
  FolderOpen,
} from 'lucide-react';
import type { DatasetImportJob, GoogleDriveImportJob, KaggleSearchResult, RawAsset, RawFile, Workspace } from '../../services/api';
import { KaggleImportPanel } from '../KaggleImportPanel';
import { GoogleDriveImportPanel } from '../GoogleDriveImportPanel';
import { UrlImportPanel } from '../UrlImportPanel';
import { savedUrlImportJob } from '../../services/urlImportSession';
import { fetchUrlImportCapability } from '../../services/api';
import { RawExplorerTree } from './RawExplorerTree';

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
  // Google Drive handlers
  onGoogleDriveStartJob: (input: {
    fileId: string;
    fileName: string;
    name: string;
    description?: string;
  }) => Promise<GoogleDriveImportJob>;
  onGoogleDriveGetJob: (jobId: string) => Promise<GoogleDriveImportJob>;
  onGoogleDriveCompleted: () => Promise<void>;
  onUrlImportCompleted: (assetId: string, signal: AbortSignal) => Promise<void>;
  activeSubTab?: 'upload' | 'kaggle' | 'google-drive' | 'url' | 'inspect';
  onSubTabChange?: (tab: 'upload' | 'kaggle' | 'google-drive' | 'url' | 'inspect') => void;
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
  onGoogleDriveStartJob,
  onGoogleDriveGetJob,
  onGoogleDriveCompleted,
  onUrlImportCompleted,
  activeSubTab = 'upload',
  onSubTabChange,
}: RawIngestionSectionProps) {
  const [internalSubTab, setInternalSubTab] = useState<'upload' | 'kaggle' | 'google-drive' | 'url' | 'inspect'>('upload');
  const subTab = onSubTabChange ? activeSubTab : internalSubTab;
  const setSubTab = (tab: 'upload' | 'kaggle' | 'google-drive' | 'url' | 'inspect') => {
    if (onSubTabChange) onSubTabChange(tab);
    else setInternalSubTab(tab);
  };

  const [urlAvailability, setUrlAvailability] = useState<{ workspaceId: string; enabled: boolean } | null>(null);
  const urlEnabled = urlAvailability?.workspaceId === workspace.id && urlAvailability.enabled;
  useEffect(() => {
    const controller = new AbortController();
    fetchUrlImportCapability(workspace.id, controller.signal)
      .then((enabled) => {
        if (!controller.signal.aborted) setUrlAvailability({ workspaceId: workspace.id, enabled });
      })
      .catch(() => {});
    return () => controller.abort();
  }, [workspace.id]);

  const [file, setFile] = useState<File | null>(null);
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [isDragging, setIsDragging] = useState(false);
  const [tableCustomNames, setTableCustomNames] = useState<Record<string, string>>({});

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
    // Switch to inspect mode to show uploaded asset
    setSubTab('inspect');
  };

  const selectedAsset = useMemo(
    () => assets.find((a) => a.id === selectedAssetId) || null,
    [assets, selectedAssetId]
  );

  const selectedFileSet = useMemo(() => new Set(selectedFiles), [selectedFiles]);

  return (
    <section className="rounded-xl border border-slate-200 bg-white p-4 sm:p-6 space-y-6 text-slate-900 shadow-xs">
      {/* Section Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 border-b border-slate-200 pb-4">
        <div className="flex items-center gap-3">
          <span className="flex h-7 w-7 items-center justify-center rounded-full bg-cyan-100 text-xs font-bold text-cyan-700 ring-1 ring-cyan-300">
            1
          </span>
          <div>
            <h2 className="text-base font-bold text-slate-900">Import & Explore Raw Files</h2>
            <p className="text-xs text-slate-500">
              Upload local datasets, import from Kaggle, or inspect extracted raw files for <strong className="text-slate-700 font-mono">{workspace.name}</strong>.
            </p>
          </div>
        </div>
      </div>

      {/* Split Pane: Left Tree Sidebar + Right Main Preview Pane */}
      <div className="flex flex-col lg:flex-row gap-6 min-h-[520px]">
        {/* Left Column: Folder Tree Navigation Sidebar */}
        <aside className="w-full lg:w-80 shrink-0 border border-slate-200 rounded-xl bg-slate-50/70 p-3.5 flex flex-col justify-between">
          <RawExplorerTree
            assets={assets}
            selectedAssetId={selectedAssetId}
            files={files}
            selectedFiles={selectedFiles}
            busy={busy}
            onSelectAsset={onSelectAsset}
            onDeleteAsset={onDeleteAsset}
            onToggleFile={onToggleFile}
            subTab={subTab}
            showUrlImport={urlEnabled || subTab === 'url' || Boolean(savedUrlImportJob(workspace.id))}
            onSubTabChange={setSubTab}
          />
        </aside>

        {/* Right Column: Main Content Details Preview & Import Pane */}
        <main className="flex-1 border border-slate-200 rounded-xl bg-white p-5 flex flex-col justify-between space-y-6">
          {/* Sub-tab 1: Upload Form View */}
          {subTab === 'upload' && (
            <div className="space-y-5 my-auto">
              <div className="flex items-center gap-2 border-b border-slate-200 pb-3">
                <FileUp className="h-4 w-4 text-cyan-600" />
                <h3 className="text-sm font-semibold text-slate-900">Upload Local File Asset</h3>
              </div>

              <form onSubmit={handleSubmitUpload} className="space-y-4">
                <div
                  onDragOver={(e) => {
                    e.preventDefault();
                    setIsDragging(true);
                  }}
                  onDragLeave={() => setIsDragging(false)}
                  onDrop={handleFileDrop}
                  className={`relative flex flex-col items-center justify-center rounded-xl border-2 border-dashed p-8 transition text-center ${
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
                          Drag & Drop a file here, or <span className="text-cyan-600 underline">browse</span>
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
                      File Name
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
                      placeholder="e.g. Transactions exported from production"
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
                    Upload to Raw
                  </button>
                </div>
              </form>
            </div>
          )}

          {/* Sub-tab 2: Kaggle Panel View */}
          {subTab === 'kaggle' && (
            <KaggleImportPanel
              onSearch={onKaggleSearch}
              onStart={onKaggleStartJob}
              onGetJob={onKaggleGetJob}
              onCompleted={async () => {
                await onKaggleCompleted();
                setSubTab('inspect');
              }}
            />
          )}

          {/* Sub-tab 2.5: Google Drive Panel View */}
          {subTab === 'google-drive' && (
            <GoogleDriveImportPanel
              onStart={onGoogleDriveStartJob}
              onGetJob={onGoogleDriveGetJob}
              onCompleted={async () => {
                await onGoogleDriveCompleted();
                setSubTab('inspect');
              }}
            />
          )}

          {subTab === 'url' && (
            <UrlImportPanel key={workspace.id} workspaceId={workspace.id} enabled={urlEnabled}
              onCompleted={async (assetId, signal) => {
                await onUrlImportCompleted(assetId, signal);
                if (!signal.aborted) setSubTab('inspect');
              }} />
          )}

          {/* Sub-tab 3: Selected Asset Details & Extracted File Preview Pane */}
          {subTab === 'inspect' && selectedAsset ? (
            <div className="space-y-4 pt-2">
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 border-b border-slate-200 pb-3">
                <div className="flex items-center gap-3">
                  <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-cyan-100 text-cyan-700 ring-1 ring-cyan-300">
                    <FolderOpen className="h-5 w-5" />
                  </div>
                  <div>
                    <div className="flex items-center gap-2">
                      <h3 className="text-sm font-semibold text-slate-900 font-mono">{selectedAsset.name}</h3>
                      <span className="rounded border border-cyan-200 bg-cyan-50 px-1.5 py-0.2 text-[10px] font-mono text-cyan-700 uppercase">
                        {selectedAsset.source_type}
                      </span>
                    </div>
                    <p className="text-xs text-slate-500 mt-0.5">
                      {selectedAsset.description || 'No description provided.'}
                    </p>
                  </div>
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

              {/* Extracted Files Inspector List */}
              <div className="space-y-2">
                <div className="flex items-center justify-between text-xs text-slate-500 px-1">
                  <span className="font-semibold text-slate-700">Extracted Files ({files.length})</span>
                  <span>Set target table names before importing</span>
                </div>

                <div className="divide-y divide-slate-200 rounded-xl border border-slate-200 bg-slate-50/50 overflow-hidden shadow-xs max-h-72 overflow-y-auto">
                  {files.map((raw) => {
                    const isChecked = selectedFileSet.has(raw.id);
                    const customName = tableCustomNames[raw.id] || '';
                    return (
                      <div
                        key={raw.id}
                        className={`flex flex-col sm:flex-row sm:items-center justify-between gap-3 p-3 text-xs transition ${
                          isChecked ? 'bg-cyan-50/80' : 'bg-white hover:bg-slate-50'
                        }`}
                      >
                        <label className="flex items-center gap-3 cursor-pointer min-w-0 flex-1">
                          <input
                            type="checkbox"
                            checked={isChecked}
                            onChange={() => onToggleFile(raw.id)}
                            className="h-4 w-4 rounded accent-cyan-500 focus:ring-cyan-400 cursor-pointer shrink-0"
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

                        {/* Target Lake Table Custom Name Input */}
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
                    <p className="p-6 text-center text-xs text-slate-500">
                      No extracted files found in this asset. Select another asset from the tree sidebar.
                    </p>
                  )}
                </div>
              </div>
            </div>
          ) : subTab === 'inspect' ? (
            <div className="rounded-xl border border-dashed border-slate-300 p-8 text-center bg-slate-50/50 my-auto">
              <HardDrive className="mx-auto h-8 w-8 text-slate-400" />
              <p className="mt-2 text-xs font-semibold text-slate-700">No Asset Selected</p>
              <p className="text-[11px] text-slate-500 mt-0.5">
                Select a file folder from the Directory Tree on the left to inspect files and import.
              </p>
            </div>
          ) : null}

          {/* Sticky Bottom Import Action Bar (Only visible in inspect mode) */}
          {subTab === 'inspect' && (
            <div className="flex items-center justify-between border-t border-slate-200 pt-4 mt-auto">
              <div className="flex items-center gap-2">
                <Sparkles className="h-4 w-4 text-cyan-600" />
                <span className="text-xs text-slate-700 font-mono">
                  {selectedFiles.length} file{selectedFiles.length === 1 ? '' : 's'} selected for Lake import
                </span>
              </div>

              <button
                type="button"
                disabled={selectedFiles.length === 0 || busy === 'lake'}
                onClick={() => onImportToLake(tableCustomNames)}
                className="inline-flex min-h-10 items-center gap-2 rounded-lg bg-violet-600 px-5 text-xs font-semibold text-white transition hover:bg-violet-500 disabled:opacity-50 cursor-pointer shadow-xs"
              >
                {busy === 'lake' ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Layers className="h-4 w-4" />}
                Import Selected to Lake
              </button>
            </div>
          )}
        </main>
      </div>
    </section>
  );
}
