'use strict';

// Run with node --test tests/owner-tasting-history-markup.test.cjs.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');

const html = () => readFileSync(join(__dirname, '../src/web/owner/tasting-history.html'), 'utf8');

test('history is an inert, uniquely identified owner template', () => {
  const markup = html();
  assert.match(markup, /^\s*<template\s+id="tasting-history">[\s\S]*<\/template>\s*$/);
  assert.doesNotMatch(markup, /<\s*(?:script|form)\b|\son\w+\s*=/i);
  for (const id of ['tasting-history', 'history-bottle-label', 'selected', 'history-status', 'history-notes', 'older']) {
    assert.equal((markup.match(new RegExp(`\\bid="${id}"`, 'g')) ?? []).length, 1, id);
  }
});

test('history exposes focusable heading and status, bottle identity, list and paging', () => {
  const markup = html();
  assert.match(markup, /<h1\b[^>]*\stabindex="-1"[^>]*>[^<]*tasting history[^<]*<\/h1>/i);
  assert.match(markup, /<p\b[^>]*id="history-bottle-label"[^>]*>Selected bottle:<\/p>\s*<h2 id="selected"><\/h2>/);
  assert.match(markup, /Bottle ID:\s*<code id="tasting-bottle-id"><\/code><\/p>\s*<details\b[^>]*id="release-reference">\s*<summary>Release ID and location<\/summary>[\s\S]*id="release-id"[\s\S]*id="tasting-location"/);
  assert.match(markup, /<p\s+id="history-status"\s+role="status"\s+tabindex="-1"><\/p>/);
  assert.match(markup, /<ol\s+id="history-notes"\s+role="list"><\/ol>/);
  assert.match(markup, /<button\s+id="older"\s+type="button"\s+hidden>Show next page of tastings<\/button>/i);
  assert.match(markup, /<a\s+href="\/owner\/collection">Return to collection<\/a>/);
});

test('history explains private observations, archived bottles, ordering and uncertain saves', () => {
  const markup = html();
  assert.match(markup, /private observations/i);
  assert.match(markup, /archived bottles/i);
  assert.match(markup, /newest tasting date first/i);
  assert.match(markup, /(?:unsure|uncertain)[\s\S]*\bID\b[\s\S]*do not save again/i);
});
