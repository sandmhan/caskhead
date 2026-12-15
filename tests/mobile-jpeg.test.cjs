const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');
const {runInNewContext} = require('node:vm');

const path = join(__dirname, '../src/web/mobile-jpeg.js');
const preflight = () => runInNewContext(`${readFileSync(path, 'utf8')}\nphoneJpegSize`);
const soi = [0xff, 0xd8];
const eoi = [0xff, 0xd9];
const u16 = n => [n >> 8, n & 0xff];
const segment = (marker, payload) => [0xff, marker, ...u16(payload.length + 2), ...payload];
const frame = (width, height, {marker = 0xc0, precision = 8, components = [1, 0x11, 0]} = {}) =>
  segment(marker, [precision, ...u16(height), ...u16(width), components.length / 3, ...components]);
const scan = (selectors = [1, 0], bands = [0, 63, 0]) =>
  segment(0xda, [selectors.length / 2, ...selectors, ...bands]);
const jpeg = (...parts) => Uint8Array.from([...soi, ...parts.flat(), ...eoi]);

// Minimal grayscale tables: quantizers of 1; a one-bit code for DC zero and AC EOB.
const dqt = segment(0xdb, [0, ...Array(64).fill(1)]);
const huffman = [1, ...Array(15).fill(0), 0];
const dht = segment(0xc4, [0, ...huffman, 0x10, ...huffman]);
const baseline = jpeg(dqt, frame(1, 1), dht, scan(), [0x3f]);
const size = result => result && {...result}; // Normalize the VM object's prototype.

test('reads baseline JPEG dimensions from a byte view without modifying it', () => {
  const phoneJpegSize = preflight();
  const buffer = Buffer.concat([Buffer.from([1]), baseline, Buffer.from([1])]);
  const view = buffer.subarray(1, -1);
  assert.deepEqual(size(phoneJpegSize(view)), {width: 1, height: 1});
  assert.deepEqual(Uint8Array.from(view), baseline);
});

test('reads a subsampled baseline color frame', () => {
  const phoneJpegSize = preflight();
  const components = [1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0];
  const bytes = jpeg(dqt, frame(9, 5, {components}), dht, scan([1, 0, 2, 0, 3, 0]), [0, 0x0f]);
  assert.deepEqual(size(phoneJpegSize(bytes)), {width: 9, height: 5});
});

test('reads progressive JPEG dimensions after multiple scans', () => {
  const phoneJpegSize = preflight();
  const progressive = jpeg(dqt, frame(1, 1, {marker: 0xc2}), dht,
    scan([1, 0], [0, 0, 0]), [0x7f], scan([1, 0], [1, 63, 0]), [0x7f]);
  assert.deepEqual(size(phoneJpegSize(progressive)), {width: 1, height: 1});
});

test('respects segment boundaries, marker fill, stuffed bytes and restart markers', () => {
  const phoneJpegSize = preflight();
  const opaque = [0xff, 0xdc, 0xff, 0xc0, 0xff, 0xda, 0xff, 0xd9];
  const bytes = jpeg([0xff], segment(0xe1, opaque), segment(0xfe, opaque),
    frame(123, 45), segment(0xdd, [0, 1]), scan(), [0xff, 0x00, 0xff, 0xff, 0xd0, 0x01, 0xff]);
  // Framing only: these scan bytes are not a decodable 123×45 raster.
  assert.deepEqual(size(phoneJpegSize(bytes)), {width: 123, height: 45});
});

test('accepts the pixel limit, rejects zero dimensions, overflow and non-8-bit frames', () => {
  const phoneJpegSize = preflight();
  assert.deepEqual(size(phoneJpegSize(jpeg(frame(5000, 4000), scan(), [1]))),
    {width: 5000, height: 4000});
  for (const header of [frame(5001, 4000), frame(0, 1), frame(1, 0),
    frame(65535, 65535), frame(1, 1, {precision: 12})]) {
    assert.equal(phoneJpegSize(jpeg(header, scan(), [1])), null, String(header));
  }
});

test('accepts exactly 10 MiB and rejects a framed file one byte larger', () => {
  const phoneJpegSize = preflight();
  for (const extra of [0, 1]) {
    const bytes = new Uint8Array(10 * 1024 * 1024 + extra);
    bytes.set(jpeg(frame(1, 1), scan()).subarray(0, -2));
    bytes.set(eoi, bytes.length - 2);
    assert.deepEqual(size(phoneJpegSize(bytes)), extra ? null : {width: 1, height: 1});
  }
});

test('rejects non-JPEG input, every truncated prefix, and trailing data', () => {
  const phoneJpegSize = preflight();
  for (const bytes of [null, [0xff, 0xd8], new Uint16Array(baseline),
    Uint8Array.of(0x89, 0x50, 0x4e, 0x47), Uint8Array.of(0, ...baseline),
    Uint8Array.of(...baseline, 0), Uint8Array.of(...baseline, ...baseline)]) {
    assert.equal(phoneJpegSize(bytes), null);
  }
  for (let i = 0; i < baseline.length; ++i) {
    assert.equal(phoneJpegSize(baseline.subarray(0, i)), null, `truncated at ${i}`);
  }
});

