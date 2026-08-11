import { useEffect, useState, useRef } from 'react';
import {
  AlertCircle,
  CheckCircle2,
  CloudDownload,
  FolderOpen,
  LoaderCircle,
  Settings,
} from 'lucide-react';
import type { GoogleDriveImportJob } from '../services/api';

interface GoogleDriveImportPanelProps {
  onStart: (input: {
    fileId: string;
    fileName: string;
    name: string;
    description?: string;
  }) => Promise<GoogleDriveImportJob>;
  onGetJob: (jobId: string) => Promise<GoogleDriveImportJob>;
  onCompleted: () => Promise<void>;
}

const activeStates = new Set(['QUEUED', 'RUNNING']);

function formatBytes(bytes?: number) {
  if (bytes === undefined || bytes === null) return 'size unavailable';
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(bytes >= 1024 * 1024 * 1024 ? 1 : 0)} MB`;
}

export function GoogleDriveImportPanel({ onStart, onGetJob, onCompleted }: GoogleDriveImportPanelProps) {
  const [job, setJob] = useState<GoogleDriveImportJob | null>(null);
  const [busy, setBusy] = useState<'loading' | 'auth' | 'start' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [customName, setCustomName] = useState('');
  const [customDescription, setCustomDescription] = useState('');
  const [selectedFile, setSelectedFile] = useState<{ id: string; name: string; size?: number } | null>(null);
  const [libsReady, setLibsReady] = useState(false);

  const tokenClientRef = useRef<any>(null);

  const clientId = import.meta.env.VITE_GOOGLE_CLIENT_ID || '';
  const developerKey = import.meta.env.VITE_GOOGLE_DEVELOPER_KEY || '';
  const appId = import.meta.env.VITE_GOOGLE_APP_ID || '';
  const isConfigured = Boolean(clientId && developerKey && appId);

  // Poll job status if active
  useEffect(() => {
    if (!job || !activeStates.has(job.status)) return;
    let cancelled = false;
    const poll = async () => {
      try {
        const updated = await onGetJob(job.id);
        if (cancelled) return;
        setJob(updated);
        if (updated.status === 'COMPLETED') {
          await onCompleted();
        }
      } catch (reason) {
        if (!cancelled) {
          setError(reason instanceof Error ? reason.message : String(reason));
        }
      }
    };
    const timer = window.setTimeout(poll, 1500);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [job, onGetJob, onCompleted]);

  // Load Google SDK script files dynamically
  useEffect(() => {
    if (!isConfigured) return;

    let cancelled = false;
    setBusy('loading');

    const loadScripts = async () => {
      try {
        // Load gsi script
        await new Promise<void>((resolve, reject) => {
          if (document.querySelector('script[src="https://accounts.google.com/gsi/client"]')) {
            resolve();
            return;
          }
          const script = document.createElement('script');
          script.src = 'https://accounts.google.com/gsi/client';
          script.async = true;
          script.defer = true;
          script.onload = () => resolve();
          script.onerror = () => reject(new Error('Failed to load Google Identity client'));
          document.body.appendChild(script);
        });

        // Load gapi script
        await new Promise<void>((resolve, reject) => {
          if (document.querySelector('script[src="https://apis.google.com/js/api.js"]')) {
            resolve();
            return;
          }
          const script = document.createElement('script');
          script.src = 'https://apis.google.com/js/api.js';
          script.async = true;
          script.defer = true;
          script.onload = () => resolve();
          script.onerror = () => reject(new Error('Failed to load Google API client'));
          document.body.appendChild(script);
        });

        if (cancelled) return;

        // Load GAPI picker client module
        const gapi = (window as any).gapi;
        await new Promise<void>((resolve) => {
          gapi.load('picker', { callback: resolve });
        });

        if (cancelled) return;

        // Initialize GIS Client Token Client
        const google = (window as any).google;
        tokenClientRef.current = google.accounts.oauth2.initTokenClient({
          client_id: clientId,
          scope: 'https://www.googleapis.com/auth/drive.readonly',
          callback: (response: any) => {
            if (response.error !== undefined) {
              setError(`Google Sign-In failed: ${response.error}`);
              setBusy(null);
              return;
            }
            openPicker(response.access_token);
          },
        });

        setLibsReady(true);
        setBusy(null);
      } catch (err: any) {
        if (!cancelled) {
          setError(err.message || 'Error loading Google SDKs');
          setBusy(null);
        }
      }
    };

    loadScripts();

    return () => {
      cancelled = true;
    };
  }, [isConfigured, clientId]);

  const triggerPicker = () => {
    if (!libsReady || !tokenClientRef.current) {
      setError('Google SDK is not loaded yet. Please wait a moment.');
      return;
    }
    setError(null);
    setBusy('auth');
    tokenClientRef.current.requestAccessToken({ prompt: 'consent' });
  };

  const openPicker = (accessToken: string) => {
    const google = (window as any).google;
    try {
      const picker = new google.picker.PickerBuilder()
        .addView(google.picker.ViewId.DOCS)
        .setOAuthToken(accessToken)
        .setDeveloperKey(developerKey)
        .setAppId(appId)
        .setCallback((data: any) => {
          if (data.action === google.picker.Action.PICKED) {
            const doc = data.docs[0];
            setSelectedFile({
              id: doc.id,
              name: doc.name,
              size: doc.sizeBytes,
            });
            const defaultName = doc.name.split('.').slice(0, -1).join('.') || doc.name;
            setCustomName(defaultName);
            setCustomDescription('');
            setError(null);
          }
          if (data.action === google.picker.Action.CANCEL) {
            setBusy(null);
          }
        })
        .build();
      picker.setVisible(true);
      setBusy(null);
    } catch (err: any) {
      setError(`Failed to open Google Picker: ${err.message || err}`);
      setBusy(null);
    }
  };

  const startImport = async () => {
    if (!selectedFile) return;
    setError(null);
    setBusy('start');
    try {
      const newJob = await onStart({
        fileId: selectedFile.id,
        fileName: selectedFile.name,
        name: customName.trim() || selectedFile.name,
        description: customDescription.trim() || undefined,
      });
      setJob(newJob);
      setSelectedFile(null);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(null);
    }
  };

  const progress = job && job.max_bytes > 0
    ? Math.min(100, Math.round((job.bytes_downloaded / job.max_bytes) * 100))
    : 0;

  if (!isConfigured) {
    return (
      <section className="rounded-xl border border-amber-200 bg-amber-50 p-4 sm:p-5 text-amber-900 animate-fade-in">
        <div className="flex items-start gap-3">
          <Settings className="mt-0.5 h-5 w-5 shrink-0 text-amber-600 animate-pulse" aria-hidden="true" />
          <div>
            <h3 className="text-sm font-semibold text-amber-900">Google Drive Integration Disabled</h3>
            <p className="mt-1.5 text-xs text-amber-800 leading-relaxed">
              Google Drive Picker variables are not set in the client's env configuration. Please set the following values in your frontend environment:
            </p>
            <ul className="mt-2 list-inside list-disc text-xs font-mono text-amber-950 space-y-1">
              <li>VITE_GOOGLE_CLIENT_ID</li>
              <li>VITE_GOOGLE_DEVELOPER_KEY</li>
              <li>VITE_GOOGLE_APP_ID</li>
            </ul>
            <p className="mt-3 text-xs text-amber-800">
              For a detailed walkthrough on setting these credentials up, refer to the project plan at <code className="rounded bg-amber-100 px-1 font-mono text-[11px]">plan/google_drive_import_plan.md</code>.
            </p>
          </div>
        </div>
      </section>
    );
  }

  return (
    <section className="rounded-xl border border-slate-200 bg-white p-4 sm:p-5 text-slate-900 shadow-sm transition-all">
      <div className="mb-4 flex items-start gap-2">
        <FolderOpen className="mt-0.5 h-4 w-4 shrink-0 text-violet-600" aria-hidden="true" />
        <div>
          <h3 className="text-sm font-semibold text-slate-900">Import from Google Drive</h3>
          <p className="mt-1 text-xs text-slate-600">Connect to your Google account to select CSV, Parquet, JSONL, SQLite, or ZIP files.</p>
        </div>
      </div>

      <div className="flex flex-col gap-3 sm:flex-row sm:items-center">
        <button
          type="button"
          disabled={busy !== null || activeStates.has(job?.status || '')}
          onClick={triggerPicker}
          className="inline-flex min-h-10 items-center justify-center gap-2 rounded-md bg-violet-600 px-4 text-sm font-semibold text-white transition hover:bg-violet-500 disabled:cursor-not-allowed disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-violet-400 cursor-pointer shadow-xs"
        >
          {busy === 'loading' || busy === 'auth' ? (
            <LoaderCircle className="h-4 w-4 animate-spin" aria-hidden="true" />
          ) : (
            <FolderOpen className="h-4 w-4" aria-hidden="true" />
          )}
          Browse Google Drive
        </button>
        {busy === 'loading' && (
          <span className="text-xs text-slate-500 animate-pulse">Initializing Google SDK...</span>
        )}
      </div>

      {error && (
        <div role="alert" className="mt-3 flex gap-2 rounded-md border border-rose-300 bg-rose-50 px-3 py-2 text-xs text-rose-800">
          <AlertCircle className="h-4 w-4 shrink-0" aria-hidden="true" />
          {error}
        </div>
      )}

      {selectedFile && (
        <div className="mt-4 rounded-lg border border-violet-300 bg-violet-50 p-4 space-y-3 animate-slide-down">
          <div>
            <h4 className="text-xs font-semibold text-violet-900">Selected File details:</h4>
            <p className="text-xs text-slate-700 mt-1 font-mono">{selectedFile.name} ({formatBytes(selectedFile.size)})</p>
          </div>

          <div className="grid gap-2">
            <div>
              <label htmlFor="custom-asset-name" className="text-xs font-medium text-slate-700">Display Name</label>
              <input
                id="custom-asset-name"
                value={customName}
                onChange={(e) => setCustomName(e.target.value)}
                placeholder="Give this asset a friendly name"
                className="mt-1 w-full rounded-md border border-slate-300 bg-white px-3 py-1.5 text-xs text-slate-900 focus:outline-none focus:ring-2 focus:ring-violet-500"
              />
            </div>
            <div>
              <label htmlFor="custom-asset-desc" className="text-xs font-medium text-slate-700">Description (Optional)</label>
              <textarea
                id="custom-asset-desc"
                value={customDescription}
                onChange={(e) => setCustomDescription(e.target.value)}
                placeholder="Add details about the data or origin"
                rows={2}
                className="mt-1 w-full rounded-md border border-slate-300 bg-white px-3 py-1.5 text-xs text-slate-900 focus:outline-none focus:ring-2 focus:ring-violet-500"
              />
            </div>
          </div>

          <div className="flex gap-2">
            <button
              type="button"
              disabled={busy === 'start'}
              onClick={startImport}
              className="inline-flex min-h-8 items-center gap-2 rounded-md bg-violet-600 px-3 text-xs font-semibold text-white hover:bg-violet-500 disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer shadow-xs"
            >
              {busy === 'start' ? (
                <LoaderCircle className="h-3 w-3 animate-spin" aria-hidden="true" />
              ) : (
                <CloudDownload className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              Start Import
            </button>
            <button
              type="button"
              disabled={busy === 'start'}
              onClick={() => setSelectedFile(null)}
              className="inline-flex min-h-8 items-center rounded-md border border-slate-300 bg-white px-3 text-xs font-semibold text-slate-700 hover:bg-slate-50 cursor-pointer"
            >
              Cancel
            </button>
          </div>
        </div>
      )}

      {job && (
        <div className={`mt-4 rounded-lg border p-3 text-sm ${job.status === 'FAILED' ? 'border-rose-300 bg-rose-50 text-rose-800' : job.status === 'COMPLETED' ? 'border-emerald-300 bg-emerald-50 text-emerald-800' : 'border-violet-300 bg-violet-50 text-violet-900'}`} role="status">
          <div className="flex items-center gap-2 font-medium">
            {activeStates.has(job.status) ? (
              <LoaderCircle className="h-4 w-4 animate-spin" aria-hidden="true" />
            ) : job.status === 'COMPLETED' ? (
              <CheckCircle2 className="h-4 w-4 text-emerald-600" aria-hidden="true" />
            ) : (
              <AlertCircle className="h-4 w-4 text-rose-600" aria-hidden="true" />
            )}
            {job.status === 'QUEUED' ? 'Google Drive import queued' : job.status === 'RUNNING' ? 'Downloading and inspecting raw data asset' : job.status === 'COMPLETED' ? 'Google Drive asset added to raw repository' : 'Google Drive import failed'}
          </div>
          {activeStates.has(job.status) && (
            <>
              <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-slate-200">
                <div className="h-full rounded-full bg-violet-600 transition-all" style={{ width: `${progress}%` }} style-change="width" />
              </div>
              <p className="mt-1 text-xs opacity-80">{formatBytes(job.bytes_downloaded)} downloaded · limit {formatBytes(job.max_bytes)}</p>
            </>
          )}
          {job.status === 'FAILED' && (
            <p className="mt-1 text-xs">{job.error_message || 'The import could not be completed. Please select a different file and retry.'}</p>
          )}
        </div>
      )}
    </section>
  );
}
