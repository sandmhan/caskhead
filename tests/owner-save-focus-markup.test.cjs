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

test('photo dialog: the initial Close control and save status have room for their outlines', () => {
  const html = read('photo.html');
  assert.match(html, /<button id="photo-close" type="button" autofocus>/);
  assert.match(html, /<p id="photo-status" role="status" tabindex="-1">/);
  for (const id of ['photo-close', 'photo-status']) {
    // The shared focus outline is 3px wide and offset by 4px.
    assert.match(declarations(`#${id}`), /scroll-margin-block:\s*7px;/, id);
  }
});
