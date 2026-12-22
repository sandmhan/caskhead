'use strict';

// Source-level markup contracts; owner-entry.test.cjs exercises the shared script.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');

const ownerAssets = join(__dirname, '../src/web/owner');

test('the shared entry stylesheet uses the ledger hooks and leaves room for heading focus', () => {
  const css = readFileSync(join(ownerAssets, 'collection.css'), 'utf8');
  assert.match(css, /\.cellar-entry-fields\s*,\s*\.cellar-entry-review\s*\{[^}]*padding:\s*clamp\(/);
  assert.match(css, /\.cellar-entry-purchase\s*\{[^}]*border-color:\s*var\(--border\)/);
  assert.match(css, /\.cellar-entry-review\s*\{[^}]*background:\s*var\(--surface\)/);
  assert.match(css, /#entry-title,\s*#entry-review-title[^{}]*\{[^}]*scroll-margin-block:/);
});

test('entry fields leave space between adjacent labels and the 7px focus ring', () => {
  const css = readFileSync(join(ownerAssets, 'collection.css'), 'utf8');
  const rule = css.match(/\.cellar-entry-fields :is\(input, select\)\s*\{([^}]+)\}/)?.[1] ?? '';
  assert.match(rule, /display:\s*block;/);
  assert.match(rule, /margin-block:\s*8px;/);
});

function controlIds(markup) {
  return [...markup.matchAll(/<(?:input|select)\b[^>]*\bid="([^"]+)"/g)].map(([, id]) => id);
}

for (const file of ['entry.html', 'another.html']) {
  const html = readFileSync(join(ownerAssets, file), 'utf8');
  const repeat = file === 'another.html';

  test(`${file}: cellar navigation stays available in entry and review`, () => {
    // Both shells belong inside the surface whose content entry.js keeps mounted.
    const surface = (repeat ? html.match(/<template id="another">([\s\S]*?)<\/template>/)
      : html.match(/<main class="session">([\s\S]*?)<\/main>/))?.[1] ?? '';
    assert.ok(surface, 'editor surface');
    const header = surface.match(/^\s*<header class="cellar-header">([\s\S]*?)<\/header>/)?.[1] ?? '';
    assert.match(header, /<strong>Caskhead<\/strong>/);
    const nav = header.match(/<nav class="cellar-nav" aria-label="[^"]+">([\s\S]*?)<\/nav>/)?.[1] ?? '';
    const skip = nav.match(/^\s*<a class="cellar-skip" href="#([\w-]+)">Skip to content<\/a>/);
    assert.ok(skip, 'skip link is first in navigation');
    assert.match(nav, /<a href="\/owner\/collection">Collection<\/a>/);
    assert.match(nav, /<a href="\/owner">Owner session<\/a>/);
    const preForm = surface.slice(surface.indexOf('</header>') + '</header>'.length, surface.indexOf('<form'));
    assert.match(preForm, new RegExp(`<h1 id="${skip[1]}" tabindex="-1">`), 'visible focusable skip target');
    if (repeat) assert.doesNotMatch(surface, /<main\b/, 'template mounts into the existing main');
  });

  test(`${file}: optional purchase controls are grouped without reordering or leaving the entry fieldset`, () => {
    const form = html.match(/<form method="post" action="\/owner\/new" autocomplete="off">([\s\S]*?)<\/form>/)?.[1] ?? '';
    assert.match(form, /<input type="hidden" name="csrf" value="\{csrf\}">/);
    assert.match(form, /<input type="hidden" name="draft" value="\{draft\}">/);
    // entry.js hides and disables this first fieldset during review.
    const fields = form.match(/<fieldset class="cellar-entry-fields">([\s\S]*)<\/fieldset>\s*$/)?.[1] ?? '';
    const purchase = fields.match(/<fieldset class="cellar-entry-purchase">\s*<legend>Optional purchase details<\/legend>([\s\S]*?)<\/fieldset>/);
    assert.ok(purchase, 'optional purchase details have a native group name');
    assert.deepEqual(controlIds(fields.slice(0, purchase.index)), [...(repeat ? [] : ['release-name', 'brand', 'entry-kind']), 'capacity']);
    assert.match(fields, /<input\b[^>]*id="capacity"[^>]*\brequired\b/);
    assert.deepEqual(controlIds(purchase[1]), ['entry-date', 'entry-amount', 'entry-currency', 'location']);
    assert.doesNotMatch(purchase[1], /<\/?(?:details|summary)\b|\b(?:required|disabled|hidden)\b/);
    assert.match(fields.slice(purchase.index + purchase[0].length), /^\s*<button type="submit">Review bottle<\/button>\s*$/);
  });

  test(`${file}: hidden confirmation keeps its focus target, groups actions after the summary, and preserves the exit path`, () => {
    const review = html.match(/<\/form>\s*<section id="review"[^>]*\baria-labelledby="([\w-]+)"[^>]*\shidden>([\s\S]*?)<\/section>/);
    assert.ok(review, 'named confirmation starts hidden outside the form');
    assert.match(review[2], new RegExp(`<h2 id="${review[1]}" tabindex="-1">Confirm `));
    assert.match(review[2], /<\/dl>\s*<div class="review-actions">/, 'action group follows the summary');
    assert.match(html, /<p id="result" role="status" tabindex="-1"><\/p>\s*<a href="\/owner\/collection">Return to collection<\/a>/);
  });
}
