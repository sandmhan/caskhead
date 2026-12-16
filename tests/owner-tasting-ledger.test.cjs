'use strict';

const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');

test('history and wishlist replies leave room for the focused status outline', () => {
  const css = readFileSync(join(__dirname, '../src/web/owner/collection.css'), 'utf8');
  for (const id of ['history-status', 'wishlist-status']) {
    assert.match(css, new RegExp(`#${id}\\b[^{}]*\\{[^}]*scroll-margin-block: 1rem;`), id);
  }
});

for (const [file, title] of [
  ['tasting.html', 'Add tasting'],
  ['tasting-history.html', 'Tasting history'],
]) {
  test(`${file} provides persistent cellar navigation and a focusable skip target`, () => {
    const html = readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
    const header = html.match(/<header\b[^>]*class="cellar-header"[^>]*>([\s\S]*?)<\/header>/)?.[1];
    assert.ok(header, 'cellar header');
    const nav = header.match(/<nav\b[^>]*class="cellar-nav"[^>]*aria-label="Cellar navigation"[^>]*>([\s\S]*?)<\/nav>/)?.[1];
    assert.ok(nav, 'labelled cellar navigation');
    const links = [...nav.matchAll(/<a\b([^>]*)>([^<]*)<\/a>/g)];
    assert.equal(links.length, 3);
    assert.match(links[0][1], /\bclass="cellar-skip"/);
    const target = links[0][1].match(/\bhref="#([^"]+)"/)?.[1];
    assert.ok(target, 'skip link points to an in-page target');
    assert.equal(links[0][2], 'Skip to content');
    assert.equal((html.match(new RegExp(`\\bid="${target}"`, 'g')) ?? []).length, 1);
    assert.match(html, new RegExp(`<h1\\b(?=[^>]*\\bid="${target}")(?=[^>]*\\btabindex="-1")[^>]*>${title}<\\/h1>`));
    assert.match(links[1][1], /\bhref="\/owner\/collection"/);
    assert.equal(links[1][2], 'Collection');
    assert.match(links[2][1], /\bhref="\/owner"/);
    assert.equal(links[2][2], 'Owner session');
    assert.ok(html.indexOf('<header') < html.indexOf('<h1'));
    if (file === 'tasting.html') {
      assert.ok(html.indexOf('</header>') < html.indexOf('<section id="review"'), 'navigation remains outside the review');
    }
  });
}
