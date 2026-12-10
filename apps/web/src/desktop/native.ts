declare global {
  interface Window {
    __TAURI__?: { core: { invoke<T>(command: string, arguments_?: Record<string, unknown>): Promise<T> } };
  }
}
export function invokeDesktop<T>(command: string, arguments_?: Record<string, unknown>): Promise<T> {
  if (!window.__TAURI__) return Promise.reject(new Error('The desktop runtime is unavailable'));
  return window.__TAURI__.core.invoke<T>(command, arguments_);
}
export const invokeLocal = <T>(request: Record<string, unknown>): Promise<T> =>
  invokeDesktop<T>('local_workspace_request', { request });
