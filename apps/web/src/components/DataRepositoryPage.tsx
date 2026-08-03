import { useCallback, useEffect, useState } from 'react';
import { AlertCircle, CheckCircle2, X } from 'lucide-react';
import type { DataEnvironment, DatasetImportJob, KaggleSearchResult, LakeTable, RawAsset, RawFile, WarehouseDataset, Workspace } from '../services/api';
import {
  createKaggleImportJob,
  createWarehouseDataset,
  deleteLakeTable,
  deleteRawAsset,
  deleteWarehouseDataset,
  fetchKaggleImportJob,
  fetchLakeTables,
  fetchRawAssets,
  fetchRawFiles,
  fetchWarehouseDatasets,
  importLakeFiles,
  searchKaggleDatasets,
  uploadRawAsset,
} from '../services/api';

import { RepositoryHeader } from './repository/RepositoryHeader';
import { RawIngestionSection } from './repository/RawIngestionSection';
import { LakeStagingSection } from './repository/LakeStagingSection';
import { WarehouseDatasetSection } from './repository/WarehouseDatasetSection';
import { ConfirmDialog } from './repository/ConfirmDialog';
import { KaggleImportPanel } from './KaggleImportPanel';

interface Props {
  workspace: Workspace;
  activeEnvironment: DataEnvironment | null;
  onBack: () => void;
}

