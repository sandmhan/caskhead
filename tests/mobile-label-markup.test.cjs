const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

const html = readFileSync(join(__dirname, '../src/web/mobile-entry.html'), 'utf8');
const css = readFileSync(join(__dirname, '../src/web/mobile-entry.css'), 'utf8');
const tag = (id) => html.match(new RegExp(`<[^>]+\\bid="${id}"[^>]*>`))?.[0] ?? '';

test('optional label preview starts hidden and separate from barcode and manual form', () => {
  const panel = html.match(/<fieldset\b(?=[^>]*\bid="phone-entry-label-panel")(?=[^>]*\bhidden\b)[^>]*>([\s\S]*?)<\/fieldset>/);
  assert.ok(panel, 'label panel is initially hidden');
  assert.match(panel[1], /<legend>[^<]*label[^<]*optional[^<]*<\/legend>/i);
  const barcodeEnd = html.indexOf('</fieldset>', html.indexOf('id="phone-entry-barcode"'));
  assert.ok(barcodeEnd >= 0 && barcodeEnd < panel.index);
  assert.ok(panel.index < html.indexOf('id="phone-entry-form"'));
  assert.match(panel[1], /<label\b[^>]*\bfor="phone-entry-label-file"[^>]*>[^<]+<\/label>/);
  const input = tag('phone-entry-label-file');
  assert.match(input, /\btype="file"/);
  assert.match(input, /\baccept="image\/png"/);
  assert.match(input, /\baria-describedby="phone-entry-label-hint"/);
  assert.doesNotMatch(input, /\b(?:required|multiple|onchange)\b/i);
  const button = tag('phone-entry-label-read');
  assert.match(button, /\btype="button"/);
  assert.doesNotMatch(button, /\bonclick\b/i);
  assert.match(tag('phone-entry-label-status'), /\brole="status"/);
  assert.ok(panel[1].indexOf('id="phone-entry-label-file"') < panel[1].indexOf('id="phone-entry-label-read"'));
  assert.ok(panel[1].indexOf('id="phone-entry-label-read"') < panel[1].indexOf('id="phone-entry-label-status"'));
});

test('results are initially hidden and contain a text preview and dynamic options', () => {
  const results = html.match(/<div\b(?=[^>]*\bid="phone-entry-label-results")(?=[^>]*\bhidden\b)[^>]*>([\s\S]*?)<\/div>/);
  assert.ok(results, 'hidden results wrap preview and options');
  assert.match(results[1], /<pre\b[^>]*\bid="phone-entry-label-text"[^>]*>\s*<\/pre>/);
  assert.match(results[1], /<ul\b[^>]*\bid="phone-entry-label-options"[^>]*>\s*<\/ul>/);
  assert.match(css, /#phone-entry-label-text\s*\{[^}]*white-space:\s*pre-wrap\s*;/);
  assert.match(css, /#phone-entry-label-text\s*\{[^}]*overflow-wrap:\s*anywhere\s*;/);
  assert.match(css, /fieldset\s*\{[^}]*min-inline-size:\s*0/);
  assert.match(css, /:focus-visible\s*\{[^}]*outline:/);
});

test('instructions describe optional support, transfer and explicit review', () => {
  const hint = html.match(/<p\b[^>]*\bid="phone-entry-label-hint"[^>]*>([\s\S]*?)<\/p>/)?.[1] ?? '';
  assert.match(hint, /optional[^.]*server/i);
  assert.match(hint, /PNG[^.]*10 MiB/i);
  assert.match(hint, /unencrypted HTTP/i);
  assert.match(hint, /check age[^.]*ABV[^.]*grain mix/i);
  assert.doesNotMatch(hint, /reference only/i);
  assert.match(hint, /explicitly[^.]*suggestion/i);
  assert.match(hint, /review[^.]*before sav/i);
  assert.match(hint, /manual/i);
  assert.doesNotMatch(html, /<script\b|\son(?:click|change|submit)\s*=/i);
});
