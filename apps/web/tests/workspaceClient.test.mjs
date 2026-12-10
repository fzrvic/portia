import assert from 'node:assert/strict';
import { test, after } from 'node:test';
import { setImmediate } from 'node:timers/promises';
import { mkdtempSync, readFileSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import ts from 'typescript';

// Use the app's compiler so this works on Node distributions without type stripping.
const compiled = mkdtempSync(join(tmpdir(), 'portia-client-tests-'));
after(() => rmSync(compiled, { recursive: true, force: true }));
for (const module of ['native', 'client']) {
  const source = readFileSync(new URL(`../src/desktop/${module}.ts`, import.meta.url), 'utf8');
  const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2023, module: ts.ModuleKind.ESNext } });
  writeFileSync(join(compiled, `${module}.mjs`), outputText.replaceAll('./native.ts', './native.mjs'));
}
const { LocalWorkspaceClient } = await import(pathToFileURL(join(compiled, 'client.mjs')).href);

test('requests stay bound to their workspace and client identities differ', async () => {
  const requests = [];
  const transport = async (request) => { requests.push(request); return []; };
  const first = new LocalWorkspaceClient('first', transport);
  const second = new LocalWorkspaceClient('second', transport);
  await first.submitQuery('SELECT 1'); await second.listTasks(); await first.cancel('shared-id');
  assert.deepEqual(requests.map((request) => request.workspace_id), ['first', 'second', 'first']);
  assert.notEqual(first.key, second.key);
  assert.equal(requests[2].task_id, 'shared-id');
});

test('unsubscribing discards an in-flight response after switching workspaces', async () => {
  let resolve = () => {};
  let requests = 0; const delivered = [];
  const transport = () => { requests += 1; return new Promise((done) => { resolve = (value) => done(value); }); };
  const client = new LocalWorkspaceClient('first', transport);
  const unsubscribe = client.subscribe((tasks) => delivered.push(tasks), () => assert.fail('Unexpected error'));
  unsubscribe(); resolve([]); await setImmediate();
  assert.deepEqual(delivered, []); assert.equal(requests, 1);
});

test('unsubscribing discards a late connection error', async () => {
  let reject = () => {}; let errors = 0;
  const transport = () => new Promise((_, fail) => { reject = fail; });
  const unsubscribe = new LocalWorkspaceClient('first', transport).subscribe(() => assert.fail(), () => { errors += 1; });
  unsubscribe(); reject(new Error('Disconnected')); await setImmediate(); assert.equal(errors, 0);
});


test('dbt revisions, build requests and artifacts retain their workspace scope', async () => {
  const requests = [];
  const client = new LocalWorkspaceClient('local-dbt', async (request) => { requests.push(request); return {}; });
  await client.saveDbtModel('project', 'expected-revision', 'orders', 'SELECT 1', []);
  await client.buildDbt('project', 'saved-revision', 'model');
  await client.getDbtArtifact('task', 'manifest');
  assert.ok(requests.every((request) => request.workspace_id === 'local-dbt'));
  assert.equal(requests[0].expected_revision_id, 'expected-revision');
  assert.equal(requests[1].revision_id, 'saved-revision');
  assert.equal(requests[2].task_id, 'task');
});
