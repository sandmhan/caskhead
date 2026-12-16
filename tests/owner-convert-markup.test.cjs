'use strict';

const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');

function markup() {
  return readFileSync(join(__dirname, '../src/web/owner/convert.html'), 'utf8');
}
function element(scope, tag, id) {
  const match = scope.match(new RegExp(`(<${tag}\\b[^>]*\\sid="${id}"[^>]*>)([\\s\\S]*?)<\\/${tag}>`));
  assert.ok(match, `expected ${tag}#${id}`);
  return match.slice(1);
}
function control(scope, tag, id) {
  const opening = scope.match(new RegExp(`<${tag}\\b[^>]*\\sid="${id}"[^>]*>`))?.[0];
  assert.ok(opening, `expected ${tag}#${id}`);
  assert.match(scope, new RegExp(`<label\\b[^>]*\\sfor="${id}"[^>]*>[^<]+<\\/label>`));
  return opening;
}

test('collection loads the conversion module and renders its inert template even without bottle cards', () => {
  const collection = readFileSync(join(__dirname, '../src/web/owner/collection.rs'), 'utf8');
  assert.match(collection, /<script type="module" src="\/owner\/convert\.js"><\/script>/);
  assert.match(collection, /html\.push_str\(&convert::form\(\)\?\);/);
});

test('conversion starts inert and requires explicit review', () => {
  const html = markup();
  const [template, body] = element(html, 'template', 'convert-editor');
  assert.match(template, /\sdata-draft="\{draft\}"/);
  assert.match(body, /<h1\b[^>]*\stabindex="-1"/);
  const [selected, summary] = element(body, 'p', 'selected');
  assert.match(selected, /\sclass="purchase-values"/);
  assert.equal(summary.trim(), '');
  const form = body.match(/(<form\b[^>]*>)([\s\S]*?)<\/form>/);
  assert.ok(form);
  assert.match(form[1], /\smethod="post"/);
  assert.match(form[1], /\saction="\/owner\/wishlist\/convert"/);
  assert.match(form[1], /\sautocomplete="off"/);
  assert.match(form[1], /\snovalidate(?:\s|>)/);
  assert.match(form[2], /<p id="error" role="alert"><\/p>\s*<fieldset\b[^>]*\shidden\s+disabled>/);
  assert.match(form[2], /<button type="submit">Review bottle<\/button>/);
  assert.equal((form[2].match(/<button\b/g) ?? []).length, 1);
  assert.doesNotMatch(form[2], /<(?:input|select|textarea)\b[^>]*\sname=/);
});

test('purchase fields are labeled, blank, and describe exact input', () => {
  const [, body] = element(markup(), 'template', 'convert-editor');
  const [fields, content] = element(body, 'fieldset', 'purchase-fields');
  assert.match(fields, /\shidden\s+disabled/);
  assert.match(control(content, 'input', 'capacity'), /\srequired(?:\s|>)/);
  assert.match(control(content, 'input', 'capacity'), /\sinputmode="numeric"/);
  control(content, 'input', 'location');
  assert.match(control(content, 'input', 'date'), /\stype="date"/);
  const amount = control(content, 'input', 'amount');
  assert.match(amount, /\stype="text"/);
  assert.match(amount, /\sinputmode="decimal"/);
  assert.match(amount, /\saria-describedby="price-help"/);
  assert.match(content, /<label for="amount">Purchase price \(optional\)<\/label>/);
  control(content, 'select', 'currency');
  assert.match(element(content, 'select', 'currency')[1], /^\s*<option value="">Unknown<\/option>\s*\{currencies\}\s*$/);
  assert.doesNotMatch(content, /<input\b[^>]*\svalue=/);
  assert.match(content, /4294967295/);
  assert.match(content, /512 UTF-8 bytes/);
  const [, priceHelp] = element(content, 'p', 'price-help');
  assert.match(priceHelp, /USD.*dollars.*12\.50.*two decimal places/i);
  assert.match(priceHelp, /other currencies.*whole minor units/i);
  assert.match(priceHelp, /both.*unknown/i);
  assert.match(priceHelp, /clear.*restore/i);
});

test('conversion review groups only Edit and Save bottle in their original order', () => {
  const [, template] = element(markup(), 'template', 'convert-editor');
  const [, body] = element(template, 'section', 'review');
  assert.match(body, /<dl class="purchase-values" id="after"><\/dl>\s*<div class="review-actions">\s*<button type="button" id="edit">Edit<\/button>\s*<button type="button" id="save">Save bottle<\/button>\s*<\/div>\s*$/);
});

test('native readback details stay in the review, outside the live status and form', () => {
  const [, template] = element(markup(), 'template', 'convert-editor');
  const [, review] = element(template, 'section', 'review');
  for (const id of ['convert-bottle-id', 'convert-stale']) {
    const [node] = element(review, 'p', id);
    assert.match(node, /\shidden(?:\s|>)/);
    assert.doesNotMatch(node, /\s(?:aria-live|role)=/);
  }
  const [, note] = element(review, 'p', 'convert-stale');
  assert.match(note, /reviewed details may be out of date/i);
  assert.match(note, /note both IDs before leaving/i);
  assert.match(note, /fresh Caskhead window on the same collection.*View wishlist.*compare.*Wish ID and Bottle ID/i);
  assert.match(note, /different Bottle ID.*another purchase/i);
  assert.match(note, /no Bottle ID.*does not prove/i);
  assert.match(template, /<p id="result" role="status" tabindex="-1"><\/p>\s*<a href="\/owner\/collection">Return to collection<\/a>/);
});

test('explains conversion and provides accessible confirmation and return', () => {
  const [, body] = element(markup(), 'template', 'convert-editor');
  assert.match(body, /draft.name[\s\S]*new release/i);
  assert.match(body, /existing release/i);
  assert.match(body, /wish (?:is|will be) kept/i);
  assert.match(body, /actual purchase/i);
  assert.match(body, /not copied/i);
  const [review, content] = element(body, 'section', 'review');
  assert.match(review, /\shidden(?:\s|>)/);
  assert.match(review, /\saria-labelledby="convert-review-title"/);
  assert.match(element(content, 'h2', 'convert-review-title')[0], /\stabindex="-1"/);
  const [after, values] = element(content, 'dl', 'after');
  assert.match(after, /\sclass="purchase-values"/);
  assert.equal(values.trim(), '');
  for (const id of ['edit', 'save']) assert.match(element(content, 'button', id)[0], /\stype="button"/);
  const [result] = element(body, 'p', 'result');
  assert.match(result, /\srole="status"/);
  assert.match(result, /\stabindex="-1"/);
  assert.match(body, /<a href="\/owner\/collection">Return to collection<\/a>/);
});
