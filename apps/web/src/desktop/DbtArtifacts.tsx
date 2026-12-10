import { useEffect, useRef, useState } from 'react';
import type { WorkspaceClient, DbtArtifact } from './client';
export function DbtArtifacts({ client, taskId }: { client: WorkspaceClient; taskId: string }) {
  const [content, setContent] = useState(''); const [error, setError] = useState('');
  const [truncated, setTruncated] = useState(false); const generation = useRef(0);
  useEffect(() => () => { generation.current += 1; }, []);
  const load = async (kind: DbtArtifact) => {
    const ticket = ++generation.current; setContent(''); setError(''); setTruncated(false);
    try {
      const artifact = await client.getDbtArtifact(taskId, kind);
      if (ticket !== generation.current) return;
      setContent(artifact.content); setTruncated(artifact.truncated);
    } catch (error) { if (ticket === generation.current) setError(String(error)); }
  };
  return <section aria-label="dbt artifacts" className="desktop-artifacts">
    <h2>dbt artifacts</h2>
    {(['logs', 'run_results', 'manifest', 'runtime_log'] as const).map((kind) => <button key={kind} onClick={() => { void load(kind); }}>{kind.replaceAll('_', ' ')}</button>)}
    {error && <p role="alert">{error}</p>}{truncated && <p>Showing the first 256 KiB.</p>}
    <pre>{content}</pre>
  </section>;
}
