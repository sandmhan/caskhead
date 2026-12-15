'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');

const html = readFileSync(join(__dirname, '../src/web/mobile-entry.html'), 'utf8');
const fields = html.match(/<fieldset\b[^>]*\bid="phone-entry-fields"[^>]*>([\s\S]*?)<\/fieldset>/)?.[1] ?? '';
const review = html.match(/<section\b[^>]*\bid="phone-entry-review"[^>]*>([\s\S]*?)<\/section>/)?.[1] ?? '';

test('review groups every term and value without mixing bare terms and divs', () => {
  const list = review.match(/<dl>([\s\S]*?)<\/dl>/)?.[1];
  assert.ok(list);
  assert.equal(list.replace(/<div\b[^>]*>\s*<dt>[^<]+<\/dt>\s*<dd\b[^>]*><\/dd>\s*<\/div>/g, '').trim(), '');
});

for (const { key, label, mode, hintChecks } of [
  { key: 'age', label: /age.*years.*optional/i, mode: 'numeric', hintChecks: [/0/, /65535/, /whole years/i] },
  { key: 'abv', label: /abv.*percent.*optional/i, mode: 'decimal', hintChecks: [/0/, /100/, /two decimal/i, /not proof/i] },
]) {
  test(`${key} has an optional, labelled mobile input with accessible limits`, () => {
    const wrapper = fields.match(new RegExp(`<([a-z]+)\\b[^>]*\\bid="phone-entry-${key}-field"[^>]*>([\\s\\S]*?)<\\/\\1>`));
    assert.ok(wrapper, 'field wrapper is inside entry fieldset');
    const content = wrapper[2];
    const text = content.match(new RegExp(`<label\\b[^>]*\\bfor="phone-entry-${key}"[^>]*>([^<]+)<\\/label>`))?.[1] ?? '';
    assert.match(text, label);
    const input = content.match(new RegExp(`<input\\b(?=[^>]*\\bid="phone-entry-${key}")[^>]*>`))?.[0] ?? '';
    assert.match(input, /\btype="text"/);
    assert.match(input, new RegExp(`\\binputmode="${mode}"`));
    assert.match(input, new RegExp(`\\baria-describedby="phone-entry-${key}-hint"`));
    assert.doesNotMatch(input, /\brequired\b|\bdisabled\b/);
    const hint = content.match(new RegExp(`<[^>]+\\bid="phone-entry-${key}-hint"[^>]*>([^<]+)<\\/[^>]+>`))?.[1] ?? '';
    for (const check of hintChecks) assert.match(hint, check);
  });

  test(`${key} has a labelled review value in its own hideable group`, () => {
    const group = review.match(new RegExp(`<div\\b[^>]*\\bid="phone-entry-${key}-review"[^>]*>([\\s\\S]*?)<\\/div>`));
    assert.ok(group, 'review group is inside review section');
    assert.match(group[1], new RegExp(`<dt>[^<]*${key}[^<]*<\\/dt>\\s*<dd\\b[^>]*\\bid="phone-entry-${key}-value"[^>]*>\\s*<\\/dd>`, 'i'));
    for (const id of [`phone-entry-${key}`, `phone-entry-${key}-field`, `phone-entry-${key}-hint`, `phone-entry-${key}-review`, `phone-entry-${key}-value`]) {
      assert.equal(html.split(`id="${id}"`).length - 1, 1, `${id} must be unique`);
    }
  });
}
