import { useState, useEffect, useCallback, useRef } from 'react';
import { Navbar } from './components/Navbar';
import { Sidebar } from './components/Sidebar';
import { SqlEditor } from './components/SqlEditor';
import { ResultsViewer } from './components/ResultsViewer';
import { ShortcutsModal } from './components/ShortcutsModal';
import { QueryHistoryDrawer } from './components/QueryHistoryDrawer';
import { EnvironmentSelectorModal } from './components/EnvironmentSelectorModal';
import { DatasetLoadingOverlay } from './components/DatasetLoadingOverlay';
import { DataRepositoryPage } from './components/DataRepositoryPage';
import {
  fetchMe,
  createWorkspace,
  deleteWorkspace,
  fetchQueryExecutions,
  fetchDataEnvironments,
  fetchEnvironmentSchema,
  createDataEnvironment,
  submitQueryJob,
  fetchQueryExecution,
  fetchQueryResult,
  cancelQueryJob,
  fetchWarehouseDatasets,
  loadWarehouseDataset,
} from './services/api';
import type { Workspace, QueryExecutionRecord, DataEnvironment, QueryResult, TableSchema, WarehouseDataset, WarehouseLoad } from './services/api';
import { subscribeToExecutionEvents } from './services/executionEvents';

const TERMINAL_JOB_STATES = new Set(['COMPLETED', 'FAILED', 'CANCELLED']);

const queryError = (error: unknown): QueryResult => ({
  columns: [],
  rows: [],
  executionTimeMs: 0,
  rowCount: 0,
  truncated: false,
  error: error instanceof Error ? error.message : String(error),
});

async function waitForQueryJob(
  workspaceId: string,
  jobId: string,
  onUpdate: (job: QueryExecutionRecord) => void
): Promise<QueryExecutionRecord> {
  while (true) {
    const job = await fetchQueryExecution(workspaceId, jobId);
    onUpdate(job);
    if (TERMINAL_JOB_STATES.has(job.status)) return job;
    await new Promise((resolve) => window.setTimeout(resolve, 500));
  }
}

