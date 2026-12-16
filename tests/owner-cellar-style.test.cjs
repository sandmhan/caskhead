const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

const css = readFileSync(join(__dirname, '../src/web/owner/collection.css'), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
function luminance(hex) {
  const values = hex.match(/[\da-f]{2}/gi).map(x => parseInt(x, 16) / 255).map(x => x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);
  return values[0] * 0.2126 + values[1] * 0.7152 + values[2] * 0.0722;
}
function contrast(a, b) { const [lo, hi] = [luminance(a), luminance(b)].sort((x, y) => x - y); return (hi + 0.05) / (lo + 0.05); }
function token(block, name) {
  const match = block.match(new RegExp(`--${name}:\\s*(#[\\da-f]{6})`, 'i'));
  assert.ok(match, `missing ${name}`); return match[1];
}

test('light and dark cellar palettes retain readable text, links and primary controls', () => {
  const light = css.match(/:root\s*\{([^}]+)\}/)[1];
  const dark = css.match(/@media\s*\(prefers-color-scheme:\s*dark\)\s*\{\s*:root\s*\{([^}]+)\}/)[1];
  for (const palette of [light, dark]) {
    for (const bg of ['background', 'surface']) {
      for (const fg of ['text', 'accent']) assert.ok(contrast(token(palette, fg), token(palette, bg)) >= 4.5, `${fg} on ${bg}`);
    }
    assert.ok(contrast(token(palette, 'button-text'), token(palette, 'accent')) >= 4.5, 'primary button text');
    for (const bg of ['background', 'surface']) assert.ok(contrast(token(palette, 'border'), token(palette, bg)) >= 3, `control boundary on ${bg}`);
  }
});

test('cellar layout covers integration classes and legacy owner pages without hiding content', () => {
  for (const selector of ['.cellar-header', '.cellar-nav', '.cellar-tools', '.cellar-add', '.cellar-grid', '.bottle-card', '.bottle-actions', '.bottle-more', '.bottle-id', '.cellar-empty', '.cellar-signin', '.signin-panel', '.dashboard', '.session']) {
    assert.ok(css.includes(selector), `missing ${selector}`);
  }
  assert.match(css, /prefers-color-scheme:\s*dark/);
  assert.match(css, /:focus-visible\s*\{[^}]*outline:/);
  assert.match(css, /\[hidden\]\s*\{\s*display:\s*none/);
  assert.doesNotMatch(css, /overflow\s*:\s*hidden/);
  assert.doesNotMatch(css, /@import|url\s*\(/i);
});
