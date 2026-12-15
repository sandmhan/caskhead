const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

const html = readFileSync(join(__dirname, '../src/web/mobile-entry.html'), 'utf8');

test('optional purchase date has a linked format hint in the shared bottle fields', () => {
  const fields = html.match(/<fieldset\b[^>]*\bid="phone-entry-fields"[^>]*>([\s\S]*?)<\/fieldset>/)?.[1] ?? '';
  const field = fields.match(/<p>\s*<label\b[^>]*\bfor="phone-entry-purchased"[^>]*>[^<]*purchase date[^<]*optional[^<]*<\/label>([\s\S]*?)<\/p>/i)?.[1] ?? '';
  const input = field.match(/<input\b[^>]*\bid="phone-entry-purchased"[^>]*>/)?.[0] ?? '';
  assert.match(input, /\bname="purchase_date"/);
  assert.match(input, /\btype="text"/);
  assert.match(input, /\baria-describedby="phone-entry-purchased-hint"/);
  assert.doesNotMatch(input, /\b(?:required|hidden|disabled)\b/i);
  assert.match(field, /<span\b[^>]*\bid="phone-entry-purchased-hint"[^>]*>[^<]*YYYY-MM-DD[^<]*blank[^<]*unknown[^<]*<\/span>/i);
  assert.ok(fields.indexOf('id="phone-entry-purchased"') < fields.indexOf('id="phone-entry-location"'));
});

test('purchase date is in the shared grouped review before location and requires explicit save', () => {
  const review = html.match(/<section\b[^>]*\bid="phone-entry-review"[^>]*>([\s\S]*?)<\/section>/)?.[1] ?? '';
  const list = review.match(/<dl>([\s\S]*?)<\/dl>/)?.[1] ?? '';
  assert.match(list, /<div>\s*<dt>Purchase date<\/dt>\s*<dd\b[^>]*\bid="phone-entry-purchased-value"[^>]*>\s*<\/dd>\s*<\/div>/i);
  assert.ok(list.indexOf('id="phone-entry-purchased-value"') < list.indexOf('id="phone-entry-location-value"'));
  assert.match(review, /<button\b[^>]*\bid="phone-entry-save"[^>]*\btype="button"[^>]*>Save bottle<\/button>/);
  assert.match(html, /Review before saving\./);
  assert.match(html, /unencrypted HTTP/);
  assert.doesNotMatch(html, /\son(?:change|input|submit)\s*=/i);
});
