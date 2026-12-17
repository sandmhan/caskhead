'use strict';

const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');

function markup() {
  return readFileSync(join(__dirname, '../src/web/owner/import.html'), 'utf8');
}

function element(scope, tag, id) {
  const match = scope.match(new RegExp(`(<${tag}\\b[^>]*\\sid="${id}"[^>]*>)([\\s\\S]*?)<\\/${tag}>`));
  assert.ok(match, `expected ${tag}#${id}`);
  return match.slice(1);
}

function input(scope, id, expectedLabel) {
  const opening = scope.match(new RegExp(`<input\\b[^>]*\\sid="${id}"[^>]*>`))?.[0];
  assert.ok(opening, `expected input#${id}`);
  const label = scope.match(new RegExp(`<label\\b[^>]*\\sfor="${id}"[^>]*>([\\s\\S]*?)<\\/label>`))?.[1];
  const name = label?.replace(opening, '').trim();
  assert.ok(name, `expected a visible label for ${id}`);
  if (expectedLabel) assert.equal(name, expectedLabel);
  return opening;
}

test('owner import markup references local assets and has no native form submission', () => {
  const html = markup();
  assert.match(html, /^<!doctype html>\s*<html lang="en"\{draft_links_mode\}>/i);
  assert.match(html, /<\/main>\s*\{draft_links\}\s*<\/body>/);
  assert.match(html, /<meta name="viewport" content="width=device-width, initial-scale=1">/);
  assert.match(html, /<title>Import CSV · Caskhead<\/title>/);
  assert.match(html, /<link rel="stylesheet" href="\/owner\/collection\.css">/);
  assert.deepEqual(html.match(/<script\b[^>]*>[\s\S]*?<\/script>/gi), [
    '<script src="/owner/history.js"></script>',
    '<script defer src="/owner/draft-links.js"></script>',
    '<script defer src="/owner/import.js"></script>',
  ]);
  assert.doesNotMatch(html, /<form\b|<style\b|\s(?:style|on\w+|formaction)\s*=|javascript:/i);
  const [main, content] = element(html, 'main', 'csv-import');
  assert.match(main, /\sdata-csrf="\{\{csrf\}\}"/);
  assert.equal(html.match(/\{\{csrf\}\}/g).length, 1);
  assert.match(content, /<h1>Import CSV<\/h1>/);
  assert.match(content, /<noscript>[\s\S]*?JavaScript[\s\S]*?<\/noscript>/);
  assert.match(content, /<a href="\/owner\/collection">Return to collection<\/a>/);
});

test('the single labeled CSV picker describes raw safety, limits and backup before Preview', () => {
  const html = markup();
  const picker = input(html, 'import-file');
  assert.match(picker, /\stype="file"/);
  assert.match(picker, /\saccept="\.csv,text\/csv"/);
  assert.doesNotMatch(picker, /\smultiple(?:\s|=|>)/);
  const descriptions = picker.match(/\saria-describedby="([^"]+)"/)?.[1];
  assert.ok(descriptions, 'the picker has linked instructions');
  const help = descriptions.split(/\s+/).map(id => element(html, 'p', id)[1]).join(' ');
  assert.match(help, /raw Caskhead CSV.*UTF-8.*no BOM/is);
  assert.match(help, /do not open.*in a spreadsheet.*formulas could run/is);
  assert.match(help, /64 MiB per file.*128 KiB per (?:encoded )?record.*10,000 data records/is);
  assert.match(html, /full ZIP backup before importing/i);
  assert.match(html, /preview does not change your collection/i);
  const [preview, text] = element(html, 'button', 'import-preview');
  assert.equal(text.trim(), 'Preview');
  assert.match(preview, /\sdisabled(?:\s|>)/);
});

