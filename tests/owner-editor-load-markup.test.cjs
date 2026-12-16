'use strict';

// Check the real templates as well as the simulated editor controls.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');

for (const [file, errorId] of [
  ['acquisition.html', 'purchase-error'], ['metadata.html', 'metadata-error'], ['release.html', 'release-error'],
]) {
  const html = readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
  test(`${file}: the load notice can receive focus while editing controls are unavailable`, () => {
    assert.match(html, /<h1\b[^>]*\stabindex="-1"/);
    assert.match(html, /<fieldset\b(?=[^>]*\shidden(?:\s|>))(?=[^>]*\sdisabled(?:\s|>))/);
    assert.match(html, /<section\b(?=[^>]*\sid="review")(?=[^>]*\shidden(?:\s|>))/);
    const notice = html.match(/<p\b(?=[^>]*\sid="result")[^>]*>/)?.[0] ?? '';
    assert.match(notice, /\srole="status"/);
    assert.match(notice, /\stabindex="-1"/);
    assert.doesNotMatch(notice, /\shidden(?:[\s=>])/);
    assert.match(html, /<\/section>\s*<p\b[^>]*\sid="result"[^>]*>[^<]*<\/p>\s*<a href="\/owner\/collection">Return to collection<\/a>/);
  });
  test(`${file}: review can move one pre-existing empty alert to the invalid field`, () => {
    assert.equal(html.match(new RegExp(`\\bid="${errorId}"`, 'g'))?.length, 1);
    assert.match(html, new RegExp(`<form\\b[^>]*>\\s*<p id="${errorId}" role="alert">\\s*</p>\\s*<fieldset\\b`));
    if (file !== 'metadata.html') assert.match(html, /<form\b[^>]*\snovalidate(?:\s|>)/);
    if (file === 'acquisition.html') {
      assert.match(html, /<input\b[^>]*\sid="amount"[^>]*\saria-describedby="price-help"[^>]*>\s*<p id="price-help">/);
    }
  });
}
