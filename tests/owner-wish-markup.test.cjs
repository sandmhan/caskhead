'use strict';

const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {before, test} = require('node:test');

let template;
before(() => {
  const html = readFileSync(join(__dirname, '../src/web/owner/wish.html'), 'utf8');
  template = html.match(/<template\b[^>]*\sid="wish-editor"[^>]*>([\s\S]*?)<\/template>/)?.[1];
  assert.ok(template, 'the client opens the inert wish-editor template');
});

function element(scope, tag, id) {
  const withId = id ? `[^>]*\\sid="${id}"` : '';
  const match = scope.match(new RegExp(`(<${tag}\\b${withId}[^>]*>)([\\s\\S]*?)<\\/${tag}>`));
  assert.ok(match, `expected ${tag}${id ? `#${id}` : ''}`);
  return match.slice(1);
}

function control(scope, tag, id) {
  const opening = scope.match(new RegExp(`<${tag}\\b[^>]*\\sid="${id}"[^>]*>`))?.[0];
  assert.ok(opening, `expected ${tag}#${id}`);
  assert.match(scope, new RegExp(`<label\\b[^>]*\\sfor="${id}"[^>]*>[^<]+<\\/label>`));
  return opening;
}

function help(scope, opening) {
  const id = opening.match(/\saria-describedby="([^"]+)"/)?.[1];
  assert.ok(id, `${opening} needs linked help`);
  return element(scope, 'p', id)[1];
}

test('the wish form starts inert and allows review rather than saving directly', () => {
  assert.match(element(template, 'h1')[0], /\stabindex="-1"/);
  assert.equal(element(template, 'p', 'selected')[1].trim(), '', 'release summary is filled with runtime text');

  const [form, body] = element(template, 'form');
  assert.match(form, /\smethod="post"/);
  assert.match(form, /\saction="\/owner\/wishlist"/);
  assert.match(form, /\sautocomplete="off"/);
  assert.match(form, /\snovalidate(?:\s|>)/);
  assert.match(element(body, 'p', 'wish-error')[0], /\srole="alert"/);
  assert.match(body, /<p\b[^>]*\sid="wish-error"[^>]*><\/p>\s*<fieldset\b/, 'alert is outside the hidden fields');

  const [fieldset, fields] = element(body, 'fieldset');
  assert.match(fieldset, /\shidden(?:\s|>)/);
  assert.match(fieldset, /\sdisabled(?:\s|>)/);
  assert.match(fields, /^\s*<legend>[^<]+<\/legend>/);
  assert.match(fields, /<button\b[^>]*\stype="submit"[^>]*>Review wish<\/button>/);
  assert.equal((body.match(/<button\b/g) ?? []).length, 1);
  assert.doesNotMatch(body, /<(?:input|textarea|select)\b[^>]*\sname=/, 'draft values are read only by the review client');
});

test('the editor labels and describes draft identity, priority, exact price and optional details', () => {
  const fields = element(element(template, 'form')[1], 'fieldset')[1];
  const nameRow = element(fields, 'div', 'name-row')[1];
  const name = control(nameRow, 'textarea', 'name');
  assert.match(name, /\srequired(?:\s|>)/);
  assert.match(help(nameRow, name), /512 UTF-8 bytes/);
  assert.doesNotMatch(nameRow, /\sid="(?:priority|amount|currency|rarity|date|notes|links)"/);
  assert.equal((fields.match(/\srequired(?:\s|>)/g) ?? []).length, 1);

  control(fields, 'select', 'priority');
  const priority = element(fields, 'select', 'priority')[1];
  assert.deepEqual([...priority.matchAll(/<option\b[^>]*\svalue="([^"]+)"[^>]*>/g)].map(match => match[1]),
    ['low', 'normal', 'high']);
  assert.deepEqual(priority.match(/<option\b[^>]*\sselected(?:\s|>)/g), ['<option value="normal" selected>']);

  const amount = control(fields, 'input', 'amount');
  assert.match(amount, /\stype="text"/);
  assert.match(amount, /\sinputmode="decimal"/);
  assert.match(fields, /<label for="amount">Target price \(optional\)<\/label>/);
  assert.match(help(fields, amount), /USD.*dollars.*12\.50.*two decimal places/i);
  assert.match(help(fields, amount), /other currencies.*whole minor units/i);
  assert.match(help(fields, amount), /clear.*restore/i);
  assert.match(help(fields, control(fields, 'select', 'currency')), /both.*unknown/i);
  assert.match(element(fields, 'select', 'currency')[1], /^\s*<option value="">Unknown<\/option>\s*\{currencies\}\s*$/);

  assert.match(control(fields, 'input', 'date'), /\stype="date"/);
  assert.match(help(fields, control(fields, 'textarea', 'rarity')), /512 UTF-8 bytes/);
  assert.match(help(fields, control(fields, 'textarea', 'notes')), /16,384 UTF-8 bytes/);
  const links = control(fields, 'textarea', 'links');
  assert.equal(element(fields, 'textarea', 'links')[1], '', 'no starting reference or empty row');
  assert.match(help(fields, links), /one per line.*no blank lines.*16 references.*2048 UTF-8 bytes/i);
  assert.match(help(fields, links), /plain text.*not (?:opened|fetched)/i);
});