test('review exposes live feedback, labeled counts and ordered issues', () => {
  const html = markup();
  const buttons = html.match(/<button\b[^>]*>/gi) ?? [];
  assert.equal(buttons.length, 2);
  for (const button of buttons) assert.match(button, /\stype="button"/);
  for (const [id, role] of [['import-status', 'status'], ['import-error', 'alert']]) {
    const [opening, message] = element(html, 'p', id);
    assert.match(opening, new RegExp(`\\srole="${role}"`));
    assert.match(opening, /\stabindex="-1"/);
    assert.doesNotMatch(opening, /\shidden(?:\s|=|>)/);
    assert.equal(message.trim(), '');
  }
  const [review, content] = element(html, 'section', 'import-review');
  assert.match(review, /\shidden(?:\s|>)/);
  assert.match(review, /\saria-labelledby="import-review-title"/);
  assert.match(element(content, 'h2', 'import-review-title')[0], /\stabindex="-1"/);
  for (const [id, label] of [
    ['import-total', 'Data records'], ['import-eligible', 'Records without issues'], ['import-issue-count', 'Records with issues'],
  ]) {
    assert.match(content, new RegExp(`<dt>${label}<\\/dt>\\s*<dd id="${id}">\\s*<\\/dd>`));
  }
  const [details, issues] = element(content, 'div', 'import-issue-details');
  assert.match(details, /\shidden(?:\s|>)/);
  const [list, entries] = element(issues, 'ol', 'import-issues');
  assert.match(list, /\saria-labelledby="import-issues-title"/);
  element(issues, 'h3', 'import-issues-title');
  assert.equal(entries.trim(), '');
  assert.match(issues, /The header is record 1\. A record can span multiple lines\./);
});

test('the private import page has a hidden, separate warning before the preview result', () => {
  const html = markup();
  const [, content] = element(html, 'main', 'csv-import');
  const [warning, message] = element(content, 'p', 'import-unconfirmed');
  assert.match(warning, /\shidden(?:\s|>)/);
  assert.doesNotMatch(warning, /\s(?:role|aria-live|tabindex)=/);
  assert.match(message.replace(/<\/?strong>/g, ''),
    /Earlier import not confirmed\. Check saved details in the collection before importing again\./);
  assert.match(content, /<\/div>\s*<p id="import-status"[^>]*><\/p>\s*<p id="import-error"[^>]*><\/p>\s*<p id="import-unconfirmed"[^>]*>[^]*?<\/p>\s*<section id="import-review"/);
});

test('duplicate choices name existing bottles and leave confirmation disabled by default', () => {
  const [, content] = element(markup(), 'section', 'import-review');
  const [policy, choices] = element(content, 'fieldset', 'import-policy');
  assert.match(policy, /\shidden(?:\s|>)/);
  assert.match(policy, /\sdisabled(?:\s|>)/);
  assert.match(choices, /<legend>Duplicate policy<\/legend>/);
  assert.equal((choices.match(/<input\b/g) ?? []).length, 2);
  for (const [value, label] of [
    ['reject', 'Reject the import if a bottle ID already exists in the collection'],
    ['skip', 'Skip records whose bottle IDs already exist in the collection'],
  ]) {
    const radio = input(choices, `import-${value}`, label);
    assert.match(radio, /\stype="radio"/);
    assert.match(radio, /\sname="duplicate-policy"/);
    assert.match(radio, new RegExp(`\\svalue="${value}"`));
    assert.doesNotMatch(radio, /\schecked(?:\s|=|>)/);
  }
  const description = policy.match(/\saria-describedby="([^"]+)"/)?.[1];
  assert.ok(description, 'the duplicate policy has linked instructions');
  const [, help] = element(choices, 'p', description);
  assert.match(help, /existing bottle IDs, including archived/i);
  assert.match(help, /never overwrites/i);
  assert.match(help, /repeated bottle IDs within the file.*reject/i);
  const [confirm, text] = element(choices, 'button', 'import-confirm');
  assert.match(confirm, /\sdisabled(?:\s|>)/);
  assert.match(text, /Confirm import/);
});
