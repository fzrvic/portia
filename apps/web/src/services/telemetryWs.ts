export interface QueryExecutionEvent {
  id: string;
  workspace_id: string;
  query_engine_id?: string;
  dataset_id?: string;
  sql_text: string;
  status: string; // 'RUNNING', 'COMPLETED', 'FAILED'
  execution_time_ms?: number;
  row_count?: number;
  error_message?: string;
}

class TelemetryWsClient {
  private ws: WebSocket | null = null;
  private workspaceId: string | null = null;
  private listeners: Array<(event: QueryExecutionEvent) => void> = [];

  public connect(workspaceId: string) {
    if (this.workspaceId === workspaceId && this.ws && this.ws.readyState === WebSocket.OPEN) {
      return;
    }

    this.disconnect();
    this.workspaceId = workspaceId;

    try {
      const wsUrl = `ws://localhost:4000/ws/workspaces/${workspaceId}`;
      const socket = new WebSocket(wsUrl);

      socket.onopen = () => {
        console.log(`⚡ WebSocket streaming connected for workspace ${workspaceId}`);
      };

      socket.onmessage = (event) => {
        try {
          const data: QueryExecutionEvent = JSON.parse(event.data);
          this.listeners.forEach((fn) => fn(data));
        } catch (err) {
          console.warn('Failed to parse WebSocket telemetry event:', err);
        }
      };

      socket.onerror = (err) => {
        console.warn('WebSocket streaming warning:', err);
      };

      socket.onclose = () => {
        console.log('WebSocket streaming closed');
      };

      this.ws = socket;
    } catch (err) {
      console.warn('Could not establish WebSocket connection:', err);
    }
  }

  public sendExecutionEvent(event: QueryExecutionEvent) {
    if (this.ws && this.ws.readyState === WebSocket.OPEN) {
      this.ws.send(JSON.stringify(event));
    }
  }

  public onEvent(fn: (event: QueryExecutionEvent) => void) {
    this.listeners.push(fn);
    return () => {
      this.listeners = this.listeners.filter((l) => l !== fn);
    };
  }

  public disconnect() {
    if (this.ws) {
      this.ws.close();
      this.ws = null;
    }
    this.workspaceId = null;
  }
}

export const telemetryWs = new TelemetryWsClient();
