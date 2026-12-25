import assert from 'node:assert/strict';
import { test } from 'node:test';
import { chromium } from 'playwright';

const baseUrl = process.env.PORTIA_WEB_TEST_URL;

test('URL import submits once, resumes polling, and opens the imported asset', { skip: !baseUrl }, async () => {
  const browser = await chromium.launch({
    executablePath: process.env.PORTIA_TEST_CHROMIUM_PATH || undefined,
    args: ['--no-proxy-server'],
  });
  try {
    const page = await browser.newPage();
    const assetId = 'url-fixture-asset';
    const jobId = 'url-fixture-job';
    let submissions = 0;
    let submittedWorkspace;
    let releaseJob = false;
    const job = (workspace, status) => ({
      id: jobId, workspace_id: workspace, status,
      raw_asset_id: status === 'COMPLETED' ? assetId : null,
      source_host: 'example.com', display_name: 'URL fixture',
      bytes_downloaded: status === 'RUNNING' ? 64 : 128, total_bytes: 128, max_bytes: 1024,
      file_name: 'fixture.csv', error_code: null, error_message: null,
    });
    await page.route('**/api/workspaces/*/raw/url/capability', (route) => route.fulfill({ json: { enabled: true } }));
    await page.route('**/api/workspaces/*/raw/url/import-jobs', async (route) => {
      submissions += 1;
      submittedWorkspace = new URL(route.request().url()).pathname.split('/')[3];
      assert.equal(route.request().postDataJSON().url, 'https://example.com/fixture.csv');
      await route.fulfill({ status: 202, json: job(submittedWorkspace, 'QUEUED') });
    });
    await page.route(`**/api/workspaces/*/raw/url/import-jobs/${jobId}`, (route) =>
      route.fulfill({ json: job(submittedWorkspace, releaseJob ? 'COMPLETED' : 'RUNNING') }));
    await page.route('**/api/workspaces/*/raw', (route) => route.fulfill({
      json: releaseJob ? [{
        id: assetId, name: 'URL fixture', source_type: 'URL', workspace_id: submittedWorkspace,
        file_count: 1, source_metadata: {}, created_at: '2026-01-01T00:00:00Z',
      }] : [],
    }));
    await page.route(`**/api/workspaces/*/raw/${assetId}/files`, (route) => route.fulfill({ json: [] }));

    await page.goto(baseUrl);
    await page.getByRole('button', { name: 'Open Data Repository', exact: true }).click();
    const urlTab = page.getByRole('button', { name: 'URL', exact: true });
    await urlTab.click();
    await page.getByLabel('Public file URL').fill('https://example.com/fixture.csv');
    await page.getByRole('button', { name: 'Import file', exact: true }).click();
    await page.getByRole('progressbar', { name: 'Download progress' }).waitFor();
    assert.equal(submissions, 1);
    assert.equal(await page.getByRole('button', { name: 'Import file', exact: true }).isDisabled(), true);

    await page.getByRole('button', { name: 'Upload', exact: true }).click();
    await urlTab.click();
    await page.getByRole('progressbar', { name: 'Download progress' }).waitFor();
    releaseJob = true;
    await page.getByRole('heading', { name: 'URL fixture' }).waitFor();
    assert.equal(submissions, 1);
  } finally {
    await browser.close();
  }
});
