const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

const html = readFileSync(join(__dirname, '../src/web/mobile-entry.html'), 'utf8');
const barcode = html.match(/<fieldset\b[^>]*\bid="phone-entry-barcode"[^>]*>([\s\S]*?)<\/fieldset>/)?.[1] ?? '';

test('optional barcode fieldset has a labelled JPEG camera picker and explicit scan button', () => {
  assert.ok(barcode, 'barcode fieldset exists');
  assert.match(barcode, /<legend>[^<]*optional[^<]*<\/legend>/i);
  assert.match(barcode, /<label\b[^>]*\bfor="phone-entry-camera-file"[^>]*>[^<]*JPEG[^<]*<\/label>/i);
  const input = barcode.match(/<input\b(?=[^>]*\bid="phone-entry-camera-file")[^>]*>/)?.[0] ?? '';
  assert.match(input, /\btype="file"/);
  assert.match(input, /\baccept="image\/jpeg"/);
  assert.match(input, /\bcapture="environment"/);
  assert.match(input, /\baria-describedby="phone-entry-camera-hint"/);
  assert.doesNotMatch(input, /\brequired\b/);
  const button = barcode.match(/<button\b(?=[^>]*\bid="phone-entry-camera-button")([^>]*)>([^<]*)<\/button>/);
  assert.ok(button, 'scan button exists');
  assert.match(button[1], /\btype="button"/);
  assert.match(button[1], /\baria-describedby="phone-entry-camera-hint"/);
  assert.equal(button[2].trim(), 'Scan JPEG');
  assert.match(barcode, /id="phone-entry-camera-result"[^>]*role="status"/);
});

test('camera hint discloses limits, explicit transfer, privacy and alternatives', () => {
  const hint = barcode.match(/<p\b[^>]*\bid="phone-entry-camera-hint"[^>]*>([\s\S]*?)<\/p>/)?.[1] ?? '';
  assert.match(hint, /10 MiB/i);
  assert.match(hint, /20 (?:MP|megapixels|million pixels)/i);
  assert.match(hint, /scaled PNG pixels[^.]*computer[^.]*unencrypted HTTP[^.]*only[^.]*Scan JPEG/i);
  assert.match(hint, /not saved by Caskhead/i);
  assert.match(hint, /HEIC[^.]*JPEG/i);
  assert.match(hint, /type[^.]*barcode/i);
  assert.match(hint, /manual/i);
  assert.match(barcode, /id="phone-entry-barcode-digits"/);
  assert.match(html, /id="phone-entry-form"/);
});
