'use strict';

// Source-level markup and wiring checks; no server or browser needed.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const owner = file => readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
const flights = owner('flights.rs');
const setup = owner('flights.html');

function htmlDocument(source, title) {
  const html = [...source.matchAll(/<!doctype html>[\s\S]*?<\/html>/g)]
    .map(([document]) => document)
    .find(document => document.includes(`<title>${title}</title>`));
  assert.ok(html, `missing document with title ${title}`);
  return html;
}

test('private collector shell uses the local dashboard header with a focusable skip destination', () => {
  const html = htmlDocument(flights, '{title} · Caskhead');
  assert.match(html, /<link rel="stylesheet" href="\/owner\/collection\.css">/);
  assert.match(html, /<script src="\/owner\/history\.js"><\/script>/);
  const header = html.match(/<body>\s*<header class="cellar-header dashboard"><strong>Caskhead<\/strong>\s*<nav class="cellar-nav" aria-label="Cellar navigation">([\s\S]*?)<\/nav>\s*<\/header>/)?.[1];
  assert.ok(header, 'header with the Caskhead wordmark precedes the main landmark');
  assert.deepEqual([...header.matchAll(/<a\b([^>]*)>([^<]*)<\/a>/g)].map(([, attrs, label]) => [attrs.trim(), label]), [
    ['class="cellar-skip" href="#collector-content"', 'Skip to content'],
    ['href="/owner/collection"', 'Collection'],
    ['href="/owner"', 'Owner session'],
  ]);
  assert.equal((html.match(/\bid="collector-content"/g) || []).length, 1);
  assert.match(html, /<\/header>\s*<main class="dashboard" id="collector-content" tabindex="-1">\s*<h1>\{title\}<\/h1>\s*\{body\}\s*<\/main>/);
});

test('flight setup and host, infinity list and detail, and sets list and detail use the private shell', () => {
  for (const [source, title, body] of [
    [flights, 'Set up a blind flight', 'form'],
    [flights, 'Private flight', 'body'],
    [owner('infinity.rs'), 'Infinity bottles', 'body'],
    [owner('infinity.rs'), 'Infinity bottle', 'body'],
    [owner('sets.rs'), 'Collectible sets', 'body'],
    [owner('sets.rs'), 'Collectible set', 'body'],
  ]) {
    assert.match(source, new RegExp(`\\bdocument\\(\\s*"${title}",\\s*&${body}\\b`), title);
  }
});

test('setup keeps review separate from the POST form and names it with its focusable heading', () => {
  assert.match(setup, /<form\b[^>]*id="flight"[^>]*method="post"[^>]*action="\/owner\/flights"[^>]*data-draft="\{draft\}"[^>]*data-csrf="\{csrf\}"[^>]*hidden>/);
  assert.match(setup, /<\/form>\s*<section id="review" aria-labelledby="flight-review-title" hidden>\s*<h2 id="flight-review-title" tabindex="-1">Review before saving<\/h2>/);
  assert.match(setup, /<button type="button" id="edit">Edit choices<\/button>/);
  assert.match(setup, /<button type="button" id="confirm">Draw and save flight<\/button>/);
  assert.match(setup, /<script type="module" src="\/owner\/flights\.js"><\/script>/);
});

test('sheet and results remain separate displays without private navigation or controls', () => {
  const sheet = htmlDocument(owner('flight_sheet.rs'), 'Blind flight score sheet');
  const results = htmlDocument(flights, 'Flight results · Caskhead');
  for (const html of [sheet, results]) {
    assert.doesNotMatch(html, /<(?:header|nav|a|form|button|input)\b|cellar-skip|collector-content|\bcsrf\b|\/owner\/flights/i);
    assert.match(html, /<th scope="col">Slot<\/th>/);
  }
  assert.doesNotMatch(sheet, /Release|Location|Bottle ID/);
  assert.doesNotMatch(results, /Location|Bottle ID/);
  assert.match(results, /<th scope="col">Release<\/th>/);
  assert.match(flights, /flight_sheet::render\(flight\.blind_sheet\(\)\)/);
  assert.match(flights, /if matches!\(display, Display::Results\) && !flight\.revealed\(\) \{\s*return Err\(StatusCode::NOT_FOUND\);\s*\}\s*let labels = flight_labels::read/);
});
