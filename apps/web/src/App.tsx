import { useState, useEffect, useCallback } from 'react';
import { Navbar } from './components/Navbar';
import { Sidebar } from './components/Sidebar';
import { SqlEditor } from './components/SqlEditor';
import { ResultsViewer } from './components/ResultsViewer';
import { SamplePreviewModal } from './components/SamplePreviewModal';
import { ShortcutsModal } from './components/ShortcutsModal';
import { LoadingProgressOverlay } from './components/LoadingProgressOverlay';
import { QueryHistoryDrawer } from './components/QueryHistoryDrawer';
import { EnvironmentSelectorModal } from './components/EnvironmentSelectorModal';
import { DatasetLoadingOverlay } from './components/DatasetLoadingOverlay';
import {
  initDuckDB,
  executeQuery,
  getSchema,
  getTableSample,
  loadSQLiteBuffer,
} from './services/duckdb';
import type { TableSchema, QueryResult, InitProgress } from './services/duckdb';
import { SAMPLE_DATASETS, loadSampleDataset } from './services/sampleData';
import {
  fetchMe,
  createWorkspace,
  fetchQueryExecutions,
  fetchDataEnvironments,
  fetchEnvironmentSchema,
  createDataEnvironment,
  queryBackendSqlite,
  loadDatasetIntoEnvironment,
} from './services/api';
import type { Workspace, QueryExecutionRecord, DataEnvironment } from './services/api';
import { telemetryWs } from './services/telemetryWs';
import type { QueryExecutionEvent } from './services/telemetryWs';

