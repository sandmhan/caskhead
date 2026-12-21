'use strict';

const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const read = file => readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
const css = read('collection.css');

function declarations(selector) {
  return [...css.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]+)\}/g)]
    .filter(([, selectors]) => selectors.split(',').some(part => part.trim() === selector))
    .map(([, , body]) => body).join('\n');
}

for (const [file, id, initial = ''] of [
  ['entry.html', 'result'], ['another.html', 'result'], ['barcode.html', 'barcode-result'],
  ['archive.html', 'result'], ['retirement.html', 'result', 'Checking purchases…'],
]) {
  test(`${file}: focusable save status precedes the return link, with room for both outlines`, () => {
    const statusAndReturn = new RegExp(`<p id="${id}" role="status" tabindex="-1">${initial}</p>\\s*<a href="/owner/collection">`);
    assert.match(read(file), statusAndReturn);
    assert.match(declarations(`.session #${id}`), /scroll-margin-block:\s*1rem;/);
    assert.match(declarations(`.session #${id} + a[href="/owner/collection"]`), /outline-offset:\s*-3px;/);
  });
}

test('cellar editor skip and review headings leave room for keyboard focus', () => {
  for (const [template, id] of [['acquisition', 'purchase'], ['contents', 'contents'], ['release', 'release'], ['metadata', 'metadata']]) {
    const html = read(`${template}.html`);
    assert.ok(html.includes(`href="#${id}-title"`));
    assert.match(declarations(`#${id}-title`), /scroll-margin-block:\s*1rem;/, id);
    assert.match(html, /<section id="review"[^>]*>\s*<h2[^>]*tabindex="-1"/);
  }
  assert.match(declarations('.session #review > h2[tabindex="-1"]'), /scroll-margin-block:\s*1rem;/);
  // A wrapped row disappearing on blur can move the fragment above the viewport.
  assert.match(declarations('.session .cellar-nav'), /position:\s*relative;/);
  assert.match(declarations('.session .cellar-skip:focus'), /position:\s*absolute;/);
});

test('review button rows wrap with space for keyboard focus at narrow widths', () => {
  const actions = declarations('.review-actions');
  assert.match(actions, /display:\s*flex;/);
  assert.match(actions, /flex-wrap:\s*wrap;/);
  assert.match(actions, /gap:\s*0\.75rem;/);
  const buttons = declarations('.review-actions > button');
  assert.match(buttons, /max-inline-size:\s*100%;/);
  assert.match(buttons, /scroll-margin-block:\s*8px;/);
});

test('purchase editor Release ID disclosures use the native summary with outline clearance', () => {
  for (const file of ['acquisition', 'contents', 'metadata']) {
    assert.match(read(`${file}.html`), /<details class="release-reference">\s*<summary>Release ID<\/summary>\s*<p id="[\w-]+" class="bottle-id"><\/p>\s*<\/details>\s*(?:<\/div>\s*)?<form\b/, file);
  }
  const summary = declarations('.release-reference > summary');
  assert.match(summary, /min-block-size:\s*44px;/);
  assert.match(summary, /scroll-margin-block:\s*8px;/);
  assert.match(declarations('.bottle-id'), /overflow-wrap:\s*anywhere;/);
});

for (const file of ['barcode', 'archive', 'retirement']) {
  test(`${file}: the cellar heading leaves room for the skip target outline`, () => {
    const id = `${file}-title`;
    const html = read(`${file}.html`);
    assert.ok(html.includes(`href="#${id}"`));
    assert.ok(html.includes(`<h1 id="${id}" tabindex="-1">`));
    assert.match(declarations(`#${id}`), /scroll-margin-block:\s*1rem;/);
  });
}

test('barcode review heading leaves room for the focus outline after the draft is hidden', () => {
  assert.match(read('barcode.html'), /<section id="barcode-review"[^>]*>\s*<h2 id="barcode-confirm-heading" tabindex="-1"/);
  assert.match(declarations('#barcode-confirm-heading'), /scroll-margin-block:\s*1rem;/);
});

test('linked editor warnings leave room for input focus and keep their own outlines inside', () => {
  for (const editor of ['acquisition', 'release', 'metadata']) {
    assert.match(declarations(`form[action="/owner/${editor}"] [aria-invalid="true"]`), /scroll-margin-block:\s*8px;/);
  }
  for (const id of ['purchase-error', 'release-error', 'metadata-error']) {
    assert.match(declarations(`#${id}`), /scroll-margin-block:\s*7px;/, id);
    assert.match(declarations(`#${id} a`), /outline-offset:\s*-3px;/, id);
  }
});

test('transfer progress and results can receive focus with space for the outline', () => {
  // At 200% zoom, fractional positions can consume part of the 7px outline clearance.
  for (const selector of ['#csv-import', '#import-file', '#import-review + a']) {
    assert.match(declarations(selector), /scroll-margin-block:\s*8px;/, selector);
  }
  for (const [file, id] of [
    ['collection.rs', 'csv-result'], ['../account.html', 'backup-result'],
    ['import.html', 'import-status'], ['import.html', 'import-error'], ['import.html', 'import-review-title'],
  ]) {
    assert.match(read(file), new RegExp(`id="${id}"[^>]*tabindex="-1"`));
    assert.match(declarations(`#${id}`), /scroll-margin-block:\s*7px;/, id);
  }
});

for (const [template, action, id] of [
  ['entry', 'new', 'error'], ['another', 'new', 'error'],
  ['contents', 'contents', 'contents-error'], ['barcode', 'barcode', 'barcode-error'],
]) {
  test(`${template}: linked warnings and invalid controls have room for keyboard focus`, () => {
    const html = read(`${template}.html`);
    const form = `form[action="/owner/${action}"]`;
    assert.ok(html.includes(`action="/owner/${action}"`));
    assert.ok(html.includes(`<p id="${id}" role="alert"></p>`));
    assert.match(declarations(`${form} [aria-invalid="true"]`), /scroll-margin-block:\s*8px;/);
    assert.match(declarations(`${form} #${id}`), /scroll-margin-block:\s*7px;/);
    assert.match(declarations(`${form} #${id} a`), /outline-offset:\s*-3px;/);
  });
}

test('photo dialog: the initial Close control and save status have room for their outlines', () => {
  const html = read('photo.html');
  assert.match(html, /<button id="photo-close" type="button" autofocus>/);
  assert.match(html, /<p id="photo-status" role="status" tabindex="-1">/);
  for (const id of ['photo-close', 'photo-status']) {
    // The shared focus outline is 3px wide and offset by 4px.
    assert.match(declarations(`#${id}`), /scroll-margin-block:\s*7px;/, id);
  }
});
