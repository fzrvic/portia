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
import { SAMPLE_DATASETS } from './services/sampleData';
import {
  fetchMe,
  createWorkspace,
  fetchQueryExecutions,
  fetchDataEnvironments,
  fetchEnvironmentSchema,
  createDataEnvironment,
  queryEnvironment,
  loadDatasetIntoEnvironment,
} from './services/api';
import type { Workspace, QueryExecutionRecord, DataEnvironment, QueryResult, TableSchema } from './services/api';
import { telemetryWs } from './services/telemetryWs';
import type { QueryExecutionEvent } from './services/telemetryWs';

export function App() {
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
    `-- Welcome to the LearnSQL remote workbench.\n-- Queries run in the selected backend environment. Press Ctrl+Enter (or click "Run Query").\n\nSELECT \n  a.name AS artist_name,\n  COUNT(t.track_id) AS total_tracks,\n  ROUND(AVG(t.unit_price), 2) AS avg_price\nFROM artists a\nJOIN albums al ON a.artist_id = al.artist_id\nJOIN tracks t ON al.album_id = t.album_id\nGROUP BY a.artist_id, a.name\nHAVING total_tracks > 3\nORDER BY total_tracks DESC;\n`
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

        setActiveEnvironment(envs[0] ?? null);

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

    const res: QueryResult = activeEnvironment && activeWorkspace
      ? await queryEnvironment(currentWorkspaceId, activeEnvironment.id, queryToRun)
      : { columns: [], rows: [], executionTimeMs: 0, rowCount: 0, error: 'Select a remote data environment before running a query.' };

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

    refreshSchema();
  };

  const handlePreviewTable = async (tableName: string) => {
    setPreviewTableName(tableName);
    setIsLoadingPreview(true);
    const escapedTableName = tableName.replaceAll('"', '""');
    const sample = activeEnvironment && activeWorkspace
      ? await queryEnvironment(activeWorkspace.id, activeEnvironment.id, `SELECT * FROM "${escapedTableName}" LIMIT 25`)
      : null;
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
    </div>
  );
}
export default App;
