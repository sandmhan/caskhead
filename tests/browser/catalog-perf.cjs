'use strict';
// #19: Node 24, tests/browser's locked playwright-core and installed Chromium.
// CHROMIUM=/path/to/chromium node tests/browser/catalog-perf.cjs target/release/caskhead
// --seed-only checks the disposable fixtures without a browser or application.
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { DatabaseSync } = require('node:sqlite');
const { setTimeout: wait } = require('node:timers/promises');

const purchases = 10000, entries = 27013, samples = 20, warmups = 2;
const gtin = '00000000000116';
const shelf = n => `Sample ${String(n).padStart(5, '0')}`;
const reference = n => `Reference ${String(n).padStart(5, '0')}`;
let stage = 'seed';

function seed(dir, catalog) {
  fs.mkdirSync(dir);
  const db = new DatabaseSync(path.join(dir, 'caskhead.sqlite3'));
  try {
    const migrations = path.resolve(__dirname, '../../migrations');
    for (const file of fs.readdirSync(migrations).filter(f => f.endsWith('.sql')).sort()) {
      db.exec(fs.readFileSync(path.join(migrations, file), 'utf8'));
    }
    // Reverse ID order so the first page also checks the default name sort.
    db.exec(`BEGIN;
      WITH RECURSIVE ranks(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM ranks WHERE n < ${purchases})
      INSERT INTO release(id, name, brand)
        SELECT unhex(printf('%032x', ${purchases + 1}-n)), printf('Sample %05d', n), 'Synthetic' FROM ranks;
      INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status)
        SELECT id, id, 750, 750, 'sealed' FROM release;
      COMMIT;`);
    assert.equal(db.prepare('SELECT count(*) AS n FROM bottle JOIN release ON release.id=bottle.release_id').get().n, purchases);
    assert.deepEqual(db.prepare('SELECT name FROM release ORDER BY name LIMIT 25').all().map(r => r.name),
      Array.from({ length: 25 }, (_, i) => shelf(i + 1)));
    assert.equal(db.prepare('SELECT count(*) AS n FROM release WHERE name LIKE ?').get(`%${shelf(purchases)}%`).n, 1);
    assert.deepEqual(db.prepare('PRAGMA foreign_key_check').all(), []);
    assert.equal(db.prepare('PRAGMA integrity_check').get().integrity_check, 'ok');
  } finally { db.close(); }
  const snapshot = require('../owner/synthetic-catalog.json');
  const [example] = snapshot.entries;
  snapshot.entries = Array.from({ length: entries }, (_, i) => ({
    ...example, id: `example:${i + 1}`, family: `example:${i + 1}`, name: reference(i + 1),
    batch: null, gtin14: i >= entries - 2 ? gtin : null,
  }));
  fs.writeFileSync(catalog, JSON.stringify(snapshot), { flag: 'wx', mode: 0o400 });
  assert(fs.statSync(catalog).size <= 32 * 1024 * 1024);
  assert.equal(new Set(snapshot.entries.map(e => e.id)).size, entries);
  assert.equal(snapshot.entries.filter(e => e.gtin14 === gtin).length, 2);
}

// Measure in the page from a trusted click, not from Playwright's actionability
// checks. Require fresh, visible results and allow a paint before stopping.
async function measure(page, button, selector, expected) {
  await button.evaluate((node, { selector, expected }) => {
    window.sampleMs = null;
    node.addEventListener('click', () => {
      const start = performance.now();
      function frame() {
        const rows = document.querySelectorAll(selector);
        if (rows.length === expected.length && Array.from(rows).every((row, i) =>
          row.textContent === expected[i] && row.checkVisibility({ visibilityProperty: true }))) {
          requestAnimationFrame(() => { window.sampleMs = performance.now() - start; });
        } else if (performance.now() - start < 10000) requestAnimationFrame(frame);
      }
      requestAnimationFrame(frame);
    }, { once: true, capture: true });
  }, { selector, expected });
  await button.click();
  await page.waitForFunction(() => window.sampleMs !== null);
  return page.evaluate(() => window.sampleMs);
}

