'use strict';

const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {before, test} = require('node:test');

let template;
before(() => {
  const html = readFileSync(join(__dirname, '../src/web/owner/tasting.html'), 'utf8');
  template = html.match(/<template\b[^>]*\sid="tasting-editor"[^>]*>([\s\S]*?)<\/template>/)?.[1];
  assert.ok(template, 'the card script opens the inert tasting-editor template');
});

function openingTag(scope, tag, id) {
  const found = scope.match(new RegExp(`<${tag}\\b[^>]*\\sid="${id}"[^>]*>`))?.[0];
  assert.ok(found, `expected ${tag}#${id}`);
  return found;
}

function label(scope, id) {
  assert.match(scope, new RegExp(`<label\\b[^>]*\\sfor="${id}"[^>]*>[^<]+<\\/label>`));
}

function formBody() {
  const form = template.match(/<form\b[^>]*>([\s\S]*?)<\/form>/)?.[1];
  assert.ok(form, 'expected a tasting form');
  return form;
}

test('tasting editor establishes bottle context and an accessible review form', () => {
  assert.match(template, /<h1\b[^>]*\stabindex="-1"[^>]*>Add tasting<\/h1>/);
  assert.match(template, /<p\b[^>]*id="selected-label"[^>]*>Selected bottle:<\/p>\s*<h2 id="selected"><\/h2>/);
  assert.match(template, /Bottle ID:\s*<code id="tasting-bottle-id"><\/code><\/p>\s*<details\b[^>]*id="release-reference">\s*<summary>Release ID and location<\/summary>[\s\S]*id="release-id"[\s\S]*id="tasting-location"/);
  const form = template.match(/<form\b[^>]*>/)?.[0];
  assert.ok(form);
  assert.match(form, /\smethod="post"/);
  assert.match(form, /\saction="\/owner\/tastings"/);
  assert.match(form, /\sautocomplete="off"/);
  assert.match(form, /\snovalidate(?:\s|>)/);

  const body = formBody();
  assert.match(openingTag(body, 'p', 'tasting-error'), /\srole="alert"/);
  const fieldset = body.match(/(<fieldset\b[^>]*>)([\s\S]*?)<\/fieldset>/);
  assert.ok(fieldset);
  assert.match(fieldset[1], /\shidden(?:\s|>)/);
  assert.match(fieldset[1], /\sdisabled(?:\s|>)/);
  assert.match(fieldset[2], /^\s*<legend>[^<]+<\/legend>/);
  assert.match(fieldset[2], /<button\b[^>]*\stype="submit"[^>]*>Review tasting<\/button>/);
});

