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
  const env = { ...process.env };
  delete env.CASKHEAD_UI; // Exercise the shipped default even from a legacy shell.
  env.CASKHEAD_CATALOG = path.join(__dirname, 'owner', 'synthetic-catalog.json');
  const app = spawn(process.argv[2], ['serve', '--owner', '--port', '0', '--data-dir', dir], {
    env, stdio: 'ignore',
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
    await page.locator('#signin-file').setInputFiles(path.join(dir, file));
    await page.waitForFunction(() => document.querySelector('#token').validity.valid);
    const button = name => page.getByRole('button', { name, exact: true });
    await button('Sign in').click();
    await page.waitForURL(origin + '/owner/collection');
    for (const route of ['ui/tools', 'ui/transfers', 'ui/overview', 'collection']) {
      await page.goto(origin + '/owner/' + route);
      await press('Tab');
      await focused('a.skip');
      await press('Enter');
      await focused('main');
      assert.equal(new URL(page.url()).hash, '');
    }
    await button('Wishlist').waitFor();
    const visualFailures = [];
    let purchases = 0;
    page.on('request', request => {
      if (request.url() === origin + '/owner/new' && request.method() === 'POST') purchases++;
    });
    for (const bottle of [true, false]) {
      if (bottle) await page.locator('main .primary').click();
      else {
        await button('Wishlist').click();
        await button('Add wish by name').click();
      }
      const name = page.locator('dialog [name=name]');
      await button('Browse local catalog').click();
      const q = bottle ? '00000000000116' : 'amber 7';
      const filters = page.locator('.catalog-search details');
      const year = filters.getByLabel('Release year');
      const size = filters.getByLabel('Package size (mL)');
      const rows = page.locator('.catalog-result');
      await rows.first().waitFor();
      await page.getByRole('searchbox').fill(q);
      assert.equal(await rows.count(), 0);
      assert.equal(await year.isVisible(), false);
      await filters.locator('summary').press('Enter');
      await year.fill('2024');
      await size.fill('0750');
      await button('Search catalog').click();
      await page.getByText(/^Package size must/).waitFor();
      assert(await size.evaluate(el => el === document.activeElement));
      const lookup = async (action, expected, number = 1) => {
        const pending = page.waitForResponse(origin + '/owner/ui/catalog');
        await button(action).click();
        const response = await pending;
        assert.equal(response.status(), 200);
        assert.deepEqual(response.request().postDataJSON(), {q, page: number, ...expected});
        return response.json();
      };
      await size.fill('700');
      await lookup('Search catalog', {year: 2024, package_ml: 700});
      await page.getByText(/^No matches on this page/).waitFor();
      await lookup('Clear filters', {});
      await rows.first().waitFor();
      assert.equal(await year.inputValue(), '');
      assert.equal(await size.inputValue(), '');
      await year.fill('2024');
      assert.equal(await rows.count(), 0);
      await size.fill('750');
      const applied = {year: 2024, package_ml: 750};
      const match = await lookup('Search catalog', applied);
      await rows.first().waitFor();
      await page.getByText(/^Release year: 2024 · Package size: 750 mL.*not proof of identity/).waitFor();
      if (bottle) {
        // Expand the synthetic collision set for two requests only.
        await page.route(origin + '/owner/ui/catalog', route => {
          const number = route.request().postDataJSON().page;
          const entries = Array.from({length: number === 1 ? 10 : 1}, (_, i) => ({
            ...match.entries[0], id: `example:collision-${number}-${i}`,
          }));
          const {version, sources} = match;
          return route.fulfill({json: {version, sources, total: 11, page: number, entries}});
        }, {times: 2});
        await lookup('Search catalog', applied);
        await lookup('Next catalog page', applied, 2);
        await button('Previous catalog page').waitFor();
        assert.equal(await rows.count(), 1);
        await lookup('Previous catalog page', applied);
      }
      await page.getByRole('button', {name: /^Review match: Example Amber/}).click();
      assert.equal(await name.inputValue(), '');
      await button('Use selected details').click();
      assert.match(await name.inputValue(), /Example Amber/);
      if (bottle) assert.equal(await page.locator('dialog [name=capacity_ml]').inputValue(), '750');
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
        await page.setViewportSize({ width: i ? 320 : 1440, height: 800 });
        const clear = await page.locator('dialog dialog').evaluate(dialog => {
          const [keep, discard] = dialog.querySelectorAll('button');
          const first = keep.getBoundingClientRect();
          const next = discard.getBoundingClientRect();
          const question = dialog.querySelector('p').getBoundingClientRect();
          // Leave room for the 3px focus outline and its 3px offset, even when wrapped.
          return first.top - question.bottom >= 8 &&
            Math.max(next.left - first.right, next.top - first.bottom) >= 8 &&
            dialog.scrollWidth <= dialog.clientWidth;
        });
        if (!clear) visualFailures.push(`Discard focus clearance: ${bottle ? 'bottle' : 'wish'}, ${page.viewportSize().width}px`);
        await press('Escape');
        await page.locator('dialog dialog').waitFor({ state: 'detached' });
        assert(await name.isVisible());
        assert.equal(await name.inputValue(), 'Synthetic draft');
      }
      await press('Escape');
      await button('Discard').click();
      await page.locator('dialog').waitFor({ state: 'detached' });
    }
    // Copy a subset, protect a typed batch, edit the ABV and check server read-back.
    await page.locator('main .primary').click();
    const field = key => page.locator(`dialog [name="${key}"]`);
    await field('batch').fill('007');
    await button('Browse local catalog').click();
    await page.getByRole('button', {name: /^Review match: Example Amber/}).click();
    for (const key of ['batch', 'age_years', 'abv_bp', 'release_year'])
      assert.equal(await field('catalog-fill-' + key).isChecked(), false);
    await field('catalog-fill-age_years').check();
    await field('catalog-fill-abv_bp').check();
    await button('Use selected details').click();
    assert.equal(await field('batch').inputValue(), '007');
    assert.equal(await field('age_years').inputValue(), '8');
    assert.equal(await field('abv_bp').inputValue(), '4500');
    assert.equal(await field('release_year').inputValue(), '');
    await field('abv_bp').fill('4525');
    await field('mash_bill').fill('Corn & rye');
    await field('cask').fill('Oak');
    await button('Review').click();
    assert.match(await page.locator('dialog dl').textContent(), /4525/);
    await button('Back to edit').click();
    assert.equal(await field('abv_bp').inputValue(), '4525');
    await button('Review').click();
    const write = page.waitForRequest(r => r.url() === origin + '/owner/new' && r.method() === 'POST');
    const saved = page.waitForResponse(r => r.url() === origin + '/owner/release');
    assert.equal(purchases, 0);
    await button('Save bottle').click();
    const body = (await write).postDataJSON();
    assert.equal(body.abv_bp, 4525);
    for (const key of ['release_year', 'distillery', 'distillery_id', 'gtin14', 'source'])
      assert.equal(Object.hasOwn(body, key), false);
    assert.deepEqual(await (await saved).json(), {
      purchases: '1', name: 'Example Amber Batch 7', brand: 'Example', kind: 'Bourbon',
      age_years: '8', abv_bp: '4525', batch: '007', release_year: '',
      mash_bill: 'Corn & rye', cask: 'Oak', notes: '',
    });
    assert.equal(purchases, 1);
    await Promise.all([
      page.waitForEvent('domcontentloaded'),
      button('Return to collection').click(),
    ]);
    await button('Wishlist').waitFor();
    // The shelf name matches but the saved batch differs. A draft wish is independent.
    await button('Wishlist').click();
    await button('Add wish by name').click();
    await field('name').fill('Example Amber Batch 7');
    await button('Review').click();
    await button('Save wish').click();
    await button('Show saved entry').waitFor();
    await button('Back to newest').click();
    // Conversion can borrow only the verified package. Preserve actual terms and wish identity.
    let conversions = 0;
    page.on('request', request => {
      if (request.url() === origin + '/owner/wishlist/convert') conversions++;
    });
    const convert = page.getByRole('button', { name: /^Convert to bottle · Example Amber/ });
    await convert.waitFor();
    const wishId = (await convert.getAttribute('aria-label')).split(' · wish ')[1];
    await convert.click();
    await field('location').fill('Upper shelf');
    await field('price').fill('12.34');
    await field('purchase_date').fill('2026-01-02');
    await button('Browse local catalog').click();
    await page.locator('.catalog-search summary').press('Enter');
    const packageFilter = page.locator('.catalog-search').getByLabel('Package size (mL)');
    await packageFilter.fill('750');
    await packageFilter.press('Enter');
    await page.getByRole('button', {name: /^Review match: Example Amber/}).click();
    const capacityChoice = field('catalog-fill-capacity_ml');
    assert.equal(await page.locator('.catalog-fields input').count(), 1);
    assert.equal(await capacityChoice.isChecked(), false);
    const applySize = button('Use selected details');
    assert(await applySize.isDisabled());
    const border = () => applySize.evaluate(el => getComputedStyle(el).borderTopStyle);
    assert.equal(await border(), 'dashed');
    assert.match(await page.locator('.catalog-discovery').textContent(), /reference only/i);
    await field('capacity_ml').fill('375');
    await capacityChoice.check();
    await button('Use selected details').click();
    await page.getByText('Draft details changed. Compare and select again.').waitFor();
    assert.equal(await field('capacity_ml').inputValue(), '375');
    assert.equal(await capacityChoice.isChecked(), false);
    await capacityChoice.focus();
    await press('Space');
    assert.equal(await border(), 'solid');
    await applySize.click();
    await focused('dialog [name=capacity_ml]');
    assert.equal(await field('capacity_ml').inputValue(), '750');
    assert.equal(await field('location').inputValue(), 'Upper shelf');
    assert.equal(await field('price').inputValue(), '12.34');
    assert.equal(await field('purchase_date').inputValue(), '2026-01-02');
    await button('Review').click();
    await button('Confirm conversion').waitFor();
    assert((await page.locator('dialog').textContent()).includes('Wish ' + wishId));
    await button('Back to edit').click();
    await button('Browse local catalog').click();
    assert.equal(await packageFilter.inputValue(), '');
    assert.equal(await packageFilter.isVisible(), false);
    await button('Enter manually').click();
    await focused('dialog [name=capacity_ml]');
    assert.equal(await field('capacity_ml').inputValue(), '750');
    await button('Cancel').click();
    await button('Discard').click();
    await page.locator('dialog').waitFor({ state: 'detached' });
    assert.equal(conversions, 0);
    // A different by-name wish keeps its own identity even when borrowing the same size.
    await button('Wishlist').click();
    await button('Add wish by name').click();
    await field('name').fill('Synthetic second wish');
    await field('price').fill('55.00');
    await button('Review').click();
    await button('Save wish').click();
    await button('Back to newest').click();
    const second = page.getByRole('button', {name: /^Convert to bottle · Synthetic second wish/});
    const secondId = (await second.getAttribute('aria-label')).split(' · wish ')[1];
    assert.notEqual(secondId, wishId);
    await second.click();
    assert.equal(await field('price').inputValue(), '');
    await field('price').fill('12.34');
    await field('location').fill('Upper shelf');
    await field('purchase_date').fill('2026-01-02');
    await button('Browse local catalog').click();
    await page.getByRole('button', {name: /^Review match: Example Amber/}).click();
    await capacityChoice.check();
    await button('Use selected details').click();
    await button('Review').click();
    assert.equal(conversions, 0);
    const conversion = page.waitForRequest(origin + '/owner/wishlist/convert');
    await button('Confirm conversion').click();
    const converted = (await conversion).postDataJSON();
    delete converted.csrf;
    delete converted.draft;
    assert.deepEqual(converted, {
      wish: secondId, release: null, revision: null, confirm: true,
      capacity_ml: 750, currency: 'USD', cost_minor: '1234',
      location: 'Upper shelf', purchase_date: '2026-01-02',
    });
    await button('Show saved entry').waitFor();
    await page.getByText(/^Converted · Bottle ID /).waitFor();
    assert.equal(conversions, 1);
    await button('Close').click();
    // Delay a fresh submission, then simulate a lost response. Neither the
    // pending save nor the unresolved receipt should disappear on Escape.
    await page.getByRole('link', {name: 'Add bottle', exact: true}).click();
    await page.locator('dialog [name=name]').fill('Unresolved draft');
    await button('Browse local catalog').click();
    const row = page.locator('.catalog-result');
    await row.waitFor();
    assert.match(await row.textContent(), /Possible wish match/);
    assert.match(await row.textContent(), /different batch or year/);
    await button('Explore other names on this page').click();
    assert.equal(await row.isVisible(), false);
    await button('Show all on this page').click();
    assert(await row.isVisible());
    await button('Hide local catalog').click();
    assert.equal(await field('name').inputValue(), 'Unresolved draft');
    assert.equal(purchases, 1);
    await page.locator('dialog [name=capacity_ml]').fill('700');
    await button('Review').click();
    let attempts = 0;
    const pending = Promise.withResolvers();
    await page.route(origin + '/owner/new', route => {
      attempts++;
      pending.resolve(route);
    });
    await button('Save bottle').click();
    const route = await Promise.race([
      pending.promise, wait(5000, null, { ref: false }),
    ]);
    assert(route, 'missing submission');
    await press('Escape');
    await press('Escape');
    assert(await page.locator('dialog').isVisible());
    await route.abort();
    await button('Return to collection').waitFor();
    const receipt = page.locator('dialog [role=status]');
    const warning = await receipt.textContent();
    assert.match(warning, /Do not resubmit/);
    await press('Escape');
    await press('Escape');
    assert(await button('Return to collection').isVisible());
    assert.equal(await receipt.textContent(), warning);
    assert.equal(attempts, 1);
    for (const colorScheme of ['light', 'dark']) {
      await page.emulateMedia({ colorScheme });
      const [ink, fill] = await receipt.evaluate(el => {
        const style = getComputedStyle(el);
        return [style.color, style.backgroundColor].map(rgb => rgb.match(/\d+/g).map(Number));
      });
      const luminance = rgb => rgb.reduce((sum, value, index) => {
        const c = value / 255;
        const linear = c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
        return sum + linear * [0.2126, 0.7152, 0.0722][index];
      }, 0);
      const [low, high] = [luminance(ink), luminance(fill)].sort((a, b) => a - b);
      assert((high + 0.05) / (low + 0.05) >= 4.5, `${colorScheme} receipt contrast`);
      if (ink[0] - Math.max(ink[1], ink[2]) < 60) visualFailures.push(`${colorScheme} warning lacks red emphasis`);
    }
    assert.deepEqual(visualFailures, []);
  } finally {
    await browser?.close();
    if (app.exitCode === null && app.kill('SIGINT')) await once(app, 'exit');
    fs.rmSync(dir, { recursive: true, force: true });
  }
}
run().catch(error => { console.error(error); process.exitCode = 1; });
