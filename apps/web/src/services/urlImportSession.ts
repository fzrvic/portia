const jobKey = (workspaceId: string) => `portia:url-import:${workspaceId}`;

export function savedUrlImportJob(workspaceId: string) {
  try {
    return sessionStorage.getItem(jobKey(workspaceId));
  } catch {
    return null;
  }
}

export function saveUrlImportJob(workspaceId: string, id: string | null) {
  try {
    if (id) sessionStorage.setItem(jobKey(workspaceId), id);
    else sessionStorage.removeItem(jobKey(workspaceId));
  } catch {
    // The job still runs if browser storage is disabled.
  }
}
