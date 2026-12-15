'use strict';

// Check the real templates as well as the simulated editor controls.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');

for (const file of ['acquisition.html', 'metadata.html', 'release.html']) {
  test(`${file}: the load notice can receive focus while editing controls are unavailable`, () => {
    const html = readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
    assert.match(html, /<h1\b[^>]*\stabindex="-1"/);
    assert.match(html, /<fieldset\b(?=[^>]*\shidden(?:\s|>))(?=[^>]*\sdisabled(?:\s|>))/);
    assert.match(html, /<section\b(?=[^>]*\sid="review")(?=[^>]*\shidden(?:\s|>))/);
    const notice = html.match(/<p\b(?=[^>]*\sid="result")[^>]*>/)?.[0] ?? '';
    assert.match(notice, /\srole="status"/);
    assert.match(notice, /\stabindex="-1"/);
    assert.doesNotMatch(notice, /\shidden(?:[\s=>])/);
    assert.match(html, /<\/section>\s*<p\b[^>]*\sid="result"[^>]*>[^<]*<\/p>\s*<a href="\/owner\/collection">Return to collection<\/a>/);
  });
}
