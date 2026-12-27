'use strict';

// Rendered acceptance drill. Only a disposable, synthetic container store is supported.
const assert = require('node:assert/strict');
const { readdir, lstat } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium } = require('playwright-core');

const origin = 'http://127.0.0.1:8080';
const name = 'Synthetic Browser Rye';
const decoy = 'Synthetic Browser Malt';
const added = 'Synthetic Redesign Malt';
const shelf = 'Browser cabinet';
const restoredShelf = 'Restored browser cabinet';
const note = 'Synthetic orchard note';
const bottleTag = 'browser cabinet tag';
const oldFlavor = 'citrus';
const flavor = 'orange peel';
// The same synthetic 1x1 RGB fixture as png_fixture() in container-owner-http.py.
const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNQaDgAAAIkAWHdFJqQAAAAAElFTkSuQmCC', 'base64');
let stage = 'browser setup';

async function signIn(page, data) {
  const files = (await readdir(data)).filter(file => /^owner-8080-[^/]+\.txt$/.test(file));
  assert.equal(files.length, 1);
  const file = join(data, files[0]);
  const info = await lstat(file);
  assert(info.isFile() && info.uid === process.getuid() && (info.mode & 0o7777) === 0o600);
  const denied = await page.goto(`${origin}/owner/collection`);
  assert.equal(denied.status(), 401);
  await page.goto(`${origin}/owner/login`);
  const chooser = page.getByLabel('Choose your sign-in file');
  await chooser.waitFor();
  await chooser.setInputFiles(file);
  await page.getByText('Code ready.', { exact: false }).waitFor();
  await page.getByRole('button', { name: 'Sign in', exact: true }).click();
  await page.waitForURL(`${origin}/owner/collection`);
  await page.getByRole('heading', { name: 'Collection', exact: true }).waitFor();
  assert(!(await readdir(data)).includes(files[0]));
}

async function returnToCollection(page) {
  await page.getByRole('link', { name: 'Return to collection', exact: true }).click();
  await page.getByRole('heading', { name: 'Collection', exact: true }).waitFor();
}

async function addBottle(page, bottle) {
  await page.getByRole('link', { name: 'Add bottle', exact: true }).click();
  await page.getByLabel('Release name', { exact: true }).fill(bottle);
  await page.getByLabel('Capacity in mL', { exact: true }).fill('700');
  await page.getByLabel('Location (optional)', { exact: true }).fill('Browser shelf');
  await page.getByRole('button', { name: 'Review bottle', exact: true }).click();
  await page.getByRole('button', { name: 'Save bottle', exact: true }).click();
  await page.getByText('Bottle saved.', { exact: false }).waitFor();
  await returnToCollection(page);
  await page.getByRole('heading', { name: bottle, exact: true }).waitFor();
}

async function search(page) {
  stage = 'find unfiltered decoy';
  await page.getByRole('heading', { name: decoy, exact: true }).waitFor();
  stage = 'submit collection search';
  const form = page.getByRole('search', { name: 'Collection search', exact: true });
  await form.getByLabel('Search name or brand').fill('Browser Rye');
  // The primary submit is a sibling of the search input wrapper. The
  // advanced submit is hidden while its details section is closed.
  await form.getByRole('button', { name: 'Apply filters', exact: true }).click();
  stage = 'check filtered collection';
  await page.getByRole('heading', { name: decoy, exact: true }).waitFor({ state: 'detached' });
  const card = page.locator('.bottle-card').filter({ has: page.getByRole('heading', { name, exact: true }) });
  await card.waitFor();
  return card;
}

async function openPhoto(page, card) {
  await card.getByText('More actions', { exact: true }).click();
  await card.getByRole('button', { name: /^Bottle photo/ }).click();
  return page.getByRole('dialog', { name: 'Bottle photo', exact: true });
}

async function verifyPixel(image) {
  await image.waitFor();
  const pixel = await image.evaluate(canvas => [...canvas.getContext('2d').getImageData(0, 0, 1, 1).data]);
  assert.deepEqual(pixel, [32, 128, 192, 255]);
}

