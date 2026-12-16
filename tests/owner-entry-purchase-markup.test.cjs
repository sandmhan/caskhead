const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

for (const file of ['entry.html', 'another.html']) {
  const html = readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');

  test(`${file}: text inputs sit outside their labels so values do not become part of the accessible name`, () => {
    const labels = {
      ...(file === 'entry.html' ? {'release-name': 'Release name', brand: 'Brand (optional)'} : {}),
      capacity: 'Capacity in mL', location: 'Location (optional)',
    };
    for (const [id, name] of Object.entries(labels)) {
      assert.ok(html.includes(`<label for="${id}">${name}</label>`), id);
      assert.match(html, new RegExp(`<input\\b[^>]*id="${id}"`));
    }
    assert.doesNotMatch(html, /<label\b[^>]*>[^<]*<input\b/);
  });

  test(`${file}: optional purchase fields have accessible labels and hints`, () => {
    const fields = html.match(/<fieldset\b[^>]*>([\s\S]*?)<\/fieldset>/)?.[1] ?? '';
    for (const [id, name, hint] of [
      ['entry-date', 'purchase_date', 'entry-date-hint'],
      ['entry-amount', 'cost_minor', 'entry-amount-hint'],
    ]) {
      assert.match(fields, new RegExp(`<label\\b[^>]*for="${id}"[^>]*>[^<]+<\\/label>`, 'i'));
      const input = fields.match(new RegExp(`<input\\b[^>]*id="${id}"[^>]*>`, 'i'))?.[0] ?? '';
      assert.match(input, new RegExp(`\\bname="${name}"`));
      assert.match(input, /\btype="text"/);
      assert.match(input, new RegExp(`\\baria-describedby="${hint}"`));
      assert.doesNotMatch(input, /\b(?:required|disabled|hidden)\b/i);
    }
    assert.match(fields, /<label for="entry-amount">Purchase price \(optional\)<\/label>/);
    assert.match(fields, /<input\b[^>]*id="entry-amount"[^>]*\binputmode="decimal"/i);
    assert.match(fields, /<[^>]+\bid="entry-date-hint"[^>]*>[^<]*YYYY-MM-DD[^<]*<\//i);
    const priceHint = fields.match(/<p id="entry-amount-hint">([^<]+)<\/p>/)?.[1] ?? '';
    assert.match(priceHint, /USD[^.]*dollars and cents[^.]*49\.05/i);
    assert.match(priceHint, /other currencies[^.]*whole minor units/i);
    assert.match(priceHint, /leave (?:the price )?blank[^.]*Unknown/i);
    assert.match(priceHint, /clear the amount before changing currency/i);
    assert.match(fields, /<label\b[^>]*for="entry-currency"[^>]*>[^<]+<\/label>/i);
    const select = fields.match(/<select\b[^>]*id="entry-currency"[^>]*>[\s\S]*?<\/select>/i)?.[0] ?? '';
    assert.match(select, /\bname="currency"/);
    assert.doesNotMatch(select.match(/<select\b[^>]*>/i)?.[0] ?? '', /\b(?:required|disabled|hidden)\b/i);
    assert.match(select, /<option\s+value="">Unknown<\/option>\s*\{currencies\}/);
    assert.ok(fields.indexOf('id="capacity"') < fields.indexOf('id="entry-date"'));
    assert.ok(fields.indexOf('id="entry-currency"') < fields.indexOf('id="location"'));
  });

  test(`${file}: review has values in the shared script order`, () => {
    const review = html.match(/<section\b[^>]*\bid="review"[^>]*>([\s\S]*?)<\/section>/)?.[1] ?? '';
    const list = review.match(/<dl>([\s\S]*?)<\/dl>/)?.[1] ?? '';
    const pairs = [...list.matchAll(/<dt>([^<]+)<\/dt>\s*<dd>\s*<\/dd>/g)].map(match => match[1]);
    assert.deepEqual(pairs, ['Release name', 'Brand', ...(file === 'another.html' ? ['Release ID:'] : []),
      'Capacity', 'Purchase date', 'Price', 'Location']);
    assert.match(review, /<button\b[^>]*id="save"[^>]*>Save bottle<\/button>/);
  });

  test(`${file}: only the existing-release selection has a visible Release ID label`, () => {
    if (file === 'another.html') {
      const beforeForm = html.split('<form')[0];
      assert.match(beforeForm, /<p>Release ID: <span id="selected-release-id"><\/span><\/p>/);
    } else {
      assert.doesNotMatch(html, /Release ID|id="selected-release-id"/);
    }
  });
}
