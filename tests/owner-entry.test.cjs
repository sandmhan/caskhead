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
const saved = {type: 'opaqueredirect', status: 0};

function setup(mode, post = () => saved) {
  const state = {focused: null, focusCalls: 0, requests: [], navigation: []};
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
    ...(mode === 'shared' ? [] : [new Element('save-next')]),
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
  const window = new Element();
  runInNewContext(readFileSync(join(__dirname, '../src/web/owner', script), 'utf8'), {
    window,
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
    location: {
      origin: 'http://localhost:8080',
      replace: path => state.navigation.push(['replace', path]),
      assign: path => state.navigation.push(['assign', path]),
      set href(path) { state.navigation.push(['href', path]); },
      reload: () => state.navigation.push(['reload']),
    },
    fetch: async (url, options) => {
      state.requests.push({url, options});
      return options.method === 'POST' ? post() : {status: 200, json: async () => original};
    },
  }, {filename: script});
  if (mode !== 'new') button.fire('click');
  return {state, nodes, form, fields, review, heading, error, values, csrf, draft, window};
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

function fillBottle(ui) {
  const {nodes} = ui;
  if (nodes['release-name']) {
    nodes['release-name'].value = original.name;
    nodes.brand.value = original.brand;
  }
  nodes.capacity.value = '700';
  nodes.location.value = 'Shelf A';
}

function assertReviewedPost(ui, index, location) {
  const {url, options} = ui.state.requests[index];
  assert.equal(url, '/owner/new');
  assert.equal(options.method, 'POST');
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.redirect, 'manual');
  assert.equal(options.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(options.body), {
    csrf: ui.csrf, draft: ui.draft, confirm: true, capacity_ml: 700, location,
    ...(ui.nodes['release-name'] ? {name: original.name, brand: original.brand} : {release: 'a'.repeat(32), revision}),
  });
}

function assertSaveLocked({state, nodes, form, fields, review}, requestCount) {
  const wasHidden = review.hidden;
  for (const id of ['edit', 'save', 'save-next']) {
    assert.equal(nodes[id].disabled, true, `${id} stays disabled`);
  }
  // Dispatch even on disabled controls to model a queued event racing the save.
  nodes.edit.fire('click');
  nodes['save-next'].fire('click');
  nodes.save.fire('click');
  assert.equal(form.fire('submit'), true);
  assert.equal(fields.disabled, true, 'a late Edit must not unlock the fields');
  assert.equal(review.hidden, wasHidden);
  assert.equal(state.requests.length, requestCount, 'no duplicate request');
}

for (const mode of ['new', 'another']) {
  for (const [action, id] of [['Save and add next', 'save-next'], ['Save bottle', 'save']]) {
    test(`Add ${mode}: ${action} sends one reviewed POST and locks all actions`, async () => {
      let respond;
      const pending = new Promise(resolve => { respond = resolve; });
      const ui = setup(mode, () => pending);
      const {state, nodes, form, heading, review} = ui;
      fillBottle(ui);
      nodes['save-next'].fire('click');
      nodes.save.fire('click');
      assert.equal(state.requests.length, 0, 'hidden review actions must not write');
      assert.equal(form.fire('submit'), true);
      assert.equal(review.hidden, false);
      assert.equal(state.focused, heading);
      assert.deepEqual(ui.values.map(value => value.textContent), [original.name, original.brand, '700 mL', 'Shelf A']);
      assert.equal(state.requests.length, 0, 'review alone must not write');
      assert.deepEqual(state.navigation, []);

      nodes.location.value = 'Unreviewed';
      nodes[id].fire('click');
      assert.equal(state.requests.length, 1, 'one explicit confirmation writes');
      assertReviewedPost(ui, 0, 'Shelf A');
      assertSaveLocked(ui, 1);
      await settle();
      assert.equal(state.requests.length, 1, 'no delayed duplicate while the response is pending');
      assert.deepEqual(state.navigation, [], 'nothing navigates while the response is pending');

      respond(saved);
      await settle();
      assertSaveLocked(ui, 1);
      await settle();
      assert.equal(state.requests.length, 1, 'no delayed duplicate after success');
      assert.deepEqual(state.navigation, id === 'save-next' ? [['replace', '/owner/new']] : []);
      if (id === 'save') assert.equal(state.focused, nodes.result);
    });
  }

  test(`Add ${mode}: leaving during Save and add next suppresses late navigation and focus`, async () => {
    let respond;
    const pending = new Promise(resolve => { respond = resolve; });
    const ui = setup(mode, () => pending);
    const {state, nodes, form, window} = ui;
    fillBottle(ui);
    form.fire('submit');
    nodes['save-next'].fire('click');
    assert.equal(state.requests.length, 1);
    window.fire('pagehide');
    const focusCalls = state.focusCalls;
    respond(saved);
    await settle();
    assert.deepEqual(state.navigation, []);
    assert.equal(state.focusCalls, focusCalls);
    assert.equal(state.requests.length, 1);
  });

  test(`Add ${mode}: 422 does not navigate and an edited review can be confirmed again`, async () => {
    const responses = [{type: 'basic', status: 422}, saved];
    const ui = setup(mode, () => responses.shift());
    const {state, nodes, form, fields, review} = ui;
    fillBottle(ui);
    form.fire('submit');
    nodes['save-next'].fire('click');
    await settle();
    assert.equal(state.requests.length, 1, '422 must not silently retry');
    assertReviewedPost(ui, 0, 'Shelf A');
    assert.deepEqual(state.navigation, []);
    assert.equal(state.focused, nodes.result);
    for (const id of ['edit', 'save', 'save-next']) assert.equal(nodes[id].disabled, false, `${id} can be used again`);

    nodes.edit.fire('click');
    assert.equal(review.hidden, true);
    assert.equal(fields.disabled, false);
    nodes.location.value = 'Shelf B';
    form.fire('input', nodes.location);
    nodes['save-next'].fire('click');
    assert.equal(state.requests.length, 1, 'editing does not authorize a retry');
    form.fire('submit');
    assert.equal(ui.values[3].textContent, 'Shelf B');
    assert.equal(state.requests.length, 1, 'a new review still needs explicit confirmation');
    assert.deepEqual(state.navigation, []);
    nodes['save-next'].fire('click');
    await settle();
    assert.equal(state.requests.length, 2);
    assertReviewedPost(ui, 1, 'Shelf B');
    assert.deepEqual(state.navigation, [['replace', '/owner/new']]);
  });

  for (const [failure, post] of [
    ['a readable 200', () => ({type: 'basic', status: 200, ok: true, redirected: true})],
    ['session expiry', () => ({type: 'basic', status: 401})],
    ['a missing release', () => ({type: 'basic', status: 404})],
    ['a conflict', () => ({type: 'basic', status: 409})],
    ['a server error', () => ({type: 'basic', status: 500})],
    ['a lost response', () => { throw new Error('network failed'); }],
  ]) {
    test(`Add ${mode}: Save and add next neither navigates nor retries after ${failure}`, async () => {
      const ui = setup(mode, post);
      const {state, nodes, form} = ui;
      fillBottle(ui);
      form.fire('submit');
      nodes['save-next'].fire('click');
      assert.equal(state.requests.length, 1);
      await settle();
      assert.equal(state.focused, nodes.result);
      assertSaveLocked(ui, 1);
      await settle();
      assert.equal(state.requests.length, 1, 'no delayed duplicate after failure');
      assert.deepEqual(state.navigation, []);
    });
  }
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