async function verifyPhoto(dialog) {
  await verifyPixel(dialog.getByRole('img', { name: 'Current saved bottle photo', exact: true }));
}

// Exercise the actual default, not a direct visit to an opt-in UI route.
async function checkRedesign(page) {
  stage = 'render the default redesigned collection';
  await page.getByRole('link', { name: 'Overview', exact: true }).waitFor();
  const result = bottle => page.getByRole('button', { name: new RegExp(`^${bottle} ·`) });
  await result(decoy).waitFor();
  stage = 'save once through the default collection and read back after reload';
  await page.locator('main .primary').click();
  await page.locator('dialog [name=name]').fill(added);
  await page.locator('dialog [name=capacity_ml]').fill('750');
  const button = name => page.getByRole('button', { name, exact: true });
  await button('Review').click();
  await button('Save bottle').click();
  await button('Return to collection').waitFor();
  assert.match(await page.locator('dialog [role=status]').textContent(), /^Save accepted\. Filters are unchanged/);
  await button('Return to collection').click();
  await result(added).waitFor();
  await page.reload();
  await result(added).waitFor();
  assert.equal(await result(added).count(), 1);
  stage = 'apply redesigned search and open the restored purchase';
  await page.getByLabel('Search name or brand', { exact: true }).fill('Browser Rye');
  await page.getByRole('button', { name: 'Apply', exact: true }).click();
  await result(decoy).waitFor({ state: 'detached' });
  await result(name).click();
  await page.getByText(`Location: ${restoredShelf}`, { exact: true }).waitFor();
  stage = 'read restored photo and tasting in the redesigned owner';
  await page.waitForFunction(() => document.querySelector('.panel canvas')?.width === 1);
  await verifyPixel(page.locator('.panel canvas'));
  await page.getByRole('button', { name: 'History', exact: true }).click();
  const history = page.getByRole('dialog', { name: 'Tasting history', exact: true });
  await history.getByText(note, { exact: true }).waitFor();
  await history.getByRole('heading', { name: '8.5 / 10', exact: true }).waitFor();
  await history.getByText(flavor, { exact: true }).waitFor();
}

async function editLocation(page, card, location) {
  await card.getByText('More actions', { exact: true }).click();
  await card.getByRole('button', { name: /^Edit purchase/ }).click();
  await page.getByLabel('Location', { exact: true }).fill(location);
  await page.getByRole('button', { name: 'Review changes', exact: true }).click();
  await page.getByRole('button', { name: 'Save changes', exact: true }).click();
  await page.getByText('Purchase saved.', { exact: false }).waitFor();
  await returnToCollection(page);
  await card.getByText(`Location: ${location}`, { exact: true }).waitFor();
}

async function applyBottleTag(page, tag) {
  const form = page.getByRole('search', { name: 'Collection search', exact: true });
  const tagField = form.getByLabel('Tag', { exact: true });
  if (!(await tagField.isVisible())) await form.getByText('Advanced filters', { exact: true }).click();
  await form.getByLabel('Search name or brand').fill('');
  await tagField.fill(tag);
  await form.locator('details').getByRole('button', { name: 'Apply filters', exact: true }).click();
  await page.getByRole('list', { name: 'Applied filters', exact: true })
    .getByText(`Tag: ${tag}`, { exact: true }).waitFor();
}

async function checkFilteredReturn(page, card) {
  const applied = page.getByRole('list', { name: 'Applied filters', exact: true });
  await applied.getByText(`Tag: ${bottleTag}`, { exact: true }).waitFor();
  assert.deepEqual(await applied.getByRole('listitem').allTextContents(), [`Tag: ${bottleTag}`]);
  await card.waitFor();
  assert.equal(await page.getByRole('heading', { name: decoy, exact: true }).count(), 0);
}

async function checkFlavorChips(view) {
  const chips = view.getByRole('list', { name: 'Flavor tags', exact: true });
  await chips.getByText(flavor, { exact: true }).waitFor();
  assert.deepEqual(await chips.getByRole('listitem').allTextContents(), [flavor]);
}

