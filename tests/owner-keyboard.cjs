// Standalone Chromium regression; see docs/ui-redesign/g8 for prerequisites.
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { setTimeout: wait } = require('node:timers/promises');
const { chromium } = require('playwright-core');

async function run() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cellar-keyboard-'));
  const app = spawn(process.argv[2], ['serve', '--owner', '--port', '0', '--data-dir', dir], {
    env: { ...process.env, CASKHEAD_UI: 'candidate' }, stdio: 'ignore',
  });
  let browser;
  try {
    let file;
    for (let i = 0; i < 100 && !file; i++) {
      await wait(100);
      file = fs.readdirSync(dir).find(f => /^owner-\d+/.test(f));
    }
    assert(file, 'owner listener did not start');
    const origin = 'http://127.0.0.1:' + parseInt(file.split('-')[1], 10);
    browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
    const page = await browser.newPage();
    const press = key => page.keyboard.press(key);
    const focused = selector => page.locator(selector + ':focus').waitFor();
    page.setDefaultTimeout(5000);
    await page.goto(origin + '/owner/login');
    await page.locator('#token').fill(fs.readFileSync(path.join(dir, file), 'utf8').trim());
    await press('Enter');
    for (const route of ['ui/tools', 'ui/transfers', 'ui/overview', 'collection']) {
      await page.goto(origin + '/owner/' + route);
      await press('Tab');
      await focused('a.skip');
      await press('Enter');
      await focused('main');
    }
    const button = name => page.getByRole('button', { name, exact: true });
    await button('Wishlist').waitFor();
    for (const bottle of [true, false]) {
      if (bottle) await page.locator('main .primary').click();
      else {
        await button('Wishlist').click();
        await button('Add wish by name').click();
      }
      const name = page.locator('dialog [name=name]');
      await name.fill('Synthetic draft');
      if (bottle) {
        await page.locator('dialog [name=capacity_ml]').fill('750');
        await button('Review').click();
        await button('Save bottle').waitFor();
        await press('Escape'); // back to edit
      }
      // No intervening input to restore the browser's close-request budget.
      for (let i = 0; i < 2; i++) {
        await press('Escape');
        await focused('dialog dialog button');
        assert.equal(await page.locator(':focus').textContent(), 'Keep editing');
        await press('Escape');
        await page.locator('dialog dialog').waitFor({ state: 'detached' });
        assert(await name.isVisible());
        assert.equal(await name.inputValue(), 'Synthetic draft');
      }
      await press('Escape');
      await button('Discard').click();
      await page.locator('dialog').waitFor({ state: 'detached' });
    }
  } finally {
    await browser?.close();
    if (app.exitCode === null && app.kill('SIGINT')) await once(app, 'exit');
    fs.rmSync(dir, { recursive: true, force: true });
  }
}
run().catch(error => { console.error(error); process.exitCode = 1; });
