const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {runInNewContext} = require('node:vm');

const read = file => readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
const full = '000000000000000000000000000000c9';

function clipboardPage(clipboard, id = full, focused = false) {
  let click, selected;
  const status = {textContent: ''};
  const textNode = {textContent: `Bottle ID: ${id}`};
  const disclosure = {
    open: true, isConnected: true,
    querySelector: selector => ({'[data-bottle-id-status]': status, 'p.bottle-id': {firstChild: textNode}})[selector],
  };
  const button = {
    hidden: true,
    dataset: {copyBottleId: id},
    closest: selector => selector === '.bottle-id-reference' ? disclosure : null,
    addEventListener(type, handler) {
      assert.equal(type, 'click');
      click = handler;
    },
  };
  runInNewContext(read('bottle-id.js'), {
    navigator: {clipboard},
    document: {
      activeElement: focused ? button : null,
      querySelectorAll: selector => selector === 'button[data-copy-bottle-id]' ? [button] : [],
      createRange: () => ({
        setStart(node, offset) { assert.equal(node, textNode); this.start = offset; },
        setEnd(node, offset) { assert.equal(node, textNode); this.end = offset; },
      }),
      getSelection: () => ({
        removeAllRanges() { selected = undefined; },
        addRange(range) { selected = textNode.textContent.slice(range.start, range.end); },
      }),
    },
  });
  assert.equal(button.hidden, id !== full, 'only a full ID enables the copy action');
  return {click, status, selected: () => selected};
}

test('copy writes the exact 32-character bottle ID, never the visible suffix', async () => {
  const written = [];
  const ui = clipboardPage({writeText: async value => written.push(value)});
  await ui.click();
  assert.deepEqual(written, [full]);
  assert.match(ui.status.textContent, /copied/i);
});

test('missing or denied clipboard access points users to manual copy', async () => {
  for (const clipboard of [undefined, {writeText: async () => { throw new Error('denied'); }}]) {
    const ui = clipboardPage(clipboard);
    await ui.click();
    assert.match(ui.status.textContent, /select.*full Bottle ID.*copy/i);
  }
});

test('clipboard denial selects only the full ID for a focused keyboard user', async () => {
  const focused = clipboardPage(undefined, full, true);
  await focused.click();
  assert.equal(focused.selected(), full);
  assert.match(focused.status.textContent, /selected.*copy/i);
  const unfocused = clipboardPage(undefined);
  await unfocused.click();
  assert.equal(unfocused.selected(), undefined);
});

test('unexpected display text is never written to the clipboard', () => {
  const written = [];
  const ui = clipboardPage({writeText: async value => written.push(value)}, '…0000c9');
  assert.equal(ui.click, undefined);
  assert.deepEqual(written, []);
});