export function DataRepositoryPage({ workspace, activeEnvironment, onBack }: Props) {
  const [assets, setAssets] = useState<RawAsset[]>([]);
  const [files, setFiles] = useState<RawFile[]>([]);
  const [lakeTables, setLakeTables] = useState<LakeTable[]>([]);
  const [warehouseDatasets, setWarehouseDatasets] = useState<WarehouseDataset[]>([]);

  // Selections
  const [selectedAsset, setSelectedAsset] = useState<string | null>(null);
  const [selectedFiles, setSelectedFiles] = useState<string[]>([]);

  // Navigation tab
  const [activeTab, setActiveTab] = useState<'all' | 'raw' | 'kaggle' | 'lake' | 'warehouse'>('all');

  // UI Modals & Popups
  const [confirmDialog, setConfirmDialog] = useState<{
    isOpen: boolean;
    title: string;
    message: string;
    action: () => Promise<void>;
    confirmLabel?: string;
  }>({ isOpen: false, title: '', message: '', action: async () => {} });

  // Async States
  const [busy, setBusy] = useState<string | null>(null);
  const [isRefreshing, setIsRefreshing] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setIsRefreshing(true);
    try {
      const [raw, lake, warehouse] = await Promise.all([
        fetchRawAssets(workspace.id),
        fetchLakeTables(workspace.id),
        fetchWarehouseDatasets(workspace.id),
      ]);
      setAssets(raw);
      setLakeTables(lake);
      setWarehouseDatasets(warehouse);
      if (!selectedAsset && raw.length > 0) {
        setSelectedAsset(raw[0].id);
      }
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setIsRefreshing(false);
    }
  }, [workspace.id, selectedAsset]);

  useEffect(() => {
    refresh().catch((reason) => setError(String(reason)));
  }, [refresh]);

  useEffect(() => {
    if (!selectedAsset) {
      setFiles([]);
      setSelectedFiles([]);
      return;
    }
    fetchRawFiles(workspace.id, selectedAsset)
      .then((value) => {
        setFiles(value);
        // Default select all files in the asset
        setSelectedFiles(value.map((f) => f.id));
      })
      .catch((reason) => setError(String(reason)));
  }, [workspace.id, selectedAsset]);

  const runAction = async (actionId: string, work: () => Promise<void>, successMessage: string) => {
    setBusy(actionId);
    setError(null);
    setMessage(null);
    try {
      await work();
      setMessage(successMessage);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(null);
    }
  };

  // Helper actions for file selection
  const handleToggleFile = (fileId: string) => {
    setSelectedFiles((prev) =>
      prev.includes(fileId) ? prev.filter((id) => id !== fileId) : [...prev, fileId]
    );
  };

  const handleSelectAllFiles = () => {
    setSelectedFiles(files.map((f) => f.id));
  };

  const handleDeselectAllFiles = () => {
    setSelectedFiles([]);
  };

  // Handlers for Raw Assets
  const handleUploadRawAsset = async (file: File, name: string, description: string) => {
    await runAction(
      'upload',
      async () => {
        const created = await uploadRawAsset(workspace.id, file, name, description);
        await refresh();
        setSelectedAsset(created.id);
      },
      `Raw file '${file.name}' uploaded successfully.`
    );
  };

  const handleDeleteRawAssetPrompt = (assetId: string, name: string) => {
    setConfirmDialog({
      isOpen: true,
      title: 'Delete Raw Ingestion Asset',
      message: `Are you sure you want to delete raw asset "${name}"? Extracted files inside will be permanently removed.`,
      confirmLabel: 'Delete Raw Asset',
      action: async () => {
        await runAction(
          `delete-asset-${assetId}`,
          async () => {
            await deleteRawAsset(workspace.id, assetId);
            if (selectedAsset === assetId) {
              setSelectedAsset(null);
            }
            await refresh();
          },
          `Raw asset '${name}' deleted.`
        );
        setConfirmDialog((prev) => ({ ...prev, isOpen: false }));
      },
    });
  };

  // Handlers for Kaggle Import
  const handleKaggleSearch = (title: string): Promise<KaggleSearchResult[]> => {
    return searchKaggleDatasets(workspace.id, title);
  };

  const handleKaggleStartJob = (input: {
    datasetRef: string;
    fileName: string;
    name: string;
    description?: string;
    termsAcknowledged: boolean;
  }): Promise<DatasetImportJob> => {
    return createKaggleImportJob(workspace.id, input);
  };

  const handleKaggleGetJob = (jobId: string): Promise<DatasetImportJob> => {
    return fetchKaggleImportJob(workspace.id, jobId);
  };

  const handleKaggleCompleted = async (): Promise<void> => {
    await refresh();
  };

  // Handlers for DuckLake Staging
  const handleImportToLake = async () => {
    if (!selectedAsset || selectedFiles.length === 0) return;
    await runAction(
      'import-lake',
      async () => {
        const result = await importLakeFiles(workspace.id, selectedFiles);
        await refresh();
        setMessage(`Imported ${result.length} staging table(s) into DuckLake.`);
      },
      'Raw files successfully staged into DuckLake Parquet tables.'
    );
  };

  const handleDeleteLakeTablePrompt = (tableId: string, name: string) => {
    setConfirmDialog({
      isOpen: true,
      title: 'Delete DuckLake Staging Table',
      message: `Are you sure you want to delete staging table "${name}"? Parquet data backing this table will be deleted.`,
      confirmLabel: 'Delete Table',
      action: async () => {
        await runAction(
          `lake-delete-${tableId}`,
          async () => {
            await deleteLakeTable(workspace.id, tableId);
            await refresh();
          },
          `Lake table '${name}' deleted.`
        );
        setConfirmDialog((prev) => ({ ...prev, isOpen: false }));
      },
    });
  };

  // Handlers for Warehouse Datasets
  const handleCreateWarehouseDataset = async (name: string, description: string, tableIds: string[]) => {
    await runAction(
      'warehouse-create',
      async () => {
        await createWarehouseDataset(workspace.id, name, tableIds, description);
        await refresh();
      },
      `Warehouse Dataset '${name}' synthesized successfully.`
    );
  };

  const handleDeleteWarehouseDatasetPrompt = (datasetId: string, datasetName: string) => {
    setConfirmDialog({
      isOpen: true,
      title: 'Delete Warehouse Dataset',
      message: `Are you sure you want to delete warehouse dataset "${datasetName}"? Environment loads generated from this dataset will be removed.`,
      confirmLabel: 'Delete Dataset',
      action: async () => {
        await runAction(
          `warehouse-delete-${datasetId}`,
          async () => {
            await deleteWarehouseDataset(workspace.id, datasetId);
            await refresh();
          },
          `Warehouse dataset '${datasetName}' deleted.`
        );
        setConfirmDialog((prev) => ({ ...prev, isOpen: false }));
      },
    });
  };

  return (
    <main className="flex-1 min-w-0 overflow-y-auto bg-slate-50 text-slate-900 p-4 sm:p-6 lg:p-8">
      <div className="mx-auto max-w-7xl space-y-6">
        {/* Repository Header & Telemetry Overview */}
        <RepositoryHeader
          workspace={workspace}
          activeEnvironment={activeEnvironment}
          rawAssets={assets}
          lakeTables={lakeTables}
          warehouseDatasets={warehouseDatasets}
          activeTab={activeTab}
          onTabChange={setActiveTab}
          onBack={onBack}
          onRefresh={() => refresh().catch((r) => setError(String(r)))}
          isRefreshing={isRefreshing}
        />

        {/* Global Success Banner */}
        {message && (
          <div className="flex items-center justify-between rounded-xl border border-emerald-300 bg-emerald-50 p-4 text-xs text-emerald-900 shadow-xs animate-fade-in">
            <div className="flex items-center gap-2">
              <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-600" />
              <span>{message}</span>
            </div>
            <button
              type="button"
              onClick={() => setMessage(null)}
              className="text-emerald-700 hover:text-emerald-900 transition cursor-pointer"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        )}

        {/* Global Error Banner */}
        {error && (
          <div className="flex items-center justify-between rounded-xl border border-rose-300 bg-rose-50 p-4 text-xs text-rose-900 shadow-xs animate-fade-in">
            <div className="flex items-center gap-2">
              <AlertCircle className="h-4 w-4 shrink-0 text-rose-600" />
              <span>{error}</span>
            </div>
            <button
              type="button"
              onClick={() => setError(null)}
              className="text-rose-700 hover:text-rose-900 transition cursor-pointer"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        )}

        {/* Pipeline Tab Content */}
        {activeTab === 'all' && (
          <div className="space-y-8">
            <KaggleImportPanel
              onSearch={handleKaggleSearch}
              onStart={handleKaggleStartJob}
              onGetJob={handleKaggleGetJob}
              onCompleted={handleKaggleCompleted}
            />

            <RawIngestionSection
              workspace={workspace}
              assets={assets}
              selectedAssetId={selectedAsset}
              files={files}
              selectedFiles={selectedFiles}
              busy={busy}
              onSelectAsset={setSelectedAsset}
              onUpload={handleUploadRawAsset}
              onDeleteAsset={handleDeleteRawAssetPrompt}
              onToggleFile={handleToggleFile}
              onSelectAllFiles={handleSelectAllFiles}
              onDeselectAllFiles={handleDeselectAllFiles}
              onImportToLake={handleImportToLake}
              onKaggleSearch={handleKaggleSearch}
              onKaggleStartJob={handleKaggleStartJob}
              onKaggleGetJob={handleKaggleGetJob}
              onKaggleCompleted={handleKaggleCompleted}
            />

            <LakeStagingSection
              lakeTables={lakeTables}
              busy={busy}
              onDeleteTable={handleDeleteLakeTablePrompt}
            />

            <WarehouseDatasetSection
              warehouseDatasets={warehouseDatasets}
              lakeTables={lakeTables}
              activeEnvironment={activeEnvironment}
              busy={busy}
              onCreateDataset={handleCreateWarehouseDataset}
              onDeleteDataset={handleDeleteWarehouseDatasetPrompt}
            />
          </div>
        )}

        {activeTab === 'raw' && (
          <RawIngestionSection
            workspace={workspace}
            assets={assets}
            selectedAssetId={selectedAsset}
            files={files}
            selectedFiles={selectedFiles}
            busy={busy}
            onSelectAsset={setSelectedAsset}
            onUpload={handleUploadRawAsset}
            onDeleteAsset={handleDeleteRawAssetPrompt}
            onToggleFile={handleToggleFile}
            onSelectAllFiles={handleSelectAllFiles}
            onDeselectAllFiles={handleDeselectAllFiles}
            onImportToLake={handleImportToLake}
            onKaggleSearch={handleKaggleSearch}
            onKaggleStartJob={handleKaggleStartJob}
            onKaggleGetJob={handleKaggleGetJob}
            onKaggleCompleted={handleKaggleCompleted}
          />
        )}

        {activeTab === 'kaggle' && (
          <KaggleImportPanel
            onSearch={handleKaggleSearch}
            onStart={handleKaggleStartJob}
            onGetJob={handleKaggleGetJob}
            onCompleted={handleKaggleCompleted}
          />
        )}

        {activeTab === 'lake' && (
          <LakeStagingSection
            lakeTables={lakeTables}
            busy={busy}
            onDeleteTable={handleDeleteLakeTablePrompt}
          />
        )}

        {activeTab === 'warehouse' && (
          <WarehouseDatasetSection
            warehouseDatasets={warehouseDatasets}
            lakeTables={lakeTables}
            activeEnvironment={activeEnvironment}
            busy={busy}
            onCreateDataset={handleCreateWarehouseDataset}
            onDeleteDataset={handleDeleteWarehouseDatasetPrompt}
          />
        )}
      </div>

      {/* Confirmation Dialog Modal */}
      <ConfirmDialog
        isOpen={confirmDialog.isOpen}
        title={confirmDialog.title}
        message={confirmDialog.message}
        confirmLabel={confirmDialog.confirmLabel}
        isBusy={busy !== null}
        onConfirm={confirmDialog.action}
        onCancel={() => setConfirmDialog((prev) => ({ ...prev, isOpen: false }))}
      />
    </main>
  );
}
