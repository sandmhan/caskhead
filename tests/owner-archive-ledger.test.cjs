'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');

for (const name of ['archive', 'retirement']) {
  test(`${name} review keeps cellar navigation and a focusable skip target`, () => {
    const html = readFileSync(`${__dirname}/../src/web/owner/${name}.html`, 'utf8');
    const surface = html.match(new RegExp(`<template id="${name}-review">([\\s\\S]*?)</template>`))?.[1];
    assert.ok(surface);
    const nav = surface.match(/^\s*<header class="cellar-header"><strong>Caskhead<\/strong>\s*<nav class="cellar-nav" aria-label="Cellar navigation">([\s\S]*?)<\/nav><\/header>/)?.[1];
    assert.ok(nav);
    assert.match(nav, new RegExp(`^\\s*<a class="cellar-skip" href="#${name}-title">Skip to content</a>\\s*<a href="/owner/collection">Collection</a>\\s*<a href="/owner">Owner session</a>\\s*$`));
    assert.match(surface, new RegExp(`<h1 id="${name}-title" tabindex="-1"></h1>`));
    assert.equal((surface.match(new RegExp(`id="${name}-title"`, 'g')) || []).length, 1);
    assert.ok(surface.indexOf('</header>') < surface.indexOf('<button'));
  });
}
