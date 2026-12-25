import { useState } from 'react';
import {
  Folder,
  FolderOpen,
  FileSpreadsheet,
  HardDrive,
  Layers,
  ChevronRight,
  ChevronDown,
  Trash2,
  Search,
  FileUp,
  CloudDownload,
  FolderOpen as InspectIcon,
  Cloud,
} from 'lucide-react';
import type { RawAsset, RawFile } from '../../services/api';

interface RawExplorerTreeProps {
  assets: RawAsset[];
  selectedAssetId: string | null;
  files: RawFile[];
  selectedFiles: string[];
  busy: string | null;
  onSelectAsset: (assetId: string) => void;
  onDeleteAsset: (assetId: string, name: string) => void;
  onToggleFile: (fileId: string) => void;
  showUrlImport?: boolean;
  subTab: 'upload' | 'kaggle' | 'google-drive' | 'url' | 'inspect';
  onSubTabChange: (tab: 'upload' | 'kaggle' | 'google-drive' | 'url' | 'inspect') => void;
}

export function RawExplorerTree({
  assets,
  selectedAssetId,
  files,
  selectedFiles,
  busy,
  onSelectAsset,
  onDeleteAsset,
  onToggleFile,
  subTab,
  showUrlImport,
  onSubTabChange,
}: RawExplorerTreeProps) {
  const [searchQuery, setSearchQuery] = useState('');
  const [collapsedAssets, setCollapsedAssets] = useState<Record<string, boolean>>({});

  const toggleAssetCollapse = (assetId: string, e: React.MouseEvent) => {
    e.stopPropagation();
    setCollapsedAssets((prev) => ({ ...prev, [assetId]: !prev[assetId] }));
  };

  const handleAssetClick = (assetId: string) => {
    onSelectAsset(assetId);
    onSubTabChange('inspect');
  };

  const filteredAssets = assets.filter((asset) => {
    if (!searchQuery.trim()) return true;
    const q = searchQuery.toLowerCase();
    return (
      asset.name.toLowerCase().includes(q) ||
      asset.source_type.toLowerCase().includes(q) ||
      (asset.description || '').toLowerCase().includes(q)
    );
  });

  const getFormatIcon = (format: string) => {
    switch (format.toUpperCase()) {
      case 'PARQUET':
        return <HardDrive className="h-3.5 w-3.5 text-cyan-600 shrink-0" />;
      case 'CSV':
      case 'JSONL':
        return <FileSpreadsheet className="h-3.5 w-3.5 text-emerald-600 shrink-0" />;
      case 'SQLITE':
      case 'DB':
        return <Layers className="h-3.5 w-3.5 text-violet-600 shrink-0" />;
      default:
        return <HardDrive className="h-3.5 w-3.5 text-cyan-600 shrink-0" />;
    }
  };

  const isImportFocusMode = subTab === 'upload' || subTab === 'kaggle' || subTab === 'google-drive' || subTab === 'url';

  return (
    <div className="flex flex-col h-full space-y-3">
      {/* Explorer Action Mode Buttons */}
      <div className="flex flex-wrap items-center rounded-lg border border-slate-200 bg-slate-100 p-1 gap-0.5">
        <button
          type="button"
          onClick={() => onSubTabChange('upload')}
          className={`flex-1 inline-flex items-center justify-center gap-1 rounded-md px-2 py-1.5 text-xs font-semibold transition cursor-pointer ${
            subTab === 'upload' ? 'bg-cyan-600 text-white shadow-xs' : 'text-slate-600 hover:text-slate-900'
          }`}
        >
          <FileUp className="h-3.5 w-3.5" />
          Upload
        </button>
        <button
          type="button"
          onClick={() => onSubTabChange('kaggle')}
          className={`flex-1 inline-flex items-center justify-center gap-1 rounded-md px-2 py-1.5 text-xs font-semibold transition cursor-pointer ${
            subTab === 'kaggle' ? 'bg-violet-600 text-white shadow-xs' : 'text-slate-600 hover:text-slate-900'
          }`}
        >
          <CloudDownload className="h-3.5 w-3.5" />
          Kaggle
        </button>
        <button
          type="button"
          onClick={() => onSubTabChange('google-drive')}
          className={`flex-1 inline-flex items-center justify-center gap-1 rounded-md px-2 py-1.5 text-xs font-semibold transition cursor-pointer ${
            subTab === 'google-drive' ? 'bg-indigo-600 text-white shadow-xs' : 'text-slate-600 hover:text-slate-900'
          }`}
        >
          <Cloud className="h-3.5 w-3.5" />
          Drive
        </button>
        {showUrlImport && (
          <button type="button" onClick={() => onSubTabChange('url')}
            aria-pressed={subTab === 'url'}
            className={`flex-1 rounded-md px-2 py-1.5 text-xs font-semibold ${subTab === 'url' ? 'bg-cyan-600 text-white' : 'text-slate-600 hover:text-slate-900'}`}>
            URL
          </button>
        )}
        <button
          type="button"
          onClick={() => onSubTabChange('inspect')}
          className={`flex-1 inline-flex items-center justify-center gap-1 rounded-md px-2 py-1.5 text-xs font-semibold transition cursor-pointer ${
            subTab === 'inspect' ? 'bg-slate-800 text-white shadow-xs' : 'text-slate-600 hover:text-slate-900'
          }`}
        >
          <InspectIcon className="h-3.5 w-3.5" />
          Files
        </button>
      </div>

      {/* Explorer Search Filter */}
      <div className="relative">
        <Search className="pointer-events-none absolute left-2.5 top-2.5 h-3.5 w-3.5 text-slate-400" />
        <input
          type="text"
          value={searchQuery}
          onChange={(e) => setSearchQuery(e.target.value)}
          placeholder="Search raw files..."
          className="w-full rounded-md border border-slate-300 bg-white py-1.5 pl-8 pr-3 text-xs text-slate-900 placeholder:text-slate-400 focus:outline-none focus:ring-1 focus:ring-cyan-500"
        />
      </div>

      {/* Directory Folder Tree */}
      <div className="flex-1 overflow-y-auto space-y-1 pr-1 max-h-[500px]">
        <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wider text-slate-500 px-2 py-1">
          <span>Directory Tree</span>
          <span className="font-mono text-[10px] bg-slate-200 text-slate-700 px-1.5 py-0.2 rounded-full">
            {filteredAssets.length}
          </span>
        </div>

        {filteredAssets.map((asset) => {
          const isSelected = selectedAssetId === asset.id;
          const isCollapsed = !!collapsedAssets[asset.id];
          const isSelectedAssetFiles = isSelected ? files : [];

          return (
            <div key={asset.id} className="space-y-0.5">
              {/* Parent Asset Folder Item */}
              <div
                onClick={() => handleAssetClick(asset.id)}
                className={`group flex items-center justify-between gap-1.5 rounded-lg px-2 py-1.5 text-xs font-medium transition cursor-pointer ${
                  isSelected && subTab === 'inspect'
                    ? 'bg-cyan-100/80 text-cyan-950 font-semibold ring-1 ring-cyan-300'
                    : 'text-slate-700 hover:bg-slate-200/60 hover:text-slate-900'
                }`}
              >
                <div className="flex items-center gap-1.5 min-w-0 flex-1">
                  <button
                    type="button"
                    onClick={(e) => toggleAssetCollapse(asset.id, e)}
                    className="p-0.5 text-slate-400 hover:text-slate-700 transition"
                  >
                    {isCollapsed ? (
                      <ChevronRight className="h-3.5 w-3.5" />
                    ) : (
                      <ChevronDown className="h-3.5 w-3.5" />
                    )}
                  </button>
                  {isCollapsed ? (
                    <Folder className="h-4 w-4 text-amber-500 shrink-0" />
                  ) : (
                    <FolderOpen className="h-4 w-4 text-amber-500 shrink-0" />
                  )}
                  <span className="truncate font-mono text-xs">{asset.name}</span>
                </div>

                <div className="flex items-center gap-1 shrink-0">
                  <span className="text-[10px] font-mono uppercase bg-slate-200 text-slate-600 px-1.5 py-0.2 rounded">
                    {asset.source_type}
                  </span>
                  <button
                    type="button"
                    aria-label={`Delete ${asset.name}`}
                    disabled={busy !== null}
                    onClick={(e) => {
                      e.stopPropagation();
                      onDeleteAsset(asset.id, asset.name);
                    }}
                    className="opacity-0 group-hover:opacity-100 p-1 text-slate-400 hover:bg-rose-100 hover:text-rose-600 rounded transition cursor-pointer"
                    title="Delete Asset"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>

              {/* Child Files under Asset Folder (Hidden during Upload & Kaggle import focus modes) */}
              {!isImportFocusMode && !isCollapsed && isSelected && isSelectedAssetFiles.length > 0 && (
                <div className="pl-5 space-y-0.5 border-l-2 border-slate-200 ml-3 py-1">
                  {isSelectedAssetFiles.map((file) => {
                    const isFileChecked = selectedFiles.includes(file.id);
                    return (
                      <div
                        key={file.id}
                        onClick={() => onToggleFile(file.id)}
                        className={`flex items-center justify-between gap-1.5 rounded-md px-2 py-1 text-[11px] font-mono transition cursor-pointer ${
                          isFileChecked
                            ? 'bg-cyan-50 text-cyan-900 font-semibold'
                            : 'text-slate-600 hover:bg-slate-100 hover:text-slate-900'
                        }`}
                      >
                        <div className="flex items-center gap-1.5 min-w-0 flex-1">
                          {getFormatIcon(file.format)}
                          <span className="truncate">{file.relative_path}</span>
                        </div>
                        <input
                          type="checkbox"
                          checked={isFileChecked}
                          onChange={() => {}}
                          className="h-3.5 w-3.5 rounded accent-cyan-600 focus:ring-cyan-400 cursor-pointer shrink-0"
                        />
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          );
        })}

        {filteredAssets.length === 0 && (
          <div className="p-4 text-center text-xs text-slate-500 bg-white rounded-lg border border-dashed border-slate-300">
            No raw files found.
          </div>
        )}
      </div>
    </div>
  );
}