async function populate(page, card) {
  stage = 'edit purchase';
  await editLocation(page, card, shelf);

  stage = 'save rendered photo';
  const dialog = await openPhoto(page, card);
  const chooser = dialog.getByLabel('Still PNG', { exact: false });
  await chooser.waitFor();
  await chooser.setInputFiles({ name: 'fixture.png', mimeType: 'image/png', buffer: png });
  await dialog.getByRole('button', { name: 'Save photo', exact: true }).click();
  await dialog.getByText('Photo saved.', { exact: false }).waitFor();
  await verifyPhoto(dialog);
  await dialog.getByRole('button', { name: 'Close', exact: true }).click();
  // Browser users reload the page; the dialog's reload link is native-only.
  await page.reload();
  await card.waitFor();

  stage = 'apply bottle metadata tag filter before tasting';
  await card.getByText('More actions', { exact: true }).click();
  await card.getByRole('button', { name: /^Edit tags and fields/ }).click();
  await page.getByRole('button', { name: 'Add tag', exact: true }).click();
  await page.getByLabel('Tag 1', { exact: true }).fill(bottleTag);
  await page.getByRole('button', { name: 'Review changes', exact: true }).click();
  await page.getByRole('button', { name: 'Save changes', exact: true }).click();
  await page.getByText('Tags and fields saved.', { exact: false }).waitFor();
  await returnToCollection(page);
  await applyBottleTag(page, bottleTag);
  await checkFilteredReturn(page, card);

  stage = 'rename tasting chip and verify review';
  await card.getByRole('button', { name: /^Add tasting/ }).click();
  await page.getByLabel('Tasting date (required)', { exact: true }).fill('2025-01-01');
  await page.getByLabel('Rating (optional)', { exact: true }).fill('8.5');
  await page.getByLabel('Notes', { exact: true }).fill(note);
  const tagEntry = page.getByLabel('New flavor tag', { exact: true });
  await tagEntry.fill(oldFlavor);
  await tagEntry.press('Enter');
  await page.getByRole('button', { name: `Edit flavor tag: ${oldFlavor}`, exact: true }).press('Enter');
  const rename = page.getByLabel('Rename flavor tag', { exact: true });
  await rename.fill(flavor);
  await rename.press('Enter');
  await page.getByRole('button', { name: 'Review tasting', exact: true }).click();
  await checkFlavorChips(page.getByRole('region', { name: 'Confirm tasting', exact: true }));

  stage = 'save tasting and return to the same tag filter';
  await page.getByRole('button', { name: 'Save tasting', exact: true }).click();
  await page.getByText('Tasting saved.', { exact: true }).waitFor();
  await returnToCollection(page);
  await checkFilteredReturn(page, card);
}

async function checkTasting(page, card) {
  stage = 'read rendered tasting';
  await card.getByRole('button', { name: /^Tasting history/ }).click();
  await page.getByRole('heading', { name: 'Tasting history', exact: true }).waitFor();
  await page.getByText(note, { exact: true }).waitFor();
  await page.getByText('Rating: 8.5 / 10', { exact: true }).waitFor();
  await checkFlavorChips(page);
}

async function checkOverview(page) {
  stage = 'read saved flavor and unfiltered inventory in Dashboard';
  await returnToCollection(page);
  await page.getByRole('link', { name: 'Dashboard', exact: true }).click();
  await page.getByRole('heading', { name: 'Collection dashboard', exact: true }).waitFor();
  const inventory = page.locator('.inventory-totals div')
    .filter({ has: page.getByText('Total bottles', { exact: true }) });
  assert.equal(await inventory.locator('dd').innerText(), '2');
  await page.getByText(`${flavor}: 1 note`, { exact: true }).waitFor();
  const flavors = page.getByRole('table', { name: 'Top flavor tags (tasting notes)', exact: true });
  await flavors.getByRole('rowheader', { name: flavor, exact: true }).waitFor();
  assert.deepEqual(await flavors.getByRole('rowheader').allTextContents(), [flavor]);
  assert.equal((await flavors.getByRole('cell').innerText()).trim(), '1');

  stage = 'verify tasting flavor is not a bottle tag filter match';
  await page.getByRole('link', { name: 'View collection', exact: true }).click();
  await applyBottleTag(page, flavor);
  await page.getByText('No bottles on this page.', { exact: true }).waitFor();
}

