'use strict';

// Source contracts, not a substitute for browser, print-preview or accessibility checks.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const owner = file => readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
const css = owner('print.css').replace(/\/\*[\s\S]*?\*\//g, '');
const [beforePrint, paper] = css.split('@media print {');
const [common, screen] = beforePrint.split('@media screen {');
const darkMedia = '@media (prefers-color-scheme: dark) {';

function rule(source, selector) {
  const match = [...source.matchAll(/^[ \t]*([^{}\n]+)\{([^{}]*)\}/gm)]
    .find(([, selectors]) => selectors.trim() === selector);
  assert.ok(match, `missing ${selector}`);
  return match[2];
}

function token(palette, name) {
  const match = palette.match(new RegExp(`--${name}:\\s*#([\\da-f]{6});`, 'i'));
  assert.ok(match, `missing --${name}`);
  return match[1];
}

test('screen uses the cellar light and dark palette with readable link contrast', () => {
  function contrast(a, b) {
    const luminance = hex => {
      const rgb = hex.match(/\w\w/g).map(x => parseInt(x, 16) / 255)
        .map(x => x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);
      return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    };
    const l = [luminance(a), luminance(b)].sort((x, y) => y - x);
    return (l[0] + 0.05) / (l[1] + 0.05);
  }
  const themes = common.split(darkMedia);
  const cellarThemes = owner('collection.css').replace(/\/\*[\s\S]*?\*\//g, '').split(darkMedia);
  assert.equal(themes.length, 2);
  for (const [i, part] of themes.entries()) {
    const palette = rule(part, ':root');
    const cellar = rule(cellarThemes[i], ':root');
    for (const [printName, cellarName] of [['paper', 'background'], ['ink', 'text'], ['accent', 'accent'], ['rule', 'border']]) {
      assert.equal(token(palette, printName), token(cellar, cellarName), printName);
    }
    const paperColor = token(palette, 'paper');
    for (const foreground of ['ink', 'accent']) {
      assert.ok(contrast(paperColor, token(palette, foreground)) >= 4.5, foreground);
    }
  }
  assert.match(rule(common, 'body'), /background: var\(--paper\);\s*color: var\(--ink\);/);
  assert.match(rule(common, 'a'), /\bcolor: var\(--accent\);/);
});

test('screen has local decorative brand, clear keyboard return and narrow label wrapping', () => {
  const layout = owner('print_layout.rs').split('#[cfg(test)]')[0];
  assert.match(layout, /<link rel="stylesheet" href="\/owner\/print\.css">/);
  assert.deepEqual(layout.match(/<script\b[^>]*>/g), ['<script src="/owner/history.js">']);
  assert.match(layout, /<header class="screen-only cellar-header">\s*<strong>Caskhead<\/strong>\s*<\/header>/);
  assert.match(layout, /<div class="screen-only">\s*<p><a href="\/owner\/collection">Back to collection<\/a>/);
  assert.ok(screen, 'missing screen-only media block');
  assert.match(rule(screen, '.cellar-header > strong::before'), /content: '';/);
  assert.match(rule(screen, '.cellar-header > strong::before'), /border-radius: 50%/);
  assert.match(rule(screen, 'h1, h2'), /Georgia/);
  assert.doesNotMatch(common + paper, /Georgia|\.cellar-header/);
  assert.match(rule(common, 'a'), /min-block-size: 44px/);
  assert.match(rule(common, 'a'), /scroll-margin-block: 8px/);
  assert.match(rule(common, 'a:focus-visible'), /outline: 3px solid var\(--accent\)/);
  assert.match(rule(common, '.label-text'), /white-space: break-spaces/);
  assert.match(rule(common, '.label-text'), /overflow-wrap: anywhere/);
  assert.match(rule(common, '.catalog dl'), /flex-wrap: wrap/);
  assert.doesNotMatch(css, /@import|url\s*\(/i);
});

test('paper remains monochrome, omits only screen chrome and keeps entries together', () => {
  assert.ok(paper);
  assert.match(rule(paper, ':root'), /color-scheme: light;/);
  assert.match(rule(paper, ':root'), /--paper: #fff;/);
  assert.match(rule(paper, ':root'), /--ink: #000;/);
  assert.match(rule(paper, '.screen-only'), /display: none/);
  assert.equal((paper.match(/display: none/g) || []).length, 1);
  assert.match(rule(paper, '.catalog > li'), /break-inside: avoid/);
});
