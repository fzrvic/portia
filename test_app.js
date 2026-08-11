import { chromium } from 'playwright';

(async () => {
  console.log('🧪 Starting E2E Verification for Remote DuckDB & SQLite Data Environment Providers...');
  const browser = await chromium.launch({ headless: true });
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });

  await page.goto('http://localhost:5173');
  await page.waitForTimeout(3000);

  // 1. Verify Top Navbar "Inspecting:"
  const navbarText = await page.innerText('header');
  console.log('Header text:', navbarText);
  if (!navbarText.includes('Inspecting:')) {
    console.error('❌ Failed: Navbar does not include "Inspecting:"');
    process.exit(1);
  }
  console.log('✅ Inspecting badge verified in top navbar');

  // Print all buttons for debugging
  const buttons = await page.$$eval('button', (btns) => btns.map((b) => b.innerText || b.getAttribute('title') || b.className));
  console.log('Available buttons:', buttons);

  // 2. Open Environment Selector Modal
  await page.click('button:has-text("Engine:")');
  await page.waitForTimeout(1000);

  const modalText = await page.innerText('.shadow-2xl');
  console.log('Modal text snippet:\n', modalText);

  if (modalText.includes('LOCAL') || modalText.includes('Local DuckDB WASM')) {
    console.error('❌ Failed: Modal still includes LOCAL WASM environment');
    process.exit(1);
  }
  if (!modalText.includes('DuckDB Engine') || !modalText.includes('SQLite Engine')) {
    console.error('❌ Failed: Modal does not list DuckDB Engine and SQLite Engine');
    process.exit(1);
  }
  if (!modalText.includes('Engine: DUCKDB') || !modalText.includes('Engine: SQLITE')) {
    console.error('❌ Failed: Modal does not list DUCKDB and SQLITE engines');
    process.exit(1);
  }
  if (modalText.includes('db_path') || modalText.includes('chinook.db')) {
    console.error('❌ Failed: Modal leaked db_path or filename');
    process.exit(1);
  }
  console.log('✅ Environment Selector Modal verified: ONLY 2 Remote Environments with correct engines');

  // 3. Select DuckDB Engine Environment & Execute Query
  console.log('Selecting DuckDB Engine...');
  await page.click('div.cursor-pointer:has-text("DuckDB Engine")');
  await page.waitForTimeout(1000);

  await page.click('button:has-text("Run Query")');
  await page.waitForTimeout(2000);

  let resultsText = await page.innerText('main');
  console.log('DuckDB query execution result snippet:\n', resultsText.slice(0, 300));

  // 4. Select SQLite Engine Environment & Execute Query
  console.log('Opening Modal to select SQLite Engine...');
  await page.click('button:has-text("Engine:")');
  await page.waitForTimeout(1000);

  await page.click('div.cursor-pointer:has-text("SQLite Engine")');
  await page.waitForTimeout(1000);

  await page.click('button:has-text("Run Query")');
  await page.waitForTimeout(2000);

  resultsText = await page.innerText('main');
  console.log('SQLite query execution result snippet:\n', resultsText.slice(0, 300));

  // Screenshot artifact
  await page.screenshot({
    path: '/home/vicky/.gemini/antigravity-cli/brain/ea0ec51a-12e7-4f5c-a618-51ecb8345c8f/remote_duckdb_and_sqlite_verified.png',
    fullPage: true,
  });
  console.log('📸 Screenshot saved to remote_duckdb_and_sqlite_verified.png');

  await browser.close();
  console.log('🎉 E2E Verification Passed Successfully!');
})();
