const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

const html = readFileSync(join(__dirname, '../src/web/mobile-entry.html'), 'utf8');
const css = readFileSync(join(__dirname, '../src/web/mobile-entry.css'), 'utf8');

test('barcode matches start hidden, labelled, empty and inside the barcode fieldset', () => {
  const barcode = html.match(/<fieldset\b[^>]*\bid="phone-entry-barcode"[^>]*>([\s\S]*?)<\/fieldset>/);
  assert.ok(barcode, 'barcode fieldset exists');
  const matches = barcode[1].match(/<([a-z]+)\b(?=[^>]*\bid="phone-entry-matches")(?=[^>]*\bhidden\b)[^>]*>([\s\S]*?)<\/\1>/);
  assert.ok(matches, 'matches wrapper starts hidden inside barcode fieldset');
  assert.match(matches[2], /<label\b[^>]*\bfor="phone-entry-choice"[^>]*>[^<]+<\/label>/);
  assert.match(matches[2], /<select\b[^>]*\bid="phone-entry-choice"[^>]*>\s*<\/select>/);
  assert.doesNotMatch(matches[2], /\brequired\b/, 'manual entry must remain available');
});

test('instructions distinguish lookup, manual entry, existing releases and explicit save', () => {
  assert.match(html, /local catalog/i);
  assert.match(html, /manual/i);
  assert.match(html, /existing release/i);
  assert.match(html, /review/i);
  assert.doesNotMatch(html, /only checked, not saved or looked up/i);
  assert.doesNotMatch(html, /This creates a new release, even if/i);
});

test('script has distinct legend and initially hidden reviewed-code targets', () => {
  assert.match(html, /<legend\s+id="phone-entry-legend">New release and sealed bottle<\/legend>/);
  const review = html.match(/<section\b[^>]*\bid="phone-entry-review"[^>]*>([\s\S]*?)<\/section>/);
  assert.ok(review);
  assert.match(review[1], /<h3\b[^>]*\bid="phone-entry-review-title"[^>]*tabindex="-1"/);
  assert.match(review[1], /<p\b(?=[^>]*\bid="phone-entry-reviewed-code")(?=[^>]*\bhidden\b)[^>]*>\s*<\/p>/);
});

test('controls remain bounded and long text can wrap on small screens', () => {
  assert.match(css, /overflow-wrap:\s*anywhere/);
  assert.match(css, /fieldset\s*\{[^}]*min-inline-size:\s*0/);
  assert.match(css, /input,\s*select,\s*button\s*\{[^}]*max-width:\s*100%/);
});
