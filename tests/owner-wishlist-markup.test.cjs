'use strict';

// Run with node --test tests/owner-wishlist-markup.test.cjs.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');

const html = () => readFileSync(join(__dirname, '../src/web/owner/wishlist.html'), 'utf8');

test('the collection includes the wishlist control and local module in its common shell', () => {
  const collection = readFileSync(join(__dirname, '../src/web/owner/collection.rs'), 'utf8');
  assert.match(collection, /<script type="module" src="\/owner\/wishlist\.js"><\/script>/);
  assert.match(collection, /<button type="button" id="show-wishlist" hidden>View wishlist<\/button>/);
  assert.match(collection, /include_str!\("wishlist\.html"\)/);
});

test('wishlist is an inert, uniquely identified owner template', () => {
  const markup = html();
  assert.match(markup, /^\s*<template\s+id="wishlist-view">[\s\S]*<\/template>\s*$/);
  assert.doesNotMatch(markup, /<\s*(?:script|form|iframe)\b|\son\w+\s*=/i);
  for (const id of ['wishlist-view', 'wishlist-status', 'wishes', 'older-wishes']) {
    assert.equal((markup.match(new RegExp(`\\bid="${id}"`, 'g')) ?? []).length, 1, id);
  }
});

test('wishlist exposes focusable heading and status, list, paging and return', () => {
  const markup = html();
  assert.match(markup, /<h1\s+id="wishlist-title"\s+tabindex="-1">Wishlist<\/h1>/i);
  assert.match(markup, /<p\s+id="wishlist-status"\s+role="status"\s+tabindex="-1"><\/p>/);
  assert.match(markup, /<ol\s+id="wishes"\s+role="list"><\/ol>/);
  assert.match(markup, /<button\s+id="older-wishes"\s+type="button"\s+hidden>Show next page of wishes<\/button>/i);
  assert.match(markup, /<a\s+href="\/owner\/collection">Return to collection<\/a>/);
});

test('wishlist introduces the list and keeps exact-ID recovery reachable in a local disclosure', () => {
  const markup = html();
  assert.match(markup, /newest first/i);
  assert.match(markup, /Wish details for notes, references and record IDs/);
  assert.match(markup, /<details\b[^>]*><summary>Check an unconfirmed save<\/summary>[\s\S]*exact Wish ID[\s\S]*Do not save again[\s\S]*<\/details>/);
});
