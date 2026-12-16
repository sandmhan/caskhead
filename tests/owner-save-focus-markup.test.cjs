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

for (const [file, id] of [['entry.html', 'result'], ['another.html', 'result'], ['barcode.html', 'barcode-result']]) {
  test(`${file}: focusable save status precedes the return link, with room for both outlines`, () => {
    const statusAndReturn = new RegExp(`<p id="${id}" role="status" tabindex="-1"></p>\\s*<a href="/owner/collection">`);
    assert.match(read(file), statusAndReturn);
    assert.match(declarations(`.session #${id}`), /scroll-margin-block:\s*1rem;/);
    assert.match(declarations(`.session #${id} + a[href="/owner/collection"]`), /outline-offset:\s*-3px;/);
  });
}

for (const [file, id, form] of [
  ['entry.html', 'error', 'form[action="/owner/new"]'],
  ['another.html', 'error', 'form[action="/owner/new"]'],
  ['contents.html', 'contents-error', 'form'],
  ['barcode.html', 'barcode-error', 'form'],
]) {
  test(`${file}: the linked validation warning and field have room for keyboard focus outlines`, () => {
    const html = read(file);
    assert.match(html, new RegExp(`<p id="${id}" role="alert"></p>`));
    if (id === 'error') assert.match(html, /<form\b[^>]*\saction="\/owner\/new"/);
    assert.match(declarations(`.session ${form} [aria-describedby~="${id}"]`), /scroll-margin-block:\s*7px;/);
    const link = id === 'error' ? `.session ${form} #${id} a` : `#${id} a`;
    assert.match(declarations(link), /outline-offset:\s*-3px;/);
  });
}

test('transfer progress and results can receive focus with space for the outline', () => {
  assert.match(declarations('#import-review + a'), /scroll-margin-block:\s*7px;/);
  for (const [file, id] of [
    ['collection.rs', 'csv-result'], ['../account.html', 'backup-result'],
    ['import.html', 'import-status'], ['import.html', 'import-error'], ['import.html', 'import-review-title'],
  ]) {
    assert.match(read(file), new RegExp(`id="${id}"[^>]*tabindex="-1"`));
    assert.match(declarations(`#${id}`), /scroll-margin-block:\s*7px;/, id);
  }
});

test('photo dialog: the initial Close control and save status have room for their outlines', () => {
  const html = read('photo.html');
  assert.match(html, /<button id="photo-close" type="button" autofocus>/);
  assert.match(html, /<p id="photo-status" role="status" tabindex="-1">/);
  for (const id of ['photo-close', 'photo-status']) {
    // The shared focus outline is 3px wide and offset by 4px.
    assert.match(declarations(`#${id}`), /scroll-margin-block:\s*7px;/, id);
  }
});
