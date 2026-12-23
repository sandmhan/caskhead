'use strict';
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const owner = file => readFileSync(require.resolve(`../src/web/owner/${file}`), 'utf8');
const markup = owner('collection.rs');
const css = owner('collection.css');
const script = owner('filters.js');

function openCollection({storage = new Map(), showToggle = true} = {}) {
  const toggle = showToggle ? Object.assign(new EventTarget(), {checked: false}) : null;
  const raw = new EventTarget();
  const download = new EventTarget();
  const fieldset = new EventTarget();
  const form = Object.assign(new EventTarget(), {
    querySelector: selector => selector === 'details' ? fieldset : null,
    querySelectorAll: () => [],
  });
  const csv = {querySelector: selector => ({'#csv-raw': raw, '#csv-download': download})[selector]};
  const window = Object.defineProperty(new EventTarget(), 'sessionStorage', {
    get() {
      if (!storage) throw new Error('Storage blocked');
      return {getItem: key => storage.get(key) ?? null, setItem: (key, value) => storage.set(key, value)};
    },
  });
  runInNewContext(script, {
    document: Object.assign(new EventTarget(), {
      documentElement: {hasAttribute: () => false},
      querySelector: selector => ({form, '#shelf-view': toggle, '#csv': csv})[selector] ?? null,
    }),
    window,
    fetch() { assert.fail('Changing the layout must not send a request'); },
  });
  return toggle;
}

function changeView(toggle, checked) {
  // The browser changes the native checkbox on pointer activation or Space.
  toggle.checked = checked;
  toggle.dispatchEvent(new Event('change'));
}

test('Shelf view is a labeled native checkbox outside filters with no scripted activation required', () => {
  const toggle = markup.match(/<label class="shelf-toggle"><input\b([^>]*)> Shelf view<\/label>/)?.[1];
  assert.ok(toggle);
  assert.match(toggle, /\btype="checkbox"\s+id="shelf-view"/);
  assert.doesNotMatch(toggle, /\b(?:checked|disabled|hidden|tabindex|name|form|role|on\w+)\s*(?:=|$)/);
  assert.match(markup, /\{controls\}[\s\S]*?id="results" tabindex="-1"[\s\S]*?\{view_toggle\}[\s\S]*?<ul class="cellar-grid" role="list">/);
  assert.match(markup, /let view_toggle = if results\.items\.is_empty\(\) \{\s*""/);
  assert.match(css, /:focus-visible\s*\{[^}]*outline:/);
});

test('the selection is local to the tab and survives navigation, including an empty result', () => {
  const storage = new Map();
  const initial = openCollection({storage});
  assert.equal(initial.checked, false);
  changeView(initial, true);
  assert.equal(openCollection({storage, showToggle: false}), null);
  const nextPage = openCollection({storage});
  assert.equal(nextPage.checked, true);
  assert.equal(openCollection().checked, false, 'a fresh tab storage defaults to Detailed');
  changeView(nextPage, false);
  assert.equal(openCollection({storage}).checked, false);
  assert.deepEqual([...storage.values()], ['0'], 'only the layout flag is persisted');

  const blocked = openCollection({storage: null});
  assert.doesNotThrow(() => changeView(blocked, true));
  assert.equal(blocked.checked, true, 'CSS still follows the native checked state');
});

test('shelf styling puts the preview first and retains text when a preview cannot render', () => {
  const media = markup.split('<div class="shelf-media">')[1]?.split('html.push_str(r#"<div class="bottle-actions">')[0];
  assert.ok(media);
  assert.match(media, /if item\.has_photo[\s\S]*?<canvas class="shelf-photo" role="img" aria-label="Saved bottle photo" hidden>/);
  assert.match(media, /class="shelf-fallback">Photo preview unavailable</);
  assert.match(media, /else\s*\{[\s\S]*?class="shelf-fallback">No photo saved</);
  assert.doesNotMatch(media, /<(button|a|p|h2)\b|\btabindex=/, 'preview adds no focus stops or editor identity fields');
  assert.match(css, /\.shelf-fallback\s*\{\s*display:\s*none/);
  assert.match(css, /:has\(#shelf-view:checked\)\s*>\s*\.cellar-grid[^{}]*\.shelf-media\s*\{[^}]*order:\s*-1/);
  assert.match(css, /\.shelf-media:has\(\.shelf-photo:not\(\[hidden\]\)\)\s*\.shelf-fallback\s*\{\s*display:\s*none/);
});
