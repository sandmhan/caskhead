'use strict';

// Run with node --test tests/owner-save-next-markup.test.cjs. No browser or dependencies.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');

for (const file of ['entry.html', 'another.html']) {
  test(`${file}: confirmation groups Edit, Save bottle, and Save and add next in order with the hint outside`, () => {
    const html = readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
    const review = html.match(/<section\b(?=[^>]*\sid="review")(?=[^>]*\shidden(?:[\s=>]))[^>]*>([\s\S]*?)<\/section>/)?.[1];
    assert.ok(review, 'actions belong in the initially hidden confirmation');
    assert.equal((html.match(/\bid="save-next"/g) ?? []).length, 1);
    assert.equal((html.match(/\bid="save-next-hint"/g) ?? []).length, 1);
    const group = review.match(/<div class="review-actions">([\s\S]*?)<\/div>\s*<p\b[^>]*\bid="save-next-hint"[^>]*>([^<]+)<\/p>/);
    assert.ok(group, 'the existing description follows the action group as a separate paragraph');
    const buttons = /<button\b([^>]*)>([^<]*)<\/button>/g;
    const actions = [...group[1].matchAll(buttons)];
    assert.equal(group[1].replace(buttons, '').trim(), '', 'group wraps only the buttons');
    assert.equal(actions.length, [...review.matchAll(buttons)].length, 'all review buttons are grouped');
    assert.deepEqual(actions.map(action => action[1].match(/\bid="([^"]+)"/)?.[1]), ['edit', 'save', 'save-next']);
    assert.equal(actions[0][2].trim(), 'Edit');
    assert.equal(actions[1][2].trim(), 'Save bottle');
    assert.equal(actions[2][2].trim(), 'Save and add next');
    assert.match(actions[2][1], /\btype="button"/);
    assert.match(actions[2][1], /\baria-describedby="save-next-hint"/);
    for (const [, attrs] of actions) assert.doesNotMatch(attrs, /\b(?:disabled|hidden|tabindex)\b/);
    const hint = group[2];
    assert.match(hint, /after (?:a )?success(?:ful save)?/i);
    assert.match(hint, /blank new release/i);
    assert.match(hint, /not another (?:bottle )?of (?:the |this )?same release/i);
  });
}