export function App() {
  // Backend Workspace & Environment state
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [activeWorkspace, setActiveWorkspace] = useState<Workspace | null>(null);
  const [environments, setEnvironments] = useState<DataEnvironment[]>([]);
  const [activeEnvironment, setActiveEnvironment] = useState<DataEnvironment | null>(null);
  const [isEnvSelectorOpen, setIsEnvSelectorOpen] = useState(false);
  const [warehouseDatasets, setWarehouseDatasets] = useState<WarehouseDataset[]>([]);
  const [view, setView] = useState<'workbench' | 'repository'>('workbench');

  const [executions, setExecutions] = useState<QueryExecutionRecord[]>([]);
  const [isHistoryOpen, setIsHistoryOpen] = useState(false);

  const [activeDatasetId, setActiveDatasetId] = useState<string>('');
  const [activeDatasetName, setActiveDatasetName] = useState<string>('No warehouse loaded');
  const [isLoadingDataset, setIsLoadingDataset] = useState(false);
  const [schemas, setSchemas] = useState<TableSchema[]>([]);

  // Editor and execution state
  const [sqlCode, setSqlCode] = useState<string>('');

  const [queryResult, setQueryResult] = useState<QueryResult | null>(null);
  const [isExecuting, setIsExecuting] = useState(false);
  const [activeJob, setActiveJob] = useState<{ workspaceId: string; jobId: string } | null>(null);

  // Modals & Panels
  const [previewTableName, setPreviewTableName] = useState<string | null>(null);
  const [previewSampleData, setPreviewSampleData] = useState<QueryResult | null>(null);
  const [isLoadingPreview, setIsLoadingPreview] = useState(false);
  const [isShortcutsOpen, setIsShortcutsOpen] = useState(false);

  // Vertical split ratio for editor & results (in percentage)
  const [editorHeightPercent, setEditorHeightPercent] = useState(45);
  const [isDraggingSplitter, setIsDraggingSplitter] = useState(false);

  const upsertExecution = useCallback((job: QueryExecutionRecord) => {
    if (job.purpose !== 'EDITOR') return;
    setExecutions((previous) => {
      const existing = previous.findIndex((execution) => execution.id === job.id);
      if (existing < 0) return [job, ...previous].slice(0, 50);
      const updated = [...previous];
      updated[existing] = job;
      return updated;
    });
  }, []);

  const syncActiveDataset = useCallback((environment: DataEnvironment | null, datasets = warehouseDatasets) => {
    const warehouseId = environment?.config?.active_warehouse_dataset_id;
    if (typeof warehouseId === 'string') {
      setActiveDatasetId(warehouseId);
      const dataset = datasets.find((candidate) => candidate.id === warehouseId);
      setActiveDatasetName(typeof environment?.config?.active_warehouse_name === 'string' ? environment.config.active_warehouse_name : dataset?.name ?? 'Warehouse dataset');
      return;
    }
    setActiveDatasetId('');
    setActiveDatasetName('No warehouse loaded');
  }, [warehouseDatasets]);

  // Load initial backend state.
  useEffect(() => {
    async function loadBackendData() {
      const data = await fetchMe();
      if (data && data.workspaces.length > 0) {
        setWorkspaces(data.workspaces);
        const defaultWs = data.workspaces[0];
        setActiveWorkspace(defaultWs);

        // Load execution history and Data Environments
        const [history, envs, warehouse] = await Promise.all([
          fetchQueryExecutions(defaultWs.id),
          fetchDataEnvironments(defaultWs.id),
          fetchWarehouseDatasets(defaultWs.id),
        ]);

        setExecutions(history);
        setEnvironments(envs);
        setWarehouseDatasets(warehouse);
        const environment = envs[0] ?? null;
        setActiveEnvironment(environment);
        syncActiveDataset(environment, warehouse);

      }
    }
    loadBackendData();
  }, []);

  // SSE is only for live cross-client history; the initiating query polls its own job.
  useEffect(() => {
    if (!activeWorkspace) return;
    return subscribeToExecutionEvents(activeWorkspace.id, upsertExecution, async () => {
      setExecutions(await fetchQueryExecutions(activeWorkspace.id));
    });
  }, [activeWorkspace, upsertExecution]);

  const handleSelectWorkspace = async (ws: Workspace) => {
    setActiveWorkspace(ws);
    const [history, envs, warehouse] = await Promise.all([
      fetchQueryExecutions(ws.id),
      fetchDataEnvironments(ws.id),
      fetchWarehouseDatasets(ws.id),
    ]);

    setExecutions(history);
    setEnvironments(envs);
    setWarehouseDatasets(warehouse);
    const environment = envs[0] ?? null;
    setActiveEnvironment(environment);
    syncActiveDataset(environment, warehouse);
  };

  const handleCreateWorkspace = async (name: string, desc?: string) => {
    const created = await createWorkspace(name, desc);
    if (created) {
      setWorkspaces((prev) => [...prev, created]);
      handleSelectWorkspace(created);
    }
  };

  const handleDeleteWorkspace = async (workspace: Workspace) => {
    await deleteWorkspace(workspace.id);
    const remaining = workspaces.filter((candidate) => candidate.id !== workspace.id);
    setWorkspaces(remaining);
    if (activeWorkspace?.id === workspace.id) {
      if (remaining[0]) await handleSelectWorkspace(remaining[0]);
      else {
        setActiveWorkspace(null);
        setActiveEnvironment(null);
        setWarehouseDatasets([]);
        setSchemas([]);
        setExecutions([]);
        syncActiveDataset(null, []);
      }
    }
  };

  const handleCreateDataEnvironment = async (
    name: string,
    providerType: 'DUCKDB' | 'SQLITE',
    datasetId?: string,
    dbPath?: string
  ) => {
    if (!activeWorkspace) return;
    const newEnv = await createDataEnvironment(activeWorkspace.id, name, providerType, datasetId, dbPath);
    if (newEnv) {
      setEnvironments((prev) => [...prev, newEnv]);
      setActiveEnvironment(newEnv);
      syncActiveDataset(newEnv);
    }
  };

  const refreshSchema = useCallback(async () => {
    if (activeEnvironment && activeWorkspace) {
      const backendSchemas = await fetchEnvironmentSchema(activeWorkspace.id, activeEnvironment.id);
      setSchemas(backendSchemas);
    } else setSchemas([]);
  }, [activeEnvironment, activeWorkspace]);

  useEffect(() => { refreshSchema(); }, [refreshSchema]);

  const [datasetLoadingMsg, setDatasetLoadingMsg] = useState('DataLoader: Loading dataset into Data Repository...');

  const handleExecuteQuery = async (queryToRun: string) => {
    if (!activeWorkspace || !activeEnvironment) {
      setQueryResult(queryError('Select a remote data environment before running a query.'));
      return;
    }
    setIsExecuting(true);
    setQueryResult(null);
    try {
      const job = await submitQueryJob(
        activeWorkspace.id,
        activeEnvironment.id,
        queryToRun,
        'EDITOR'
      );
      setActiveJob({ workspaceId: activeWorkspace.id, jobId: job.id });
      upsertExecution(job);
      const completed = await waitForQueryJob(activeWorkspace.id, job.id, upsertExecution);
      if (completed.status === 'COMPLETED') {
        setQueryResult(await fetchQueryResult(activeWorkspace.id, job.id));
      } else {
        setQueryResult(queryError(completed.error_message || `Query ${completed.status.toLowerCase()}`));
      }
    } catch (error) {
      setQueryResult(queryError(error));
    } finally {
      setActiveJob(null);
      setIsExecuting(false);
    }
  };

  const handleCancelQuery = async () => {
    if (!activeJob) return;
    try {
      upsertExecution(await cancelQueryJob(activeJob.workspaceId, activeJob.jobId));
    } catch (error) {
      console.warn('Failed to cancel query job:', error);
    }
  };

  const handlePreviewTable = async (tableName: string) => {
    setPreviewTableName(tableName);
    setIsLoadingPreview(true);
    const escapedTableName = tableName.replaceAll('"', '""');
    try {
      if (!activeEnvironment || !activeWorkspace) throw new Error('Select a remote environment first.');
      const job = await submitQueryJob(
        activeWorkspace.id,
        activeEnvironment.id,
        `SELECT * FROM "${escapedTableName}" LIMIT 25`,
        'PREVIEW'
      );
      const completed = await waitForQueryJob(activeWorkspace.id, job.id, () => {});
      setPreviewSampleData(
        completed.status === 'COMPLETED'
          ? await fetchQueryResult(activeWorkspace.id, job.id)
          : queryError(completed.error_message || `Preview ${completed.status.toLowerCase()}`)
      );
    } catch (error) {
      setPreviewSampleData(queryError(error));
    } finally {
      setIsLoadingPreview(false);
    }
  };

  const handleInsertQuery = (query: string) => {
    setSqlCode((prev) => (prev.trim() ? `${prev}\n\n${query}` : query));
  };

  const handleWarehouseLoaded = async (load: WarehouseLoad) => {
    if (!activeEnvironment || !activeWorkspace) return;
    const refreshed = await fetchDataEnvironments(activeWorkspace.id);
    const updatedEnvironment = refreshed.find((environment) => environment.id === activeEnvironment.id) ?? {
      ...activeEnvironment,
      config: { ...activeEnvironment.config, db_path: load.file_path, active_warehouse_dataset_id: load.warehouse_dataset_id, active_warehouse_load_id: load.id },
    };
    setActiveEnvironment(updatedEnvironment);
    setEnvironments(refreshed);
    syncActiveDataset(updatedEnvironment);
    setSchemas(await fetchEnvironmentSchema(activeWorkspace.id, activeEnvironment.id));
  };

  const handleSelectDataset = async (dataset: WarehouseDataset) => {
    const previousDataset = { id: activeDatasetId, name: activeDatasetName };
    setIsLoadingDataset(true);
    setActiveDatasetName(dataset.name);
    setDatasetLoadingMsg(`DataLoader: Loading '${dataset.name}' into the selected backend environment...`);
    try {
      if (!activeWorkspace || !activeEnvironment) throw new Error('Select a remote environment first.');
      await handleWarehouseLoaded(await loadWarehouseDataset(activeWorkspace.id, activeEnvironment.id, dataset.id));
    } catch (error) {
      setActiveDatasetId(previousDataset.id);
      setActiveDatasetName(previousDataset.name);
      setQueryResult(queryError(error));
      throw error;
    } finally {
      setIsLoadingDataset(false);
    }
  };

  const mainContainerRef = useRef<HTMLDivElement>(null);

  // Splitter dragging handlers
  const handleMouseDownSplitter = (e: React.MouseEvent) => {
    e.preventDefault();
    setIsDraggingSplitter(true);
  };

  const handleMouseMove = useCallback(
    (e: MouseEvent) => {
      if (!isDraggingSplitter || !mainContainerRef.current) return;
      const rect = mainContainerRef.current.getBoundingClientRect();
      const relativeY = e.clientY - rect.top;
      const newPercent = (relativeY / rect.height) * 100;
      if (newPercent >= 15 && newPercent <= 85) {
        setEditorHeightPercent(newPercent);
      }
    },
    [isDraggingSplitter]
  );

  const handleMouseUp = useCallback(() => {
    setIsDraggingSplitter(false);
  }, []);

  useEffect(() => {
    if (isDraggingSplitter) {
      window.addEventListener('mousemove', handleMouseMove);
      window.addEventListener('mouseup', handleMouseUp);
    } else {
      window.removeEventListener('mousemove', handleMouseMove);
      window.removeEventListener('mouseup', handleMouseUp);
    }
    return () => {
      window.removeEventListener('mousemove', handleMouseMove);
      window.removeEventListener('mouseup', handleMouseUp);
    };
  }, [isDraggingSplitter, handleMouseMove, handleMouseUp]);

  return (
    <div className="h-screen w-screen flex flex-col bg-slate-50 text-slate-900 overflow-hidden font-sans">
      {/* Top Navbar */}
      <Navbar
        currentDbName={activeDatasetName}
        workspaces={workspaces}
        activeWorkspace={activeWorkspace}
        activeEnvironment={activeEnvironment}
        onSelectWorkspace={handleSelectWorkspace}
        onCreateWorkspace={handleCreateWorkspace}
        onDeleteWorkspace={handleDeleteWorkspace}
        onOpenEnvironmentSelector={() => setIsEnvSelectorOpen(true)}
        onOpenHistory={() => setIsHistoryOpen(true)}
        onOpenRepository={() => setView('repository')}
        onOpenShortcuts={() => setIsShortcutsOpen(true)}
      />

      {view === 'repository' && activeWorkspace ? (
        <DataRepositoryPage
          workspace={activeWorkspace}
          activeEnvironment={activeEnvironment}
          onBack={() => setView('workbench')}
          onWarehouseLoaded={handleWarehouseLoaded}
        />
      ) : (
      /* Main Workspace split */
      <div className="flex-1 flex overflow-hidden relative">
        {/* Left Sidebar */}
        <Sidebar
          activeDatasetId={activeDatasetId}
          isLoadingDataset={isLoadingDataset}
          datasets={warehouseDatasets}
          schemas={schemas}
          onSelectDataset={handleSelectDataset}
          onPreviewTable={handlePreviewTable}
          onInsertQuery={handleInsertQuery}
          onOpenRepository={() => setView('repository')}
        />

        {/* Center/Right Area: Split Editor & Results */}
        <main ref={mainContainerRef} className="flex-1 flex flex-col h-full overflow-hidden bg-slate-50">
          {/* Top Panel: Monaco SQL Editor */}
          <div style={{ height: `${editorHeightPercent}%` }} className="w-full relative">
            <SqlEditor
              value={sqlCode}
              onChange={setSqlCode}
              onExecute={handleExecuteQuery}
              schemas={schemas}
            />
          </div>

          {/* Resizable Divider - Light Mode */}
          <div
            onMouseDown={handleMouseDownSplitter}
            className={`h-2 bg-slate-200 hover:bg-cyan-400/60 border-y border-slate-300 cursor-row-resize transition flex items-center justify-center shrink-0 z-20 select-none ${
              isDraggingSplitter ? 'bg-cyan-500 hover:bg-cyan-500' : ''
            }`}
            title="Drag to resize SQL editor and results viewer"
          >
            <div className={`w-8 h-1 rounded-full transition-colors ${isDraggingSplitter ? 'bg-white' : 'bg-slate-400'}`}></div>
          </div>

          {/* Bottom Panel: Query Results Viewer / Docked Sample Preview */}
          <div style={{ height: `${100 - editorHeightPercent}%` }} className="w-full relative">
            <ResultsViewer
              result={queryResult}
              isExecuting={isExecuting}
              onCancel={activeJob ? handleCancelQuery : undefined}
              previewTableName={previewTableName}
              previewSampleData={previewSampleData}
              isLoadingPreview={isLoadingPreview}
              onClosePreview={() => setPreviewTableName(null)}
              onInsertQuery={handleInsertQuery}
            />
          </div>
        </main>
      </div>
      )}

      {/* Shortcuts & Help Modal */}
      <ShortcutsModal isOpen={isShortcutsOpen} onClose={() => setIsShortcutsOpen(false)} />

      {/* Query Execution Telemetry History Drawer */}
      <QueryHistoryDrawer
        isOpen={isHistoryOpen}
        executions={executions}
        onClose={() => setIsHistoryOpen(false)}
        onLoadQuery={(sql) => setSqlCode(sql)}
      />

      {/* Data Environment Provider Selector Modal */}
      <EnvironmentSelectorModal
        isOpen={isEnvSelectorOpen}
        environments={environments}
        activeEnvironment={activeEnvironment}
        onSelectEnvironment={(env) => {
          setActiveEnvironment(env);
          syncActiveDataset(env);
        }}
        onCreateEnvironment={handleCreateDataEnvironment}
        onClose={() => setIsEnvSelectorOpen(false)}
      />

      {/* Dataset DataLoader Loading Progress Overlay */}
      <DatasetLoadingOverlay
        isLoading={isLoadingDataset}
        datasetName={activeDatasetName}
        loadingMessage={datasetLoadingMsg}
      />
    </div>
  );
}
export default App;
