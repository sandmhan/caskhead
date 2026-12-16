'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');

const html = readFileSync(join(__dirname, '../src/web/mobile-entry.html'), 'utf8');
const fields = html.match(/<fieldset\b[^>]*\bid="phone-entry-fields"[^>]*>([\s\S]*?)<\/fieldset>/)?.[1] ?? '';
const review = html.match(/<section\b[^>]*\bid="phone-entry-review"[^>]*>([\s\S]*?)<\/section>/)?.[1] ?? '';

test('optional price controls are labelled, linked to privacy guidance and precede location', () => {
  assert.match(fields, /<label\b[^>]*for="phone-entry-amount"[^>]*>[^<]*price[^<]*optional[^<]*<\/label>/i);
  const amount = fields.match(/<input\b(?=[^>]*\bid="phone-entry-amount")[^>]*>/)?.[0] ?? '';
  for (const attribute of ['name="cost_minor"', 'type="text"', 'inputmode="decimal"', 'aria-describedby="phone-entry-amount-hint"']) assert.ok(amount.includes(attribute), attribute);
  assert.doesNotMatch(amount, /\brequired\b|\bdisabled\b/);
  const hint = fields.match(/<[^>]+\bid="phone-entry-amount-hint"[^>]*>([^<]+)<\/[^>]+>/)?.[1] ?? '';
  for (const check of [/USD.*dollars.*cents/i, /other currencies.*whole minor units/i, /unencrypted HTTP|plaintext HTTP/i, /leave blank/i, /desktop/i]) assert.match(hint, check);
  assert.match(fields, /<label\b[^>]*for="phone-entry-currency"[^>]*>[^<]*currency[^<]*<\/label>/i);
  const select = fields.match(/<select\b(?=[^>]*\bid="phone-entry-currency")([^>]*)>([\s\S]*?)<\/select>/);
  assert.ok(select);
  assert.match(select[1], /\bname="currency"/);
  assert.doesNotMatch(select[1], /\brequired\b|\bdisabled\b/);
  assert.match(select[2], /<option\s+value="">Unknown<\/option>/);
  assert.match(select[2], /<!--currency-options-->/);
  assert.ok(fields.indexOf('id="phone-entry-amount"') < fields.indexOf('id="phone-entry-currency"'));
  assert.ok(fields.indexOf('id="phone-entry-currency"') < fields.indexOf('id="phone-entry-location"'));
});

test('price has one grouped review value shared by both entry paths', () => {
  assert.match(review, /<div>\s*<dt>Price<\/dt>\s*<dd\s+id="phone-entry-price-value"><\/dd>\s*<\/div>/);
  for (const id of ['phone-entry-amount', 'phone-entry-amount-hint', 'phone-entry-currency', 'phone-entry-price-value']) {
    assert.equal(html.split(`id="${id}"`).length - 1, 1, `${id} must be unique`);
  }
});
