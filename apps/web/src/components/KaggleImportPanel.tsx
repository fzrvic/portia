import { useEffect, useState } from 'react';
import {
  AlertCircle,
  CheckCircle2,
  CloudDownload,
  ExternalLink,
  LoaderCircle,
  Search,
} from 'lucide-react';
import type { DatasetImportJob, KaggleFile, KaggleSearchResult } from '../services/api';

interface KaggleImportPanelProps {
  onSearch: (title: string) => Promise<KaggleSearchResult[]>;
  onStart: (input: {
    datasetRef: string;
    fileName: string;
    name: string;
    description?: string;
    termsAcknowledged: boolean;
  }) => Promise<DatasetImportJob>;
  onGetJob: (jobId: string) => Promise<DatasetImportJob>;
  onCompleted: () => Promise<void>;
}

const activeStates = new Set(['QUEUED', 'RUNNING']);

function formatBytes(bytes?: number) {
  if (bytes === undefined || bytes === null) return 'size unavailable';
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(bytes >= 1024 * 1024 * 1024 ? 1 : 0)} MB`;
}

function isZip(name: string) {
  return name.toLowerCase().endsWith('.zip');
}

export function KaggleImportPanel({ onSearch, onStart, onGetJob, onCompleted }: KaggleImportPanelProps) {
  const [title, setTitle] = useState('');
  const [results, setResults] = useState<KaggleSearchResult[]>([]);
  const [selection, setSelection] = useState<{ result: KaggleSearchResult; file: KaggleFile } | null>(null);
  const [termsAcknowledged, setTermsAcknowledged] = useState(false);
  const [job, setJob] = useState<DatasetImportJob | null>(null);
  const [busy, setBusy] = useState<'search' | 'start' | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!job || !activeStates.has(job.status)) return;
    let cancelled = false;
    const poll = async () => {
      try {
        const updated = await onGetJob(job.id);
        if (cancelled) return;
        setJob(updated);
        if (updated.status === 'COMPLETED') await onCompleted();
      } catch (reason) {
        if (!cancelled) setError(reason instanceof Error ? reason.message : String(reason));
      }
    };
    const timer = window.setTimeout(poll, 1500);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [job, onCompleted, onGetJob]);

  const search = async (event: React.FormEvent) => {
    event.preventDefault();
    setBusy('search');
    setError(null);
    setSelection(null);
    setTermsAcknowledged(false);
    try {
      setResults(await onSearch(title));
    } catch (reason) {
      setResults([]);
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(null);
    }
  };

  const start = async () => {
    if (!selection || !termsAcknowledged) return;
    setBusy('start');
    setError(null);
    try {
      setJob(await onStart({
        datasetRef: selection.result.datasetRef,
        fileName: selection.file.name,
        name: selection.result.title,
        description: selection.result.subtitle,
        termsAcknowledged,
      }));
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(null);
    }
  };

  const progress = job && job.max_bytes > 0 ? Math.min(100, Math.round((job.bytes_downloaded / job.max_bytes) * 100)) : 0;

  return (
    <section className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 sm:p-5">
      <div className="mb-4 flex items-start gap-2">
        <CloudDownload className="mt-0.5 h-4 w-4 shrink-0 text-violet-300" aria-hidden="true" />
        <div>
          <h3 className="text-sm font-semibold text-slate-100">Import from Kaggle</h3>
          <p className="mt-1 text-xs text-slate-400">Search dataset titles, then choose SQLite or a ZIP containing exactly one SQLite file.</p>
        </div>
      </div>

      <form onSubmit={search} className="flex flex-col gap-2 sm:flex-row">
        <label className="sr-only" htmlFor="kaggle-title-search">Kaggle dataset title</label>
        <div className="relative flex-1">
          <Search className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-slate-500" aria-hidden="true" />
          <input id="kaggle-title-search" value={title} onChange={(event) => setTitle(event.target.value)} minLength={2} required placeholder="Search Kaggle by title" className="w-full rounded-md border border-slate-700 bg-slate-950 py-2 pl-9 pr-3 text-sm text-slate-200 placeholder:text-slate-600 focus:outline-none focus:ring-2 focus:ring-violet-500/60" />
        </div>
        <button type="submit" disabled={busy !== null || activeStates.has(job?.status || '')} className="inline-flex min-h-10 items-center justify-center gap-2 rounded-md bg-violet-600 px-4 text-sm font-semibold text-white transition hover:bg-violet-500 disabled:cursor-not-allowed disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-violet-400">
          {busy === 'search' ? <LoaderCircle className="h-4 w-4 animate-spin" aria-hidden="true" /> : <Search className="h-4 w-4" aria-hidden="true" />} Search
        </button>
      </form>

      {error && <div role="alert" className="mt-3 flex gap-2 rounded-md border border-rose-500/40 bg-rose-950/30 px-3 py-2 text-xs text-rose-200"><AlertCircle className="h-4 w-4 shrink-0" aria-hidden="true" />{error}</div>}

      {job && <div className={`mt-4 rounded-lg border p-3 text-sm ${job.status === 'FAILED' ? 'border-rose-500/40 bg-rose-950/20 text-rose-200' : job.status === 'COMPLETED' ? 'border-emerald-500/40 bg-emerald-950/20 text-emerald-200' : 'border-violet-500/40 bg-violet-950/20 text-violet-100'}`} role="status">
        <div className="flex items-center gap-2 font-medium">
          {activeStates.has(job.status) ? <LoaderCircle className="h-4 w-4 animate-spin" aria-hidden="true" /> : job.status === 'COMPLETED' ? <CheckCircle2 className="h-4 w-4" aria-hidden="true" /> : <AlertCircle className="h-4 w-4" aria-hidden="true" />}
          {job.status === 'QUEUED' ? 'Kaggle import queued' : job.status === 'RUNNING' ? 'Downloading and validating SQLite' : job.status === 'COMPLETED' ? 'Kaggle SQLite added to the repository' : 'Kaggle import failed'}
        </div>
        {activeStates.has(job.status) && <><div className="mt-2 h-1.5 overflow-hidden rounded-full bg-slate-800"><div className="h-full rounded-full bg-violet-400 transition-all" style={{ width: `${progress}%` }} /></div><p className="mt-1 text-xs opacity-80">{formatBytes(job.bytes_downloaded)} downloaded · limit {formatBytes(job.max_bytes)}</p></>}
        {job.status === 'FAILED' && <p className="mt-1 text-xs">{job.error_message || 'The import could not be completed. Search again to retry.'}</p>}
      </div>}

      {results.length > 0 && <div className="mt-4 space-y-3" aria-live="polite">
        {results.map((result) => <article key={result.datasetRef} className="rounded-lg border border-slate-800 bg-slate-950/50 p-3">
          <div className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
            <div><h4 className="text-sm font-semibold text-slate-200">{result.title}</h4><p className="mt-0.5 text-xs text-slate-400">{result.subtitle || result.datasetRef}</p></div>
            <a href={result.url} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 text-xs text-violet-300 hover:text-violet-200 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-violet-400">View source <ExternalLink className="h-3 w-3" aria-hidden="true" /></a>
          </div>
          <p className="mt-2 text-[11px] text-slate-500">{result.licenseName ? `License: ${result.licenseName}` : 'License details are available on Kaggle'}{result.version ? ` · Version ${result.version}` : ''}</p>
          <div className="mt-3 flex flex-wrap gap-2">{result.files.map((file) => {
            const selected = selection?.result.datasetRef === result.datasetRef && selection.file.name === file.name;
            return <button type="button" key={file.name} disabled={activeStates.has(job?.status || '')} onClick={() => { setSelection({ result, file }); setTermsAcknowledged(false); }} className={`rounded-md border px-2.5 py-1.5 text-xs transition focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-violet-400 ${selected ? 'border-violet-400 bg-violet-500/15 text-violet-100' : 'border-slate-700 text-slate-300 hover:border-slate-600 hover:bg-slate-800'} disabled:cursor-not-allowed disabled:opacity-50`}>{file.name} {isZip(file.name) && <span className="text-violet-300">ZIP</span>} <span className="text-slate-500">({formatBytes(file.sizeBytes)})</span></button>;
          })}</div>
        </article>)}</div>}

      {results.length === 0 && !error && title && busy !== 'search' && <p className="mt-3 text-xs text-slate-500">No Kaggle datasets with SQLite files or supported ZIPs were found for this title.</p>}

      {selection && <div className="mt-4 rounded-lg border border-violet-500/30 bg-violet-950/20 p-3">
        <p className="text-xs font-medium text-violet-100">Selected: {selection.file.name}{isZip(selection.file.name) ? ' (must contain exactly one SQLite file)' : ''} from {selection.result.title}</p>
        <label className="mt-3 flex cursor-pointer items-start gap-2 text-xs text-slate-300"><input type="checkbox" checked={termsAcknowledged} onChange={(event) => setTermsAcknowledged(event.target.checked)} className="mt-0.5 h-4 w-4 rounded border-slate-600 bg-slate-950 text-violet-500 focus:ring-violet-500" />I reviewed the Kaggle source and its license before importing.</label>
        <button type="button" disabled={!termsAcknowledged || busy !== null || activeStates.has(job?.status || '')} onClick={start} className="mt-3 inline-flex min-h-10 items-center gap-2 rounded-md bg-violet-600 px-3 text-sm font-semibold text-white hover:bg-violet-500 disabled:cursor-not-allowed disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-violet-400">{busy === 'start' ? <LoaderCircle className="h-4 w-4 animate-spin" aria-hidden="true" /> : <CloudDownload className="h-4 w-4" aria-hidden="true" />} Import selected source</button>
      </div>}
    </section>
  );
}
