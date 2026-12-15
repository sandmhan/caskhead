'use strict';

// Run with node --test tests/owner-save-next-markup.test.cjs. No browser or dependencies.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');

for (const file of ['entry.html', 'another.html']) {
  test(`${file}: confirmation offers an explained save-and-add-next after ordinary save`, () => {
    const html = readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
    const review = html.match(/<section\b(?=[^>]*\sid="review")(?=[^>]*\shidden(?:[\s=>]))[^>]*>([\s\S]*?)<\/section>/)?.[1];
    assert.ok(review, 'actions belong in the initially hidden confirmation');
    assert.equal((html.match(/\bid="save-next"/g) ?? []).length, 1);
    assert.equal((html.match(/\bid="save-next-hint"/g) ?? []).length, 1);
    const actions = [...review.matchAll(/<button\b([^>]*)>([^<]*)<\/button>/g)];
    assert.deepEqual(actions.map(action => action[1].match(/\bid="([^"]+)"/)?.[1]), ['edit', 'save', 'save-next']);
    assert.equal(actions[0][2].trim(), 'Edit');
    assert.equal(actions[1][2].trim(), 'Save bottle');
    assert.equal(actions[2][2].trim(), 'Save and add next');
    assert.match(actions[2][1], /\btype="button"/);
    assert.match(actions[2][1], /\baria-describedby="save-next-hint"/);
    assert.doesNotMatch(actions[2][1], /\b(?:disabled|hidden|tabindex)\b/);
    const hint = review.match(/<p\b[^>]*\bid="save-next-hint"[^>]*>([^<]+)<\/p>/)?.[1] ?? '';
    assert.match(hint, /after (?:a )?success(?:ful save)?/i);
    assert.match(hint, /blank new release/i);
    assert.match(hint, /not another (?:bottle )?of (?:the |this )?same release/i);
  });
}
