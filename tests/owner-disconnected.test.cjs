'use strict';

const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');

const html = readFileSync(join(__dirname, '../src/desktop/disconnected.html'), 'utf8');
const head = html.match(/<head>([\s\S]*?)<\/head>/)?.[1] ?? '';
const main = html.match(/<main>([\s\S]*?)<\/main>/)?.[1] ?? '';

test('native disconnection identifies Caskhead and opts in to light and dark browser colors', () => {
  assert.match(html, /<html lang="en">/);
  assert.match(head, /<title>[^<]*Caskhead<\/title>/);
  assert.match(head, /<meta name="color-scheme" content="light dark">/);
  assert.match(head, /<meta name="viewport" content="width=device-width, initial-scale=1">/);
  assert.match(main, />\s*Caskhead\s*</, 'visible app name separate from instructions');
  assert.deepEqual([...main.matchAll(/<h1>([^<]*)<\/h1>/g)].map(([, heading]) => heading), ['Desktop disconnected']);
});

test('native disconnection explains reopening and checking an interrupted save before retrying', () => {
  const text = main.replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ');
  assert.match(text, /close this window and (?:reopen|open) Caskhead.*return to your collection/i);
  assert.match(text, /unsaved edits won’t carry over/i);
  assert.match(text, /interrupted save may still finish/i);
  assert.match(text, /check your collection[^.]*before trying (?:that save )?again/i);
});

test('native disconnection is static text without resources, controls, or template fields', () => {
  // Allow only text structure and inert metadata; no URLs, CSS, handlers, or other attributes.
  const allowed = /^(?:<!doctype html>|<html lang="en">|<\/?(?:head|title|body|main|h1|p|strong)>|<\/html>|<meta (?:charset="utf-8"|name="viewport" content="width=device-width, initial-scale=1"|name="color-scheme" content="light dark")>)$/;
  for (const [tag] of html.matchAll(/<[^>]*>/g)) {
    assert.match(tag, allowed, `unexpected markup: ${tag}`);
  }
  assert.doesNotMatch(html, /[{}]/, 'no template interpolation');
});
