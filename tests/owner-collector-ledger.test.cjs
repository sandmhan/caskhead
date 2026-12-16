'use strict';

// Source-level markup and wiring checks; no server or browser needed.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');
const owner = file => readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
const flights = owner('flights.rs');
const setup = owner('flights.html');
const css = owner('collection.css');
const historyScript = owner('../history.js');

function declarations(selector) {
  return [...css.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]+)\}/g)]
    .filter(([, selectors]) => selectors.split(',').some(part => part.trim() === selector))
    .map(([, , body]) => body).join('\n');
}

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
  const header = html.match(/<body>\s*<header class="cellar-header dashboard collector-header"><strong>Caskhead<\/strong>\s*<nav class="cellar-nav" aria-label="Cellar navigation">([\s\S]*?)<\/nav>\s*<\/header>/)?.[1];
  assert.ok(header, 'header with the Caskhead wordmark precedes the main landmark');
  assert.deepEqual([...header.matchAll(/<a\b([^>]*)>([^<]*)<\/a>/g)].map(([, attrs, label]) => [attrs.trim(), label]), [
    ['class="cellar-skip" href="#collector-content"', 'Skip to content'],
    ['href="/owner/collection"', 'Collection'],
    ['href="/owner"', '{owner_label}'],
  ]);
  assert.match(flights, /let owner_label = if desktop \{\s*"Desktop settings"\s*\} else \{\s*"Owner session"\s*\};/);
  assert.equal((html.match(/\bid="collector-content"/g) || []).length, 1);
  assert.match(html, /<\/header>\s*<main class="dashboard" id="collector-content" tabindex="-1">\s*<h1>\{title\}<\/h1>\s*\{body\}\s*<\/main>/);
});

test('the private collector shell mounts the shared draft guard with the mode-specific document root', () => {
  const html = htmlDocument(flights, '{title} · Caskhead');
  const asset = '<script defer src="/owner/draft-links.js"></script>';
  assert.equal(html.split(asset).length, 2);
  assert.ok(html.indexOf(asset) < html.indexOf('</head>'));
  assert.match(html, /<html lang="en"\{draft_links_mode\}>/);
  assert.match(flights, /let draft_links_mode = super::draft_links_mode\(desktop\);/);
  assert.match(flights, /let draft_links = super::DRAFT_LINKS_TEMPLATE;/);
  assert.match(html, /<\/main>\s*\{draft_links\}\s*<\/body>/);
});

test('the collector shortcut stays out of layout and the skip and review targets reserve space for focus', () => {
  assert.match(declarations('.collector-header .cellar-nav'), /position:\s*relative;/);
  assert.match(declarations('.collector-header .cellar-skip:focus'), /position:\s*absolute;/);
  for (const selector of ['#collector-content', '#flight-review-title']) {
    assert.match(declarations(selector), /scroll-margin-block:\s*1rem;/, selector);
  }
});

test('collector navigation, pending reviews and save warnings leave room for the focus outline at high zoom', () => {
  for (const selector of [
    '.collector-header .cellar-nav a', '#flight-review > h2', '#collector-content #review > h2',
    '#flight-problem', '#collector-content #problem',
  ]) {
    assert.match(declarations(selector), /scroll-margin-block:\s*1rem;/, selector);
  }
});

test('collector Skip to content focuses and scrolls without replacing the prior host URL with a fragment', () => {
  const handlers = new Map();
  const calls = [];
  for (const hasShortcut of [false, true]) {
    const link = {addEventListener(type, listener) { handlers.set(type, listener); }};
    const content = {
      focus(options) { calls.push(['focus', options.preventScroll]); },
      scrollIntoView(options) { calls.push(['scroll', options.block]); },
    };
    runInNewContext(historyScript, {
      window: {addEventListener(type, listener) { handlers.set(type, listener); }},
      document: {
        querySelector: selector => hasShortcut && selector === '.collector-header .cellar-skip' ? link : null,
        getElementById: id => id === 'collector-content' ? content : null,
      },
    });
    handlers.get('DOMContentLoaded')?.();
    if (!hasShortcut) assert.equal(handlers.has('click'), false);
  }
  assert.equal(typeof handlers.get('click'), 'function');
  handlers.get('click')({preventDefault() { calls.push(['prevent fragment']); }});
  assert.deepEqual(calls, [['prevent fragment'], ['focus', true], ['scroll', 'start']]);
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
    assert.match(source, new RegExp(`\\bdocument\\(\\s*"${title}",\\s*&${body},\\s*desktop,?\\s*\\)`), title);
  }
});

test('setup links to Saved flights before the draw form, even without JavaScript', () => {
  assert.match(setup.split('<form')[0], /<p>\s*<a href="\/owner\/saved-flights">Saved flights<\/a>/);
});

test('saved flight links keep a padded focus ring inside wrapped rows and paging controls', () => {
  const saved = owner('saved_flights.rs');
  assert.match(saved, /class="saved-flights"/);
  assert.match(saved, /aria-label="Saved flight pages"/);
  for (const selector of ['.saved-flights a', 'nav[aria-label="Saved flight pages"] a']) {
    assert.match(declarations(selector), /padding:\s*0\.5rem/);
    assert.match(declarations(selector), /outline-offset:\s*-4px/, 'allow one extra pixel for WebKit rounding');
    assert.match(declarations(selector), /max-width:\s*100%/);
  }
});

test('Saved flights uses the private shell, never the participant display', () => {
  const saved = owner('saved_flights.rs');
  assert.match(saved, /\bflights::document\(\s*"Saved flights",\s*&body,\s*desktop,?\s*\)/);
  for (const [source, title] of [[owner('flight_sheet.rs'), 'Blind flight score sheet'], [flights, 'Flight results · Caskhead']]) {
    assert.doesNotMatch(htmlDocument(source, title), /Saved flights|\/owner\/saved-flights/);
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
    assert.doesNotMatch(html, /draft.links|data-native-desktop/i);
    assert.match(html, /<th scope="col">Slot<\/th>/);
  }
  assert.doesNotMatch(sheet, /Release|Location|Bottle ID/);
  assert.doesNotMatch(results, /Location|Bottle ID/);
  assert.match(results, /<th scope="col">Release<\/th>/);
  assert.match(flights, /flight_sheet::render\(flight\.blind_sheet\(\)\)/);
  assert.match(flights, /if matches!\(display, Display::Results\) && !flight\.revealed\(\) \{\s*return Err\(StatusCode::NOT_FOUND\);\s*\}\s*let labels = flight_labels::read/);
});
