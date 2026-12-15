const assert = require('node:assert/strict');
const {spawnSync} = require('node:child_process');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');

const fixtures = join(__dirname, '../fixtures');
const vectors = readFileSync(join(fixtures, 'retail-codes.txt'), 'utf8').trim().split(/\r?\n/);
// Run outside the repository root to check that fixture lookup is script-relative.
const print = (...args) => spawnSync(process.execPath, [join(fixtures, 'print-barcode.cjs'), ...args],
  {cwd: __dirname, encoding: 'utf8'});

for (const vector of vectors) {
  const [format, digits, expected, modules] = vector.split(/\s+/);
  test(`prints one ${format} ${digits} card (${expected === 'reject' ? 'invalid checksum' : 'valid'})`, () => {
    const {error, status, stderr, stdout} = print(format, digits);
    assert.ifError(error);
    assert.equal(status, 0, stderr);
    assert.equal(stderr, '');

    assert.equal([...stdout.matchAll(/<svg\b/g)].length, 1);
    assert.match(stdout, /<\/svg>\s*$/);
    const size = stdout.match(/<svg\b[^>]*\bwidth="(\d+)mm" height="(\d+)mm" viewBox="0 0 (\d+) (\d+)"/);
    assert.ok(size, 'physical dimensions and viewBox');
    const [, width, height, viewWidth, viewHeight] = size.map(Number);
    assert.equal(width, modules.length + 24);
    assert.equal(height, 64);
    assert.equal(width, viewWidth, 'one viewBox unit per millimeter');
    assert.equal(height, viewHeight);
    assert.match(stdout, new RegExp(`<rect width="${width}" height="${height}" fill="white"\\s*/>`));

    const bars = stdout.match(/<g\b[^>]*\bfill="black"[^>]*>([\s\S]*?)<\/g>/);
    assert.ok(bars, 'black bars');
    const scanline = Array(width).fill('0');
    for (const rect of bars[1].trim().split(/\r?\n/)) {
      const box = rect.trim().match(/^<rect x="(\d+)" y="(\d+)" width="(\d+)" height="(\d+)"\s*\/>$/);
      assert.ok(box, rect);
      const [, x, y, run, barHeight] = box.map(Number);
      assert.equal(y, 8);
      assert.equal(barHeight, 32);
      assert.ok(run > 0 && x >= 12 && x + run <= width - 12, rect);
      assert.ok(scanline.slice(x, x + run).every(bit => bit === '0'), `overlap: ${rect}`);
      scanline.fill('1', x, x + run);
    }
    assert.equal(scanline.join(''), `${'0'.repeat(12)}${modules}${'0'.repeat(12)}`);

    const labels = [...stdout.matchAll(/<text\b[^>]*\by="(\d+)"[^>]*\bfont-size="(\d+)"[^>]*>([^<]*)<\/text>/g)];
    assert.deepEqual(labels.map(label => label[3]), [
      `${format} ${digits}`,
      expected === 'reject' ? 'Synthetic: invalid checksum' : 'Synthetic test fixture',
    ]);
    for (const [, y, fontSize] of labels) {
      assert.ok(Number(fontSize) >= 4, 'readable printed type');
      assert.ok(y - fontSize > 40 && Number(y) < height, 'label is outside the bars and inside the card');
    }
  });
}

test('names the SVG image using its title element', () => {
  const {status, stderr, stdout} = print('EAN_8', '01234565');
  assert.equal(status, 0, stderr);
  const labelledBy = stdout.match(/<svg\b[^>]*\brole="img"[^>]*\baria-labelledby="([\w-]+)"/);
  const title = stdout.match(/<title\b[^>]*\bid="([\w-]+)"[^>]*>([^<]*)<\/title>/);
  assert.ok(labelledBy && title, 'SVG image names a title element');
  assert.equal(labelledBy[1], title[1]);
  assert.equal(title[2], 'EAN_8 01234565 (Synthetic test fixture)');
});

test('rejects malformed, unknown, and multiple selections without emitting SVG', () => {
  for (const args of [[], ['EAN_8'], ['ean_8', '01234565'], ['EAN_8', '01234558'],
    ['EAN_8', '1234565'], ['UPC_E', '01234565'], ['EAN_8', '01234565\n'],
    ['EAN_8', '<01234565>'], ['EAN_8', '01234565', 'EAN_8', '01234566']]) {
    const {error, status, stderr, stdout} = print(...args);
    const input = JSON.stringify(args);
    assert.ifError(error);
    assert.equal(status, 1, input);
    assert.equal(stdout, '', input);
    assert.match(stderr, /usage: node fixtures\/print-barcode\.cjs FORMAT DIGITS/i, input);
  }
});
