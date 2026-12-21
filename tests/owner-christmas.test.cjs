'use strict';

const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const web = path => readFileSync(join(__dirname, '../src/web', path), 'utf8');
const preference = 'caskhead-christmas';

function open(storage = new Map()) {
  const attributes = new Map([['aria-pressed', 'false']]);
  const indicator = {textContent: 'Off'};
  const dataset = {nativeDesktop: ''};
  const strip = {hidden: true};
  const button = new EventTarget();
  button.setAttribute = (name, value) => attributes.set(name, value);
  const asset = web('owner/christmas.js');
  runInNewContext(asset, {
    document: {
      documentElement: {dataset},
      getElementById(id) {
        return {'christmas-strip': strip, 'christmas-toggle': button, 'christmas-state': indicator}[id];
      },
    },
    get sessionStorage() {
      if (!storage) throw new Error('Storage unavailable');
      return {getItem: key => storage.get(key) ?? null, setItem: (key, value) => storage.set(key, value)};
    },
  });
  return {
    click: () => button.dispatchEvent(new Event('click')),
    state: () => [strip.hidden, dataset.christmas, attributes.get('aria-pressed'), indicator.textContent],
  };
}

const off = [false, undefined, 'false', 'Off'];
const on = [false, '', 'true', 'On'];

test('a fresh owner page is off and the button reverses the presentation state', () => {
  const page = open();
  assert.deepEqual(page.state(), off);
  page.click();
  assert.deepEqual(page.state(), on);
  page.click();
  assert.deepEqual(page.state(), off);
});

test('the opt-in survives owner page navigation only in the current tab', () => {
  const storage = new Map([[preference, 'unexpected']]);
  const collection = open(storage);
  assert.deepEqual(collection.state(), off);
  collection.click();
  const editor = open(storage);
  assert.deepEqual(editor.state(), on);
  assert.deepEqual(open().state(), off);
  editor.click();
  assert.deepEqual(open(storage).state(), off);
  assert.deepEqual([...storage], [[preference, 'off']]);
});

test('blocked session storage still allows reversible use on the current page', () => {
  const page = open(null);
  assert.deepEqual(page.state(), off);
  page.click();
  assert.deepEqual(page.state(), on);
  page.click();
  assert.deepEqual(page.state(), off);
});

test('private owner shells load CSP-compatible assets and keep the toggle outside editor swaps', () => {
  const router = web('owner.rs');
  for (const [asset, type, handler] of [
    ['christmas.css', 'text/css', 'christmas_style'],
    ['christmas.js', 'text/javascript', 'christmas_script'],
  ]) {
    assert.ok(router.includes(`.route("/owner/${asset}", get(${handler}))`), `${asset} route`);
    const response = router.split(`async fn ${handler}()`)[1]?.split('\n}')[0];
    assert.ok(response?.includes(`"${type}; charset=utf-8"`), `${asset} type`);
    assert.ok(response?.includes(`include_str!("owner/${asset}")`), `${asset} body`);
  }
  for (const shell of [web('owner/collection.rs'), web('owner/entry.html')]) {
    assert.match(shell, /<link rel="stylesheet" href="\/owner\/christmas\.css">/);
    assert.match(shell, /<script defer src="\/owner\/christmas\.js"><\/script>/);
    assert.match(shell, /<body>\s*\{christmas_strip\}\s*<main[ >]/);
  }
  const markup = web('owner/christmas.html');
  assert.match(markup, /<button type="button" id="christmas-toggle" aria-pressed="false">\s*Christmas mode/);
  assert.match(markup, /<svg\b[^>]*aria-hidden="true"[^>]*focusable="false"/);
  assert.doesNotMatch(markup, /\s(?:style|on\w+)\s*=/i);
});
