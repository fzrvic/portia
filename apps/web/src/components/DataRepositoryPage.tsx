import { useCallback, useEffect, useState } from 'react';
import { AlertCircle, CheckCircle2, X } from 'lucide-react';
import type { DataEnvironment, LakeTable, RawAsset, RawFile, WarehouseDataset, WarehouseLoad, Workspace } from '../services/api';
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
  loadWarehouseDataset,
  searchKaggleDatasets,
  uploadRawAsset,
} from '../services/api';

import { RepositoryHeader } from './repository/RepositoryHeader';
import { RawIngestionSection } from './repository/RawIngestionSection';
import { LakeStagingSection } from './repository/LakeStagingSection';
import { WarehouseDatasetSection } from './repository/WarehouseDatasetSection';
import { ConfirmDialog } from './repository/ConfirmDialog';
import { SchemaModal } from './repository/SchemaModal';

interface Props {
  workspace: Workspace;
  activeEnvironment: DataEnvironment | null;
  onBack: () => void;
  onWarehouseLoaded: (load: WarehouseLoad) => Promise<void>;
}

export function DataRepositoryPage({ workspace, activeEnvironment, onBack, onWarehouseLoaded }: Props) {
  const [assets, setAssets] = useState<RawAsset[]>([]);
  const [files, setFiles] = useState<RawFile[]>([]);
  const [lakeTables, setLakeTables] = useState<LakeTable[]>([]);
  const [warehouseDatasets, setWarehouseDatasets] = useState<WarehouseDataset[]>([]);

  // Selections
  const [selectedAsset, setSelectedAsset] = useState<string | null>(null);
  const [selectedFiles, setSelectedFiles] = useState<string[]>([]);
  const [selectedTables, setSelectedTables] = useState<string[]>([]);

  // Navigation tab
  const [activeTab, setActiveTab] = useState<'all' | 'raw' | 'kaggle' | 'lake' | 'warehouse'>('all');

  // UI Modals & Popups
  const [inspectingSchemaTable, setInspectingSchemaTable] = useState<LakeTable | null>(null);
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

  // Helper actions for file and table selection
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

  const handleToggleTable = (tableId: string) => {
    setSelectedTables((prev) =>
      prev.includes(tableId) ? prev.filter((id) => id !== tableId) : [...prev, tableId]
    );
  };

  const handleSelectAllTables = () => {
    setSelectedTables(lakeTables.map((t) => t.id));
  };

  const handleDeselectAllTables = () => {
    setSelectedTables([]);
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
      `Raw asset '${name}' uploaded and inspected successfully.`
    );
  };

  const handleDeleteRawAssetPrompt = (assetId: string, assetName: string) => {
    setConfirmDialog({
      isOpen: true,
      title: 'Delete Raw Asset',
      message: `Are you sure you want to delete raw asset "${assetName}"? Its extracted files will also be removed.`,
      confirmLabel: 'Delete Raw Asset',
      action: async () => {
        await runAction(
          `raw-delete-${assetId}`,
          async () => {
            await deleteRawAsset(workspace.id, assetId);
            if (selectedAsset === assetId) setSelectedAsset(null);
            await refresh();
          },
          `Raw asset '${assetName}' deleted.`
        );
        setConfirmDialog((prev) => ({ ...prev, isOpen: false }));
      },
    });
  };

  // Import Raw Files to DuckLake Staging
  const handleImportToLake = async (tableCustomNames: Record<string, string>) => {
    if (selectedFiles.length === 0) return;
    await runAction(
      'lake',
      async () => {
        await importLakeFiles(workspace.id, selectedFiles, tableCustomNames);
        await refresh();
      },
      `Imported ${selectedFiles.length} file(s) into DuckLake staging tables.`
    );
  };

  // Handlers for Lake Tables
  const handleDeleteLakeTablePrompt = (tableId: string, tableName: string) => {
    setConfirmDialog({
      isOpen: true,
      title: 'Delete Lake Table',
      message: `Are you sure you want to delete DuckLake table "${tableName}"?`,
      confirmLabel: 'Delete Lake Table',
      action: async () => {
        await runAction(
          `lake-delete-${tableId}`,
          async () => {
            await deleteLakeTable(workspace.id, tableId);
            setSelectedTables((prev) => prev.filter((id) => id !== tableId));
            await refresh();
          },
          `Lake table '${tableName}' deleted.`
        );
        setConfirmDialog((prev) => ({ ...prev, isOpen: false }));
      },
    });
  };

  const handleDeleteSelectedLakeTablesPrompt = () => {
    if (selectedTables.length === 0) return;
    setConfirmDialog({
      isOpen: true,
      title: 'Delete Selected Lake Tables',
      message: `Are you sure you want to delete ${selectedTables.length} checked DuckLake table(s)?`,
      confirmLabel: `Delete ${selectedTables.length} Tables`,
      action: async () => {
        await runAction(
          'lake-delete-batch',
          async () => {
            await Promise.all(selectedTables.map((id) => deleteLakeTable(workspace.id, id)));
            setSelectedTables([]);
            await refresh();
          },
          `Deleted ${selectedTables.length} Lake tables.`
        );
        setConfirmDialog((prev) => ({ ...prev, isOpen: false }));
      },
    });
  };

  // Handlers for Warehouse Datasets
  const handleCreateWarehouseDataset = async (name: string, description: string) => {
    await runAction(
      'warehouse-create',
      async () => {
        await createWarehouseDataset(workspace.id, name, selectedTables, description);
        setSelectedTables([]);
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

  const handleLoadWarehouseDatasetIntoEnvironment = async (dataset: WarehouseDataset) => {
    if (!activeEnvironment) {
      setError('Select a target data environment before loading a dataset.');
      return;
    }
    await runAction(
      `warehouse-load-${dataset.id}`,
      async () => {
        const load = await loadWarehouseDataset(workspace.id, activeEnvironment.id, dataset.id);
        await onWarehouseLoaded(load);
      },
      `Dataset '${dataset.name}' loaded successfully into ${activeEnvironment.name} (${activeEnvironment.provider_type}).`
    );
  };

  return (
    <main className="flex-1 min-w-0 overflow-y-auto bg-slate-950 p-4 sm:p-6 lg:p-8">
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
          onRefresh={() => refresh()}
          isRefreshing={isRefreshing}
        />

        {/* Global Alert Notification Banner */}
        {(message || error) && (
          <div
            className={`flex items-center justify-between rounded-xl border px-4 py-3 text-xs sm:text-sm font-medium animate-fade-in ${
              error
                ? 'border-rose-500/40 bg-rose-950/40 text-rose-200 shadow-lg shadow-rose-950/20'
                : 'border-emerald-500/40 bg-emerald-950/40 text-emerald-200 shadow-lg shadow-emerald-950/20'
            }`}
            role={error ? 'alert' : 'status'}
          >
            <div className="flex items-center gap-2.5">
              {error ? <AlertCircle className="h-4 w-4 shrink-0 text-rose-400" /> : <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" />}
              <span>{error || message}</span>
            </div>
            <button
              type="button"
              onClick={() => {
                setMessage(null);
                setError(null);
              }}
              className="rounded p-1 opacity-70 hover:opacity-100 hover:bg-slate-800 transition"
              aria-label="Dismiss message"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        {/* Dynamic Pipeline Content View */}
        {activeTab === 'all' && (
          <div className="space-y-8">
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
              onKaggleSearch={(title) => searchKaggleDatasets(workspace.id, title)}
              onKaggleStartJob={(input) => createKaggleImportJob(workspace.id, input)}
              onKaggleGetJob={(jobId) => fetchKaggleImportJob(workspace.id, jobId)}
              onKaggleCompleted={refresh}
            />

            <LakeStagingSection
              lakeTables={lakeTables}
              selectedTables={selectedTables}
              busy={busy}
              onToggleTable={handleToggleTable}
              onSelectAllTables={handleSelectAllTables}
              onDeselectAllTables={handleDeselectAllTables}
              onDeleteTable={handleDeleteLakeTablePrompt}
              onDeleteSelectedTables={handleDeleteSelectedLakeTablesPrompt}
              onInspectSchema={setInspectingSchemaTable}
              onNavigateToWarehouse={() => setActiveTab('warehouse')}
            />

            <WarehouseDatasetSection
              warehouseDatasets={warehouseDatasets}
              lakeTables={lakeTables}
              selectedTables={selectedTables}
              activeEnvironment={activeEnvironment}
              busy={busy}
              onCreateDataset={handleCreateWarehouseDataset}
              onDeleteDataset={handleDeleteWarehouseDatasetPrompt}
              onLoadDatasetIntoEnvironment={handleLoadWarehouseDatasetIntoEnvironment}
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
            onKaggleSearch={(title) => searchKaggleDatasets(workspace.id, title)}
            onKaggleStartJob={(input) => createKaggleImportJob(workspace.id, input)}
            onKaggleGetJob={(jobId) => fetchKaggleImportJob(workspace.id, jobId)}
            onKaggleCompleted={refresh}
            activeSubTab="upload"
          />
        )}

        {activeTab === 'kaggle' && (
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
            onKaggleSearch={(title) => searchKaggleDatasets(workspace.id, title)}
            onKaggleStartJob={(input) => createKaggleImportJob(workspace.id, input)}
            onKaggleGetJob={(jobId) => fetchKaggleImportJob(workspace.id, jobId)}
            onKaggleCompleted={refresh}
            activeSubTab="kaggle"
          />
        )}

        {activeTab === 'lake' && (
          <LakeStagingSection
            lakeTables={lakeTables}
            selectedTables={selectedTables}
            busy={busy}
            onToggleTable={handleToggleTable}
            onSelectAllTables={handleSelectAllTables}
            onDeselectAllTables={handleDeselectAllTables}
            onDeleteTable={handleDeleteLakeTablePrompt}
            onDeleteSelectedTables={handleDeleteSelectedLakeTablesPrompt}
            onInspectSchema={setInspectingSchemaTable}
            onNavigateToWarehouse={() => setActiveTab('warehouse')}
          />
        )}

        {activeTab === 'warehouse' && (
          <WarehouseDatasetSection
            warehouseDatasets={warehouseDatasets}
            lakeTables={lakeTables}
            selectedTables={selectedTables}
            activeEnvironment={activeEnvironment}
            busy={busy}
            onCreateDataset={handleCreateWarehouseDataset}
            onDeleteDataset={handleDeleteWarehouseDatasetPrompt}
            onLoadDatasetIntoEnvironment={handleLoadWarehouseDatasetIntoEnvironment}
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

      {/* Schema Inspector Modal */}
      <SchemaModal
        table={inspectingSchemaTable}
        onClose={() => setInspectingSchemaTable(null)}
      />
    </main>
  );
}
