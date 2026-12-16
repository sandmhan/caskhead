'use strict';

// Source contracts, not a substitute for browser, print-preview or accessibility checks.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const css = readFileSync(join(__dirname, '../src/web/owner/print.css'), 'utf8');
const layout = readFileSync(join(__dirname, '../src/web/owner/print_layout.rs'), 'utf8');
const [screen, paper] = css.split('@media print {');

function rule(source, selector) {
  const start = source.indexOf(`${selector} {`);
  assert.notEqual(start, -1, `missing ${selector}`);
  return source.slice(start).split('}')[0];
}

test('screen uses the cellar light and dark palette with readable link contrast', () => {
  const [light, dark] = screen.split('@media (prefers-color-scheme: dark) {');
  for (const [part, values] of [[light, ['#f8f4ec', '#28231f', '#783d20']],
    [dark, ['#17191c', '#f2eee8', '#e6b879']]]) {
    for (const value of values) assert.ok(part.includes(value), value);
  }
  function contrast(a, b) {
    const luminance = hex => {
      const rgb = hex.match(/\w\w/g).map(x => parseInt(x, 16) / 255)
        .map(x => x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);
      return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    };
    const l = [luminance(a), luminance(b)].sort((x, y) => y - x);
    return (l[0] + 0.05) / (l[1] + 0.05);
  }
  for (const [bg, ink, accent] of [['f8f4ec', '28231f', '783d20'], ['17191c', 'f2eee8', 'e6b879']]) {
    assert.ok(contrast(bg, ink) >= 4.5);
    assert.ok(contrast(bg, accent) >= 4.5);
  }
});

test('screen has local decorative brand, clear keyboard return and narrow label wrapping', () => {
  assert.match(layout, /<header class="screen-only cellar-header">\s*<strong>Caskhead<\/strong>\s*<\/header>/);
  assert.match(layout, /<a href="\/owner\/collection">Back to collection<\/a>/);
  assert.match(rule(screen, '.cellar-header > strong::before'), /content: '';/);
  assert.match(rule(screen, '.cellar-header > strong::before'), /border-radius: 50%/);
  assert.match(rule(screen, 'h1, h2'), /Georgia/);
  assert.match(rule(screen, 'a'), /min-block-size: 44px/);
  assert.match(rule(screen, 'a:focus-visible'), /outline: 3px solid var\(--accent\)/);
  assert.match(rule(screen, '.label-text'), /white-space: break-spaces/);
  assert.match(rule(screen, '.label-text'), /overflow-wrap: anywhere/);
  assert.match(rule(screen, '.catalog dl'), /flex-wrap: wrap/);
  assert.doesNotMatch(css, /@import|url\s*\(/i);
  assert.equal((layout.match(/<script src=/g) || []).length, 2); // render and its expected snapshot
  assert.match(layout, /<script src="\/owner\/history\.js"><\/script>/);
});

test('paper remains monochrome, omits only screen chrome and keeps entries together', () => {
  assert.ok(paper);
  assert.match(paper, /--paper: #fff;/);
  assert.match(paper, /--ink: #000;/);
  assert.match(rule(paper, '.screen-only'), /display: none/);
  assert.equal((paper.match(/display: none/g) || []).length, 1);
  assert.match(rule(paper, '.catalog > li'), /break-inside: avoid/);
});