export function App() {
  const [isInitializing, setIsInitializing] = useState(true);
  const [isEngineReady, setIsEngineReady] = useState(false);
  const [initProgress, setInitProgress] = useState<InitProgress | null>(null);
  const [initError, setInitError] = useState<string | null>(null);
  const [retryCount, setRetryCount] = useState(0);

  // Backend Workspace & Environment state
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [activeWorkspace, setActiveWorkspace] = useState<Workspace | null>(null);
  const [environments, setEnvironments] = useState<DataEnvironment[]>([]);
  const [activeEnvironment, setActiveEnvironment] = useState<DataEnvironment | null>(null);
  const [isEnvSelectorOpen, setIsEnvSelectorOpen] = useState(false);

  const [executions, setExecutions] = useState<QueryExecutionRecord[]>([]);
  const [isHistoryOpen, setIsHistoryOpen] = useState(false);

  const [activeDatasetId, setActiveDatasetId] = useState<string>('chinook');
  const [activeDatasetName, setActiveDatasetName] = useState<string>('Chinook Music Store');
  const [isLoadingDataset, setIsLoadingDataset] = useState(false);
  const [schemas, setSchemas] = useState<TableSchema[]>([]);

  // Editor and execution state
  const [sqlCode, setSqlCode] = useState<string>(
    `-- Welcome to LearnSQL Workbench powered by DuckDB WASM!\n-- Write SQL queries below and press Ctrl+Enter (or click "Run Query")\n\nSELECT \n  a.name AS artist_name,\n  COUNT(t.track_id) AS total_tracks,\n  ROUND(AVG(t.unit_price), 2) AS avg_price\nFROM artists a\nJOIN albums al ON a.artist_id = al.artist_id\nJOIN tracks t ON al.album_id = t.album_id\nGROUP BY a.artist_id, a.name\nHAVING total_tracks > 3\nORDER BY total_tracks DESC;\n`
  );

  const [queryResult, setQueryResult] = useState<QueryResult | null>(null);
  const [isExecuting, setIsExecuting] = useState(false);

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

  // Setup DuckDB WASM Engine with real-time download progress tracking
  const setupEngine = useCallback(async () => {
    try {
      setIsInitializing(true);
      setInitError(null);

      await initDuckDB((prog) => {
        setInitProgress(prog);
      });

      setIsEngineReady(true);
      await handleSelectDataset('chinook');
    } catch (err: any) {
      console.error('Engine startup error:', err);
      setInitError(err?.message || String(err));
    } finally {
      setIsInitializing(false);
    }
  }, []);

  useEffect(() => {
    setupEngine();
  }, [setupEngine]);

  // Connect to backend API & WebSocket telemetry
  useEffect(() => {
    async function loadBackendData() {
      const data = await fetchMe();
      if (data && data.workspaces.length > 0) {
        setWorkspaces(data.workspaces);
        const defaultWs = data.workspaces[0];
        setActiveWorkspace(defaultWs);

        // Load execution history and Data Environments
        const [history, envs] = await Promise.all([
          fetchQueryExecutions(defaultWs.id),
          fetchDataEnvironments(defaultWs.id),
        ]);

        setExecutions(history);
        setEnvironments(envs);

        if (envs.length > 0) {
          setActiveEnvironment(envs[0]);
        } else {
          // Default local environment fallback
          const defaultLocalEnv: DataEnvironment = {
            id: 'local-default',
            workspace_id: defaultWs.id,
            name: 'Local DuckDB WASM Environment',
            provider_type: 'LOCAL',
            engine_type: 'DUCKDB_WASM',
            storage_type: 'LOCAL_VFS',
            config: {},
            created_at: new Date().toISOString(),
          };
          setEnvironments([defaultLocalEnv]);
          setActiveEnvironment(defaultLocalEnv);
        }

        // Connect WebSocket streaming
        telemetryWs.connect(defaultWs.id);
      }
    }
    loadBackendData();

    // Listen to streaming execution telemetry events from WebSocket
    const unsubscribe = telemetryWs.onEvent((event) => {
      setExecutions((prev) => {
        const existingIdx = prev.findIndex((e) => e.id === event.id);
        const record: QueryExecutionRecord = {
          id: event.id,
          workspace_id: event.workspace_id,
          query_engine_id: event.query_engine_id,
          dataset_id: event.dataset_id,
          sql_text: event.sql_text,
          status: event.status,
          execution_time_ms: event.execution_time_ms,
          row_count: event.row_count,
          error_message: event.error_message,
          executed_at: new Date().toISOString(),
        };

        if (existingIdx >= 0) {
          const updated = [...prev];
          updated[existingIdx] = record;
          return updated;
        }
        return [record, ...prev];
      });
    });

    return () => {
      unsubscribe();
      telemetryWs.disconnect();
    };
  }, []);

  const handleSelectWorkspace = async (ws: Workspace) => {
    setActiveWorkspace(ws);
    const [history, envs] = await Promise.all([
      fetchQueryExecutions(ws.id),
      fetchDataEnvironments(ws.id),
    ]);

    setExecutions(history);
    setEnvironments(envs);

    if (envs.length > 0) {
      setActiveEnvironment(envs[0]);
    }
    telemetryWs.connect(ws.id);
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
    providerType: 'LOCAL' | 'SQLITE',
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

  const handleRetryInit = () => {
    setRetryCount((c) => c + 1);
    setupEngine();
  };

  const refreshSchema = useCallback(async () => {
    if (activeEnvironment?.provider_type === 'SQLITE' && activeWorkspace) {
      const backendSchemas = await fetchEnvironmentSchema(activeWorkspace.id, activeEnvironment.id);
      setSchemas(backendSchemas);
    } else {
      const tableSchemas = await getSchema();
      setSchemas(tableSchemas);
    }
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

      if (activeEnvironment?.provider_type === 'SQLITE' && activeWorkspace) {
        setDatasetLoadingMsg(`DataLoader: Provisioning '${ds.name}' into backend Data Repository...`);
        await loadDatasetIntoEnvironment(activeWorkspace.id, activeEnvironment.id, datasetId);
      } else {
        setDatasetLoadingMsg(`DataLoader: Downloading '${ds.name}' binary from Data Source into VFS...`);
        await loadSampleDataset(datasetId);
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

  const handleFileUpload = async (file: File) => {
    setIsLoadingDataset(true);
    try {
      const buffer = new Uint8Array(await file.arrayBuffer());
      const fileName = file.name;
      const schemaName = await loadSQLiteBuffer(fileName, buffer);
      setActiveDatasetId('custom');
      setActiveDatasetName(`Uploaded: ${file.name} (${schemaName})`);
      await refreshSchema();
      setSqlCode(`-- Loaded custom SQLite file: ${file.name}\nSELECT * FROM information_schema.tables;`);
    } catch (err) {
      console.error('Failed to load custom SQLite file:', err);
      alert(`Error loading file ${file.name}: ${err}`);
    } finally {
      setIsLoadingDataset(false);
    }
  };

  const handleExecuteQuery = async (queryToRun: string) => {
    setIsExecuting(true);
    const executionId = crypto.randomUUID();
    const currentWorkspaceId = activeWorkspace ? activeWorkspace.id : '00000000-0000-0000-0000-000000000000';

    // Broadcast RUNNING event via WebSocket
    const runningEvt: QueryExecutionEvent = {
      id: executionId,
      workspace_id: currentWorkspaceId,
      sql_text: queryToRun,
      status: 'RUNNING',
    };
    telemetryWs.sendExecutionEvent(runningEvt);

    let res: QueryResult;

    // Check if active environment is Backend SQLITE
    if (activeEnvironment?.provider_type === 'SQLITE') {
      res = await queryBackendSqlite(currentWorkspaceId, activeEnvironment.id, queryToRun);
    } else {
      // Execute local DuckDB WASM query
      res = await executeQuery(queryToRun);
    }

    setQueryResult(res);
    setIsExecuting(false);

    // Broadcast COMPLETED or FAILED event via WebSocket
    const completionEvt: QueryExecutionEvent = {
      id: executionId,
      workspace_id: currentWorkspaceId,
      sql_text: queryToRun,
      status: res.error ? 'FAILED' : 'COMPLETED',
      execution_time_ms: res.executionTimeMs,
      row_count: res.rowCount,
      error_message: res.error,
    };
    telemetryWs.sendExecutionEvent(completionEvt);

    if (activeEnvironment?.provider_type === 'LOCAL') {
      refreshSchema();
    }
  };

  const handlePreviewTable = async (tableName: string) => {
    setPreviewTableName(tableName);
    setIsLoadingPreview(true);
    const sample = await getTableSample(tableName, 25);
    setPreviewSampleData(sample);
    setIsLoadingPreview(false);
  };

  const handleInsertQuery = (query: string) => {
    setSqlCode((prev) => (prev.trim() ? `${prev}\n\n${query}` : query));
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
        isEngineReady={isEngineReady}
        isInitializing={isInitializing}
        progress={initProgress}
        workspaces={workspaces}
        activeWorkspace={activeWorkspace}
        activeEnvironment={activeEnvironment}
        onSelectWorkspace={handleSelectWorkspace}
        onCreateWorkspace={handleCreateWorkspace}
        onOpenEnvironmentSelector={() => setIsEnvSelectorOpen(true)}
        onOpenHistory={() => setIsHistoryOpen(true)}
        theme={theme}
        onToggleTheme={() => setTheme((t) => (t === 'dark' ? 'light' : 'dark'))}
        onOpenShortcuts={() => setIsShortcutsOpen(true)}
        onFileUpload={handleFileUpload}
      />

      {/* Main Workspace split */}
      <div className="flex-1 flex overflow-hidden relative">
        {/* Left Sidebar */}
        <Sidebar
          activeDatasetId={activeDatasetId}
          isLoadingDataset={isLoadingDataset}
          schemas={schemas}
          onSelectDataset={handleSelectDataset}
          onPreviewTable={handlePreviewTable}
          onInsertQuery={handleInsertQuery}
          onFileUpload={handleFileUpload}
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
            <ResultsViewer result={queryResult} isExecuting={isExecuting} />
          </div>
        </main>
      </div>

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

      {/* WASM Download & Loading Progress Overlay */}
      <LoadingProgressOverlay
        progress={initProgress}
        error={initError}
        retryCount={retryCount}
        onRetry={handleRetryInit}
      />
    </div>
  );
}
export default App;
