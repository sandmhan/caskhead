// Run with node --test tests/mobile-convert.test.cjs. No browser or server required.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const maxBytes = 10 * 1024 * 1024;
const jpeg = Uint8Array.of(0xff, 0xd8, 0xff);
const png = new Blob(['mock PNG'], {type: 'image/png'});

function file(overrides = {}) {
  return {type: 'image/jpeg', size: jpeg.length, arrayBuffer: async () => jpeg.slice().buffer, ...overrides};
}

function setup({width = 4000, height = 3000, preflight, decode, encode, context, globals} = {}) {
  const calls = [], draws = [], encodes = [];
  const bitmap = {width, height, close() { calls.push('close'); }};
  const canvas = {
    width: 300, height: 150,
    getContext(kind) {
      assert.equal(kind, '2d');
      if (context) return context();
      return {drawImage: (...args) => { calls.push('draw'); draws.push(args); }};
    },
    toBlob(done, type) {
      calls.push('encode');
      encodes.push({type, width: this.width, height: this.height});
      if (encode) encode(done);
      else done(png);
    },
  };
  const convert = runInNewContext(
    `${readFileSync(resolve(__dirname, '../src/web/mobile-convert.js'), 'utf8')}\n;phoneJpegPng`,
    {
      ArrayBuffer, Uint8Array, Blob,
      phoneJpegSize(bytes) {
        calls.push('preflight');
        assert.ok(bytes instanceof Uint8Array);
        return preflight ? preflight(bytes) : {width: 4000, height: 3000};
      },
      async createImageBitmap(source) {
        calls.push('decode');
        return decode ? decode(source) : bitmap;
      },
      document: {createElement(tag) {
        assert.equal(tag, 'canvas');
        calls.push('canvas');
        return canvas;
      }},
      ...globals,
    },
  );
  return {convert, canvas, bitmap, calls, draws, encodes};
}

function assertReleased({canvas, calls}) {
  assert.equal(calls.filter(call => call === 'close').length, 1);
  assert.equal(canvas.width, 0);
  assert.equal(canvas.height, 0);
}

for (const [width, height, outWidth, outHeight] of [[4000, 3000, 2048, 1536], [3000, 4000, 1536, 2048]]) {
  test(`decodes only preflighted bytes and scales ${width}×${height} to ${outWidth}×${outHeight}`, async () => {
    let checkedBytes;
    let ui;
    ui = setup({
      width, height,
      preflight(bytes) {
        assert.deepEqual(bytes, jpeg);
        checkedBytes = bytes;
        return {width: 4000, height: 3000};
      },
      async decode(source) {
        assert.ok(checkedBytes, 'preflight ran before decode');
        assert.ok(source instanceof Blob);
        assert.equal(source.type, 'image/jpeg');
        assert.deepEqual(new Uint8Array(await source.arrayBuffer()), checkedBytes);
        return ui.bitmap;
      },
    });
    const input = file({async arrayBuffer() { ui.calls.push('read'); return jpeg.slice().buffer; }});
    assert.equal(await ui.convert(input), png);
    assert.deepEqual(ui.calls.filter(call => call !== 'canvas'), ['read', 'preflight', 'decode', 'draw', 'close', 'encode']);
    assert.deepEqual(ui.draws, [[ui.bitmap, 0, 0, outWidth, outHeight]]);
    assert.deepEqual(ui.encodes, [{type: 'image/png', width: outWidth, height: outHeight}]);
    assertReleased(ui);
  });
}

test('accepts both encoded size endpoints without upscaling small images', async () => {
  const ui = setup({width: 2, height: 1, preflight: () => ({width: 2, height: 1})});
  for (const size of [1, maxBytes]) {
    assert.equal(await ui.convert(file({size, arrayBuffer: async () => new ArrayBuffer(size)})), png);
  }
  assert.deepEqual(ui.encodes, Array.from({length: 2}, () => ({type: 'image/png', width: 2, height: 1})));
});

test('scaling a very narrow raster keeps its short edge at least one pixel', async () => {
  const ui = setup({width: 1, height: 5000, preflight: () => ({width: 1, height: 5000})});
  assert.equal(await ui.convert(file()), png);
  assert.deepEqual(ui.encodes, [{type: 'image/png', width: 1, height: 2048}]);
  assertReleased(ui);
});

test('refuses other MIME types and invalid sizes before reading or decoding', async () => {
  const ui = setup();
  let reads = 0;
  for (const invalid of [
    {type: 'image/png'}, {type: 'image/jpg'}, {type: 'IMAGE/JPEG'}, {type: 'image/jpeg; x=y'}, {type: ''},
    {size: 0}, {size: -1}, {size: 1.5}, {size: '3'}, {size: maxBytes + 1},
  ]) {
    await assert.rejects(ui.convert(file({arrayBuffer: async () => { reads++; return jpeg.buffer; }, ...invalid})));
  }
  assert.equal(reads, 0);
  assert.deepEqual(ui.calls, []);
});

test('refuses failed or inconsistent byte reads before passing them to preflight', async () => {
  const ui = setup();
  for (const arrayBuffer of [
    undefined, async () => { throw new Error('read failed'); },
    async () => new ArrayBuffer(0), async () => new ArrayBuffer(4), async () => 3,
  ]) {
    await assert.rejects(ui.convert(file({arrayBuffer})));
  }
  assert.deepEqual(ui.calls, []);
});

