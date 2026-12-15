const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

const html = readFileSync(join(__dirname, '../src/web/mobile-entry.html'), 'utf8');
const css = readFileSync(join(__dirname, '../src/web/mobile-entry.css'), 'utf8');

test('PNG scan has a labelled chooser, explicit action and live status in keyboard order', () => {
  const barcode = html.match(/<fieldset\b[^>]*\bid="phone-entry-barcode"[^>]*>([\s\S]*?)<\/fieldset>/);
  assert.ok(barcode);
  const content = barcode[1];
  assert.match(content, /<label\b[^>]*\bfor="phone-entry-scan-file"[^>]*>[^<]+<\/label>/);
  const chooser = content.match(/<input\b(?=[^>]*\bid="phone-entry-scan-file")(?=[^>]*\btype="file")(?=[^>]*\baccept="image\/png")(?=[^>]*\baria-describedby="phone-entry-scan-hint")[^>]*>/);
  const button = content.match(/<button\b(?=[^>]*\bid="phone-entry-scan-button")(?=[^>]*\btype="button")[^>]*>[^<]+<\/button>/);
  const status = content.match(/<p\b(?=[^>]*\bid="phone-entry-scan-status")(?=[^>]*\brole="status")[^>]*>\s*<\/p>/);
  assert.ok(chooser, 'PNG chooser with associated instructions');
  assert.ok(button, 'scan is a non-submit action');
  assert.ok(status, 'status is announced');
  assert.ok(chooser.index < button.index && button.index < status.index);
  assert.ok(content.indexOf('id="phone-entry-scan-status"') < content.indexOf('id="phone-entry-barcode-format"'));
  assert.doesNotMatch(chooser[0], /\b(?:required|multiple|onchange)\b/i);
  assert.doesNotMatch(button[0], /\bonclick\b/i);
});

test('scan instructions explain limits and preserve typed and manual entry', () => {
  const hint = html.match(/<p\b[^>]*\bid="phone-entry-scan-hint"[^>]*>([\s\S]*?)<\/p>/);
  assert.ok(hint);
  assert.match(hint[1], /PNG only/i);
  assert.match(hint[1], /10 MiB/i);
  assert.match(hint[1], /not saved/i);
  assert.match(hint[1], /Scan PNG.*whole file.*metadata.*unencrypted HTTP/i);
  assert.match(html, /id="phone-entry-barcode-format"/);
  assert.match(html, /id="phone-entry-barcode-digits"/);
  assert.match(html, /enter a new release manually/i);
  assert.doesNotMatch(html, /<script\b|\son(?:click|change|submit)\s*=/i);
});

test('PNG chooser describes local signature check, transfer and fallbacks', () => {
  const hint = html.match(/<p\b[^>]*\bid="phone-entry-scan-hint"[^>]*>([\s\S]*?)<\/p>/);
  assert.ok(hint);
  assert.match(hint[1], /choosing a file.*sends nothing/i);
  assert.match(hint[1], /Scan PNG.*phone.*signature.*before/i);
  assert.match(hint[1], /original.*PNG.*metadata.*unencrypted HTTP/i);
  assert.match(hint[1], /Scan JPEG/i);
  assert.match(hint[1], /manually/i);
  assert.match(html, /<input\b(?=[^>]*\bid="phone-entry-scan-file")(?=[^>]*\baria-describedby="phone-entry-scan-hint")[^>]*>/);
});

test('file chooser is constrained for narrow screens and keyboard focus remains visible', () => {
  assert.match(css, /fieldset\s*\{[^}]*min-inline-size:\s*0/);
  assert.match(css, /input,\s*select,\s*button\s*\{[^}]*max-width:\s*100%/);
  assert.match(css, /:focus-visible\s*\{[^}]*outline:/);
});
