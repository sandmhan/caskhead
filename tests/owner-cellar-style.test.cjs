const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

const web = file => readFileSync(join(__dirname, '../src/web', file), 'utf8');
const css = web('owner/collection.css').replace(/\/\*[\s\S]*?\*\//g, '');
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
    for (const bg of ['background', 'surface', 'wash']) {
      for (const fg of ['text', 'accent', 'muted']) assert.ok(contrast(token(palette, fg), token(palette, bg)) >= 4.5, `${fg} on ${bg}`);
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

test('the photo release disclosure leaves room for the focus ring next to Close', () => {
  assert.match(css, /#photo-close\s*\+\s*\.release-reference\s*\{[^}]*margin-block-start:\s*0\.5rem/);
  assert.match(css, /dialog \.release-reference > summary\s*\{[^}]*scroll-margin-block-end:\s*5rem/,
    'Tab should leave space for the wrapped ID when the summary opens');
});

test('the primary add action, search and native disclosures are wired to cellar styles', () => {
  assert.match(css, /\.cellar-add\s*\{[^}]*color:\s*var\(--button-text\)[^}]*background:\s*var\(--accent\)/);
  assert.match(css, /\.cellar-search textarea\s*\{[^}]*inline-size:\s*100%/);
  for (const disclosure of ['cellar-links', 'cellar-advanced', 'cellar-output', 'bottle-more', 'release-reference']) {
    const rule = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
      .find(([, selectors]) => selectors.split(',').some(selector => selector.trim() === `.${disclosure} > summary`));
    assert.match(rule?.[2] ?? '', /min-block-size:\s*44px/, disclosure);
    assert.match(rule[2], /scroll-margin-block:\s*8px/, disclosure);
  }
});

test('shared and barcode reviews separate Edit from confirmation even when the actions wrap', () => {
  for (const [page, ids] of [
    ['release', ['edit', 'save']],
    ['barcode', ['barcode-edit', 'barcode-check', 'barcode-save']],
  ]) {
    const actions = web(`owner/${page}.html`).match(/<div class="review-actions">([\s\S]*?)<\/div>/);
    assert.ok(actions, page);
    assert.deepEqual([...actions[1].matchAll(/<button\b[^>]*\bid="([^"]+)"/g)].map(match => match[1]),
      ids);
  }
  assert.match(css, /\.review-actions\s*\{[^}]*display:\s*flex;[^}]*flex-wrap:\s*wrap;[^}]*gap:\s*0\.75rem/);
  assert.match(css, /\.review-actions > button\s*\{[^}]*scroll-margin-block:\s*8px/);
});

test('the owner login keeps the local ledger panel around the file and paste controls', () => {
  const login = web('login.html');
  assert.match(login, /<header>\s*<strong>Caskhead<\/strong>\s*<\/header>/);
  assert.match(login, /<main class="session cellar-signin">\s*<section class="signin-panel">/);
  assert.match(login, /<input id="signin-file" type="file"/);
  assert.match(login, /<form action="\/owner\/login" method="post" autocomplete="off">\s*[\s\S]*<input\b[^>]*type="password"[^>]*name="token"[^>]*required/);
  assert.match(login, /<p id="signin-error" role="alert"><\/p>/);
});
