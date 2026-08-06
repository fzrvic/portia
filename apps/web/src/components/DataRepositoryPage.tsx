import { useCallback, useEffect, useState } from 'react';
import { AlertCircle, CheckCircle2, X } from 'lucide-react';
import type { DataEnvironment, DatasetImportJob, KaggleSearchResult, LakeTable, RawAsset, RawFile, RepositoryDataset, Workspace } from '../services/api';
import {
  createKaggleImportJob,
  createRepositoryDataset,
  deleteLakeTable,
  deleteRawAsset,
  deleteRepositoryDataset,
  updateRepositoryDataset,
  fetchKaggleImportJob,
  waitForLakeImportJob,
  fetchLakeTables,
  fetchRawAssets,
  fetchRawFiles,
  fetchRepositoryDatasets,
  importLakeFiles,
  searchKaggleDatasets,
  uploadRawAsset,
  waitForDatasetReconciliationJob,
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
  const [warehouseDatasets, setWarehouseDatasets] = useState<RepositoryDataset[]>([]);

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
        fetchRepositoryDatasets(workspace.id),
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

  const runAction = async (actionId: string, work: () => Promise<void>, successMessage: string): Promise<boolean> => {
    setBusy(actionId);
    setError(null);
    setMessage(null);
    try {
      await work();
      setMessage(successMessage);
      return true;
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
      return false;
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
      title: 'Delete File',
      message: `Are you sure you want to delete "${name}"? Any extracted files will also be removed.`,
      confirmLabel: 'Delete File',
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
          `File '${name}' deleted.`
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

  // Handlers for imported tables
  const handleImportToLake = async () => {
    if (!selectedAsset || selectedFiles.length === 0) return;
    await runAction(
      'import-lake',
      async () => {
        const job = await importLakeFiles(workspace.id, selectedFiles);
        const result = await waitForLakeImportJob(workspace.id, job.id);
        await refresh();
        setMessage(`Imported ${result.created_table_ids.length} table${result.created_table_ids.length === 1 ? '' : 's'}.`);
      },
      'Files imported as tables.'
    );
  };

  const handleDeleteLakeTablePrompt = (tableId: string, name: string) => {
    setConfirmDialog({
      isOpen: true,
      title: 'Delete Table',
      message: `Are you sure you want to delete table "${name}"? Its stored data will also be deleted.`,
      confirmLabel: 'Delete Table',
      action: async () => {
        await runAction(
          `lake-delete-${tableId}`,
          async () => {
            await deleteLakeTable(workspace.id, tableId);
            await refresh();
          },
          `Table '${name}' deleted.`
        );
        setConfirmDialog((prev) => ({ ...prev, isOpen: false }));
      },
    });
  };

  // Handlers for datasets
  const handleCreateWarehouseDataset = async (name: string, description: string, tableIds: string[]) => {
    await runAction(
      'warehouse-create',
      async () => {
        const job = await createRepositoryDataset(workspace.id, name, tableIds, description);
        await waitForDatasetReconciliationJob(workspace.id, job.id);
        await refresh();
      },
      `Dataset '${name}' created.`
    );
  };

  const handleEditWarehouseDataset = async (
    datasetId: string,
    datasetName: string,
    description: string,
    tableIds: string[],
  ): Promise<boolean> => {
    return runAction(
      `warehouse-edit-${datasetId}`,
      async () => {
        const job = await updateRepositoryDataset(workspace.id, datasetId, tableIds, description);
        await waitForDatasetReconciliationJob(workspace.id, job.id);
        await refresh();
      },
      `Dataset '${datasetName}' updated.`
    );
  };

  const handleDeleteWarehouseDatasetPrompt = (datasetId: string, datasetName: string) => {
    setConfirmDialog({
      isOpen: true,
      title: 'Delete Dataset',
      message: `Are you sure you want to delete dataset "${datasetName}"? Any copies loaded into environments will be removed.`,
      confirmLabel: 'Delete Dataset',
      action: async () => {
        await runAction(
          `warehouse-delete-${datasetId}`,
          async () => {
            const job = await deleteRepositoryDataset(workspace.id, datasetId);
            await waitForDatasetReconciliationJob(workspace.id, job.id);
            await refresh();
          },
          `Dataset '${datasetName}' deleted.`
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
              error={error}
              onCreateDataset={handleCreateWarehouseDataset}
              onEditDataset={handleEditWarehouseDataset}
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
            error={error}
            onCreateDataset={handleCreateWarehouseDataset}
            onEditDataset={handleEditWarehouseDataset}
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