test('never decodes a rejected or out-of-bounds JPEG preflight', async () => {
  for (const size of [null, {width: 0, height: 100}, {width: 2.5, height: 100}, {width: 5001, height: 4000}]) {
    const ui = setup({preflight: () => size});
    await assert.rejects(ui.convert(file()));
    assert.deepEqual(ui.calls, ['preflight']);
  }
});

test('refuses unsupported preflight, decoder or canvas APIs without drawing', async () => {
  for (const globals of [{phoneJpegSize: undefined}, {createImageBitmap: undefined}, {document: undefined}, {Blob: undefined}]) {
    const ui = setup({globals});
    await assert.rejects(ui.convert(file()));
    assert.equal(ui.calls.includes('decode'), false);
    assert.deepEqual(ui.draws, []);
  }
  for (const canvasApi of ['toBlob', 'getContext']) {
    const ui = setup();
    ui.canvas[canvasApi] = undefined;
    await assert.rejects(ui.convert(file()));
    assert.equal(ui.calls.includes('decode'), false);
    assert.equal(ui.canvas.width, 0);
    assert.equal(ui.canvas.height, 0);
  }
});

test('refuses mismatched decoded dimensions and closes the bitmap without drawing', async () => {
  for (const [width, height] of [[4001, 3000], [3000, 3000], [0, 3000], ['4000', 3000]]) {
    const ui = setup({width, height});
    await assert.rejects(ui.convert(file()));
    assert.deepEqual(ui.draws, []);
    assert.deepEqual(ui.encodes, []);
    assertReleased(ui);
  }
});

test('releases an allocated canvas on decoder failure or unavailable drawing context', async () => {
  const ui = setup({decode() { throw new Error('decode failed'); }});
  await assert.rejects(ui.convert(file()));
  assert.equal(ui.canvas.width, 0);
  assert.equal(ui.canvas.height, 0);
  assert.deepEqual(ui.encodes, []);

  const noContext = setup({context: () => null});
  await assert.rejects(noContext.convert(file()));
  assert.equal(noContext.calls.includes('decode'), false);
  assert.equal(noContext.canvas.width, 0);
  assert.equal(noContext.canvas.height, 0);
  assert.deepEqual(noContext.encodes, []);
});

test('releases both resources if drawing or PNG encoding throws', async () => {
  const drawFailure = setup({context: () => ({drawImage() { throw new Error('draw failed'); }})});
  await assert.rejects(drawFailure.convert(file()));
  assert.deepEqual(drawFailure.encodes, []);
  assertReleased(drawFailure);

  const encodeFailure = setup({encode() { throw new Error('encode failed'); }});
  await assert.rejects(encodeFailure.convert(file()));
  assertReleased(encodeFailure);
});

test('refuses null, empty, wrong-type, oversized and non-Blob output, then releases the canvas', async () => {
  for (const output of [null, new Blob([], {type: 'image/png'}), new Blob(['x'], {type: 'image/jpeg'}),
    new Blob([new Uint8Array(maxBytes + 1)], {type: 'image/png'}), {type: 'image/png', size: 3}]) {
    const ui = setup({encode: done => done(output)});
    await assert.rejects(ui.convert(file()));
    assertReleased(ui);
  }
  const limit = new Blob([new Uint8Array(maxBytes)], {type: 'image/png'});
  const ui = setup({encode: done => done(limit)});
  assert.equal(await ui.convert(file()), limit);
  assertReleased(ui);
});

test('one conversion holds the slot from file read through async encoding; a failure makes it reusable', async () => {
  let finishRead, finishDecode, finishEncode, startDecode, startEncode;
  const reading = new Promise(done => { finishRead = done; });
  const decoding = new Promise(done => { startDecode = done; });
  const encoding = new Promise(done => { startEncode = done; });
  const ui = setup({
    decode: () => finishDecode ? ui.bitmap : new Promise(done => { finishDecode = done; startDecode(); }),
    encode(done) { finishEncode = done; startEncode(); },
  });
  const pending = ui.convert(file({arrayBuffer: () => reading}));
  let competingReads = 0;
  const next = file({async arrayBuffer() { competingReads++; return jpeg.slice().buffer; }});
  await assert.rejects(ui.convert(next));
  assert.deepEqual(ui.calls, []);
  finishRead(jpeg.slice().buffer);
  await decoding;
  await assert.rejects(ui.convert(next));
  assert.deepEqual(ui.draws, []);
  finishDecode(ui.bitmap);
  await encoding;
  await assert.rejects(ui.convert(next));
  assert.equal(competingReads, 0);
  assert.equal(ui.calls.filter(call => call === 'decode').length, 1);
  assert.equal(ui.calls.filter(call => call === 'close').length, 1, 'bitmap is released while encoding');
  assert.equal(ui.canvas.width, 2048, 'canvas stays live until the encoder is done');
  finishEncode(null);
  await assert.rejects(pending);
  assertReleased(ui);

  ui.canvas.toBlob = done => done(png);
  assert.equal(await ui.convert(next), png);
  assert.equal(competingReads, 1);
  assert.equal(ui.calls.filter(call => call === 'close').length, 2);
  assert.equal(ui.canvas.width, 0);
  assert.equal(ui.canvas.height, 0);
});
