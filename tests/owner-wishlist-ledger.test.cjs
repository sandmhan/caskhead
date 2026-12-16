'use strict';

const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');

for (const [file, title] of [
  ['wish.html', 'Add wish'],
  ['wishlist.html', 'Wishlist'],
  ['convert.html', 'Convert wish to a sealed bottle'],
]) {
  test(`${file} keeps cellar navigation and its focusable skip target available`, () => {
    const html = readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
    const header = html.match(/<header\b[^>]*class="cellar-header"[^>]*>([\s\S]*?)<\/header>/)?.[1];
    assert.ok(header, 'compact cellar header');
    assert.match(header, /^\s*<strong>Caskhead<\/strong>/);
    const nav = header.match(/<nav\b[^>]*class="cellar-nav"[^>]*aria-label="Cellar navigation"[^>]*>([\s\S]*?)<\/nav>/)?.[1];
    assert.ok(nav, 'labelled cellar navigation');
    const links = [...nav.matchAll(/<a\b([^>]*)>([^<]*)<\/a>/g)];
    assert.equal(links.length, 3);
    assert.equal(html.match(/<a\b[^>]*>[^<]*<\/a>/)?.[0], links[0][0], 'skip is the first link');
    assert.match(links[0][1], /\bclass="cellar-skip"/);
    assert.doesNotMatch(links[0][1], /\s(?:hidden|inert|aria-hidden|tabindex)\b/);
    const target = links[0][1].match(/\bhref="#([^"]+)"/)?.[1];
    assert.match(target ?? '', /^[a-z-]+$/, 'skip link points to an in-page target');
    assert.equal(links[0][2], 'Skip to content');
    const css = readFileSync(join(__dirname, '../src/web/owner/collection.css'), 'utf8');
    assert.match(css, new RegExp(`#${target}(?=\\s*[,\\{])[^{}]*\\{[^}]*scroll-margin-block: 1rem`),
      'skip target leaves room for the focus outline after a native fragment jump');
    assert.equal((html.match(new RegExp(`\\bid="${target}"`, 'g')) ?? []).length, 1);
    assert.match(html, new RegExp(`<h1\\b(?=[^>]*\\bid="${target}")(?=[^>]*\\btabindex="-1")[^>]*>${title}<\\/h1>`));
    assert.match(links[1][1], /\bhref="\/owner\/collection"/);
    assert.equal(links[1][2], 'Collection');
    assert.match(links[2][1], /\bhref="\/owner"/);
    assert.equal(links[2][2], 'Owner session');
    assert.ok(html.indexOf('</header>') < html.indexOf('<h1'));
    if (file !== 'wishlist.html') {
      assert.ok(html.indexOf('</header>') < html.indexOf('<form'), 'navigation stays outside the form hidden on review');
    }
  });
}