async function downloadBackup(page, archive) {
  stage = 'download confirmed full backup';
  await returnToCollection(page);
  await page.getByText('Cellar menu', { exact: true }).click();
  await page.getByRole('link', { name: 'Owner session', exact: true }).click();
  await page.getByRole('checkbox', { name: 'I will keep this backup private' }).check();
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: 'Download full backup', exact: true }).click(),
  ]);
  assert.equal(download.suggestedFilename(), 'caskhead.zip');
  await download.saveAs(archive);
}

async function main() {
  const [phase, data, archive] = process.argv.slice(2);
  assert(['populate', 'reopened', 'restored', 'restored-reopened', 'default-redesign', 'fallback'].includes(phase) && data);
  assert.equal(Boolean(archive), phase === 'reopened');
  const browser = await chromium.launch({ headless: true });
  try {
    const context = await browser.newContext({ serviceWorkers: 'block' });
    let external = false;
    let tastingPosts = 0;
    let bottlePosts = 0;
    await context.route('**/*', async route => {
      const request = route.request();
      const url = new URL(request.url());
      if (url.origin === origin) {
        if (url.pathname === '/owner/tastings' && request.method() === 'POST') tastingPosts++;
        if (url.pathname === '/owner/new' && request.method() === 'POST') bottlePosts++;
        return route.continue();
      }
      external = true;
      return route.abort();
    });
    const page = await context.newPage();
    page.setDefaultTimeout(10000);
    stage = 'private rendered sign-in';
    await signIn(page, data);
    if (phase === 'default-redesign') {
      await checkRedesign(page);
      assert.equal(bottlePosts, 1);
    } else if (phase === 'fallback') {
      stage = 'verify the redesigned save survived a legacy restart';
      assert.equal(await page.locator('script[src="/owner/ui/assets/owner.js"]').count(), 0);
      await page.getByRole('heading', { name: added, exact: true }).waitFor();
      assert.equal(bottlePosts, 0);
    } else {
      await legacyJourney(page, phase, archive);
    }
    stage = 'verify tasting write count and no external page requests';
    assert.equal(tastingPosts, phase === 'populate' ? 1 : 0);
    assert.equal(external, false);
    console.log(`Rendered Chromium ${browser.version()} ${phase} passed`);
  } finally {
    await browser.close();
  }
}

async function legacyJourney(page, phase, archive) {
  stage = 'verify explicit legacy renderer';
  assert.equal(await page.locator('script[src="/owner/ui/assets/owner.js"]').count(), 0);
  if (phase === 'populate') {
    stage = 'add two rendered bottles';
    await page.getByText('No bottles on this page.', { exact: true }).waitFor();
    await addBottle(page, name);
    await addBottle(page, decoy);
  }
  stage = 'filter rendered collection';
  const card = await search(page);
  if (phase === 'populate') {
    await populate(page, card);
  } else if (phase === 'restored-reopened') {
    stage = 'read restored edit after recreation';
    await card.getByText(`Location: ${restoredShelf}`, { exact: true }).waitFor();
  } else {
    stage = 'read saved purchase and photo';
    await card.getByText(`Location: ${shelf}`, { exact: true }).waitFor();
    const dialog = await openPhoto(page, card);
    await verifyPhoto(dialog);
    await dialog.getByRole('button', { name: 'Close', exact: true }).click();
  }
  if (phase !== 'restored-reopened') await checkTasting(page, card);
  if (phase === 'populate') await checkOverview(page);
  if (phase === 'reopened') await downloadBackup(page, archive);
  if (phase === 'restored') {
    stage = 'edit restored purchase';
    await returnToCollection(page);
    await editLocation(page, card, restoredShelf);
  }
}

main().catch(() => {
  // Playwright call logs can contain collection details or one-time file paths.
  console.error(`::error file=tests/browser/owner.cjs::Rendered browser failed: ${stage}`);
  process.exitCode = 1;
});
