const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');
const {runInNewContext} = require('node:vm');

const asset = name => readFileSync(join(__dirname, '../src/web', name), 'utf8');
const prefix = 'phone-entry-';
const fieldIds = ['name', 'brand', 'capacity', 'location'];
const controls = [
  'title', 'form', 'fields', 'error', 'error-link', 'result', 'review', 'review-title',
  ...fieldIds, ...fieldIds.map(field => `${field}-value`), 'edit', 'save',
];

function setup({random = bytes => bytes.set(Array.from(bytes, (_, i) => i + 0xc0))} = {}) {
  const state = {mounted: null, focused: null, randomCalls: 0};
  class Element extends EventTarget {
    attributes = new Map();
    disabled = false;
    hidden = false;
    value = '';
    textContent = '';

    constructor(id) {
      super();
      this.id = id;
    }
    setAttribute(name, value) { this.attributes.set(name, value); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    removeAttribute(name) { this.attributes.delete(name); }
    focus() { state.focused = this; }
    set innerHTML(_) { assert.fail('Use textContent for reviewed values'); }
    fire(type, target = this) {
      const event = new Event(type, {cancelable: true});
      if (target !== this) Object.defineProperty(event, 'target', {value: target});
      this.dispatchEvent(event);
      return event.defaultPrevented;
    }
  }

  const template = {
    content: {
      cloneNode(deep) {
        assert.equal(deep, true);
        const nodes = Object.fromEntries(controls.map(id => [id, new Element(prefix + id)]));
        nodes.review.hidden = true;
        nodes.form.reset = () => fieldIds.forEach(id => { nodes[id].value = ''; });
        return {
          firstElementChild: {
            nodes,
            querySelector(selector) {
              const node = Object.values(nodes).find(el => `#${el.id}` === selector);
              assert.ok(node, `Missing fixture control: ${selector}`);
              return node;
            },
            remove() { if (state.mounted === this) state.mounted = null; },
          },
        };
      },
    },
    after(entry) { state.mounted = entry; },
  };
  const mount = runInNewContext(`${asset('mobile-entry.js')}\nmountPhoneEntry`, {
    document: {
      getElementById(id) {
        if (id === 'mobile-entry') return template;
        if (id === 'phone-entry') return state.mounted;
        return null;
      },
    },
    TextEncoder,
    AbortController,
    crypto: {
      getRandomValues(bytes) {
        assert.equal(bytes.length, 32);
        state.randomCalls++;
        random(bytes);
        return bytes;
      },
    },
  });
  return {mount, state};
}

function fill(nodes, {name = 'Cask sample', brand = '', capacity = '750', location = ''} = {}) {
  for (const [id, value] of Object.entries({name, brand, capacity, location})) nodes[id].value = value;
}

function review(nodes) {
  assert.equal(nodes.form.fire('submit'), true, 'native form submission is cancelled');
  assert.equal(nodes.review.hidden, false);
}

function turn() {
  return new Promise(resolve => setImmediate(resolve));
}

test('HTML contains only an inert template with named controls and live feedback', () => {
  const html = asset('mobile-entry.html').trim();
  assert.match(html, /^<template id="mobile-entry">[\s\S]*<\/template>$/);
  assert.doesNotMatch(html, /<script\b|\s(?:src|action|on\w+)\s*=/i);
  for (const id of controls) assert.ok(html.includes(`id="${prefix}${id}"`), id);
  for (const id of fieldIds) assert.ok(html.includes(`for="${prefix}${id}"`), id);
  assert.match(html, /<input\b[^>]*id="phone-entry-name"[^>]*\brequired\b/);
  assert.match(html, /<input\b[^>]*id="phone-entry-capacity"[^>]*inputmode="numeric"[^>]*\brequired\b/);
  assert.match(html, /<section\b[^>]*id="phone-entry-review"[^>]*\bhidden\b/);
  assert.match(html, /id="phone-entry-error"[^>]*role="alert"/);
  assert.match(html, /id="phone-entry-result"[^>]*role="status"/);
});

test('review is editable, renders literal text and writes only on explicit Save', async () => {
  const {mount, state} = setup();
  assert.equal(state.mounted, null);
  assert.equal(state.randomCalls, 0);
  const payloads = [];
  let finish;
  const cleanup = mount(draft => {
    payloads.push(structuredClone(draft));
    return new Promise(resolve => { finish = resolve; });
  });
  const {nodes} = state.mounted;
  assert.equal(state.focused, nodes.title);
  assert.equal(nodes.review.hidden, true);
  nodes.save.fire('click');
  assert.equal(payloads.length, 0);

  fill(nodes, {name: '<img src=x onerror=alert(1)>', brand: '<b>Brand</b>', capacity: '4294967295'});
  review(nodes);
  assert.equal(state.focused, nodes['review-title']);
  assert.equal(nodes.fields.hidden, true);
  assert.equal(nodes['name-value'].textContent, nodes.name.value);
  assert.equal(nodes['brand-value'].textContent, nodes.brand.value);
  assert.equal(nodes['capacity-value'].textContent, '4294967295 mL');
  assert.equal(nodes['location-value'].textContent, 'Not specified');
  assert.equal(payloads.length, 0);
  nodes.edit.fire('click');
  assert.equal(state.focused, nodes.name);
  assert.equal(nodes.fields.hidden, false);
  assert.equal(nodes.name.value, '<img src=x onerror=alert(1)>');
  nodes.location.value = '<Shelf>';
  review(nodes);
  assert.equal(nodes['location-value'].textContent, '<Shelf>');
  nodes.name.value = 'Not the reviewed name';
  nodes.save.fire('click');
  nodes.save.fire('click');
  nodes.edit.fire('click');
  nodes.form.fire('submit');
  assert.equal(nodes.save.disabled, true);
  assert.equal(nodes.edit.disabled, true);
  assert.match(nodes.result.textContent, /saving/i);
  assert.deepEqual(payloads, [{
    draft: 'c0c1c2c3c4c546c788c9cacbcccdcecfd0d1d2d3d4d546d798d9dadbdcdddedf',
    confirm: true,
    name: '<img src=x onerror=alert(1)>',
    brand: '<b>Brand</b>',
    capacity_ml: 4294967295,
    location: '<Shelf>',
  }]);

  finish(201);
  await turn();
  assert.match(nodes.result.textContent, /bottle saved/i);
  assert.equal(state.focused, nodes.result);
  assert.equal(nodes.review.hidden, true);
  assert.equal(nodes.fields.hidden, false);
  assert.equal(nodes.name.value, '');
  nodes.save.fire('click');
  assert.equal(payloads.length, 1);
  cleanup();
});

test('a second bottle after success requires a new review and a fresh draft', async () => {
  let draw = 0;
  const {mount, state} = setup({random: bytes => bytes.fill(draw++)});
  const saved = [];
  const cleanup = mount(async payload => { saved.push(structuredClone(payload)); return 201; });
  const {nodes} = state.mounted;
  for (const name of ['First bottle', 'Second bottle']) {
    fill(nodes, {name, capacity: '1'});
    review(nodes);
    nodes.save.fire('click');
    await turn();
    assert.equal(nodes.review.hidden, true);
  }
  assert.deepEqual(saved, [
    {draft: '00000000000040008000000000000000'.repeat(2), confirm: true,
      name: 'First bottle', brand: '', capacity_ml: 1, location: ''},
    {draft: '01010101010141018101010101010101'.repeat(2), confirm: true,
      name: 'Second bottle', brand: '', capacity_ml: 1, location: ''},
  ]);
  cleanup();
});

test('validates required fields, UTF-8 limits and whole u32 capacity with linked errors', () => {
  const {mount, state} = setup();
  const cleanup = mount(() => assert.fail('review must not save'));
  const {nodes} = state.mounted;
  for (const [field, value] of [
    ['name', ''], ['name', '\u2003'], ['name', 'a'.repeat(513)], ['name', 'é'.repeat(257)],
    ['brand', '🍷'.repeat(129)], ['brand', ' '], ['location', 'é'.repeat(257)], ['location', 'a\0b'],
    ['capacity', ''], ['capacity', '0'], ['capacity', '4294967296'], ['capacity', '-1'],
    ['capacity', '1e3'], ['capacity', '1.5'], ['capacity', '01'],
  ]) {
    fill(nodes);
    const validValue = nodes[field].value;
    nodes[field].value = value;
    assert.equal(nodes.form.fire('submit'), true);
    assert.equal(nodes.review.hidden, true);
    assert.equal(nodes[field].getAttribute('aria-invalid'), 'true');
    assert.equal(nodes[field].getAttribute('aria-describedby'), nodes.error.id);
    assert.equal(nodes['error-link'].getAttribute('href'), `#${nodes[field].id}`);
    assert.notEqual(nodes['error-link'].textContent, '');
    assert.equal(state.focused, nodes[field]);
    const other = nodes[field === 'name' ? 'brand' : 'name'];
    other.focus();
    nodes.form.fire('input', other);
    assert.equal(nodes[field].getAttribute('aria-invalid'), 'true');
    assert.equal(nodes['error-link'].fire('click'), true);
    assert.equal(state.focused, nodes[field]);
    nodes[field].value = validValue;
    nodes.form.fire('input', nodes[field]);
    assert.equal(nodes[field].getAttribute('aria-invalid'), null);
    assert.equal(nodes[field].getAttribute('aria-describedby'), null);
  }
  assert.equal(state.randomCalls, 0);
  fill(nodes, {name: 'é'.repeat(256), brand: '🍷'.repeat(128), capacity: '1', location: 'a'.repeat(512)});
  review(nodes);
  assert.equal(nodes['capacity-value'].textContent, '1 mL');
  cleanup();
});

for (const [field, initial, stillInvalid, corrected] of [
  ['capacity', '00', '0', '1'],
  ['name', 'é'.repeat(258), 'é'.repeat(257), 'é'.repeat(256)],
]) {
  test(`a reported ${field} error stays linked until the input is valid`, () => {
    const {mount, state} = setup();
    let writes = 0;
    const cleanup = mount(() => { writes++; });
    const {nodes} = state.mounted;
    const input = nodes[field];
    const other = nodes[field === 'name' ? 'capacity' : 'name'];
    const link = nodes['error-link'];
    fill(nodes, {[field]: initial});
    assert.equal(nodes.form.fire('submit'), true);
    assert.equal(state.focused, input);
    const message = link.textContent;
    assert.notEqual(message, '');

    other.focus();
    other.value = '';
    nodes.form.fire('input', other);
    input.value = stillInvalid;
    nodes.form.fire('input', input);
    assert.equal(link.getAttribute('href'), `#${input.id}`);
    assert.equal(link.textContent, message);
    assert.equal(input.getAttribute('aria-invalid'), 'true');
    assert.equal(input.getAttribute('aria-describedby'), nodes.error.id);
    assert.equal(state.focused, other);
    assert.equal(link.fire('click'), true);
    assert.equal(state.focused, input);

    other.focus();
    input.value = corrected;
    nodes.form.fire('input', input);
    assert.equal(link.getAttribute('href'), null);
    assert.equal(link.textContent, '');
    assert.equal(input.getAttribute('aria-invalid'), null);
    assert.equal(input.getAttribute('aria-describedby'), null);
    assert.equal(other.getAttribute('aria-invalid'), null);
    assert.equal(state.focused, other);
    assert.equal(nodes.review.hidden, true);
    assert.equal(state.randomCalls, 0);
    assert.equal(writes, 0);
    cleanup();
  });
}

for (const [name, respond, message] of [
  ['403', async () => 403, /pair again/i],
  ['409', async () => 409, /check.*desktop/i],
  ['unexpected status', async () => 500, /not confirmed.*check.*desktop/i],
  ['lost response', async () => { throw new Error('offline'); }, /not confirmed.*check.*desktop/i],
]) {
  test(`${name} locks this save and gives recovery instructions`, async () => {
    const {mount, state} = setup();
    let writes = 0;
    const cleanup = mount(() => { writes++; return respond(); });
    const {nodes} = state.mounted;
    fill(nodes);
    review(nodes);
    nodes.save.fire('click');
    await turn();
    assert.match(nodes.result.textContent, message);
    assert.equal(nodes.review.hidden, false);
    assert.equal(nodes['name-value'].textContent, 'Cask sample');
    assert.equal(nodes.save.disabled, true);
    assert.equal(nodes.edit.disabled, true);
    nodes.edit.fire('click');
    nodes.form.fire('submit');
    nodes.save.fire('click');
    assert.equal(writes, 1);
    cleanup();
  });
}

test('cleanup detaches the form and ignores a stale completion after re-pairing', async () => {
  const {mount, state} = setup();
  let finish;
  const cleanup = mount(() => new Promise(resolve => { finish = resolve; }));
  const old = state.mounted.nodes;
  fill(old);
  review(old);
  old.save.fire('click');
  const pending = old.result.textContent;
  cleanup();
  assert.equal(state.mounted, null);
  const nextCleanup = mount(() => assert.fail('new form must not save'));
  const next = state.mounted.nodes;
  cleanup();
  assert.equal(state.mounted.nodes, next);
  finish(201);
  await turn();
  assert.equal(old.result.textContent, pending);
  assert.equal(next.result.textContent, '');
  assert.equal(state.focused, next.title);
  nextCleanup();
  assert.equal(next.form.fire('submit'), false, 'listeners were removed');
});

test('without secure randomness the form cannot reach Save', () => {
  const {mount, state} = setup({random() { throw new Error('entropy unavailable'); }});
  const cleanup = mount(() => assert.fail('no draft to save'));
  const {nodes} = state.mounted;
  fill(nodes);
  nodes.form.fire('submit');
  assert.equal(nodes.review.hidden, true);
  assert.match(nodes.result.textContent, /nothing was sent/i);
  nodes.save.fire('click');
  cleanup();
});