test('rejects truncated or undersized markers, stray bytes and unsupported markers', () => {
  const phoneJpegSize = preflight();
  for (const invalid of [[0xff, 0xe1, 0, 0], [0xff, 0xfe, 0, 1], [0xff, 0xe0, 0xff, 0xff],
    [0x01], [0xff, 0x00], [0xff, 0xd0], [0xff, 0xd8], [0xff, 0x01], [0xff, 0x02, 0, 2],
    segment(0xcc, [0, 0]), segment(0xde, []), segment(0xdf, [0]), segment(0xdd, [1])]) {
    assert.equal(phoneJpegSize(jpeg(invalid, frame(1, 1), scan(), [1])), null, String(invalid));
  }
});

test('rejects unsupported frame modes, duplicate frames and DNL before or during scans', () => {
  const phoneJpegSize = preflight();
  for (const marker of [0xc1, 0xc3, 0xc5, 0xc6, 0xc7, 0xc9, 0xca, 0xcb, 0xcd, 0xce, 0xcf]) {
    assert.equal(phoneJpegSize(jpeg(frame(1, 1, {marker}), scan(), [1])), null, `SOF ${marker}`);
  }
  for (const invalid of [frame(2, 2), segment(0xdc, [0, 1])]) {
    assert.equal(phoneJpegSize(jpeg(frame(1, 1), invalid, scan(), [1])), null);
    assert.equal(phoneJpegSize(jpeg(frame(1, 1), scan(), [1], invalid, scan(), [1])), null);
  }
});

test('bounds the component and scan counts before browser decoding', () => {
  const phoneJpegSize = preflight();
  const components = Array.from({length: 5}, (_, i) => [i + 1, 0x11, 0]).flat();
  assert.equal(phoneJpegSize(jpeg(frame(1, 1, {components}), scan(), [1])), null);
  const header = frame(1, 1, {marker: 0xc2});
  const scans = Array.from({length: 65}, () => [...scan([1, 0], [0, 0, 0]), 1]);
  assert.equal(phoneJpegSize(jpeg(header, ...scans)), null);
});

test('rejects malformed frame and scan headers', () => {
  const phoneJpegSize = preflight();
  for (const header of [segment(0xc0, [8, 0, 1, 0, 1, 2, 1, 0x11, 0]),
    frame(1, 1, {components: []}), frame(1, 1, {components: [1, 0x11, 0, 1, 0x11, 0]}),
    frame(1, 1, {components: [1, 0x01, 0]}), frame(1, 1, {components: [1, 0x15, 0]}),
    frame(1, 1, {components: [1, 0x11, 4]})]) {
    assert.equal(phoneJpegSize(jpeg(header, scan(), [1])), null, String(header));
  }
  const rgb = frame(1, 1, {components: [1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0]});
  for (const header of [segment(0xda, [1, 1, 0, 0, 63]), scan([]), scan([4, 0]),
    scan([1, 0, 1, 0]), scan([1, 0x40]), scan([1, 0], [0, 62, 0]),
    scan([1, 0], [0, 63, 1])]) {
    assert.equal(phoneJpegSize(jpeg(rgb, header, [1])), null, String(header));
  }
  const progressive = frame(1, 1, {marker: 0xc2, components: [1, 0x11, 0, 2, 0x11, 0]});
  for (const header of [scan([1, 0], [0, 1, 0]), scan([1, 0], [4, 3, 0]),
    scan([1, 0], [1, 64, 0]), scan([1, 0], [0, 0, 0x31]), scan([1, 0], [0, 0, 0x0e]),
    scan([1, 0, 2, 0], [1, 63, 0])]) {
    assert.equal(phoneJpegSize(jpeg(progressive, header, [1])), null, String(header));
  }
});

test('rejects malformed quantization and Huffman table headers', () => {
  const phoneJpegSize = preflight();
  for (const table of [segment(0xdb, []), segment(0xdb, [0, 1]),
    segment(0xdb, [4, ...Array(64).fill(1)]), segment(0xdb, [0, ...Array(64).fill(0)]),
    segment(0xc4, []), segment(0xc4, [0, ...huffman.slice(0, -1)]),
    segment(0xc4, [0x20, ...huffman]), segment(0xc4, [0, 2, ...huffman.slice(1), 1])]) {
    assert.equal(phoneJpegSize(jpeg(table, frame(1, 1), scan(), [1])), null, String(table));
  }
});

test('requires a frame before SOS, scan data, and a final EOI after SOS', () => {
  const phoneJpegSize = preflight();
  for (const bytes of [jpeg(), jpeg(frame(1, 1)), jpeg(scan(), [1], frame(1, 1)),
    jpeg(frame(1, 1), scan()), jpeg(frame(1, 1), scan(), [0xff, 0xd0]),
    jpeg(frame(1, 1), scan(), [1, 0xff, 0xff, 0x00]),
    jpeg(frame(1, 1), scan(), [1], segment(0xfe, []), scan()),
    jpeg(segment(0xe0, [...soi, ...frame(1, 1), ...scan(), 1, ...eoi]))]) {
    assert.equal(phoneJpegSize(bytes), null, String(bytes));
  }
});
