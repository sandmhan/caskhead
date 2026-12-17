'use strict';

const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');

const html = readFileSync(join(__dirname, '../src/web/owner/barcode.html'), 'utf8');

test('barcode edit and review share the cellar header and a focusable skip destination', () => {
  const shell = html.match(/<template id="barcode-form">\s*<header class="cellar-header">([\s\S]*?)<\/header>\s*(<h1[^>]*>Save barcode<\/h1>)/);
  assert.ok(shell, 'the header and heading precede the edit and review controls');
  const [, header, heading] = shell;
  assert.match(header, /^\s*<strong>Caskhead<\/strong>/);
  const nav = header.match(/<nav class="cellar-nav" aria-label="Cellar navigation">([\s\S]*?)<\/nav>/)?.[1];
  assert.ok(nav, 'labelled cellar navigation');
  assert.doesNotMatch(header, /<details\b|\s(?:hidden|inert|aria-hidden)\b/);
  const links = [...nav.matchAll(/<a\b[^>]*>[^<]*<\/a>/g)].map(match => match[0]);
  assert.deepEqual(links, [
    '<a class="cellar-skip" href="#barcode-title">Skip to content</a>',
    '<a href="/owner/collection">Collection</a>',
    '<a href="/owner">Owner session</a>', // Exact string for desktop label substitution.
  ]);
  assert.match(heading, /\sid="barcode-title"/);
  assert.match(heading, /\stabindex="-1"/);
  assert.equal((html.match(/\sid="barcode-title"/g) ?? []).length, 1);
});

test('barcode review retains a labelled focus target and dedicated return after the save status', () => {
  assert.match(html, /<section id="barcode-review" aria-labelledby="barcode-confirm-heading" hidden>\s*<h2 id="barcode-confirm-heading" tabindex="-1">Confirm barcode mapping<\/h2>/);
  assert.match(html, /<\/section>\s*<p id="barcode-result" role="status" tabindex="-1"><\/p>\s*<a href="\/owner\/collection">Return to collection<\/a>/);
});

test('optional verification is hidden until needed and stays with the proposal outside the live status', () => {
  const review = html.match(/<section id="barcode-review"[^>]*>([\s\S]*?)<\/section>/)?.[1];
  const note = review?.match(/<p id="barcode-proposed"><\/p>\s*<p id="barcode-unconfirmed-note" hidden>([\s\S]*?)<\/p>/)?.[1];
  assert.ok(note, 'the review contains the initially hidden readback instructions after the proposal');
  assert.doesNotMatch(note, /<(?:a|button|form|input)\b|aria-live|role="status"/);
  assert.match(note, /Check saved mapping.*this exact mapping is stored/s);
  assert.match(note, /does not save anything/i);
  assert.match(note, /match does not prove this save succeeded/i);
  assert.match(note, /no match does not prove it failed/i);
  assert.doesNotMatch(note, /phone/i);
  assert.match(review, /<button type="button" id="barcode-check" hidden>Check saved mapping<\/button>/);
  assert.match(review, /<p id="barcode-check-result" role="status" tabindex="-1" hidden><\/p>/);
});
