// Standalone Chromium contract: same CHROMIUM, NODE_PATH and binary argument as owner-keyboard.cjs.
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { setTimeout: wait } = require('node:timers/promises');
const { chromium } = require('playwright-core');

async function noOfflineState(page) {
  assert.deepEqual(await page.evaluate(async () => ({
    secure: isSecureContext,
    controlled: navigator.serviceWorker.controller !== null,
    registrations: (await navigator.serviceWorker.getRegistrations()).length,
    caches: (await caches.keys()).length,
  })), { secure: true, controlled: false, registrations: 0, caches: 0 });
}

async function manifest(page, cdp, origin) {
  const url = origin + '/owner/app.webmanifest';
  assert.equal(await page.locator('link[rel=manifest]').evaluate(el => el.href), url);
  assert.equal(await page.locator('link[rel=apple-touch-icon]').evaluate(el => el.href),
    origin + '/owner/icon-180.png');
  const report = await cdp.send('Page.getAppManifest');
  assert.equal(report.url, url);
  assert.deepEqual(report.errors, []);
  const app = JSON.parse(report.data);
  const expected = {
    name: 'Caskhead', id: '/owner/', start_url: '/owner/login', scope: '/owner',
    display: 'standalone', theme_color: '#263b32', background_color: '#fbf6eb',
  };
  for (const [key, value] of Object.entries(expected)) assert.equal(app[key], value, key);
  for (const size of [192, 512]) {
    assert(app.icons.some(icon => icon.src === `/owner/icon-${size}.png` &&
      icon.type === 'image/png' && icon.sizes === `${size}x${size}` && icon.purpose === 'any'),
    `missing ${size}px installation icon`);
  }
  for (const icon of app.icons) assert.match(icon.src, /^\/owner\/icon-(192|512)\.png$/);
  for (const size of [180, 192, 512]) {
    const src = `/owner/icon-${size}.png`;
    const dimensions = await page.evaluate(async src => {
      const image = new Image();
      image.src = src;
      await image.decode();
      return [image.naturalWidth, image.naturalHeight];
    }, src);
    assert.deepEqual(dimensions, [size, size]);
  }
  const { installabilityErrors } = await cdp.send('Page.getInstallabilityErrors');
  assert.deepEqual(installabilityErrors, []);
  await noOfflineState(page);
  return new URL(app.start_url, url).href;
}

async function run() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cellar-pwa-'));
  const env = { ...process.env };
  delete env.CASKHEAD_UI;
  env.CASKHEAD_CATALOG = path.join(__dirname, 'owner', 'synthetic-catalog.json');
  const app = spawn(process.argv[2], ['serve', '--owner', '--port', '0', '--data-dir', dir], {
    env, stdio: 'ignore',
  });
  let context;
  try {
    let file;
    for (let i = 0; i < 100 && !file; i++) {
      await wait(100);
      file = fs.readdirSync(dir).find(f => /^owner-\d+/.test(f));
    }
    assert(file, 'owner listener did not start');
    const origin = 'http://127.0.0.1:' + parseInt(file.split('-')[1], 10);
    const login = origin + '/owner/login';
    const collection = origin + '/owner/collection';
    // Chromium excludes incognito profiles from installation. Use a fresh temporary profile.
    context = await chromium.launchPersistentContext('', { executablePath: process.env.CHROMIUM });
    const page = await context.newPage();
    page.setDefaultTimeout(5000);
    const cdp = await context.newCDPSession(page);
    await cdp.send('Page.enable');
    const workers = [];
    context.on('serviceworker', () => workers.push(true));
    async function navigate(url, target, status = 200) {
      const response = await page.goto(url);
      assert.equal(response.status(), status);
      assert.equal(page.url(), target);
      assert.match(response.headers()['cache-control'], /\bno-store\b/);
      return response;
    }

    await navigate(login, login);
    const launch = await manifest(page, cdp, origin);
    await navigate(launch, login);
    assert.equal((await context.cookies(origin)).length, 0);
    await page.locator('#signin-file').setInputFiles(path.join(dir, file));
    await page.waitForFunction(() => document.querySelector('#token').validity.valid);
    await page.getByRole('button', { name: 'Sign in', exact: true }).click();
    await page.waitForURL(collection);
    const wishlist = page.getByRole('button', { name: 'Wishlist', exact: true });
    await wishlist.waitFor();
    assert.equal(await manifest(page, cdp, origin), launch);
    const response = await navigate(launch, collection);
    const redirect = response.request().redirectedFrom();
    assert.equal(redirect.url(), login);
    assert.equal((await redirect.response()).status(), 303);
    await wishlist.waitFor();
    await noOfflineState(page);

    await page.locator('nav a[href="/owner"]').click();
    await page.waitForURL(origin + '/owner');
    await page.getByRole('button', { name: 'Sign out', exact: true }).click();
    await page.waitForURL(login);
    await navigate(collection, collection, 401);
    await context.clearCookies();
    await navigate(launch, login);
    await page.locator('#signin-file').waitFor();
    await navigate(collection, collection, 401);
    await page.getByRole('heading', { name: 'Sign-in required' }).waitFor();
    assert.equal(await wishlist.count(), 0);
    await noOfflineState(page);
    assert.equal(workers.length, 0);
    console.log('Owner loopback: manifest, Chromium installability, launch and session checks passed');
  } finally {
    await context?.close();
    if (app.exitCode === null && app.kill('SIGINT')) await once(app, 'exit');
    fs.rmSync(dir, { recursive: true, force: true });
  }
}
run().catch(error => { console.error(error); process.exitCode = 1; });
