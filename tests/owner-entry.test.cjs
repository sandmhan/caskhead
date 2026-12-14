// Run with node --test tests/owner-entry.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');
const {runInNewContext} = require('node:vm');

const settle = () => new Promise(setImmediate);
const original = {
  purchases: '2', name: 'Sample <Rye>', brand: '  Sample & Co  ', kind: '', age_years: '0',
  abv_bp: '4525', batch: '', release_year: '2024', mash_bill: '', cask: '', notes: 'First\r\nSecond',
};
const revision = '9007199254740993';

function setup(mode) {
  const state = {focused: null, focusCalls: 0, requests: []};
  class Element extends EventTarget {
    attributes = new Map();
    children = [];
    hidden = false;
    disabled = false;
    textContent = '';
    constructor(id) { super(); this.id = id; }
    setAttribute(name, value) { this.attributes.set(name, value); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    hasAttribute(name) { return this.attributes.has(name); }
    removeAttribute(name) { this.attributes.delete(name); }
    append(...children) { this.children.push(...children); }
    replaceChildren(...children) { this.children = children; }
    focus() { state.focused = this; state.focusCalls++; }
    fire(type, target = this) {
      const event = new Event(type, {cancelable: true});
      if (target !== this) Object.defineProperty(event, 'target', {value: target});
      this.dispatchEvent(event);
      return event.defaultPrevented;
    }
  }
  const field = (id, name, label, required = false) => {
    const input = Object.assign(new Element(id), {name, labels: [{textContent: label}], required});
    let value = '';
    Object.defineProperties(input, {
      value: {
        get: () => value,
        // The shared editor puts text in textareas; browsers normalize CRLF there.
        set: text => { value = mode === 'shared' ? text.replace(/\r\n?/g, '\n') : text; },
      },
      validity: {get: () => ({valid: !required || value !== ''})},
    });
    return input;
  };
  const inputs = mode === 'shared'
    ? Object.keys(original).filter(id => id !== 'purchases').map(id => field(id, id, id, id === 'name'))
    : [
      ...(mode === 'new' ? [field('release-name', 'name', 'Release name', true), field('brand', 'brand', 'Brand')] : []),
      field('capacity', 'capacity_ml', 'Capacity in mL', true), field('location', 'location', 'Location'),
    ];
  const error = new Element(mode === 'shared' ? 'release-error' : 'error');
  const form = Object.assign(new Element(), {action: mode === 'shared' ? '/owner/release' : '/owner/new'});
  const fields = new Element();
  fields.hidden = fields.disabled = mode === 'shared';
  fields.querySelectorAll = () => inputs;
  fields.querySelector = selector => selector === 'input' ? inputs[0] : inputs.find(input => input.hasAttribute('aria-invalid'));
  form.querySelector = selector => selector === 'fieldset' ? fields : null;
  const review = new Element('review'), heading = new Element(), edit = new Element('edit'), save = new Element('save');
  review.hidden = true;
  review.querySelector = selector => selector === 'h2' ? heading : null;
  const values = Array.from({length: 4}, () => new Element());
  review.querySelectorAll = selector => selector === 'dd' ? values : [];
  const title = new Element();
  const nodes = Object.fromEntries([
    error, review, edit, save, ...inputs,
    ...['result', 'selected', 'selected-name', 'selected-brand', 'impact', 'confirm-impact', 'before', 'after'].map(id => new Element(id)),
  ].map(node => [node.id, node]));
  const content = {
    querySelector: selector => ({form, h1: title})[selector] ?? nodes[selector.slice(1)] ?? null,
  };
  const main = new Element();
  main.querySelector = selector => main.children[0]?.querySelector(selector) ?? null;
  const cardName = {textContent: original.name}, cardBrand = {textContent: original.brand};
  const button = Object.assign(new Element(), {
    dataset: {release: 'a'.repeat(32), shared: 'a'.repeat(32), revision},
    closest: () => ({querySelector: selector => selector === 'h2' ? cardName : cardBrand,
      querySelectorAll: () => [cardName, cardBrand]}),
  });
  const csrf = 'b'.repeat(64), draft = 'c'.repeat(mode === 'another' ? 32 : 64);
  const script = mode === 'shared' ? 'release.js' : 'entry.js';
  runInNewContext(readFileSync(join(__dirname, '../src/web/owner', script), 'utf8'), {
    document: {
      querySelector: selector => ({
        '#another': mode === 'another' ? {content} : null,
        '#release-editor': {content}, main, '[name=csrf]': {value: csrf},
      })[selector] ?? content.querySelector(selector),
      querySelectorAll: selector => selector === (mode === 'shared' ? 'button[data-shared]' : 'button[data-release]') ? [button] : [],
      createElement: () => new Element(),
    },
    FormData: function (submittedForm) {
      assert.equal(submittedForm, form);
      assert.equal(fields.disabled, false);
      return Object.entries({csrf, draft}).concat(inputs.map(input => [input.name, input.value]));
    },
    TextEncoder,
    location: {origin: 'http://localhost:8080'},
    fetch: async (url, options) => {
      state.requests.push({url, options});
      return options.method === 'POST' ? {type: 'opaqueredirect'} : {status: 200, json: async () => original};
    },
  }, {filename: script});
  if (mode !== 'new') button.fire('click');
  return {state, nodes, form, fields, review, heading, error, values, csrf, draft};
}

function exerciseError(ui, input, values, corrected, other) {
  const {state, form, fields, review, error, nodes} = ui;
  const requestCount = state.requests.length;
  const change = (field, value) => { field.value = value; form.fire('input', field); };
  input.value = values[0];
  assert.equal(form.fire('submit'), true, 'prevent native submit');
  assert.equal(state.focused, input);
  assert.equal(review.hidden, true);
  const [link] = error.children;
  assert.ok(link?.textContent);
  const message = link.textContent;
  const assertLinked = () => {
    assert.equal(error.children.length, 1, 'keep the error link while invalid');
    assert.equal(error.children[0], link, 'do not recreate the error link while typing');
    assert.equal(link.textContent, message);
    assert.equal(link.href, '#' + input.id);
    assert.equal(input.getAttribute('aria-invalid'), 'true');
    assert.equal(input.getAttribute('aria-describedby'), error.id);
  };
  assertLinked();
  other.focus();
  const beforeOther = state.focusCalls;
  change(other, other.value + ' updated');
  assertLinked();
  assert.equal(state.focusCalls, beforeOther);
  assert.equal(link.fire('click'), true, 'the error link does not navigate');
  assert.equal(state.focused, input);
  const beforeCorrection = state.focusCalls;
  for (const invalid of values.slice(1)) {
    change(input, invalid);
    assertLinked();
    assert.equal(input.value, invalid);
    assert.equal(state.focusCalls, beforeCorrection);
    assert.equal(review.hidden, true);
  }
  change(input, corrected);
  assert.equal(input.value, corrected);
  assert.deepEqual(error.children, []);
  assert.equal(input.getAttribute('aria-invalid'), null);
  assert.equal(input.getAttribute('aria-describedby'), null);
  assert.equal(state.focusCalls, beforeCorrection, 'input must not call focus');
  assert.equal(review.hidden, true, 'correction does not open review');
  assert.equal(fields.disabled || fields.hidden, false);
  nodes.save.fire('click');
  assert.equal(state.requests.length, requestCount, 'typing must not trigger a request or enable saving');
}

for (const mode of ['new', 'another']) {
  test(`Add ${mode}: capacity error stays linked until a valid whole mL value`, () => {
    const ui = setup(mode);
    const {state, nodes, form, review, heading, values, csrf, draft} = ui;
    if (mode === 'new') nodes['release-name'].value = original.name;
    else assert.equal(nodes['selected-name'].textContent, original.name);
    nodes.location.value = '  Shelf';
    exerciseError(ui, nodes.capacity, ['00', '000', '0', '', '4294967296'], '4294967295', nodes.location);
    assert.equal(form.fire('submit'), true);
    assert.equal(review.hidden, false);
    assert.equal(state.focused, heading);
    assert.deepEqual(values.map(value => value.textContent), [
      original.name, mode === 'new' ? 'Unknown' : original.brand, '4294967295 mL', '  Shelf updated',
    ]);
    assert.equal(state.requests.length, 0);
    nodes.save.fire('click');
    assert.equal(state.requests.length, 1);
    assert.equal(state.requests[0].options.method, 'POST');
    assert.deepEqual(JSON.parse(state.requests[0].options.body), {
      csrf, draft, confirm: true, capacity_ml: 4294967295, location: '  Shelf updated',
      ...(mode === 'new' ? {name: original.name, brand: ''} : {release: 'a'.repeat(32), revision}),
    });
  });
}

test('Add new: the required name stays linked through whitespace and over-limit UTF-8', () => {
  const ui = setup('new');
  ui.nodes.capacity.value = '700';
  exerciseError(ui, ui.nodes['release-name'], ['', '\u2003', 'é'.repeat(257)], 'é'.repeat(256), ui.nodes.brand);
});

test('Edit shared release: ABV stays linked through invalid input, then reviews and saves an exact decimal', async () => {
  const ui = setup('shared');
  const {state, nodes, form, review, heading, csrf} = ui;
  await settle();
  const descriptions = () => nodes.after.children.filter((_, index) => index % 2 === 1).map(node => node.textContent);
  assert.equal(state.requests.length, 1, 'initial release read only');
  assert.equal(nodes.abv_bp.value, '45.25');
  assert.equal(nodes.notes.value, 'First\nSecond');
  exerciseError(ui, nodes.abv_bp, ['00', '000', '100.01', '45.200'], '0', nodes.brand);
  assert.equal(form.fire('submit'), true);
  assert.equal(review.hidden, false);
  assert.equal(state.focused, heading);
  assert.ok(descriptions().includes('0.00'), 'zero ABV is not unknown');
  nodes.edit.fire('click');
  assert.equal(state.requests.length, 1, 'review and edit must not save');
  assert.equal(nodes.notes.value, 'First\nSecond');
  nodes.abv_bp.value = '2.30'; // 2.30 * 100 is not exactly 230 in JavaScript.
  form.fire('input', nodes.abv_bp);
  assert.equal(review.hidden, true);
  assert.equal(state.focused, nodes.name);
  assert.equal(form.fire('submit'), true);
  assert.ok(descriptions().includes('2.30'));
  assert.equal(state.requests.length, 1);
  nodes.save.fire('click');
  assert.equal(state.requests.length, 2);
  assert.equal(state.requests[1].options.method, 'POST');
  assert.deepEqual(JSON.parse(state.requests[1].options.body), {
    ...original, brand: original.brand + ' updated', abv_bp: '230', csrf, release: 'a'.repeat(32), revision, confirm: true,
  });
});
