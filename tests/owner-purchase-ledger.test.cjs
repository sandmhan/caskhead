'use strict';

const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');

const readTemplate = file => readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');

const templates = [
  ['acquisition.html', 'Edit purchase', 'Confirm purchase changes'],
  ['contents.html', 'Edit contents', 'Confirm correction'],
].map(([file, title, review]) => ({
  file, title, review, html: readTemplate(file),
}));

for (const {file, title, review, html} of templates) {
  test(`${file} keeps cellar navigation before the editor and outside the review`, () => {
    const header = html.match(/<header class="cellar-header">([\s\S]*?)<\/header>/)?.[1];
    assert.ok(header, 'cellar header');
    assert.match(header, /<strong>Caskhead<\/strong>/);
    const nav = header.match(/<nav class="cellar-nav" aria-label="Cellar navigation">([\s\S]*?)<\/nav>/)?.[1];
    assert.ok(nav, 'labelled cellar navigation');
    const first = html.match(/<(?:a|button|input|select|textarea)\b[^>]*>/)?.[0];
    const skip = nav.match(/^\s*(<a class="cellar-skip" href="#([\w-]+)">)Skip to content<\/a>/);
    assert.ok(skip, 'skip is the first link in the header');
    assert.equal(first, skip[1], 'skip is the first keyboard control');
    assert.match(nav, /<a href="\/owner\/collection">Collection<\/a>\s*<a href="\/owner">Owner session<\/a>/);
    assert.ok(html.indexOf('</header>') < html.indexOf('<h1'), 'navigation remains outside the edit form and review');
    assert.doesNotMatch(html.slice(0, html.indexOf('</header>')), /\bhidden\b/);
    assert.match(html, new RegExp(`<h1 id="${skip[2]}" tabindex="-1">${title}</h1>`));

    const confirmation = html.match(/<section id="review" aria-labelledby="([\w-]+)" hidden>([\s\S]*?)<\/section>/);
    assert.ok(confirmation, 'review starts hidden and is labelled');
    assert.match(confirmation[2], new RegExp(`<h2 id="${confirmation[1]}" tabindex="-1">${review}</h2>`));

    // Both editors are shipped in the same collection document. Their heading IDs
    // must be distinct even though the unused templates are inert.
    for (const id of [skip[2], confirmation[1]]) {
      const all = templates.flatMap(({html}) => [...html.matchAll(new RegExp(`\\sid="${id}"`, 'g'))]);
      assert.equal(all.length, 1, `unique heading ID ${id}`);
    }
  });
}

for (const {file, html} of [...templates, {file: 'metadata.html', html: readTemplate('metadata.html')}]) {
  test(`${file} groups only Edit then Save changes in the hidden review`, () => {
    const review = html.match(/<\/form>\s*<section id="review"[^>]*\shidden>([\s\S]*?)<\/section>/)?.[1];
    assert.ok(review, 'the initially hidden review remains outside the editor form');
    const actions = review.match(/<div class="review-actions">([\s\S]*?)<\/div>\s*$/);
    assert.ok(actions, 'the review ends with a shared actions wrapper');
    assert.doesNotMatch(review.slice(0, actions.index), /<button\b/);
    const type = file === 'metadata.html' ? '' : ' type="button"';
    assert.equal(actions[1].trim().replace(/>\s+</g, '><'),
      `<button${type} id="edit">Edit</button><button${type} id="save">Save changes</button>`);
  });
}