async function exercise(page, origin, file) {
  page.setDefaultTimeout(12000);
  let unexpected = false;
  page.on('pageerror', () => { unexpected = true; });
  await page.route(url => url.origin !== origin, route => { unexpected = true; return route.abort(); });
  const button = name => page.getByRole('button', { name, exact: true });
  stage = 'owner login';
  assert.equal((await page.goto(origin + '/owner/collection')).status(), 401);
  await page.goto(origin + '/owner/login');
  await page.locator('#signin-file').setInputFiles(file);
  await page.getByText('Code ready.', { exact: false }).waitFor();
  await button('Sign in').click();
  await page.waitForURL(origin + '/owner/collection');
  await page.getByRole('link', { name: 'Overview', exact: true }).waitFor();
  const rows = '[data-result] button.name';
  const firstPage = Array.from({ length: 25 }, (_, i) => shelf(i + 1));
  await button('Next page').waitFor();
  assert.deepEqual(await page.locator(rows).allTextContents(), firstPage);
  const list = [], search = [], catalog = [];
  stage = 'collection apply and clear';
  for (let i = -warmups; i < samples; i++) {
    const name = shelf(purchases - (i + warmups));
    await page.getByLabel('Search name or brand', { exact: true }).fill(name);
    const filtered = await measure(page, button('Apply'), rows, [name]);
    const cleared = await measure(page, button('Clear'), rows, firstPage);
    if (i >= 0) { search.push(filtered); list.push(cleared); }
  }
  stage = 'catalog browse and comparison cap';
  await page.locator('main .primary').click();
  const [browse] = await Promise.all([
    page.waitForResponse(r => r.url() === origin + '/owner/ui/catalog'),
    button('Browse local catalog').click(),
  ]);
  assert.equal(browse.status(), 200);
  assert.equal(browse.request().headers()['x-caskhead-compare'], '1');
  const data = await browse.json();
  assert.equal(data.total, entries);
  assert(!Object.hasOwn(data, 'comparison'));
  const fallback = page.getByText('Shelf and wish comparison unavailable.', { exact: false });
  await fallback.waitFor();
  assert.equal(await page.locator('.catalog-result').count(), 10);
  assert.equal(await button('Explore other names on this page').count(), 0);
  const query = page.getByLabel('Catalog search', { exact: true });
  stage = 'catalog text search';
  for (let i = -warmups; i < samples; i++) {
    const name = reference(entries - (i + warmups));
    await query.fill(name);
    const ms = await measure(page, button('Search catalog'), '.catalog-result h4', [name]);
    await fallback.waitFor();
    if (i >= 0) catalog.push(ms);
  }
  stage = 'GTIN collision review';
  await query.fill(gtin);
  await button('Search catalog').click();
  await page.getByText(/^2 matches · Page 1 of 1/).waitFor();
  await fallback.waitFor();
  const draft = page.locator('dialog [name=name]');
  const choices = page.locator('.catalog-result');
  assert.deepEqual(await choices.locator('h4').allTextContents(), [reference(entries - 1), reference(entries)]);
  assert.equal(await draft.inputValue(), '');
  await choices.last().getByRole('button', { name: /^Review match:/ }).click();
  assert.equal(await draft.inputValue(), '');
  await button('Use selected details').click();
  assert.equal(await draft.inputValue(), reference(entries));
  assert(!unexpected);
  const p95 = values => +values.sort((a, b) => a - b)[Math.ceil(values.length * 0.95) - 1].toFixed(1);
  return { purchases, entries, samples, warmups, listClearP95Ms: p95(list), searchApplyP95Ms: p95(search), catalogSearchP95Ms: p95(catalog) };
}

async function run() {
  process.umask(0o077);
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'catalog-perf-'));
  const dir = path.join(root, 'live'), catalog = path.join(root, 'catalog.json');
  let browser, app, closed;
  try {
    seed(dir, catalog);
    if (process.argv[2] === '--seed-only') return { purchases, entries };
    stage = 'startup';
    assert(!process.env.DEBUG && !process.env.PWDEBUG, 'Disable browser debugging');
    const { chromium } = require('playwright-core');
    app = spawn(path.resolve(process.argv[2]), ['serve', '--owner', '--port', '0', '--data-dir', dir], {
      cwd: root, stdio: 'ignore', env: { HOME: root, TMPDIR: root, CASKHEAD_CATALOG: catalog },
    });
    app.on('error', () => {});
    closed = new Promise(resolve => app.once('close', resolve));
    let file;
    for (let i = 0; i < 150 && !file; i++) {
      assert(app.pid && app.exitCode === null && app.signalCode === null);
      await wait(100);
      file = fs.readdirSync(dir).find(f => /^owner-\d+-[A-Za-z0-9]+\.txt$/.test(f));
    }
    assert(file);
    const origin = 'http://127.0.0.1:' + file.split('-')[1];
    browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
    return await exercise(await browser.newPage(), origin, path.join(dir, file));
  } finally {
    try { await browser?.close(); } finally {
      try {
        if (app?.pid) {
          const sent = app.kill('SIGTERM');
          const timer = setTimeout(() => app.kill('SIGKILL'), 10000);
          try { assert.equal(await closed, 0); assert(sent); } finally { clearTimeout(timer); }
        }
      } finally { fs.rmSync(root, { recursive: true, force: true }); }
    }
  }
}

run().then(result => console.log(JSON.stringify(result))).catch(() => {
  // Never print a Playwright trace, sign-in filename, request, or browser state.
  console.error(`Catalog drill failed: ${stage}`);
  process.exitCode = 1;
});
