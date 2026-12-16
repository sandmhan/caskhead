'use strict';

const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');

const html = readFileSync(join(__dirname, '../src/web/owner/import.html'), 'utf8');

test('CSV import offers a first keyboard link to bypass cellar navigation', () => {
  const firstLink = html.match(/<body\b[^>]*>[\s\S]*?(<a\b[^>]*>)([^<]+)<\/a>/);
  assert.ok(firstLink, 'expected a skip link before the other links');
  const [, link, label] = firstLink;
  assert.match(link, /\sclass="cellar-skip"/);
  assert.match(link, /\shref="#csv-import"/);
  assert.doesNotMatch(link, /\s(?:hidden|inert|aria-hidden|tabindex)\b/);
  assert.equal(label, 'Skip to import');

  const main = html.match(/<\/header>\s*(<main\b[^>]*>)\s*<h1>Import CSV<\/h1>/)?.[1];
  assert.ok(main, 'expected the import landmark and heading after the header');
  assert.match(main, /\sid="csv-import"/);
  assert.match(main, /\stabindex="-1"/);
  assert.equal((html.match(/\sid="csv-import"/g) ?? []).length, 1);
});

test('the picker follows the backup warning without pushing safety guidance past Preview', () => {
  const markers = ['Make a full ZIP backup', 'for="import-file"', 'id="import-file"',
    'id="import-format"', 'id="import-limits"', 'id="import-preview"'];
  let previous = -1;
  for (const marker of markers) {
    const position = html.indexOf(marker);
    assert.ok(position > previous, `missing or misplaced ${marker}`);
    previous = position;
  }
});

test('the compact cellar header links directly to collection and owner session', () => {
  const header = html.match(/<header\b[^>]*class="[^"]*\bcellar-header\b[^"]*"[^>]*>([\s\S]*?)<\/header>/)?.[1];
  assert.ok(header, 'expected the compact cellar header');
  assert.match(header, /^\s*<strong>Caskhead<\/strong>/);
  const nav = header.match(/<nav class="cellar-nav" aria-label="Cellar navigation">([\s\S]*?)<\/nav>/)?.[1];
  assert.ok(nav, 'expected labelled cellar navigation');
  assert.match(nav, /<a href="\/owner\/collection">Collection<\/a>/);
  assert.match(nav, /<a href="\/owner">Owner session<\/a>/);
  assert.doesNotMatch(nav, /<details\b/, 'do not hide the two routes in a disclosure');
});
