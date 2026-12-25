import { useEffect, useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { createUrlImportJob, fetchUrlImportJob } from '../services/api';
import type { UrlImportJob } from '../services/api';

import { savedUrlImportJob, saveUrlImportJob } from '../services/urlImportSession';

interface UrlImportPanelProps {
  workspaceId: string;
  enabled: boolean;
  onCompleted: (assetId: string, signal: AbortSignal) => Promise<void>;
}

const fieldClass = 'mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm';
const isActive = (job: UrlImportJob) => job.status === 'QUEUED' || job.status === 'RUNNING';

export function UrlImportPanel({ workspaceId, enabled, onCompleted }: UrlImportPanelProps) {
  const [url, setUrl] = useState('');
  const [name, setName] = useState('');
  const [fileName, setFileName] = useState('');
  const [description, setDescription] = useState('');
  const [jobId, setJobId] = useState(() => savedUrlImportJob(workspaceId));
  const [job, setJob] = useState<UrlImportJob | null>(null);
  const [error, setError] = useState('');
  const [checking, setChecking] = useState(0);
  const [submitting, setSubmitting] = useState(false);
  const pendingSubmit = useRef<AbortController | null>(null);
  const completion = useRef(onCompleted);

  useEffect(() => { completion.current = onCompleted; }, [onCompleted]);
  useEffect(() => () => pendingSubmit.current?.abort(), []);

  useEffect(() => {
    if (!jobId) return;
    const controller = new AbortController();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const poll = async () => {
      try {
        const updated = await fetchUrlImportJob(workspaceId, jobId, controller.signal);
        if (controller.signal.aborted) return;
        if (!updated) {
          saveUrlImportJob(workspaceId, null);
          setJobId(null);
          setJob(null);
          setError('URL import job not found in this workspace.');
          return;
        }
        if (updated.workspace_id !== workspaceId) return;
        setJob(updated);
        setError('');
        if (isActive(updated)) {
          timer = setTimeout(poll, 1000);
        } else {
          if (updated.status === 'COMPLETED' && updated.raw_asset_id) {
            await completion.current(updated.raw_asset_id, controller.signal);
          }
          if (!controller.signal.aborted) saveUrlImportJob(workspaceId, null);
        }
      } catch (reason) {
        if (!controller.signal.aborted) setError((reason as Error).message);
      }
    };
    void poll();
    return () => {
      controller.abort();
      clearTimeout(timer);
    };
  }, [workspaceId, jobId, checking]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!enabled || pendingSubmit.current || (jobId && (!job || isActive(job)))) return;
    const source = url.trim();
    try {
      const parsed = new URL(source);
      if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') throw new Error();
    } catch {
      setError('Enter a direct HTTP or HTTPS file link.');
      return;
    }
    const controller = new AbortController();
    pendingSubmit.current = controller;
    setSubmitting(true);
    setError('');
    try {
      const created = await createUrlImportJob(workspaceId, {
        url: source,
        name: name.trim() || undefined,
        description: description.trim() || undefined,
        file_name: fileName.trim() || undefined,
      }, controller.signal);
      if (controller.signal.aborted || created.workspace_id !== workspaceId) return;
      saveUrlImportJob(workspaceId, created.id);
      setJob(created);
      setJobId(created.id);
      setUrl('');
    } catch (reason) {
      if (!controller.signal.aborted) setError((reason as Error).message || 'Could not submit the import.');
    } finally {
      pendingSubmit.current = null;
      if (!controller.signal.aborted) setSubmitting(false);
    }
  }

  const active = Boolean(jobId && (!job || isActive(job)));
  const mb = (bytes: number) => `${(bytes / 1024 / 1024).toFixed(2)} MiB`;
  return (
    <div className="space-y-4">
      <h3 className="text-sm font-semibold">Import from URL</h3>
      {enabled ? (
        <form onSubmit={submit} className="space-y-3">
          <label className="block text-sm">
            Public file URL
            <input required type="url" maxLength={8192} value={url} onChange={(event) => setUrl(event.target.value)}
              placeholder="https://example.com/data.csv" className={fieldClass} autoComplete="off" />
          </label>
          <p className="text-xs text-slate-600">Use a direct link to a CSV, JSON Lines, Parquet, SQLite, or ZIP file.</p>
          <label className="block text-sm">Display name (optional)
            <input value={name} onChange={(event) => setName(event.target.value)} className={fieldClass} />
          </label>
          <label className="block text-sm">Filename override (optional)
            <input maxLength={255} value={fileName} onChange={(event) => setFileName(event.target.value)} className={fieldClass} />
          </label>
          <label className="block text-sm">Description (optional)
            <textarea maxLength={4096} value={description} onChange={(event) => setDescription(event.target.value)} className={fieldClass} />
          </label>
          <button type="submit" disabled={active || submitting}
            className="rounded-lg bg-cyan-700 px-4 py-2 text-sm font-medium text-white disabled:opacity-50">
            {submitting ? 'Submitting…' : 'Import file'}
          </button>
        </form>
      ) : <p className="text-sm text-slate-600">New URL imports are unavailable.</p>}
      {active && !job && <p role="status" className="text-sm">Checking import status…</p>}
      {job && (
        <div role="status" className="space-y-2 text-sm">
          <p>{job.status === 'RUNNING' ? 'Importing' : job.status.charAt(0) + job.status.slice(1).toLowerCase()}
            {job.status === 'RUNNING' ? ` · ${mb(job.bytes_downloaded)} downloaded` : ''}
          </p>
          {job.status === 'RUNNING' && (
            <progress aria-label="Download progress"
              {...(job.total_bytes ? { max: job.total_bytes, value: job.bytes_downloaded } : {})} />
          )}
          {job.error_message && <p className="text-red-700">{job.error_message}</p>}
        </div>
      )}
      {error && <p role="alert" className="text-sm text-red-700">{error}</p>}
      {error && jobId && (
        <button type="button" className="text-sm font-medium text-cyan-700" onClick={() => setChecking(checking + 1)}>
          Check status again
        </button>
      )}
    </div>
  );
}
