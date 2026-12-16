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

  for (const link of ['skip', 'collection', 'session', 'skip-activated']) {
    test(`${name}: delayed load failure does not steal focus from ${link} navigation`, async () => {
      let active, resolveLoad, calls = 0;
      class Element extends EventTarget {
        focus() { active = this; calls++; }
        scrollIntoView() { throw new Error('navigation must not scroll after delayed response'); }
      }
      const heading = new Element(), result = Object.assign(new Element(), {isConnected: true});
      const navigation = new Element();
      const nav = {skip: new Element(), collection: new Element(), session: new Element()};
      const form = {action: '/owner/' + name, querySelector: () => ({querySelectorAll: () => []})};
      const nodes = Object.fromEntries(['selected', 'review', 'save', 'edit', name + '-error'].map(id => [id, new Element()]));
      nodes.result = result;
      const main = {replaceChildren() {}, querySelector: query => ({h1: heading, form, '.cellar-nav': navigation})[query] || nodes[query.slice(1)]};
      const button = Object.assign(new Element(), {dataset: {[selector]: 'id', revision: '1'}, closest: () => ({querySelectorAll: () => []})});
      const document = {
        get activeElement() { return active; },
        querySelector: query => ({'[name=csrf]': {value: 'token'}, main, [`#${name}-editor`]: {content: {}}})[query],
        querySelectorAll: () => [button],
      };
      runInNewContext(readFileSync(join(assets, name + '.js'), 'utf8'), {
        document, fetch: () => new Promise(resolve => { resolveLoad = resolve; }), TextEncoder,
      });
      button.dispatchEvent(new Event('click'));
      assert.equal(active, heading);
      const target = link === 'skip-activated' ? heading : nav[link];
      (link === 'skip-activated' ? nav.skip : target).focus();
      navigation.dispatchEvent(new Event('focusin'));
      if (link === 'skip-activated') heading.focus();
      const before = calls;
      resolveLoad({status: 409});
      await new Promise(setImmediate);
      assert.match(result.textContent, /changed|unavailable/i);
      assert.equal(active, target);
      assert.equal(calls, before);
    });
  }
}