test('the date is required and all optional fields describe their limits', () => {
  const body = formBody();
  label(body, 'date');
  const date = openingTag(body, 'input', 'date');
  assert.match(date, /\stype="date"/);
  assert.match(date, /\srequired(?:\s|>)/);

  label(body, 'rating');
  const rating = openingTag(body, 'input', 'rating');
  assert.match(rating, /\stype="text"/);
  assert.match(rating, /\sinputmode="decimal"/);
  assert.match(rating, /\saria-describedby="rating-help"/);
  assert.match(body, /<p\b[^>]*\sid="rating-help"[^>]*>[^<]*0 to 10[^<]*at most one decimal place[^<]*<\/p>/);

  for (const id of ['nose', 'palate', 'finish', 'notes']) {
    label(body, id);
    const observation = openingTag(body, 'textarea', id);
    assert.match(observation, /\saria-describedby="observation-help"/);
    assert.doesNotMatch(observation, /\smaxlength=/, 'UTF-16 length is not the UTF-8 byte limit');
  }
  assert.match(body, /<p\b[^>]*\sid="observation-help"[^>]*>[^<]*16 KiB[^<]*16,384 UTF-8 bytes[^<]*<\/p>/);
  assert.deepEqual([...body.matchAll(/<(?:input|textarea|select)\b[^>]*>/g)]
    .map(([tag]) => tag.match(/\sid="([^"]+)"/)?.[1]), ['date', 'rating', 'nose', 'palate', 'finish', 'notes', 'tag-entry', 'tag-edit-entry']);
  assert.equal((body.match(/\srequired(?:\s|>)/g) ?? []).length, 1);
});

test('tasting review groups only Edit tasting and Save tasting in their original order', () => {
  const review = template.match(/<section\b[^>]*\sid="review"[^>]*>([\s\S]*?)<\/section>/)?.[1];
  assert.ok(review);
  assert.match(review, /<div id="after"><\/div>\s*<div class="review-actions">\s*<button type="button" id="edit">Edit tasting<\/button>\s*<button type="button" id="save">Save tasting<\/button>\s*<\/div>/);
  assert.equal((review.match(/<button\b/g) ?? []).length, 2);
});

test('the native review groups both submitted IDs outside the live region and hides manual guidance initially', () => {
  const review = template.match(/<section\b[^>]*\sid="review"[^>]*>([\s\S]*?)<\/section>/)?.[0];
  assert.ok(review);
  const readback = review.match(/(<div\b[^>]*\sid="tasting-readback"[^>]*>)([\s\S]*?)<\/div>/);
  assert.ok(readback, 'readback stays inside the tasting review');
  assert.match(readback[1], /\shidden(?:\s|>)/);
  assert.doesNotMatch(review, /\s(?:aria-live|role|aria-describedby)=/);
  assert.match(readback[2], /Bottle ID:\s*<code\b[^>]*\sid="tasting-readback-bottle"[^>]*><\/code>/);
  assert.match(readback[2], /Proposed Tasting ID:\s*<code\b[^>]*\sid="tasting-readback-id"[^>]*><\/code>/);
  for (const id of ['tasting-readback-bottle', 'tasting-readback-id']) {
    assert.match(openingTag(readback[2], 'code', id), /\sclass="bottle-id"/);
  }
  const help = readback[2].match(/(<p\b[^>]*\sid="tasting-readback-help"[^>]*>)([\s\S]*?)<\/p>/);
  assert.ok(help);
  assert.match(help[1], /\shidden(?:\s|>)/);
  assert.match(help[2], /fresh Caskhead window on the same collection[\s\S]*same Bottle ID[\s\S]*Include archived bottles[\s\S]*apply filters[\s\S]*Tasting history[\s\S]*exact Tasting ID/i);
  assert.doesNotMatch(readback[2], /<(?:a|button|input)\b/, 'readback instructions do not offer navigation or resubmission controls');
});

test('flavor tags are added without submission, and saving is separate from review', () => {
  const body = formBody();
  assert.match(body, /<ul\b[^>]*\sid="tags"[^>]*\saria-label="Added flavor tags"[^>]*>\s*<\/ul>/);
  const entry = openingTag(body, 'input', 'tag-entry');
  assert.match(entry, /\stype="text"/);
  assert.match(entry, /\saria-describedby="tags-help"/);
  label(body, 'tag-entry');
  const addTag = openingTag(body, 'button', 'add-tag');
  assert.match(addTag, /\stype="button"/);
  assert.match(body, /<p\b[^>]*\sid="tags-help"[^>]*>[^<]*32[^<]*64 UTF-8 bytes[^<]*<\/p>/);

  assert.doesNotMatch(body, /\sid="(?:review|edit|save)"/);
  const review = template.match(/(<section\b[^>]*\sid="review"[^>]*>)([\s\S]*?)<\/section>/);
  assert.ok(review);
  assert.match(review[1], /\shidden(?:\s|>)/);
  assert.match(review[2], /<h2\b[^>]*\stabindex="-1"[^>]*>[^<]+<\/h2>/);
  assert.match(review[2], /<div\b[^>]*\sid="after"[^>]*>\s*<\/div>/);
  for (const id of ['edit', 'save']) {
    assert.match(openingTag(review[2], 'button', id), /\stype="button"/);
  }
  const result = openingTag(template, 'p', 'result');
  assert.match(result, /\srole="status"/);
  assert.match(result, /\stabindex="-1"/);
  assert.match(template, /<p\b[^>]*\sid="result"[^>]*><\/p>\s*<a\b[^>]*\shref="\/owner\/collection"[^>]*>Return to collection<\/a>/,
    'the return link immediately follows the status so a delayed reply can keep it in view');
});
