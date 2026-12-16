'use strict';

const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {runInNewContext} = require('node:vm');
const assets = join(__dirname, '../src/web/owner');

for (const [name, title, selector] of [
  ['release', 'Edit shared release', 'shared'],
  ['metadata', 'Edit tags and fields', 'metadata'],
]) {
  test(`${name} retains first skip link and cellar navigation throughout edit and review`, () => {
    const html = readFileSync(join(assets, name + '.html'), 'utf8');
    const surface = html.match(new RegExp(`<template id="${name}-editor">([\\s\\S]*?)</template>`))?.[1];
    assert.ok(surface);
    const header = surface.match(/^\s*<header class="cellar-header"><strong>Caskhead<\/strong>\s*<nav class="cellar-nav" aria-label="Cellar navigation">([\s\S]*?)<\/nav><\/header>/)?.[1];
    assert.ok(header, 'persistent ledger header is first in editor');
    const links = [...header.matchAll(/<a\b([^>]*)>([^<]*)<\/a>/g)];
    assert.equal(links.length, 3);
    assert.match(links[0][1], /\bclass="cellar-skip"/);
    assert.equal(links[0][2], 'Skip to content');
    const target = links[0][1].match(/\bhref="#([\w-]+)"/)?.[1];
    assert.ok(target);
    assert.equal((surface.match(new RegExp(`\\bid="${target}"`, 'g')) || []).length, 1);
    assert.match(surface, new RegExp(`<h1 id="${target}" tabindex="-1">${title}</h1>`));
    assert.match(links[1][1], /\bhref="\/owner\/collection"/);
    assert.equal(links[1][2], 'Collection');
    assert.match(links[2][1], /\bhref="\/owner"/);
    assert.equal(links[2][2], 'Owner session');
    assert.ok(surface.indexOf('</header>') < surface.indexOf('<form'));
    assert.ok(surface.indexOf('</header>') < surface.indexOf('<section id="review"'));
    assert.doesNotMatch(surface, /<main\b/);
  });

  const destinations = ['skip', 'collection', 'session', 'skip-activated', 'returned to heading', 'background tab'];
  if (name === 'metadata') destinations.push('Release ID');
  for (const destination of destinations) {
    test(`${name}: delayed load failure preserves focus (${destination})`, async () => {
      let active, resolveLoad, calls = 0;
      const scrolls = [];
      class Element extends EventTarget {
        focus() {
          if (active !== this) active?.dispatchEvent(new Event('blur'));
          active = this;
          calls++;
        }
        scrollIntoView() { scrolls.push(this); }
      }
      const heading = new Element(), result = Object.assign(new Element(), {isConnected: true});
      const nav = {skip: new Element(), collection: new Element(), session: new Element(), 'Release ID': new Element()};
      const returnLink = new Element();
      const form = {action: '/owner/' + name, isConnected: false, querySelector: () => ({querySelectorAll: () => []})};
      const nodes = Object.fromEntries(['selected', 'review', 'save', 'edit', name + '-error', 'release-reference'].map(id => [id, new Element()]));
      nodes.result = result;
      const main = {
        replaceChildren() { form.isConnected = true; },
        querySelector: query => ({h1: heading, form})[query] || nodes[query.slice(1)],
      };
      const reference = {textContent: 'Release ID: 11111111111111111111111111111111'};
      const card = {
        querySelector: query => query === '[id^="release-"] .bottle-id' ? reference : null,
        querySelectorAll: () => [reference],
      };
      const button = Object.assign(new Element(), {dataset: {[selector]: 'id', revision: '1'}, closest: () => card});
      const document = {
        get activeElement() { return active; },
        hasFocus: () => destination !== 'background tab',
        querySelector: query => ({'[name=csrf]': {value: 'token'}, main, [`#${name}-editor`]: {content: {}}})[query],
        querySelectorAll: () => [button],
      };
      runInNewContext(readFileSync(join(assets, name + '.js'), 'utf8'), {
        document, fetch: () => new Promise(resolve => { resolveLoad = resolve; }), TextEncoder,
      });
      button.dispatchEvent(new Event('click'));
      assert.equal(active, heading);
      if (name === 'metadata') assert.equal(nodes['release-reference'].textContent, reference.textContent);
      if (destination in nav || destination === 'skip-activated') {
        const link = destination === 'skip-activated' ? nav.skip : nav[destination];
        link.focus();
        if (destination === 'skip-activated') heading.focus();
      } else if (destination === 'returned to heading') {
        returnLink.focus();
        heading.focus();
      }
      const target = nav[destination] ?? heading;
      const before = calls;
      resolveLoad({status: 409});
      await new Promise(setImmediate);
      assert.match(result.textContent, /changed|unavailable/i);
      assert.equal(active, target, 'the delayed reply must not take focus');
      assert.equal(calls, before);
      assert.deepEqual(scrolls, [], 'the delayed reply must not scroll');
    });
  }
}