test('wish review groups only Edit and Save wish in their original order', () => {
  const [, body] = element(template, 'section', 'review');
  assert.match(body, /<dl class="purchase-values" id="after"><\/dl>\s*<div class="review-actions">\s*<button type="button" id="edit">Edit<\/button>\s*<button type="button" id="save">Save wish<\/button>\s*<\/div>/);
  assert.equal((body.match(/<button\b/g) ?? []).length, 2);
});

test('native wish ID, earlier release warning and manual readback are in the review, not a live region', () => {
  const [review, body] = element(template, 'section', 'review');
  assert.doesNotMatch(review + body, /\b(?:role="(?:status|alert)"|aria-live=)/);
  const [identity, value] = element(body, 'p', 'wish-identity');
  const [warning, warningText] = element(body, 'p', 'wish-release-warning');
  const [readback, advice] = element(body, 'p', 'wish-readback');
  for (const panel of [identity, warning, readback]) assert.match(panel, /\shidden(?:\s|>)/);
  assert.equal(element(value, 'span', 'wish-id-label')[1], '');
  const [id, idText] = element(value, 'code', 'wish-id');
  assert.equal(idText, '', 'only the current private ID is filled by the client');
  assert.match(id, /\sclass="bottle-id"/, 'use the existing wrapping style for long IDs');
  assert.match(warningText, /earlier release details may be out of date/i);
  assert.match(advice, /fresh Caskhead window on the same collection.*View wishlist.*Wish details.*exact Wish ID/is);
  assert.match(advice, /unconfirmed save can still finish/i, 'do not suggest a rejected submission is still pending');
  assert.doesNotMatch(advice, /href=|Return to collection/i, 'no link from the locked review');
  assert.equal(element(template, 'p', 'result')[1], '', 'the short live status starts empty');
});

test('confirmation is separate, labeled and focusable, with a collection return link', () => {
  assert.doesNotMatch(element(template, 'form')[1], /\sid="(?:review|edit|save)"/);
  const [review, body] = element(template, 'section', 'review');
  assert.match(review, /\shidden(?:\s|>)/);
  assert.match(review, /\saria-labelledby="wish-review-title"/);
  assert.match(element(body, 'h2', 'wish-review-title')[0], /\stabindex="-1"/);
  const [summary, values] = element(body, 'dl', 'after');
  assert.match(summary, /\sclass="purchase-values"/);
  assert.equal(values.trim(), '', 'review values are rendered only from the draft');
  for (const [id, label] of [['edit', 'Edit'], ['save', 'Save wish']]) {
    const [button, text] = element(body, 'button', id);
    assert.match(button, /\stype="button"/);
    assert.equal(text, label);
  }
  const [result] = element(template, 'p', 'result');
  assert.match(result, /\srole="status"/);
  assert.match(result, /\stabindex="-1"/);
  assert.deepEqual([...template.matchAll(/<a\b[^>]*\shref="([^"]+)"[^>]*>([^<]*)<\/a>/g)].map(match => match.slice(1)), [
    ['#wish-title', 'Skip to content'],
    ['/owner/collection', 'Collection'],
    ['/owner', 'Owner session'],
    ['/owner/collection', 'Return to collection'],
  ]);
});
