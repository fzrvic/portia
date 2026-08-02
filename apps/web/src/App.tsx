import { useState, useEffect, useCallback } from 'react';
import { Navbar } from './components/Navbar';
import { Sidebar } from './components/Sidebar';
import { SqlEditor } from './components/SqlEditor';
import { ResultsViewer } from './components/ResultsViewer';
import { SamplePreviewModal } from './components/SamplePreviewModal';
import { ShortcutsModal } from './components/ShortcutsModal';
import { QueryHistoryDrawer } from './components/QueryHistoryDrawer';
import { EnvironmentSelectorModal } from './components/EnvironmentSelectorModal';
import { DatasetLoadingOverlay } from './components/DatasetLoadingOverlay';
import { DataRepositoryPage } from './components/DataRepositoryPage';
import { SAMPLE_DATASETS } from './services/sampleData';
import {
  fetchMe,
  createWorkspace,
  fetchQueryExecutions,
  fetchDataEnvironments,
  fetchEnvironmentSchema,
  createDataEnvironment,
  submitQueryJob,
  fetchQueryExecution,
  fetchQueryResult,
  cancelQueryJob,
  loadDatasetIntoEnvironment,
  fetchDatasets,
  importBundledDataset,
  uploadDataset,
  updateDataset,
  deleteDataset,
  loadManagedDataset,
  searchKaggleDatasets,
  createKaggleImportJob,
  fetchKaggleImportJob,
} from './services/api';
import type { Workspace, QueryExecutionRecord, DataEnvironment, DatasetRecord, QueryResult, TableSchema } from './services/api';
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
  const [datasets, setDatasets] = useState<DatasetRecord[]>([]);
  const [view, setView] = useState<'workbench' | 'repository'>('workbench');

  const [executions, setExecutions] = useState<QueryExecutionRecord[]>([]);
  const [isHistoryOpen, setIsHistoryOpen] = useState(false);

  const [activeDatasetId, setActiveDatasetId] = useState<string>('chinook');
  const [activeDatasetName, setActiveDatasetName] = useState<string>('Chinook Music Store');
  const [isLoadingDataset, setIsLoadingDataset] = useState(false);
  const [schemas, setSchemas] = useState<TableSchema[]>([]);

  // Editor and execution state
  const [sqlCode, setSqlCode] = useState<string>(
    `-- Welcome to the LearnSQL remote workbench.\n-- Queries run in the selected backend environment. Press Ctrl+Enter (or click "Run Query").\n\nSELECT \n  a.name AS artist_name,\n  COUNT(t.track_id) AS total_tracks,\n  ROUND(AVG(t.unit_price), 2) AS avg_price\nFROM artists a\nJOIN albums al ON a.artist_id = al.artist_id\nJOIN tracks t ON al.album_id = t.album_id\nGROUP BY a.artist_id, a.name\nHAVING total_tracks > 3\nORDER BY total_tracks DESC;\n`
  );

  const [queryResult, setQueryResult] = useState<QueryResult | null>(null);
  const [isExecuting, setIsExecuting] = useState(false);
  const [activeJob, setActiveJob] = useState<{ workspaceId: string; jobId: string } | null>(null);

  // Modals & Panels
  const [previewTableName, setPreviewTableName] = useState<string | null>(null);
  const [previewSampleData, setPreviewSampleData] = useState<QueryResult | null>(null);
  const [isLoadingPreview, setIsLoadingPreview] = useState(false);
  const [isShortcutsOpen, setIsShortcutsOpen] = useState(false);

  // UI Theme (dark default)
  const [theme, setTheme] = useState<'dark' | 'light'>('dark');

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

  // Load initial backend state.
  useEffect(() => {
    async function loadBackendData() {
      const data = await fetchMe();
      if (data && data.workspaces.length > 0) {
        setWorkspaces(data.workspaces);
        const defaultWs = data.workspaces[0];
        setActiveWorkspace(defaultWs);

        // Load execution history and Data Environments
        const [history, envs, repositoryDatasets] = await Promise.all([
          fetchQueryExecutions(defaultWs.id),
          fetchDataEnvironments(defaultWs.id),
          fetchDatasets(defaultWs.id),
        ]);

        setExecutions(history);
        setEnvironments(envs);
        setDatasets(repositoryDatasets);

        setActiveEnvironment(envs[0] ?? null);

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
    const [history, envs, repositoryDatasets] = await Promise.all([
      fetchQueryExecutions(ws.id),
      fetchDataEnvironments(ws.id),
      fetchDatasets(ws.id),
    ]);

    setExecutions(history);
    setEnvironments(envs);
    setDatasets(repositoryDatasets);

    setActiveEnvironment(envs[0] ?? null);
  };

  const handleCreateWorkspace = async (name: string, desc?: string) => {
    const created = await createWorkspace(name, desc);
    if (created) {
      setWorkspaces((prev) => [...prev, created]);
      handleSelectWorkspace(created);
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
    }
  };

  const refreshSchema = useCallback(async () => {
    if (activeEnvironment && activeWorkspace) {
      const backendSchemas = await fetchEnvironmentSchema(activeWorkspace.id, activeEnvironment.id);
      setSchemas(backendSchemas);
    } else setSchemas([]);
  }, [activeEnvironment, activeWorkspace]);

  useEffect(() => {
    refreshSchema();
    if (activeEnvironment?.config?.dataset_id === 'northwind') {
      setSqlCode(
        `SELECT \n  c.category_name,\n  COUNT(p.product_id) AS total_products,\n  ROUND(AVG(p.unit_price), 2) AS avg_unit_price,\n  SUM(p.units_in_stock) AS total_stock\nFROM categories c\nJOIN products p ON c.category_id = p.category_id\nGROUP BY c.category_name\nORDER BY total_products DESC;`
      );
    } else if (activeEnvironment?.config?.dataset_id === 'ecommerce') {
      setSqlCode(
        `SELECT \n  u.subscription_tier,\n  COUNT(DISTINCT u.user_id) AS user_count,\n  ROUND(AVG(u.lifetime_value), 2) AS avg_lifetime_value,\n  COUNT(o.order_id) AS total_orders\nFROM users u\nLEFT JOIN sales_orders o ON u.user_id = o.user_id\nGROUP BY u.subscription_tier\nORDER BY avg_lifetime_value DESC;`
      );
    } else if (activeEnvironment?.config?.dataset_id === 'chinook') {
      setSqlCode(
        `SELECT \n  a.name AS artist_name,\n  COUNT(t.track_id) AS total_tracks,\n  ROUND(AVG(t.unit_price), 2) AS avg_price\nFROM artists a\nJOIN albums al ON a.artist_id = al.artist_id\nJOIN tracks t ON al.album_id = t.album_id\nGROUP BY a.artist_id, a.name\nHAVING total_tracks > 3\nORDER BY total_tracks DESC;`
      );
    }
  }, [activeEnvironment, refreshSchema]);

  const [datasetLoadingMsg, setDatasetLoadingMsg] = useState('DataLoader: Loading dataset into Data Repository...');

  const handleSelectDataset = async (datasetId: string) => {
    setIsLoadingDataset(true);
    const ds = SAMPLE_DATASETS.find((d) => d.id === datasetId);
    if (ds) {
      setActiveDatasetId(datasetId);
      setActiveDatasetName(ds.name);

      if (activeWorkspace && activeEnvironment) {
        setDatasetLoadingMsg(`DataLoader: Provisioning '${ds.name}' into backend Data Repository...`);
        await loadDatasetIntoEnvironment(activeWorkspace.id, activeEnvironment.id, datasetId);
      }

      await refreshSchema();

      if (datasetId === 'chinook') {
        setSqlCode(
          `SELECT \n  a.name AS artist_name,\n  COUNT(t.track_id) AS total_tracks,\n  ROUND(AVG(t.unit_price), 2) AS avg_price\nFROM artists a\nJOIN albums al ON a.artist_id = al.artist_id\nJOIN tracks t ON al.album_id = t.album_id\nGROUP BY a.artist_id, a.name\nHAVING total_tracks > 3\nORDER BY total_tracks DESC;`
        );
      } else if (datasetId === 'northwind') {
        setSqlCode(
          `SELECT \n  c.category_name,\n  COUNT(p.product_id) AS total_products,\n  ROUND(AVG(p.unit_price), 2) AS avg_unit_price,\n  SUM(p.units_in_stock) AS total_stock\nFROM categories c\nJOIN products p ON c.category_id = p.category_id\nGROUP BY c.category_name\nORDER BY total_products DESC;`
        );
      } else if (datasetId === 'ecommerce') {
        setSqlCode(
          `SELECT \n  u.subscription_tier,\n  COUNT(DISTINCT u.user_id) AS user_count,\n  ROUND(AVG(u.lifetime_value), 2) AS avg_lifetime_value,\n  COUNT(o.order_id) AS total_orders\nFROM users u\nLEFT JOIN sales_orders o ON u.user_id = o.user_id\nGROUP BY u.subscription_tier\nORDER BY avg_lifetime_value DESC;`
        );
      }
    }
    setIsLoadingDataset(false);
  };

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

  const refreshDatasets = useCallback(async () => {
    if (!activeWorkspace) return;
    setDatasets(await fetchDatasets(activeWorkspace.id));
  }, [activeWorkspace]);

  const handleRepositoryImport = async (sample: typeof SAMPLE_DATASETS[number]) => {
    if (!activeWorkspace) throw new Error('Select a workspace first.');
    await importBundledDataset(activeWorkspace.id, sample.id, sample.name, sample.description);
    await refreshDatasets();
  };

  const handleRepositoryUpload = async (file: File, name: string, description: string) => {
    if (!activeWorkspace) throw new Error('Select a workspace first.');
    await uploadDataset(activeWorkspace.id, file, name, description);
    await refreshDatasets();
  };

  const handleRepositoryUpdate = async (dataset: DatasetRecord, name: string, description: string) => {
    if (!activeWorkspace) throw new Error('Select a workspace first.');
    await updateDataset(activeWorkspace.id, dataset.id, name, description);
    await refreshDatasets();
  };

  const handleRepositoryDelete = async (dataset: DatasetRecord) => {
    if (!activeWorkspace) throw new Error('Select a workspace first.');
    await deleteDataset(activeWorkspace.id, dataset.id);
    await refreshDatasets();
  };

  const handleRepositoryLoad = async (dataset: DatasetRecord) => {
    if (!activeWorkspace || !activeEnvironment) throw new Error('Select a remote environment first.');
    await loadManagedDataset(activeWorkspace.id, dataset.id, activeEnvironment.id);
    setActiveDatasetId(dataset.id);
    setActiveDatasetName(dataset.name);
    const updatedEnvironment = {
      ...activeEnvironment,
      config: {
        ...activeEnvironment.config,
        active_dataset_id: dataset.id,
        active_dataset_name: dataset.name,
      },
    };
    setActiveEnvironment(updatedEnvironment);
    setEnvironments((previous) => previous.map((environment) =>
      environment.id === updatedEnvironment.id ? updatedEnvironment : environment
    ));
    setSchemas(await fetchEnvironmentSchema(activeWorkspace.id, activeEnvironment.id));
  };

  const handleKaggleSearch = async (title: string) => {
    if (!activeWorkspace) throw new Error('Select a workspace first.');
    return searchKaggleDatasets(activeWorkspace.id, title);
  };

  const handleKaggleStart = async (input: { datasetRef: string; fileName: string; name: string; description?: string; termsAcknowledged: boolean }) => {
    if (!activeWorkspace) throw new Error('Select a workspace first.');
    return createKaggleImportJob(activeWorkspace.id, input);
  };

  const handleKaggleJob = async (jobId: string) => {
    if (!activeWorkspace) throw new Error('Select a workspace first.');
    return fetchKaggleImportJob(activeWorkspace.id, jobId);
  };

  // Splitter dragging handlers
  const handleMouseDownSplitter = () => {
    setIsDraggingSplitter(true);
  };

  const handleMouseMove = useCallback(
    (e: MouseEvent) => {
      if (!isDraggingSplitter) return;
      const containerHeight = window.innerHeight - 56;
      const newPercent = (e.clientY / containerHeight) * 100;
      if (newPercent > 20 && newPercent < 80) {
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
    <div className={`h-screen w-screen flex flex-col ${theme === 'dark' ? 'dark' : ''} overflow-hidden font-sans`}>
      {/* Top Navbar */}
      <Navbar
        currentDbName={activeDatasetName}
        workspaces={workspaces}
        activeWorkspace={activeWorkspace}
        activeEnvironment={activeEnvironment}
        onSelectWorkspace={handleSelectWorkspace}
        onCreateWorkspace={handleCreateWorkspace}
        onOpenEnvironmentSelector={() => setIsEnvSelectorOpen(true)}
        onOpenHistory={() => setIsHistoryOpen(true)}
        onOpenRepository={() => setView('repository')}
        theme={theme}
        onToggleTheme={() => setTheme((t) => (t === 'dark' ? 'light' : 'dark'))}
        onOpenShortcuts={() => setIsShortcutsOpen(true)}
      />

      {view === 'repository' && activeWorkspace ? (
        <DataRepositoryPage
          workspace={activeWorkspace}
          datasets={datasets}
          activeEnvironment={activeEnvironment}
          onBack={() => setView('workbench')}
          onImport={handleRepositoryImport}
          onUpload={handleRepositoryUpload}
          onUpdate={handleRepositoryUpdate}
          onDelete={handleRepositoryDelete}
          onLoad={handleRepositoryLoad}
          onKaggleSearch={handleKaggleSearch}
          onKaggleStart={handleKaggleStart}
          onKaggleJob={handleKaggleJob}
          onKaggleCompleted={refreshDatasets}
        />
      ) : (
      /* Main Workspace split */
      <div className="flex-1 flex overflow-hidden relative">
        {/* Left Sidebar */}
        <Sidebar
          activeDatasetId={activeDatasetId}
          isLoadingDataset={isLoadingDataset}
          schemas={schemas}
          onSelectDataset={handleSelectDataset}
          onPreviewTable={handlePreviewTable}
          onInsertQuery={handleInsertQuery}
        />

        {/* Center/Right Area: Split Editor & Results */}
        <main className="flex-1 flex flex-col h-full overflow-hidden bg-slate-950">
          {/* Top Panel: Monaco SQL Editor */}
          <div style={{ height: `${editorHeightPercent}%` }} className="w-full relative">
            <SqlEditor
              value={sqlCode}
              onChange={setSqlCode}
              onExecute={handleExecuteQuery}
              schemas={schemas}
              theme={theme}
            />
          </div>

          {/* Resizable Divider */}
          <div
            onMouseDown={handleMouseDownSplitter}
            className="h-2 bg-slate-800 hover:bg-cyan-500/50 cursor-row-resize transition flex items-center justify-center shrink-0 z-20"
          >
            <div className="w-8 h-1 bg-slate-600 rounded-full"></div>
          </div>

          {/* Bottom Panel: Query Results Viewer */}
          <div style={{ height: `${100 - editorHeightPercent}%` }} className="w-full relative">
            <ResultsViewer
              result={queryResult}
              isExecuting={isExecuting}
              onCancel={activeJob ? handleCancelQuery : undefined}
            />
          </div>
        </main>
      </div>
      )}

      {/* Table Sample Data Preview Modal */}
      <SamplePreviewModal
        tableName={previewTableName}
        sampleData={previewSampleData}
        isLoading={isLoadingPreview}
        onClose={() => setPreviewTableName(null)}
        onInsertQuery={handleInsertQuery}
      />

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
        onSelectEnvironment={(env) => setActiveEnvironment(env)}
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
