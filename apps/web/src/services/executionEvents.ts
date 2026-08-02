import { API_BASE_URL } from './api';
import type { QueryExecutionRecord } from './api';

const EVENT_TYPES = ['queued', 'running', 'completed', 'failed', 'cancelled'];

export function subscribeToExecutionEvents(
  workspaceId: string,
  onEvent: (job: QueryExecutionRecord) => void,
  onOpen: () => void
): () => void {
  const source = new EventSource(`${API_BASE_URL}/workspaces/${workspaceId}/executions/events`);
  const receive = (event: Event) => {
    try {
      onEvent(JSON.parse((event as MessageEvent).data));
    } catch (error) {
      console.warn('Failed to parse execution event:', error);
    }
  };
  EVENT_TYPES.forEach((type) => source.addEventListener(type, receive));
  source.onopen = onOpen;
  source.onerror = () => console.warn('Execution event stream disconnected; reconnecting...');
  return () => source.close();
}
