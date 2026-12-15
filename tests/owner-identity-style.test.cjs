const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

test('desktop identity selectors preserve whitespace and allow long values to wrap', () => {
  // Source-level guard only; browser layout and spoken names need separate checks.
  const css = readFileSync(join(__dirname, '../src/web/owner/collection.css'), 'utf8')
    .replace(/\/\*[\s\S]*?\*\//g, '');
  const preserving = new Set();
  for (const [, selectors, declarations] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (/(?:^|;)\s*white-space\s*:\s*pre-wrap\s*(?:;|$)/.test(declarations) &&
        /(?:^|;)\s*overflow-wrap\s*:\s*anywhere\s*(?:;|$)/.test(declarations)) {
      for (const selector of selectors.split(',')) preserving.add(selector.trim());
    }
  }
  for (const selector of [
    'li > [id^="release-"]', 'li > [id^="details-"] > p:last-child',
    '#selected-name', '#selected-brand', '#review dd',
    '#selected', '#current-bottle', '#purchase', '#photo-details',
    '#barcode-release', '#barcode-proposed',
  ]) {
    assert.ok(preserving.has(selector), `${selector} must preserve spaces and line breaks while wrapping`);
  }
});
