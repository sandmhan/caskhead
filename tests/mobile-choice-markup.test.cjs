const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

const html = readFileSync(join(__dirname, '../src/web/mobile-entry.html'), 'utf8');
const css = readFileSync(join(__dirname, '../src/web/mobile-entry.css'), 'utf8');
const fields = html.match(/<fieldset\b[^>]*\bid="phone-entry-fields"[^>]*>([\s\S]*?)<\/fieldset>/)?.[1] ?? '';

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

test('matched release identity starts hidden with labelled text slots that preserve line breaks', () => {
  const identity = fields.match(/<dl\b(?=[^>]*\bid="phone-entry-matched-identity")(?=[^>]*\shidden(?=[\s=>]))[^>]*>([\s\S]*?)<\/dl>/);
  assert.ok(identity, 'matched release identity starts hidden inside the entry fieldset');
  assert.match(identity[1], /<dt>Release name<\/dt>\s*<dd\b[^>]*\bid="phone-entry-matched-name"[^>]*>\s*<\/dd>/);
  assert.match(identity[1], /<dt>Brand<\/dt>\s*<dd\b[^>]*\bid="phone-entry-matched-brand"[^>]*>\s*<\/dd>/);
  assert.match(css, /\bdd\s*\{[^}]*white-space:\s*pre-wrap\b/);
});

test('manual identity keeps its labelled editable inputs and the required numeric capacity', () => {
  for (const [key, label, required] of [
    ['name', 'Release name', true],
    ['brand', 'Brand', false],
  ]) {
    const wrapper = fields.match(new RegExp(`<p\\b[^>]*\\bid="phone-entry-${key}-field"[^>]*>([\\s\\S]*?)<\\/p>`));
    assert.ok(wrapper, `${key} has a separate wrapper inside the entry fieldset`);
    assert.doesNotMatch(wrapper[0], /^<p\b[^>]*\shidden\b/);
    assert.ok(wrapper[1].includes(`<label for="phone-entry-${key}">${label} (${required ? 'required' : 'optional'})</label>`));
    const input = wrapper[1].match(new RegExp(`<input\\b[^>]*\\bid="phone-entry-${key}"[^>]*>`))?.[0] ?? '';
    assert.match(input, new RegExp(`\\sname="${key}"`));
    assert.match(input, /\btype="text"/);
    assert.equal(/\srequired\b/.test(input), required);
    assert.doesNotMatch(input, /\s(?:disabled|readonly)\b/i);
  }
  assert.match(fields, /<label for="phone-entry-capacity">Capacity in mL \(required\)<\/label>\s*<input\b[^>]*id="phone-entry-capacity"[^>]*name="capacity_ml"[^>]*type="text"[^>]*inputmode="numeric"[^>]*\brequired\b/);
});

test('controls remain bounded and long text can wrap on small screens', () => {
  assert.match(css, /overflow-wrap:\s*anywhere/);
  assert.match(css, /fieldset\s*\{[^}]*min-inline-size:\s*0/);
  assert.match(css, /input,\s*select,\s*button\s*\{[^}]*max-width:\s*100%/);
});
