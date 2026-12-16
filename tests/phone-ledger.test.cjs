const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const test = require('node:test');

const read = path => readFileSync(join(__dirname, '..', path), 'utf8');
const css = read('src/web/mobile-entry.css');
const pair = read('src/web/mobile-pair.html');
const entry = read('src/web/mobile-entry.html');

function contrast(a, b) {
  const luminance = hex => {
    const c = hex.match(/[\da-f]{2}/gi).map(v => parseInt(v, 16) / 255)
      .map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return .2126 * c[0] + .7152 * c[1] + .0722 * c[2];
  };
  const values = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (values[0] + .05) / (values[1] + .05);
}

test('phone identity uses the owner palette with readable text and controls in both themes', () => {
  const light = css.match(/:root\s*\{([^}]*)\}/)[1];
  const dark = css.match(/@media\s*\(prefers-color-scheme:\s*dark\)\s*\{\s*:root\s*\{([^}]*)\}/)[1];
  for (const [block, expected] of [[light, ['#f8f4ec', '#fffdf8', '#28231f', '#783d20', '#ffffff']],
    [dark, ['#17191c', '#22262b', '#f2eee8', '#e6b879', '#17191c']]]) {
    const token = name => block.match(new RegExp(`--${name}:\\s*(#[\\da-f]{6})`, 'i'))?.[1];
    const values = ['background', 'surface', 'text', 'accent', 'button-text'].map(token);
    assert.deepEqual(values, expected);
    assert.ok(contrast(values[2], values[0]) >= 4.5);
    assert.ok(contrast(values[2], values[1]) >= 4.5);
    assert.ok(contrast(values[4], values[3]) >= 4.5);
    assert.ok(contrast(values[3], values[0]) >= 3);
  }
});

test('pairing and entry retain semantic structure and a local, decorative cellar identity', () => {
  assert.match(pair, /<header[^>]*>\s*<strong[^>]*>Caskhead<\/strong>\s*<\/header>/);
  assert.match(css, /header\s*>\s*strong::before\s*\{[^}]*repeating-linear-gradient/s);
  assert.match(pair, /<!--entry-assets-->/);
  assert.match(pair, /<main>/);
  assert.match(pair, /id="pairing-template"/);
  assert.match(pair, /id="pairing-pin"[^>]*aria-describedby="pairing-hint"/);
  assert.match(entry, /<template id="mobile-entry">/);
  assert.match(entry, /<form id="phone-entry-form"/);
  assert.doesNotMatch(css, /@import|url\s*\(/i);
});

test('phone review reserves space for its focus outline before the form collapses', () => {
  assert.match(css, /#phone-entry-review-title\s*\{[^}]*scroll-margin-block:\s*1rem;/);
});

test('phone layout avoids empty feedback gaps without hiding live regions', () => {
  assert.match(pair, /<label for="pairing-pin">Pairing PIN<\/label><br>/);
  assert.match(css, /label\s*\+\s*br\s*\{[^}]*display:\s*none/s);
  assert.match(css, /p\[role="status"\]:empty\s*\{[^}]*margin:\s*0/s);
  assert.match(css, /p\[role="alert"\]\s*\{[^}]*margin:\s*0/s);
  assert.match(css, /p\[role="alert"\]\s*>\s*a\s*\{[^}]*display:\s*block/s);
  assert.match(css, /p\[role="alert"\]\s*>\s*a:not\(:empty\)\s*\{[^}]*margin-block:\s*1rem/s);
  assert.doesNotMatch(css, /(?:role="(?:status|alert)"[^{}]*|:empty)\s*\{[^}]*(?:display:\s*none|visibility:\s*hidden)/s);
});

test('phone outlines clear adjacent labels and hints and the success announcement stays accessible', () => {
  assert.match(css, /label\s*\{[^}]*margin-block-end:\s*8px/);
  assert.match(css, /input\s*\+\s*span\s*\{[^}]*display:\s*block;[^}]*margin-block-start:\s*8px/);
  const announcement = css.match(/#pairing-status\.paired-announcement\s*\{([^}]*)\}/)?.[1] ?? '';
  assert.match(announcement, /clip-path:\s*inset\(50%\)/);
  assert.doesNotMatch(announcement, /display:\s*none|visibility:\s*hidden/);
});

test('phone headings, legends and file pickers have narrow layout constraints', () => {
  assert.match(css, /header\s*\{[^}]*margin-block-end:\s*1rem/s);
  assert.match(css, /h1\s*\{[^}]*font-size:\s*clamp\(1\.75rem,/s);
  assert.match(css, /legend\s*\{[^}]*max-inline-size:\s*100%/s);
  assert.match(css, /input\[type="file"\]\s*\{[^}]*min-inline-size:\s*0[^}]*max-inline-size:\s*100%/s);
});

test('phone styles preserve narrow, zoomed layouts and keyboard focus', () => {
  assert.match(css, /overflow-wrap:\s*anywhere/);
  assert.match(css, /fieldset\s*\{[^}]*min-inline-size:\s*0/s);
  assert.match(css, /input,\s*select,\s*button\s*\{[^}]*min-height:\s*(?:44px|2\.75rem)/s);
  assert.match(css, /:focus-visible\s*\{[^}]*outline:\s*3px solid var\(--accent\)/s);
  assert.match(css, /\[hidden\]\s*\{\s*display:\s*none\s*!important/);
});
