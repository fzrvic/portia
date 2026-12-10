import { useState } from 'react';

import { invokeDesktop } from './native';

interface ProofResult {
  imported_rows: number;
  total_amount: number;
  dbt_total_amount: number;
  run_directory: string;
}
export default function PackagingProof() {
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<ProofResult | null>(null);
  const [error, setError] = useState('');
  const run = async () => {
    setRunning(true); setError(''); setResult(null);
    try {
      const result = await invokeDesktop<ProofResult>('run_packaging_proof');
      setResult(result);
    } catch (error) { setError(String(error)); }
    finally { setRunning(false); }
  };
  return <main style={{ maxWidth: 760, margin: '60px auto', padding: 24 }}>
    <h1>Portia Desktop</h1>
    <p>Desktop packaging verification</p>
    <p>Import a bundled SQLite fixture, query it with the Rust DuckDB engine,
      and build a dbt model in a private database using the bundled Python runtime.</p>
    <button onClick={run} disabled={running} style={{ padding: '12px 20px', border: '1px solid', borderRadius: 6 }}>
      {running ? 'Running…' : 'Run offline packaging proof'}
    </button>
    <div role="status" aria-live="polite">
      {result && <><p>Passed: {result.imported_rows} rows imported. SQL total: {result.total_amount}.
        dbt total: {result.dbt_total_amount}.</p><p>Artifacts: {result.run_directory}</p></>}
      {error && <p role="alert">{error}</p>}
    </div>
  </main>;
}
