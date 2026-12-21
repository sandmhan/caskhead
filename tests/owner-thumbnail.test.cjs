'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const {readFileSync} = require('node:fs');
const source = readFileSync(require.resolve('../src/web/owner/photo.js'), 'utf8');

test('visible cards load verified photos in sequence, never draw another revision, and clear on departure', async () => {
  let visible, leave, active = 0, peak = 0;
  const observed = [], seen = [], draws = [];
  const cards = ['a', 'b', 'c'].map(bottle => {
    const canvas = {hidden: true, getContext: () => ({drawImage: () => draws.push(bottle)})};
    const card = {querySelector: selector => selector === '.shelf-photo' ? canvas : button};
    const button = {addEventListener() {}, dataset: {bottle, revision: '2'}, closest: () => card};
    return {button, canvas};
  });
  vm.runInNewContext(source, {
    document: {documentElement: {hasAttribute: () => false}, querySelector: () => ({value: 'test'}),
      querySelectorAll: () => cards.map(c => c.button)},
    window: {addEventListener(event, fn) { if (event === 'pagehide') leave = fn; }}, AbortController,
    IntersectionObserver: class {
      constructor(fn) { visible = fn; }
      observe(card) { observed.push(card); }
      unobserve() {} disconnect() {}
    },
    async fetch(path, options) {
      const bottle = options.headers['X-Caskhead-Bottle'];
      seen.push([path, bottle, options.headers['X-Caskhead-Csrf'], options.cache]);
      peak = Math.max(peak, ++active);
      // The third card scrolls out while the first request is in flight.
      if (bottle === 'a') visible([{target: observed[2], isIntersecting: false}]);
      await Promise.resolve();
      active--;
      return {status: 200, headers: {get: key => key === 'Content-Type' ? 'image/png' : bottle === 'b' ? '3' : '2'}, blob: async () => ({})};
    },
    createImageBitmap: async () => ({width: 640, height: 960, close() {}}),
  });
  assert.equal(observed.length, 3);
  assert.equal(seen.length, 0);
  visible(observed.map(target => ({target, isIntersecting: true})));
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(seen, ['a', 'b'].map(id => ['/owner/photo', id, 'test', 'no-store']));
  assert.equal(peak, 1);
  assert.deepEqual(draws, ['a']);
  assert.equal(cards[0].canvas.hidden, false);
  assert.equal(cards[0].canvas.height, 192);
  assert.equal(cards[1].canvas.hidden, true);
  visible([{target: observed[2], isIntersecting: true}]);
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(draws, ['a', 'c']);
  assert.equal(seen.length, 3);
  leave();
  assert.equal(cards[0].canvas.width, 0);
  assert.equal(cards[0].canvas.hidden, true);
});
