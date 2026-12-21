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
const releaseId = 'a'.repeat(32);
const matchingReleaseId = '0123456789abcdef'.repeat(2);
const newReleaseId = '1023456789ab4defa123456789abcdef';
const proposedBottleId = '0f1e2d3c4b5a497897a6b5c4d3e2f101';
const sourceBottleIds = ['1'.repeat(32), '2'.repeat(32)];
const sourcePurchase = bottle => ['Opened · 500 of 700 mL remaining', `Bottle ID: ${bottle}`, 'Location:  Rack <A>\nShelf  B '];
const releaseIdentity = (identity, id) => [identity.name, identity.brand, `Release ID: ${id}`];
const saved = {type: 'opaqueredirect', status: 0};
const nativeRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
const nativeDataset = {nativeDesktop: '', nativeRecovery};
const browserRecovery = 'Session expired. Restart Caskhead to sign in.';
const nativeUnconfirmed = 'Save not confirmed. See the review for the proposed Bottle ID. Do not resubmit.';

function setup(mode, post = () => saved, cardIdentity = original, cardIndex = 0,
    get = () => ({status: 200, json: async () => original}), dataset = {}, draftOverride, labelScan) {
  const state = {focused: null, pageFocused: true, focusCalls: 0, scrolls: [], interactions: [], formDataCalls: 0, requests: [], navigation: []};
  const frames = [], tabScrolls = [];
  let scrollTop = 0;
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
    append(...children) {
      for (const child of children) child.parentElement = this;
      this.children.push(...children);
    }
    replaceChildren(...children) {
      for (const child of this.children) child.parentElement = null;
      this.children = [];
      this.append(...children);
    }
    contains(target) {
      for (let current = target; current; current = current.parentElement) {
        if (current === this) return true;
      }
      return false;
    }
    getBoundingClientRect() {
      const top = (this.top ?? 50) - scrollTop, height = this.height ?? 46.5;
      return {top, bottom: top + height, height};
    }
    after(node) {
      const siblings = this.parentElement.children;
      const previous = node.parentElement.children;
      const index = previous.indexOf(node);
      assert.notEqual(index, -1, 'move the existing alert');
      previous.splice(index, 1);
      siblings.splice(siblings.indexOf(this) + 1, 0, node);
      node.parentElement = this.parentElement;
    }
    nativeFocus() {
      if (state.focused === this) return;
      state.focused = this;
      document.fire('focusin', this);
    }
    focus(options) {
      state.focusCalls++;
      state.interactions.push(['focus', this, {...options}]);
      this.nativeFocus();
    }
    scrollIntoView(options) {
      state.scrolls.push([this, {...options}]);
      state.interactions.push(['scroll', this, {...options}]);
    }
    fire(type, target = this) {
      const event = new Event(type, {cancelable: true});
      if (target !== this) Object.defineProperty(event, 'target', {value: target});
      this.dispatchEvent(event);
      return event.defaultPrevented;
    }
  }
  const field = (id, name, label, required = false, tag = mode === 'shared' ? 'textarea' : 'input') => {
    const input = Object.assign(new Element(id), {tag, name, labels: [{textContent: label}], required});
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
      field('capacity', 'capacity_ml', 'Capacity in mL', true),
      field('entry-date', 'purchase_date', 'Purchase date'), field('entry-amount', 'cost_minor', 'Purchase price (optional)'),
      field('entry-currency', 'currency', 'Currency', false, 'select'), field('location', 'location', 'Location'),
    ];
  const hints = {'entry-date': 'entry-date-hint', 'entry-amount': 'entry-amount-hint'};
  for (const input of inputs) {
    if (hints[input.id]) input.setAttribute('aria-describedby', hints[input.id]);
  }
  const error = new Element(mode === 'shared' ? 'release-error' : 'error');
  const form = Object.assign(new Element(), {dataset: {}, action: mode === 'shared' ? '/owner/release' : '/owner/new'});
  const fields = new Element();
  const purchase = new Element();
  if (mode === 'shared') {
    form.append(error, fields);
    fields.append(...inputs);
  } else {
    const mainContent = new Element();
    mainContent.append(form, error);
    form.append(fields);
    // The entry templates put every control from purchase date onward in a
    // nested fieldset. Exercise moving the same alert across both groups.
    for (const input of inputs) {
      if (input.id === 'entry-date') fields.append(purchase);
      const group = purchase.parentElement ? purchase : fields;
      group.append(input);
      if (hints[input.id]) group.append(new Element(hints[input.id]));
    }
  }
  fields.hidden = fields.disabled = mode === 'shared';
  form.isConnected = fields.isConnected = mode === 'new';
  fields.querySelectorAll = selector => inputs.filter(input => selector.split(', ').includes(input.tag));
  fields.querySelector = selector => selector === 'input' ? inputs[0] : inputs.find(input => input.hasAttribute('aria-invalid'));
  form.querySelector = selector => selector === 'fieldset' ? fields : null;
  const review = new Element('review'), heading = new Element(), edit = new Element('edit'), save = new Element('save');
  review.hidden = true;
  const readback = new Element('entry-readback'), readbackId = new Element('entry-readback-id');
  readback.hidden = true;
  readback.append(readbackId);
  if (mode !== 'shared') review.append(readback);
  review.querySelector = selector => selector === 'h2' ? heading : null;
  const values = Array.from({length: mode === 'another' ? 7 : mode === 'new' ? 6 : 4}, () => new Element());
  review.querySelectorAll = selector => selector === 'dd' ? values : [];
  const title = new Element();
  const nodes = Object.fromEntries([
    error, review, edit, save, ...inputs,
    ...(mode === 'shared' ? [] : [new Element('save-next'), readback, readbackId]),
    ...(mode === 'another' ? [new Element('selected-release-id')] : []),
    ...(mode === 'shared' ? [new Element('release-reference'),
      Object.assign(new Element('before-title'), {textContent: 'Current'}),
      Object.assign(new Element('after-title'), {textContent: 'Proposed'}),
    ] : []),
    ...['result', 'selected', 'selected-name', 'selected-brand', 'impact', 'confirm-impact', 'before', 'after'].map(id => new Element(id)),
  ].map(node => [node.id, node]));
  if (labelScan) {
    for (const id of ['panel', 'file', 'read', 'clear', 'status', 'results', 'text', 'options', 'photo', 'canvas', 'attach', 'photo-review']) {
      nodes[`label-${id}`] = new Element(`label-${id}`);
    }
    nodes['label-canvas'].getContext = () => ({drawImage() { state.thumbnailDrawn = true; }});
    nodes['label-photo'].hidden = true;
    form.querySelector = selector => selector === 'fieldset' ? fields : {value: csrf};
  }
  const content = {
    querySelector: selector => ({form, h1: title})[selector] ?? nodes[selector.slice(1)] ?? null,
  };
  const main = new Element();
  main.replaceChildren = fragment => {
    main.children = [fragment];
    form.isConnected = fields.isConnected = true;
  };
  main.querySelector = selector => main.children[0]?.querySelector(selector) ?? null;
  const disclosure = Object.assign(new Element(), {open: false});
  const summary = Object.assign(new Element(), {textContent: 'Source purchase'});
  if (mode === 'shared') disclosure.append(summary, nodes['release-reference']);
  const buttons = [releaseId, matchingReleaseId].map((id, index) => {
    const identity = releaseIdentity(cardIdentity, id).map(textContent => ({textContent}));
    const source = sourcePurchase(sourceBottleIds[index]).map(textContent => ({textContent}));
    const card = {
      querySelector: selector => selector === 'h2' ? identity[0] : identity[1],
      querySelectorAll: selector => ({
        '[id^="release-"] > h2, [id^="release-"] > p': identity,
        '[id^="details-"] > p': source,
        'h2, p': [...identity, ...source, {textContent: 'Other card text'}],
      })[selector] ?? [],
    };
    return Object.assign(new Element(), {dataset: {release: id, shared: id, revision}, closest: () => card});
  });
  const csrf = 'b'.repeat(64);
  const draft = draftOverride ?? (mode === 'another' ? proposedBottleId : newReleaseId + proposedBottleId);
  const script = mode === 'shared' ? 'release.js' : 'entry.js';
  const window = new Element();
  const returnLink = new Element();
  nodes.result.nextElementSibling = returnLink;
  if (mode === 'shared') nodes.result.textContent = 'Loading release…';
  nodes.result.isConnected = returnLink.isConnected = true;
  // history.js clears the document on pagehide.
  window.addEventListener('pagehide', () => {
    form.isConnected = nodes.result.isConnected = returnLink.isConnected = false;
  });
  const document = new Element();
  Object.defineProperty(document, 'activeElement', {get: () => state.focused});
  Object.assign(document, {
    hasFocus: () => state.pageFocused,
    visibilityState: 'visible',
    documentElement: {clientHeight: 360, dataset, hasAttribute: name => name === 'data-native-desktop' && 'nativeDesktop' in dataset},
    querySelector: selector => ({
      '#another': mode === 'another' ? {content} : null,
      '#release-editor': {content}, main, '[name=csrf]': {value: csrf},
    })[selector] ?? content.querySelector(selector),
    querySelectorAll: selector => selector === (mode === 'shared' ? 'button[data-shared]' : 'button[data-release]') ? buttons : [],
    createElement: () => new Element(),
  });
  window.scrollBy = ({top, behavior}) => {
    tabScrolls.push({top, behavior});
    scrollTop += top;
  };
  const priceSource = mode === 'shared' ? '' : readFileSync(join(__dirname, '../src/web/price.js'), 'utf8') + '\n';
  const labelSource = typeof labelScan === 'function' ? readFileSync(join(__dirname, '../src/web/label-review.js'), 'utf8') + '\n' : '';
  runInNewContext(priceSource + labelSource + readFileSync(join(__dirname, '../src/web/owner', script), 'utf8'), {
    window, document,
    requestAnimationFrame: callback => frames.push(callback),
    getComputedStyle: target => ({outlineStyle: 'solid', outlineWidth: '3px', outlineOffset: target.outlineOffset ?? '4px'}),
    FormData: function (submittedForm) {
      assert.equal(submittedForm, form);
      assert.equal(fields.disabled, false);
      state.formDataCalls++;
      // Model FormData's USVString conversion, which replaces lone surrogates.
      const data = new FormData();
      for (const [name, value] of Object.entries({csrf, draft})) data.append(name, value);
      for (const input of inputs) data.append(input.name, input.value);
      return data;
    },
    TextEncoder, AbortController, Blob,
    createImageBitmap: async () => ({width: 1, height: 1, close() {}}),
    location: {
      origin: 'http://localhost:8080',
      replace: path => {
        state.draftStateAtReplace = form.dataset.draftState;
        state.navigation.push(['replace', path]);
        if (state.blockNavigation) throw new Error('Navigation unavailable');
      },
      assign: path => state.navigation.push(['assign', path]),
      set href(path) { state.navigation.push(['href', path]); },
      reload: () => state.navigation.push(['reload']),
    },
    fetch: async (url, options) => {
      state.requests.push({url, options});
      if (url === '/owner/new/ocr') return labelScan();
      return options.method === 'POST' ? post() : get();
    },
  }, {filename: script});
  if (mode !== 'new') buttons[cardIndex].fire('click');
  return {
    state, nodes, form, fields, purchase, review, heading, title, error, values, csrf, draft, window, returnLink,
    document, tabScrolls, disclosure, summary,
    tab(target, options) {
      const event = Object.assign(new Event('keydown', {cancelable: true}), {key: 'Tab'}, options);
      document.dispatchEvent(event);
      if (!event.defaultPrevented) target?.nativeFocus();
      return event.defaultPrevented;
    },
    nativeScrollTo: top => { scrollTop = top; },
    paint: () => { for (const frame of frames.splice(0)) frame(); },
  };
}

test('a missing optional label script leaves manual review and explicit save working', async () => {
  const {nodes, form, state} = setup('new', undefined, undefined, undefined, undefined, nativeDataset, undefined, 'missing');
  assert.equal(nodes['label-panel'].hidden, true);
  nodes['release-name'].value = 'Manual Rye';
  nodes.capacity.value = '750';
  form.fire('submit');
  assert.equal(state.requests.length, 0);
  nodes.save.fire('click');
  await settle();
  assert.deepEqual(state.requests.map(({url}) => url), ['/owner/new']);
  const payload = JSON.parse(state.requests[0].options.body);
  assert.equal(payload.name, 'Manual Rye');
  assert.equal(payload.thumbnail_png, undefined);
});

test('native label scan never saves until confirmation and keeps the reviewed photo opt-in', async () => {
  const thumbnail = '89504e470d0a1a0a0000000d49484452000000010000000108000000003a7e9b550000000a49444154789c6360020000040003726e2c180000000049454e44ae426082';
  for (const attach of [false, true]) {
    const labelScan = () => ({status: 200, json: async () => ({
      text: 'North Oak\nCoastal Reserve\n0.75 L',
      names: [{value: 'Coastal Reserve', source: 'Coastal Reserve'}],
      brands: [{value: 'North Oak', source: 'North Oak'}],
      volume_ml: [{value: 750, source: '0.75 L'}], thumbnail_png: thumbnail,
    })});
    const {nodes, form, state, csrf} = setup('new', undefined, undefined, undefined, undefined, nativeDataset, undefined, labelScan);
    nodes['label-file'].files = [new Blob([Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10)], {type: 'image/png'})];
    nodes['label-file'].fire('change');
    assert.equal(state.requests.length, 0);
    nodes['label-read'].fire('click');
    await settle();
    assert.equal(state.thumbnailDrawn, true);
    assert.equal(nodes['label-attach'].checked, false);
    assert.deepEqual(state.requests.map(({url}) => url), ['/owner/new/ocr']);
    for (const row of nodes['label-options'].children) row.children[0].fire('click');
    assert.deepEqual([nodes['release-name'].value, nodes.brand.value, nodes.capacity.value], ['Coastal Reserve', 'North Oak', '750']);
    nodes.brand.value = 'Edited Oak';
    nodes['label-attach'].checked = attach;
    form.fire('submit');
    assert.equal(state.requests.length, 1);
    nodes.save.fire('click');
    await settle();
    assert.equal(state.requests.length, 2);
    const {url, options} = state.requests[1];
    const payload = JSON.parse(options.body);
    assert.equal(payload.brand, 'Edited Oak');
    assert.equal(payload.thumbnail_png, attach ? thumbnail : undefined);
    assert.equal(url, attach ? '/owner/new/label' : '/owner/new');
    assert.equal(options.headers['X-Caskhead-Csrf'], attach ? csrf : undefined);
  }
});

function exerciseError(ui, input, values, corrected, other) {
  const {state, form, fields, review, error, nodes} = ui;
  const {formDataCalls} = state;
  const requestCount = state.requests.length;
  const hint = input.getAttribute('aria-describedby');
  const change = (field, value) => { field.value = value; form.fire('input', field); };
  input.value = values[0];
  assert.equal(form.fire('submit'), true, 'prevent native submit');
  assert.equal(state.formDataCalls, formDataCalls, 'reject invalid input before FormData');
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
    assert.deepEqual(input.getAttribute('aria-describedby').split(/\s+/).sort(), [error.id, hint].filter(Boolean).sort());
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
  assert.equal(input.getAttribute('aria-describedby'), hint);
  assert.equal(state.focusCalls, beforeCorrection, 'input must not call focus');
  assert.equal(review.hidden, true, 'correction does not open review');
  assert.equal(fields.disabled || fields.hidden, false);
  nodes.save.fire('click');
  assert.equal(state.requests.length, requestCount, 'typing must not trigger a request or enable saving');
  assert.equal(state.formDataCalls, formDataCalls, 'correction must not serialize the draft');
  return message;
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
      original.name, mode === 'new' ? 'Unknown' : original.brand, ...(mode === 'another' ? [releaseId] : []),
      '4294967295 mL', 'Unknown', 'Unknown', '  Shelf updated',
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
  nodes['entry-date'].value = '2024-02-29';
  nodes['entry-amount'].value = '0';
  nodes['entry-currency'].value = 'JPY';
}

for (const mode of ['new', 'another']) {
  for (const [event, id, value] of [['input', 'capacity', '0'], ['change', 'entry-currency', 'JPY']]) {
    test(`Add ${mode}: the first ${event} marks the editable draft dirty`, () => {
      const {state, form, nodes, review} = setup(mode);
      assert.equal(form.dataset.draftState, undefined, 'opening the form is not an edit');
      nodes[id].value = value;
      const focusCalls = state.focusCalls;
      form.fire(event, nodes[id]);
      assert.equal(form.dataset.draftState, 'dirty', 'even invalid or incomplete input must be guarded');
      assert.equal(state.focusCalls, focusCalls);
      assert.equal(review.hidden, true);
      assert.deepEqual(state.requests, []);
    });
  }

  test(`Add ${mode}: Tab and Shift+Tab keep the draft controls and their full outlines visible`, () => {
    const ui = setup(mode);
    const {state, nodes, form, review, values, tabScrolls} = ui;
    fillBottle(ui);
    const [first, next] = mode === 'new' ? [nodes['release-name'], nodes.brand] : [nodes.capacity, nodes['entry-date']];
    // 640×720 at 200%: the 654–747 device-pixel box spans 327–373.5 CSS px.
    next.top = 427;
    first.nativeFocus();
    const focusCalls = state.focusCalls;
    assert.equal(ui.tab(next), false, 'do not cancel the native Tab');
    ui.nativeScrollTo(100);
    assert.equal(next.getBoundingClientRect().bottom, 373.5);
    assert.deepEqual(tabScrolls, [], 'let native focus scrolling settle before measuring');
    ui.paint();
    assert.equal(state.focused, next);
    assert.ok(next.getBoundingClientRect().bottom + 7 <= 360, 'the bottom outline fits');
    assert.ok(next.getBoundingClientRect().top >= 7, 'the top outline fits too');

    first.top = 103;
    assert.equal(ui.tab(first, {key: 'Unidentified', code: 'Tab', shiftKey: true}), false);
    ui.nativeScrollTo(100); // The field itself fits, but its top outline is clipped.
    ui.paint();
    assert.equal(state.focused, first);
    assert.ok(first.getBoundingClientRect().top >= 7, 'the reverse Tab reveals the top outline');
    assert.equal(tabScrolls.length, 2);
    assert.equal(state.focusCalls, focusCalls, 'correction never calls focus');
    assert.equal(state.formDataCalls, 0, 'tabbing does not serialize the draft');
    assert.equal(review.hidden, true);
    form.fire('submit');
    assert.deepEqual(values.map(value => value.textContent), [
      original.name, original.brand, ...(mode === 'another' ? [releaseId] : []),
      '700 mL', '2024-02-29', '0 JPY (minor units)', 'Shelf A',
    ]);
    assert.deepEqual(state.requests, [], 'tabbing and review make no requests');
    assert.deepEqual(state.navigation, []);
  });
}

test('Add bottle: only the live draft Tab destination may get a corrective scroll', () => {
  for (const [scenario, interrupt] of [
    ['window loses focus', ui => { ui.state.pageFocused = false; }],
    ['tab becomes hidden', ui => { ui.document.visibilityState = 'hidden'; }],
    ['page is discarded', ui => ui.window.fire('pagehide')],
    ['pagehide then restore', ui => {
      ui.window.fire('pagehide');
      ui.window.dispatchEvent(Object.assign(new Event('pageshow'), {persisted: true}));
    }],
    ['draft detaches', ui => { ui.fields.isConnected = false; }],
    ['destination detaches', ui => ui.fields.replaceChildren()],
    ['draft becomes hidden', ui => { ui.fields.hidden = true; }],
    ['draft becomes disabled', ui => { ui.fields.disabled = true; }],
    ['focus moves away and back', (ui, target) => { ui.returnLink.focus(); target.focus(); }],
    ['owner uses pointer', ui => ui.document.fire('pointerdown')],
    ['owner scrolls manually', ui => ui.document.fire('wheel')],
    ['owner presses PageDown', ui => {
      ui.document.dispatchEvent(Object.assign(new Event('keydown'), {key: 'PageDown'}));
    }],
    ['window blur then refocus', ui => ui.window.fire('blur')],
    ['visibility changes before painting', ui => ui.document.fire('visibilitychange')],
  ]) {
    const ui = setup('new');
    const {brand} = ui.nodes;
    brand.top = 327;
    ui.nodes['release-name'].nativeFocus();
    ui.tab(brand);
    interrupt(ui, brand);
    ui.paint();
    assert.deepEqual(ui.tabScrolls, [], scenario);
  }
});

test('Add bottle: ordinary focus, modified or canceled Tab, and visible or oversized destinations are left alone', () => {
  const ui = setup('new');
  const first = ui.nodes['release-name'], {brand} = ui.nodes;
  brand.top = ui.returnLink.top = 327;
  first.nativeFocus();
  ui.tab(); // Tab without a focus transition expires by the next frame.
  ui.paint();
  brand.focus();
  ui.paint();
  for (const modifier of ['ctrlKey', 'metaKey', 'altKey']) {
    first.nativeFocus();
    ui.tab(brand, {[modifier]: true});
    ui.paint();
  }
  first.nativeFocus();
  ui.document.addEventListener('keydown', event => {
    brand.focus();
    event.preventDefault();
  }, {once: true});
  assert.equal(ui.tab(brand), true);
  ui.paint();
  ui.tab(ui.returnLink);
  ui.paint();
  ui.tab(first); // Already visible.
  ui.paint();
  brand.top = 4;
  brand.height = 350; // The field fits, but its full outline cannot fit.
  ui.tab(brand);
  ui.paint();
  assert.deepEqual(ui.tabScrolls, []);
});

test('Add bottle: rapid Tab navigation only reveals the final draft control', () => {
  const ui = setup('new');
  const {brand, capacity} = ui.nodes;
  brand.top = 327;
  capacity.top = 410;
  ui.nodes['release-name'].nativeFocus();
  ui.tab(brand);
  ui.tab(capacity);
  ui.paint();
  assert.equal(ui.state.focused, capacity);
  assert.ok(capacity.getBoundingClientRect().bottom + 7 <= 360);
  assert.equal(ui.tabScrolls.length, 1);
});

test('Add bottle: Tab reveals the warning link without changing its correction behavior', () => {
  const ui = setup('new');
  fillBottle(ui);
  const {state, nodes, form, error} = ui;
  nodes.capacity.value = '0';
  assertWarningReveal(ui, nodes.capacity, () => form.fire('submit'));
  const [link] = error.children;
  link.top = 330;
  link.outlineOffset = '-3px'; // Existing inset link outline.
  const focusCalls = state.focusCalls;
  assert.equal(ui.tab(link), false);
  ui.paint();
  assert.equal(state.focused, link);
  assert.equal(state.focusCalls, focusCalls);
  assert.ok(link.getBoundingClientRect().bottom <= 360);
  assertWarningReveal(ui, nodes.capacity, () => link.fire('click'));
  ui.paint();
  assert.equal(ui.tabScrolls.length, 1, 'link activation does not schedule another Tab correction');
  assert.deepEqual(state.requests, []);
  assert.deepEqual(state.navigation, []);
});

function assertReviewedPost(ui, index, location, release = releaseId) {
  const {url, options} = ui.state.requests[index];
  assert.equal(url, '/owner/new');
  assert.equal(options.method, 'POST');
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.redirect, 'manual');
  assert.equal(options.referrer, 'http://localhost:8080/');
  assert.equal(options.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(options.body), {
    csrf: ui.csrf, draft: ui.draft, confirm: true, capacity_ml: 700, location,
    purchase_date: '2024-02-29', cost_minor: '0', currency: 'JPY',
    ...(ui.nodes['release-name'] ? {name: original.name, brand: original.brand} : {release, revision}),
  });
}

for (const mode of ['new', 'another']) {
  test(`Add ${mode}: preserves exact identity and location text through review and confirmation`, async () => {
    // Stored identities can contain LF. New-entry inputs remain single-line.
    // These assertions concern DOM strings, not their visual layout.
    const identity = mode === 'another' ? {
      name: '  Sample  <Rye>\nReserve  ', brand: '  A  &amp;  B\n<Co>  ',
    } : original;
    const ui = setup(mode, undefined, identity);
    const {state, nodes, form, review, values} = ui;
    fillBottle(ui);
    const location = '  Shelf  <West> & East  ';
    nodes.location.value = location;
    if (mode === 'another') {
      assert.equal(nodes['selected-name'].textContent, identity.name);
      assert.equal(nodes['selected-brand'].textContent, identity.brand);
    }

    assert.equal(form.fire('submit'), true);
    assert.equal(review.hidden, false);
    assert.deepEqual(values.map(value => value.textContent), [
      identity.name, identity.brand, ...(mode === 'another' ? [releaseId] : []),
      '700 mL', '2024-02-29', '0 JPY (minor units)', location,
    ]);
    assert.equal(state.requests.length, 0, 'selection and review do not write');

    nodes.save.fire('click');
    await settle();
    assert.equal(state.requests.length, 1);
    assertReviewedPost(ui, 0, location);
  });
}

test('Add another: same-name, same-brand releases show the chosen full ID at selection and review', async () => {
  // Open each card from a fresh collection, as the editor replaces the list.
  for (const [cardIndex, id] of [releaseId, matchingReleaseId].entries()) {
    const ui = setup('another', undefined, original, cardIndex);
    const {state, nodes, form, review, heading, values} = ui;
    assert.equal(nodes['selected-name'].textContent, original.name);
    assert.equal(nodes['selected-brand'].textContent, original.brand);
    assert.equal(nodes['selected-release-id'].textContent, id);

    fillBottle(ui);
    assert.equal(form.fire('submit'), true);
    assert.equal(review.hidden, false);
    assert.equal(state.focused, heading);
    assert.deepEqual(values.slice(0, 3).map(value => value.textContent), [original.name, original.brand, id]);
    assert.equal(state.requests.length, 0, 'the selected identity is shown without a request');
    assert.deepEqual(state.navigation, []);

    nodes.save.fire('click');
    await settle();
    assert.equal(state.requests.length, 1);
    assertReviewedPost(ui, 0, 'Shelf A', id);
    assert.deepEqual(state.navigation, []);
  }
});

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

function assertReadback(ui, expectedId) {
  const {nodes, review, draft, csrf} = ui;
  const readback = nodes['entry-readback'], id = nodes['entry-readback-id'];
  assert.ok(review.contains(readback) && readback.contains(id));
  assert.equal(readback.hidden, expectedId === undefined);
  assert.equal(id.textContent, expectedId ?? '');
  assert.ok(!nodes.result.textContent.includes(proposedBottleId), 'do not announce the ID in the live status');
  assert.ok(!nodes.result.textContent.includes(draft), 'do not announce the submitted draft');
  if (draft.length === 64) {
    assert.ok(!nodes.result.textContent.includes(draft.slice(0, 32)), 'do not announce the proposed Release ID');
  }
  assert.ok(!nodes.result.textContent.includes(csrf), 'do not announce the CSRF token');
}

for (const mode of ['new', 'another']) {
  test(`Add ${mode}: readback instructions are hidden inside the review, outside the live status`, () => {
    const file = mode === 'new' ? 'entry.html' : 'another.html';
    const html = readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
    const review = html.match(/<section\b[^>]*\bid="review"[^>]*>([\s\S]*?)<\/section>/)?.[1];
    const note = review?.match(/<p id="entry-readback" hidden>([\s\S]*?)<\/p>/)?.[1];
    assert.ok(note, 'the recovery note starts hidden inside the review');
    assert.match(note, /^Note the proposed Bottle ID: <code id="entry-readback-id"[^>]*><\/code>/);
    assert.match(note, /if this save is not confirmed, do not resubmit/i);
    assert.match(note, /fresh Caskhead window on the same collection/);
    assert.match(note, /clear filters, select Include archived bottles and apply filters/i);
    assert.match(note, /check for this exact Bottle ID before adding another bottle/i);
    assert.doesNotMatch(note, /aria-live|role=|\{draft\}|\{csrf\}/);
  });

  function testEntrySave(description, run) {
    test(`Add ${mode}: native ${description}`, () => run(nativeDataset, proposedBottleId));
    test(`Add ${mode}: browser ${description}`, () => run(undefined, undefined));
  }

  for (const [action, id] of [['Save and add next', 'save-next'], ['Save bottle', 'save']]) {
    testEntrySave(`${action} sends once and shows the pending ID only in the native app`, async (dataset, expectedId) => {
      let respond, draftStateAtPost, idAtPost;
      const pending = new Promise(resolve => { respond = resolve; });
      const ui = setup(mode, () => {
        draftStateAtPost = ui.form.dataset.draftState;
        if (!ui.nodes['entry-readback'].hidden) idAtPost = ui.nodes['entry-readback-id'].textContent;
        return pending;
      }, undefined, 0, undefined, dataset);
      const {state, nodes, form, heading, review} = ui;
      fillBottle(ui);
      nodes['save-next'].fire('click');
      nodes.save.fire('click');
      assert.equal(state.requests.length, 0, 'hidden review actions must not write');
      assert.equal(form.dataset.draftState, undefined);
      assert.equal(form.fire('submit'), true);
      assert.equal(form.dataset.draftState, 'dirty', 'valid review marks a draft even without an input event');
      assert.equal(review.hidden, false);
      assert.equal(state.focused, heading);
      assert.deepEqual(ui.values.map(value => value.textContent), [
        original.name, original.brand, ...(mode === 'another' ? [releaseId] : []),
        '700 mL', '2024-02-29', '0 JPY (minor units)', 'Shelf A',
      ]);
      assert.equal(state.requests.length, 0, 'review alone must not write');
      assert.deepEqual(state.navigation, []);
      assertReadback(ui);

      nodes.location.value = 'Unreviewed';
      nodes[id].focus();
      const beforeConfirm = state.focusCalls;
      nodes[id].fire('click');
      assert.equal(state.requests.length, 1, 'one explicit confirmation writes');
      assert.equal(idAtPost, expectedId, 'only the locked native review shows the exact Bottle ID before the reply');
      assertReadback(ui, expectedId);
      assertReviewedPost(ui, 0, 'Shelf A');
      assert.equal(nodes.result.textContent, 'Saving…');
      assert.equal(state.focused, nodes.result, 'confirmation focuses Saving synchronously');
      assert.equal(state.focusCalls, beforeConfirm + 1);
      assertSaveLocked(ui, 1);
      await settle();
      assert.equal(draftStateAtPost, 'saving', 'guard sees the pending save before sending');
      form.fire('change', nodes['entry-currency']);
      assert.equal(form.dataset.draftState, 'saving', 'late field events cannot overwrite the pending state');
      assert.equal(state.requests.length, 1, 'no delayed duplicate while the response is pending');
      assert.deepEqual(state.navigation, [], 'nothing navigates while the response is pending');
      if (id === 'save-next') ui.returnLink.focus();
      const focused = state.focused, focusCalls = state.focusCalls, scrollCount = state.scrolls.length;

      respond(saved);
      await settle();
      assertReadback(ui);
      assert.equal(review.hidden, true);
      assertSaveLocked(ui, 1);
      await settle();
      assert.equal(state.requests.length, 1, 'no delayed duplicate after success');
      assert.deepEqual(state.navigation, id === 'save-next' ? [['replace', '/owner/new']] : []);
      form.fire('input', nodes.location);
      assert.equal(Object.hasOwn(form.dataset, 'draftState'), false, 'confirmed save clears the guard attribute');
      assert.equal(state.draftStateAtReplace, undefined, 'save-next navigates only after clearing the guard');
      assert.equal(state.focused, focused);
      assert.equal(state.focusCalls, focusCalls, 'the response does not focus again');
      assert.deepEqual(state.scrolls.slice(scrollCount), [[focused, {block: 'nearest'}]]);
    });
  }

  for (const [outcome, reply, message, draftState, dataset, expectedId] of [
    ['success', saved, /^Bottle saved\./, undefined],
    ['native success', saved, /^Bottle saved\./, undefined, nativeDataset],
    ['lost response', new Error('network failed'), /^Save not confirmed\./, 'uncertain'],
    ['native lost response', new Error('network failed'), nativeUnconfirmed, 'uncertain', nativeDataset, proposedBottleId],
    ['native replay conflict', {status: 409}, nativeUnconfirmed, 'uncertain', nativeDataset, proposedBottleId],
    ['422 rejection', {status: 422}, /^Not saved\./, 'dirty'],
    ['native 422 rejection', {status: 422}, /^Not saved\./, 'dirty', nativeDataset],
    ['browser 401', {status: 401}, browserRecovery, 'uncertain'],
    ['native 401', {status: 401}, nativeRecovery, 'uncertain', nativeDataset, proposedBottleId],
  ]) {
    const destinations = ['the status', 'Return', 'the page heading'];
    if (outcome === 'native lost response') destinations.push('the inactive status', 'inactive Return');
    for (const destination of destinations) {
      test(`Add ${mode}: delayed ${outcome} keeps focus on ${destination}`, async () => {
        let finish;
        const pending = new Promise((resolve, reject) => {
          finish = () => reply instanceof Error ? reject(reply) : resolve(reply);
        });
        const ui = setup(mode, () => pending, undefined, 0, undefined, dataset);
        const {state, nodes, form, title, review} = ui;
        fillBottle(ui);
        form.fire('submit');
        assertReadback(ui);
        nodes.save.fire('click');
        assertReadback(ui, dataset === nativeDataset ? proposedBottleId : undefined);
        if (destination.endsWith('Return')) ui.returnLink.focus();
        if (destination === 'the page heading') title.focus();
        if (destination.includes('inactive')) state.pageFocused = false;
        const focused = state.focused, focusCalls = state.focusCalls, scrollCount = state.scrolls.length;
        finish();
        await settle();
        assertReadback(ui, expectedId);
        if (typeof message === 'string') assert.equal(nodes.result.textContent, message);
        else assert.match(nodes.result.textContent, message);
        assert.equal(form.dataset.draftState, draftState, 'a live reply updates the guard regardless of focus');
        assert.equal(ui.values.at(-1).textContent, 'Shelf A');
        assert.equal(state.focused, focused);
        assert.equal(state.focusCalls, focusCalls);
        const scroll = state.pageFocused && destination !== 'the page heading';
        assert.deepEqual(state.scrolls.slice(scrollCount), scroll ? [[focused, {block: 'nearest'}]] : []);
        assert.equal(review.hidden, reply === saved);
        assert.deepEqual(state.navigation, []);
        if (reply.status === 422) {
          for (const id of ['edit', 'save', 'save-next']) assert.equal(nodes[id].disabled, false);
        } else {
          assertSaveLocked(ui, 1);
        }
        assert.equal(state.requests.length, 1);
      });
    }
  }

  // Exercise the entry script independently of history.js, which normally
  // clears the private page and forces a fresh load on persisted pageshow.
  for (const id of ['save', 'save-next']) {
    test(`Add ${mode}: a restored unsaved review can still confirm with ${id}`, async () => {
      const ui = setup(mode);
      fillBottle(ui);
      ui.form.fire('submit');
      ui.window.fire('pagehide');
      ui.nodes[id].fire('click');
      assert.equal(ui.state.requests.length, 0);
      ui.window.dispatchEvent(Object.assign(new Event('pageshow'), {persisted: true}));
      assert.equal(ui.state.requests.length, 0, 'restoring never auto-submits');
      ui.nodes[id].fire('click');
      await settle();
      assert.equal(ui.state.requests.length, 1);
      assertReviewedPost(ui, 0, 'Shelf A');
      assert.deepEqual(ui.state.navigation, id === 'save-next' ? [['replace', '/owner/new']] : []);
    });
  }

  testEntrySave('Leave page wins over Save and add next even before pagehide', async (dataset, expectedId) => {
    const reply = Promise.withResolvers();
    const ui = setup(mode, () => reply.promise, undefined, 0, undefined, dataset);
    const {followCollection, keep, leave, message} = guardOwnerDeparture(ui);
    fillBottle(ui);
    ui.form.fire('submit');
    ui.nodes['save-next'].fire('click');
    assert.equal(ui.form.dataset.draftState, 'saving');
    assertReadback(ui, expectedId);
    assert.equal(followCollection(), true);
    assert.equal(keep.textContent, expectedId ? 'Stay here' : 'Keep editing');
    assert.equal(leave.textContent, 'Leave page');
    if (expectedId) assert.match(message.textContent, /Do not resubmit\. Note the Bottle ID\./);
    assertReadback(ui, expectedId);
    leave.dispatchEvent(new Event('click'));
    assert.equal(ui.form.dataset.leaveRequested, 'true');
    assert.equal(ui.form.isConnected, true, 'pagehide has not run yet');
    reply.resolve(saved);
    await settle();
    assertReadback(ui);
    assert.deepEqual(ui.state.navigation, [ui.returnLink.href]);
    assert.match(ui.nodes.result.textContent, /^Bottle saved\./);
    assertSaveLocked(ui, 1);
  });

  for (const restored of [false, true]) {
    for (const [outcome, reply, dataset] of [
      ['success', saved], ['422 rejection', {status: 422}], ['lost response', new Error('network failed')],
      ['native conflict', {status: 409}, nativeDataset], ['native lost response', new Error('network failed'), nativeDataset],
    ]) {
      test(`Add ${mode}: leaving during Save and add next ignores late ${outcome} (restored: ${restored})`, async () => {
        let finish;
        const pending = new Promise((resolve, reject) => {
          finish = () => reply instanceof Error ? reject(reply) : resolve(reply);
        });
        const ui = setup(mode, () => pending, undefined, 0, undefined, dataset);
        const {state, nodes, form, window} = ui;
        fillBottle(ui);
        form.fire('submit');
        nodes['save-next'].fire('click');
        assert.equal(state.requests.length, 1);
        window.fire('pagehide');
        if (restored) window.dispatchEvent(Object.assign(new Event('pageshow'), {persisted: true}));
        assertSaveLocked(ui, 1);
        const focusCalls = state.focusCalls, scrollCount = state.scrolls.length, loading = nodes.result.textContent;
        finish();
        await settle();
        assert.deepEqual(state.navigation, []);
        assert.equal(state.focusCalls, focusCalls);
        assert.equal(state.scrolls.length, scrollCount);
        assert.equal(nodes.result.textContent, loading, 'do not update a discarded page');
        assertReadback(ui, dataset === nativeDataset ? proposedBottleId : undefined);
        assert.equal(form.dataset.draftState, 'saving', 'do not change guard state on a discarded page');
        assertSaveLocked(ui, 1);
      });
    }
  }

  testEntrySave('422 leaves no proposed ID and allows a corrected review', async (dataset, expectedId) => {
    const responses = [{type: 'basic', status: 422}, saved];
    const ui = setup(mode, () => responses.shift(), undefined, 0, undefined, dataset);
    const {state, nodes, form, fields, review} = ui;
    fillBottle(ui);
    form.fire('submit');
    nodes['save-next'].fire('click');
    assertReadback(ui, expectedId);
    await settle();
    assertReadback(ui);
    assert.equal(state.requests.length, 1, '422 must not silently retry');
    assert.equal(form.dataset.draftState, 'dirty');
    assertReviewedPost(ui, 0, 'Shelf A');
    assert.deepEqual(state.navigation, []);
    assert.equal(state.focused, nodes.result);
    for (const id of ['edit', 'save', 'save-next']) assert.equal(nodes[id].disabled, false, `${id} can be used again`);

    nodes.edit.fire('click');
    assert.equal(review.hidden, true);
    assert.equal(fields.disabled, false);
    assert.equal(form.dataset.draftState, 'dirty', 'returning to edit keeps the draft guarded');
    nodes.location.value = 'Shelf B';
    form.fire('input', nodes.location);
    nodes['save-next'].fire('click');
    assert.equal(state.requests.length, 1, 'editing does not authorize a retry');
    form.fire('submit');
    assert.equal(ui.values.at(-1).textContent, 'Shelf B');
    assert.equal(state.requests.length, 1, 'a new review still needs explicit confirmation');
    assert.deepEqual(state.navigation, []);
    assertReadback(ui);
    nodes['save-next'].fire('click');
    assertReadback(ui, expectedId);
    await settle();
    assertReadback(ui);
    assert.equal(state.requests.length, 2);
    assertReviewedPost(ui, 1, 'Shelf B');
    assert.deepEqual(state.navigation, [['replace', '/owner/new']]);
  });

  test(`Add ${mode}: blocked navigation keeps the confirmed save message`, async () => {
    const ui = setup(mode);
    fillBottle(ui);
    ui.state.blockNavigation = true;
    ui.form.fire('submit');
    ui.nodes['save-next'].fire('click');
    await settle();
    assert.deepEqual(ui.state.navigation, [['replace', '/owner/new']]);
    assert.match(ui.nodes.result.textContent, /^Bottle saved\./);
    assert.equal(ui.state.focused, ui.nodes.result);
    assertSaveLocked(ui, 1);
  });

  const browserUnconfirmed = 'Save not confirmed. Check the collection and clear filters before adding another bottle.';
  const browserConflict = mode === 'another'
    ? 'The release changed, is unavailable, or this draft was saved already. Return to the collection and check before adding another bottle.'
    : browserUnconfirmed;
  for (const [failure, post, message, dataset, expectedId] of [
    ['a readable 200', () => ({type: 'basic', status: 200, ok: true, redirected: true}), browserUnconfirmed],
    ['browser 401', () => ({type: 'basic', status: 401}), browserRecovery],
    ['native 401', () => ({type: 'basic', status: 401}), nativeRecovery, nativeDataset, proposedBottleId],
    ['a missing release', () => ({type: 'basic', status: 404}), browserConflict],
    ['a conflict', () => ({type: 'basic', status: 409}), browserConflict],
    ['a server error', () => ({type: 'basic', status: 500}), browserUnconfirmed],
    ['a lost response', () => { throw new Error('network failed'); }, browserUnconfirmed],
    ['a native timeout', () => ({type: 'basic', status: 408}), nativeUnconfirmed, nativeDataset, proposedBottleId],
    ['a native conflict', () => ({type: 'basic', status: 409}), nativeUnconfirmed, nativeDataset, proposedBottleId],
  ]) {
    test(`Add ${mode}: Save and add next neither navigates nor retries after ${failure}`, async () => {
      const ui = setup(mode, post, undefined, 0, undefined, dataset);
      const {state, nodes, form} = ui;
      fillBottle(ui);
      form.fire('submit');
      nodes['save-next'].fire('click');
      assert.equal(state.requests.length, 1);
      await settle();
      assert.equal(state.focused, nodes.result);
      assertReadback(ui, expectedId);
      if (typeof message === 'string') assert.equal(nodes.result.textContent, message);
      else assert.match(nodes.result.textContent, message);
      assertSaveLocked(ui, 1);
      form.fire('input', nodes.location);
      assert.equal(form.dataset.draftState, 'uncertain', 'a locked, unconfirmed save stays guarded');
      await settle();
      assert.equal(state.requests.length, 1, 'no delayed duplicate after failure');
      assert.deepEqual(state.navigation, []);
    });
  }

  test(`Add ${mode}: malformed native drafts do not expose an ID for readback`, async () => {
    const goodDraft = mode === 'new' ? newReleaseId + proposedBottleId : proposedBottleId;
    for (const draft of [
      mode === 'new' ? proposedBottleId : newReleaseId + proposedBottleId,
      'x' + goodDraft.slice(1),
      goodDraft.toUpperCase(),
      goodDraft.replace(/4(?=[0-9a-f]{19}$)/, '5'), // Wrong bottle UUID version.
      goodDraft.replace(/[89ab](?=[0-9a-f]{15}$)/, 'c'), // Wrong bottle UUID variant.
      goodDraft + '\n',
      ...(mode === 'new' ? ['f'.repeat(32) + proposedBottleId] : []),
    ]) {
      const ui = setup(mode, () => ({status: 409}), undefined, 0, undefined, nativeDataset, draft);
      fillBottle(ui);
      ui.form.fire('submit');
      ui.nodes.save.fire('click');
      assertReadback(ui);
      await settle();
      assertReadback(ui);
      assert.doesNotMatch(ui.nodes.result.textContent, /See the review/);
      assert.equal(ui.form.dataset.draftState, 'uncertain');
      assertSaveLocked(ui, 1);
      assert.deepEqual(ui.state.navigation, []);
    }
  });
}

function openEntry(mode) {
  const ui = setup(mode);
  if (mode === 'new') {
    ui.nodes['release-name'].value = original.name;
    ui.nodes.brand.value = original.brand;
  }
  ui.nodes.capacity.value = '700';
  return ui;
}

function assertWarningReveal({state, error}, input, action) {
  const before = state.interactions.length;
  assert.equal(action(), true, 'handle the action without native submission or navigation');
  assert.deepEqual(state.interactions.slice(before), [
    ['focus', input, {preventScroll: true}],
    ['scroll', error, {block: 'nearest'}],
    ['scroll', input, {block: 'nearest'}],
  ]);
  assert.equal(state.focused, input);
}

for (const mode of ['new', 'another']) {
  test(`Add ${mode}: review and warning link reveal the capacity field and adjacent warning`, () => {
    const ui = openEntry(mode);
    const {state, nodes, fields, form, error, review} = ui;
    const input = nodes.capacity;
    input.value = '0';
    assertWarningReveal(ui, input, () => form.fire('submit'));
    assert.equal(form.dataset.draftState, undefined, 'invalid review alone is not an edit');
    assert.equal(error.parentElement, fields, 'the warning must stay outside the wrapping label');
    assert.equal(input.parentElement, fields);
    assert.equal(fields.children[fields.children.indexOf(input) + 1], error);
    assert.equal(input.labels[0].textContent, 'Capacity in mL');
    assert.equal(input.getAttribute('aria-invalid'), 'true');
    assert.equal(input.getAttribute('aria-describedby'), error.id);
    const [link] = error.children;
    assert.equal(link.href, '#capacity');

    // Revisiting Review with the same error must reveal it again, as must following the link.
    assertWarningReveal(ui, input, () => form.fire('submit'));
    link.focus();
    assertWarningReveal(ui, input, () => link.fire('click'));
    const beforeCorrection = state.interactions.length;
    input.value = '700';
    form.fire('input', input);
    assert.deepEqual(error.children, []);
    assert.equal(input.getAttribute('aria-invalid'), null);
    assert.equal(input.getAttribute('aria-describedby'), null);
    assert.equal(state.interactions.length, beforeCorrection, 'correction does not focus or scroll');
    assert.equal(state.focused, input);
    assert.equal(review.hidden, true);
    assert.equal(state.formDataCalls, 0);
    assert.equal(state.requests.length, 0);
  });

  test(`Add ${mode}: a non-calendar purchase date keeps its link and hint until corrected`, () => {
    const ui = openEntry(mode);
    exerciseError(ui, ui.nodes['entry-date'], ['2023-02-29', '0000-01-01', '2024-04-31', '2024-02-3', ' 2024-02-29'],
      '2024-02-29', ui.nodes.location);
  });

  test(`Add ${mode}: linked price errors follow the missing or invalid side without moving focus`, () => {
    const ui = openEntry(mode);
    const {state, nodes, fields, purchase, form, review, error} = ui;
    const amount = nodes['entry-amount'], currency = nodes['entry-currency'];
    const update = (input, value, event = 'input') => { input.value = value; form.fire(event, input); };
    const linked = (input, message) => {
      const other = input === amount ? currency : amount;
      const index = purchase.children.indexOf(input);
      assert.equal(error.parentElement, purchase);
      assert.equal(purchase.children[index + 1], error, 'the warning follows the invalid side of the pair');
      if (input === amount) assert.equal(purchase.children[index + 2].id, 'entry-amount-hint');
      assert.equal(error.children.length, 1);
      const [link] = error.children;
      assert.equal(link.href, '#' + input.id);
      assert.match(link.textContent, message);
      assert.equal(input.getAttribute('aria-invalid'), 'true');
      assert.deepEqual(input.getAttribute('aria-describedby').split(/\s+/).sort(),
        input === amount ? ['entry-amount-hint', error.id].sort() : [error.id]);
      assert.equal(other.getAttribute('aria-invalid'), null);
      assert.equal(other.getAttribute('aria-describedby'), other === amount ? 'entry-amount-hint' : null);
      return link;
    };
    update(amount, '00');
    update(nodes.capacity, '0');
    assertWarningReveal(ui, nodes.capacity, () => form.fire('submit'));
    assert.equal(error.parentElement, fields);
    update(nodes.capacity, '700');
    assert.equal(error.children.length, 0);
    assertWarningReveal(ui, amount, () => form.fire('submit'));
    assert.ok(!fields.children.includes(error), 'move the existing warning into the purchase group');
    const before = state.interactions.length;
    const firstLink = linked(amount, /leading zeros/i);
    for (const invalid of ['000', '+1', '-1', '1e3', '１', ' 1', '9223372036854775808']) {
      update(amount, invalid);
      assert.equal(linked(amount, /leading zeros/i), firstLink);
    }
    update(amount, '0');
    linked(currency, /choose a currency/i);
    update(amount, '9223372036854775808');
    linked(amount, /leading zeros/i);
    update(amount, '0');
    const currencyLink = linked(currency, /choose a currency/i);
    assert.equal(state.interactions.length, before, 'typing neither focuses nor scrolls, even when the warning moves');
    assert.equal(state.focused, amount);
    currencyLink.focus();
    assertWarningReveal(ui, currency, () => currencyLink.fire('click'));
    const afterLink = state.interactions.length;
    update(amount, ''); // Clearing the price also resolves the missing currency.
    assert.equal(error.children.length, 0);
    assert.equal(currency.getAttribute('aria-invalid'), null);
    assert.equal(currency.getAttribute('aria-describedby'), null);
    assert.equal(state.interactions.length, afterLink);
    update(currency, 'USD', 'change');
    assertWarningReveal(ui, amount, () => form.fire('submit'));
    linked(amount, /enter a price/i);
    const beforeUnknown = state.interactions.length;
    update(currency, '', 'change'); // Selecting Unknown also resolves the missing price.
    assert.equal(error.children.length, 0);
    assert.equal(amount.getAttribute('aria-invalid'), null);
    assert.equal(amount.getAttribute('aria-describedby'), 'entry-amount-hint');
    assert.equal(state.interactions.length, beforeUnknown);
    assert.equal(review.hidden, true);
    nodes.save.fire('click');
    assert.equal(state.requests.length, 0);
  });

  for (const [typed, code, minor, label] of [
    ['49', 'USD', '4900', '$49.00'], ['0', 'USD', '0', '$0.00'],
    ['0.05', 'USD', '5', '$0.05'], ['12.5', 'USD', '1250', '$12.50'],
    ['92233720368547758.07', 'USD', '9223372036854775807', '$92233720368547758.07'],
    ['49', 'JPY', '49', '49 JPY (minor units)'], ['', '', undefined, 'Unknown'],
  ]) {
    test(`Add ${mode}: ${typed || 'unknown'} ${code} reviews as ${label} and saves exact minor units`, async () => {
      const {state, nodes, form, review, values} = openEntry(mode);
      const amount = nodes['entry-amount'], currency = nodes['entry-currency'];
      // Enter amount first: the first currency selection determines its units.
      amount.value = typed;
      form.fire('input', amount);
      currency.value = code;
      form.fire('change', currency);
      assert.equal(form.fire('submit'), true);
      assert.equal(review.hidden, false);
      assert.equal(values.at(-2).textContent, label);
      assert.equal(amount.value, typed, 'do not replace the editable value with wire units');
      assert.deepEqual(state.requests, [], 'review is private');
      nodes.save.fire('click');
      await settle();
      assert.equal(state.requests.length, 1);
      const [{url, options}] = state.requests;
      assert.equal(url, '/owner/new');
      assert.equal(options.method, 'POST');
      const body = JSON.parse(options.body);
      assert.equal(body.cost_minor, minor);
      assert.equal(body.currency, code || undefined);
      assert.equal(body.confirm, true);
    });
  }

  test(`Add ${mode}: USD overflow and excess precision stay rejected until corrected`, () => {
    const ui = openEntry(mode);
    const {form, nodes, state, review, values} = ui;
    nodes['entry-currency'].value = 'USD';
    form.fire('change', nodes['entry-currency']);
    assert.match(exerciseError(ui, nodes['entry-amount'], [
      '92233720368547758.08', '12.345', '49.000', '01.05', '1.', '.05', '$49', '49,05',
    ], '92233720368547758.07', nodes.location), /dollars.*(two|2) decimal/i);
    form.fire('submit');
    assert.equal(review.hidden, false);
    assert.equal(values.at(-2).textContent, '$92233720368547758.07');
    assert.deepEqual(state.requests, []);
  });

  test(`Add ${mode}: a non-USD currency still rejects decimal input`, () => {
    const ui = openEntry(mode);
    ui.nodes['entry-currency'].value = 'JPY';
    ui.form.fire('change', ui.nodes['entry-currency']);
    assert.match(exerciseError(ui, ui.nodes['entry-amount'], ['12.5', '12.00'], '12', ui.nodes.location), /whole minor units/i);
  });

  test(`Add ${mode}: changing a bound price's currency blocks review until restored or cleared`, () => {
    const ui = openEntry(mode);
    const {state, nodes, form, review, error, values} = ui;
    const amount = nodes['entry-amount'], currency = nodes['entry-currency'];
    const update = (input, value, event) => { input.value = value; form.fire(event, input); };
    update(currency, 'USD', 'change');
    update(amount, '49', 'input');
    update(currency, 'JPY', 'change');
    assertWarningReveal(ui, amount, () => form.fire('submit'));
    assert.match(error.children[0].textContent, /clear.*price.*restor.*currency/i);
    assert.equal(amount.getAttribute('aria-describedby'), 'entry-amount-hint error');
    assert.equal(state.formDataCalls, 0);
    assert.equal(review.hidden, true);
    nodes.save.fire('click');
    assert.deepEqual(state.requests, []);
    assert.equal(form.dataset.draftState, 'dirty');

    const interactions = state.interactions.length;
    update(amount, '50', 'input');
    assert.equal(amount.getAttribute('aria-invalid'), 'true', 'typing cannot rebind a still-populated price');
    update(currency, 'USD', 'input');
    assert.equal(amount.getAttribute('aria-invalid'), null);
    assert.equal(amount.getAttribute('aria-describedby'), 'entry-amount-hint');
    assert.equal(state.interactions.length, interactions, 'correction neither focuses nor scrolls');
    assert.equal(review.hidden, true);
    assert.equal(state.formDataCalls, 0);
    form.fire('submit');
    assert.equal(values.at(-2).textContent, '$50.00');
    nodes.edit.fire('click');

    // Bypass input/change to ensure review itself checks for reinterpretation.
    currency.value = 'JPY';
    assertWarningReveal(ui, amount, () => form.fire('submit'));
    assert.equal(review.hidden, true);
    update(amount, '', 'change');
    update(amount, '49', 'input');
    assert.equal(amount.getAttribute('aria-invalid'), null);
    form.fire('submit');
    assert.equal(review.hidden, false);
    assert.equal(values.at(-2).textContent, '49 JPY (minor units)');
    assert.deepEqual(state.requests, []);
  });

  test(`Add ${mode}: a decimal entered before currency stays eligible for the first currency, not a second`, () => {
    const ui = openEntry(mode);
    const {nodes, form, error, review} = ui;
    const amount = nodes['entry-amount'], currency = nodes['entry-currency'];
    amount.value = '12.5';
    form.fire('change', amount);
    assertWarningReveal(ui, currency, () => form.fire('submit'));
    assert.match(error.children[0].textContent, /choose a currency/i);
    currency.value = 'USD';
    form.fire('input', currency);
    assert.equal(error.children.length, 0);
    currency.value = 'JPY';
    assertWarningReveal(ui, amount, () => form.fire('submit'));
    assert.match(error.children[0].textContent, /clear.*price.*restor.*currency/i);
    assert.equal(review.hidden, true);
  });

  test(`Add ${mode}: review and edit exact purchase strings; only Save sends the reviewed draft`, async () => {
    const {state, nodes, form, fields, review, heading, values, csrf, draft} = openEntry(mode);
    const date = nodes['entry-date'], amount = nodes['entry-amount'], currency = nodes['entry-currency'];
    nodes.location.value = 'Shelf B';
    date.value = '0001-01-01';
    amount.value = '0';
    form.fire('submit');
    assert.equal(state.focused, currency, 'zero still needs a currency');
    currency.value = 'USD';
    form.fire('change', currency);
    assert.equal(currency.getAttribute('aria-invalid'), null);
    assert.equal(review.hidden, true);
    nodes.save.fire('click');
    assert.equal(state.requests.length, 0);
    form.fire('submit');
    assert.equal(review.hidden, false);
    assert.equal(fields.disabled && fields.hidden, true);
    assert.equal(state.focused, heading);
    assert.deepEqual(values.map(value => value.textContent), [
      original.name, original.brand, ...(mode === 'another' ? [releaseId] : []),
      '700 mL', '0001-01-01', '$0.00', 'Shelf B',
    ]);
    nodes.edit.fire('click');
    assert.equal(review.hidden, true);
    assert.equal(fields.disabled || fields.hidden, false);
    assert.equal(state.focused, mode === 'new' ? nodes['release-name'] : nodes.capacity);
    assert.deepEqual([date.value, amount.value, currency.value], ['0001-01-01', '0', 'USD']);
    date.value = '2000-02-29';
    amount.value = '';
    form.fire('input', amount);
    currency.value = 'JPY';
    form.fire('change', currency);
    amount.value = '9223372036854775807';
    form.fire('input', amount);
    nodes.save.fire('click');
    assert.equal(state.requests.length, 0);
    form.fire('submit');
    assert.deepEqual(values.map(value => value.textContent), [
      original.name, original.brand, ...(mode === 'another' ? [releaseId] : []),
      '700 mL', '2000-02-29', '9223372036854775807 JPY (minor units)', 'Shelf B',
    ]);
    assert.equal(state.requests.length, 0);
    nodes.save.fire('click');
    nodes.save.fire('click');
    await settle();
    assert.equal(state.requests.length, 1);
    const [{url, options}] = state.requests;
    assert.equal(url, '/owner/new');
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), {
      csrf, draft, confirm: true, capacity_ml: 700, location: 'Shelf B',
      purchase_date: '2000-02-29', cost_minor: '9223372036854775807', currency: 'JPY',
      ...(mode === 'new' ? {name: original.name, brand: original.brand} : {release: 'a'.repeat(32), revision}),
    });
  });
}

test('Add new: the required name stays linked through whitespace and over-limit UTF-8', () => {
  const ui = setup('new');
  ui.nodes.capacity.value = '700';
  exerciseError(ui, ui.nodes['release-name'], ['', '\u2003', 'é'.repeat(257)], 'é'.repeat(256), ui.nodes.brand);
});

for (const [mode, ids] of [['new', ['release-name', 'brand', 'location']], ['another', ['location']]]) {
  for (const id of ids) {
    for (const [kind, invalid] of [
      ['embedded NUL', ['A\0B', '🪵\0🪵']],
      ['unpaired surrogate', ['A\uD800B', '🪵\uDC00🪵', 'A\uDBFF']],
    ]) {
      test(`Add ${mode}: ${id} rejects ${kind} before FormData and saves only corrected text`, async () => {
        const ui = setup(mode);
        const {state, nodes, form, review, heading, values, csrf, draft} = ui;
        if (mode === 'new') nodes['release-name'].value = original.name;
        nodes.capacity.value = '700';
        const input = nodes[id], other = nodes['entry-date'];
        // Exercise preservation of any existing description on the invalid field.
        input.setAttribute('aria-describedby', `${id}-hint`);
        // 512 UTF-8 bytes, including intact pairs and a literal replacement character.
        const corrected = input.required || kind === 'embedded NUL' ? '🪵'.repeat(127) + '\uFFFDA' : '';
        assert.match(exerciseError(ui, input, invalid, corrected, other), /clear and retype/i);
        other.value = ''; // Undo the unrelated edit made by exerciseError.

        const name = id === 'release-name' ? corrected : original.name;
        const brand = id === 'brand' ? corrected : mode === 'another' ? original.brand : '';
        const location = id === 'location' ? corrected : '';
        assert.equal(form.fire('submit'), true);
        assert.equal(review.hidden, false);
        assert.equal(state.focused, heading);
        assert.deepEqual(values.map(value => value.textContent), [
          name, brand || 'Unknown', ...(mode === 'another' ? [releaseId] : []),
          '700 mL', 'Unknown', 'Unknown', location || 'Unknown',
        ]);
        assert.equal(state.requests.length, 0, 'review alone must not write');
        nodes.save.fire('click');
        await settle();
        assert.equal(state.requests.length, 1);
        const [{url, options}] = state.requests;
        assert.equal(url, '/owner/new');
        assert.equal(options.method, 'POST');
        assert.deepEqual(JSON.parse(options.body), {
          csrf, draft, confirm: true, capacity_ml: 700, location,
          ...(mode === 'new' ? {name, brand} : {release: releaseId, revision}),
        });
      });
    }
  }
}

test('Edit shared release: markup keeps release identity and a closed Source purchase outside both edit and review', () => {
  const html = readFileSync(join(__dirname, '../src/web/owner/release.html'), 'utf8');
  assert.match(html, /<\/h1>\s*<p>Selected release: <strong id="selected"><\/strong><\/p>\s*<details class="release-reference"><summary>Source purchase<\/summary>\s*<p id="release-reference" class="purchase-values"><\/p>\s*<\/details>\s*<p id="impact" role="status"><\/p>\s*<form\b/);
});

test('Edit shared release: markup identifies both sides of the conflict review', () => {
  const html = readFileSync(join(__dirname, '../src/web/owner/release.html'), 'utf8');
  assert.match(html, /<h3 id="before-title">Current<\/h3>\s*<dl class="purchase-values" id="before"><\/dl>/);
  assert.match(html, /<h3 id="after-title">Proposed<\/h3>\s*<dl class="purchase-values" id="after"><\/dl>/);
});

test('Edit shared release: same-name, same-brand releases keep the correct full ID visible through review and save', async () => {
  const identity = {...original, name: '  Twin <Rye>\nSecond line  ', brand: '  Bottle ID: literal & brand  '};
  for (const [index, id] of [releaseId, matchingReleaseId].entries()) {
    const {state, nodes, form, fields, review, csrf, disclosure} = setup('shared', undefined, identity, index,
      () => ({status: 200, json: async () => identity}));
    const checkIdentity = () => {
      assert.equal(nodes.selected.textContent, releaseIdentity(identity, id).join(' · '));
      assert.equal(nodes['release-reference'].textContent, sourcePurchase(sourceBottleIds[index]).join(' · '));
      assert.equal(disclosure.open, false);
    };
    checkIdentity();
    assert.equal(fields.disabled, true);
    assert.equal(nodes.result.textContent, 'Loading release…');
    assert.equal(state.requests[0].options.headers['X-Caskhead-Release'], id);
    await settle();
    assert.equal(fields.disabled, false);
    assert.match(nodes.impact.textContent, /^Purchases affected: 2\..*including archived and filtered-out bottles\.$/);
    nodes.name.value = 'Renamed Rye';
    form.fire('submit');
    assert.equal(review.hidden, false);
    assert.equal(nodes['confirm-impact'].textContent, nodes.impact.textContent);
    checkIdentity();
    assert.equal(state.requests.length, 1, 'only the opening read before confirmation');
    nodes.save.fire('click');
    await settle();
    assert.equal(state.requests.length, 2);
    const {url, options} = state.requests[1];
    assert.equal(url, '/owner/release');
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), {...identity, name: 'Renamed Rye', csrf, release: id, revision, confirm: true});
    assert.match(nodes.result.textContent, /^Release saved\./);
  }
});

function toggleSourcePurchase({state, disclosure, summary}) {
  assert.equal(disclosure.open, false);
  const paragraph = disclosure.children[1], source = paragraph.textContent;
  assert.notEqual(source, '', 'toggling reveals populated source details');
  summary.nativeFocus();
  const {focusCalls} = state, scrolls = state.scrolls.length;
  for (const open of [true, false]) {
    assert.equal(summary.fire('click'), false);
    // Model the native default action; keyboard and layout are browser checks.
    disclosure.open = open;
    disclosure.fire('toggle');
    assert.equal(paragraph.textContent, source);
    assert.equal(state.focused, summary);
    assert.equal(state.focusCalls, focusCalls);
    assert.equal(state.scrolls.length, scrolls);
  }
}

test('Edit shared release: toggling Source purchase leaves loading, validation, draft and review alone', async () => {
  const ui = setup('shared');
  const {state, form, fields, review, nodes, error} = ui;
  toggleSourcePurchase(ui);
  assert.equal(fields.disabled, true);
  assert.equal(form.dataset.draftState, undefined);
  assert.equal(state.requests.length, 1);
  await settle();
  assert.equal(state.focused, ui.summary, 'loading must not take focus from the disclosure');
  assert.equal(fields.disabled, false);
  assert.equal(nodes.result.textContent, '');

  nodes.notes.value = '  Unsaved <notes>\nSecond line  ';
  form.fire('input', nodes.notes);
  nodes.name.value = '';
  form.fire('submit');
  const warning = error.children[0];
  assert.equal(warning.href, '#name');
  toggleSourcePurchase(ui);
  assert.equal(error.children[0], warning);
  assert.equal(nodes.name.getAttribute('aria-describedby'), 'release-error');
  assert.equal(form.dataset.draftState, 'dirty');
  assert.equal(review.hidden, true);
  assert.equal(state.requests.length, 1);

  nodes.name.value = 'New Rye';
  form.fire('input', nodes.name);
  form.fire('submit');
  const proposed = nodes.after.children.map(node => node.textContent);
  assert.ok(proposed.includes(nodes.notes.value));
  toggleSourcePurchase(ui);
  assert.equal(review.hidden, false);
  assert.equal(fields.disabled, true);
  assert.deepEqual(nodes.after.children.map(node => node.textContent), proposed);
  assert.equal(form.dataset.draftState, 'dirty');
  assert.equal(state.requests.length, 1);
  nodes.edit.fire('click');
  assert.equal(nodes.name.value, 'New Rye');
  assert.equal(nodes.notes.value, '  Unsaved <notes>\nSecond line  ');
  assert.equal(state.requests.length, 1);
});

for (const [failure, response, message, dataset] of [
  ['browser 401', {status: 401}, browserRecovery],
  ['native 401', {status: 401}, nativeRecovery, nativeDataset],
  ['missing release', {status: 404}, /Release or purchase count changed/],
  ['stale release', {status: 409}, /Release or purchase count changed/],
  ['native stale release', {status: 409}, 'Release or purchase count changed. Return to the collection and review again.', nativeDataset],
  ['server error', {status: 500}, /Cannot load/],
  ['network error', new Error('network'), /Cannot load/],
  ['invalid data', {status: 200, json: async () => ({...original, purchases: '0'})}, /Cannot load/],
  ['invalid field', {status: 200, json: async () => ({...original, notes: null})}, /Cannot load/],
]) {
  for (const destination of ['heading', 'return link', 'pagehide']) {
    test(`Edit shared release: ${failure} focuses result only while still at heading (${destination})`, async () => {
      let finish;
      const pending = new Promise((resolve, reject) => {
        finish = () => response instanceof Error ? reject(response) : resolve(response);
      });
      const ui = setup('shared', undefined, original, 0, () => pending, dataset);
      const {state, nodes, fields, form, review, title, window, returnLink} = ui;
      assert.equal(state.focused, title);
      if (destination === 'return link') returnLink.focus();
      if (destination === 'pagehide') window.fire('pagehide');
      const focused = state.focused, calls = state.focusCalls, loading = nodes.result.textContent;
      finish();
      await settle();
      if (destination === 'pagehide') assert.equal(nodes.result.textContent, loading);
      else if (typeof message === 'string') assert.equal(nodes.result.textContent, message);
      else assert.match(nodes.result.textContent, message);
      assert.equal(nodes.selected.textContent, releaseIdentity(original, releaseId).join(' · '));
      assert.equal(form.dataset.draftState, undefined);
      assert.deepEqual(state.scrolls, destination === 'heading' ? [[nodes.result, {block: 'nearest'}]] : []);
      assert.equal(state.focused, destination === 'heading' ? nodes.result : focused);
      assert.equal(state.focusCalls, calls + (destination === 'heading' ? 1 : 0));
      assert.equal(fields.disabled, true);
      assert.equal(review.hidden, true);
      form.fire('submit');
      nodes.save.fire('click');
      assert.equal(state.requests.length, 1, 'failed load must not write');
    });
  }
}

function guardOwnerDeparture({state, document, window, form, returnLink}) {
  const origin = 'http://localhost:8080', path = '/owner/collection';
  const keep = new EventTarget(), leave = new EventTarget(), title = {}, message = {};
  keep.textContent = 'Keep editing';
  const dialog = Object.assign(new EventTarget(), {
    querySelector: selector => ({
      '#draft-links-keep': keep, '#draft-links-leave': leave,
      '#draft-links-title': title, '#draft-links-message': message,
    })[selector],
    showModal() { this.open = true; },
    close() { this.open = false; },
    remove() { this.open = this.isConnected = false; },
  });
  const select = document.querySelector;
  Object.assign(document, {
    querySelector: selector => selector === '#draft-links-template'
      ? {content: {querySelector: () => ({cloneNode: () => dialog})}} : select(selector),
    querySelectorAll: selector => selector === 'form[data-draft-state], main[data-draft-state]' && form.isConnected &&
      Object.hasOwn(form.dataset, 'draftState') ? [form] : [],
    body: {append(node) { node.isConnected = true; }},
  });
  // The browser resolves the template's relative form action before the guard reads it.
  form.action = new URL(form.action, origin).href;
  Object.assign(returnLink, {href: origin + path, closest: () => returnLink});
  returnLink.setAttribute('href', path);
  runInNewContext(readFileSync(join(__dirname, '../src/web/owner/draft-links.js'), 'utf8'), {
    document, window, location: {origin, assign: url => state.navigation.push(url)},
    MutationObserver: class { observe() {} disconnect() {} },
  });
  const followCollection = () => {
    const event = Object.assign(new Event('click', {cancelable: true}), {button: 0});
    Object.defineProperty(event, 'target', {value: returnLink});
    return !document.dispatchEvent(event);
  };
  return {dialog, followCollection, keep, leave, title, message};
}

test('Edit shared release: Collection warns for edits, not toggling Source purchase', async () => {
  const ui = setup('shared');
  const {state, form, fields, nodes, returnLink} = ui;
  const {dialog, followCollection, keep, leave, title} = guardOwnerDeparture(ui);

  assert.equal(fields.disabled, true);
  form.fire('input', nodes.name);
  form.fire('change', nodes.name);
  assert.equal(followCollection(), false, 'disabled loading fields do not guard departure');
  await settle();
  toggleSourcePurchase(ui);
  assert.equal(followCollection(), false, 'toggling on an untouched release does not prompt');
  assert.ok(!dialog.open);
  assert.equal(state.requests.length, 1);
  nodes.name.disabled = true;
  form.fire('input', nodes.name);
  form.fire('change', nodes.name);
  assert.equal(followCollection(), false, 'events from a disabled field are not edits');
  nodes.name.disabled = false;
  assert.equal(form.dataset.draftState, undefined);
  nodes.name.value = '';
  form.fire('submit');
  assert.equal(followCollection(), false, 'an invalid review alone is not an edit');
  assert.equal(nodes.name.getAttribute('aria-invalid'), 'true');

  nodes.name.value = 'Draft Rye';
  form.fire('input', nodes.name);
  assert.equal(nodes.name.getAttribute('aria-invalid'), null);
  assert.equal(followCollection(), true, 'guard a release draft before review');
  assert.equal(dialog.open, true);
  assert.equal(title.textContent, 'Unsaved draft');
  assert.equal(leave.textContent, 'Discard draft');
  keep.dispatchEvent(new Event('click'));
  assert.equal(state.focused, returnLink);
  assert.equal(nodes.name.value, 'Draft Rye');
  assert.deepEqual(state.navigation, []);

  assert.equal(followCollection(), true);
  leave.dispatchEvent(new Event('click'));
  assert.deepEqual(state.navigation, [returnLink.href]);
  assert.equal(state.requests.length, 1, 'keeping or discarding never saves');
});

test('Edit shared release: native 409 keeps the stale snapshot and locked unsaved proposal guarded', async () => {
  const snapshot = {...original, purchases: '37'};
  const proposal = 'Unsaved <draft> notes';
  const ui = setup('shared', () => ({status: 409}), snapshot, 1,
    () => ({status: 200, json: async () => snapshot}), {nativeDesktop: ''});
  const {state, nodes, form, fields, review, returnLink} = ui;
  const {dialog, followCollection, keep, leave, title, message} = guardOwnerDeparture(ui);
  await settle();
  nodes.notes.value = proposal;
  form.fire('submit');
  const values = id => nodes[id].children.map(node => node.textContent);
  const before = values('before'), after = values('after');
  assert.ok(before.includes(snapshot.notes));
  assert.ok(after.includes(proposal));
  assert.match(nodes.impact.textContent, /^Purchases affected: 37\./);
  assert.equal(nodes['confirm-impact'].textContent, nodes.impact.textContent);

  nodes.save.fire('click');
  await settle();
  assert.equal(nodes.result.textContent,
    'Release or purchase count changed. Your proposal was not saved. Keep this review open. Check the same Release ID and purchase count in a fresh Caskhead window on the same collection.');
  assert.equal(nodes['before-title'].textContent, 'When opened (may be out of date)');
  assert.equal(nodes['after-title'].textContent, 'Proposed (not saved)');
  assert.deepEqual(values('before'), before);
  assert.deepEqual(values('after'), after);
  assert.equal(nodes.selected.textContent, releaseIdentity(snapshot, matchingReleaseId).join(' · '));
  assert.equal(ui.heading.textContent, 'Stale shared release review');
  assert.equal(nodes.impact.hidden, true);
  assert.equal(ui.heading.getAttribute('aria-describedby'), 'confirm-impact');
  assert.equal(nodes['confirm-impact'].textContent, 'Purchases when opened: 37 (may be out of date).');
  assert.equal(form.dataset.draftState, 'dirty');
  assert.equal(followCollection(), true, 'leaving the rejected proposal requires consent to discard it');
  assert.equal(dialog.open, true);
  assert.equal(title.textContent, 'Unsaved draft');
  assert.match(message.textContent, /^Your changes have not been saved\./);
  assert.equal(leave.textContent, 'Discard draft');
  keep.dispatchEvent(new Event('click'));
  assert.equal(state.focused, returnLink);
  assert.equal(review.hidden, false);
  assert.ok(fields.disabled && nodes.edit.disabled && nodes.save.disabled);
  nodes.edit.fire('click');
  nodes.save.fire('click');
  form.fire('submit');
  assert.deepEqual(values('after'), after);
  assert.deepEqual(state.requests.map(({options}) => options.method), [undefined, 'POST']);
  assert.deepEqual(state.navigation, []);
});

test('Edit shared release: a lost native reply keeps the exact release and locked proposal for comparison', async () => {
  const snapshot = {...original, purchases: '37'};
  const proposal = 'Proposed <draft> notes';
  const ui = setup('shared', () => { throw new Error('reply lost'); }, snapshot, 1,
    () => ({status: 200, json: async () => snapshot}), nativeDataset);
  const {state, nodes, form, fields, review, heading, returnLink} = ui;
  const {dialog, followCollection, keep, leave, title, message} = guardOwnerDeparture(ui);
  await settle();
  nodes.notes.value = proposal;
  form.fire('submit');
  const describe = id => nodes[id].children.map(node => node.textContent);
  const before = describe('before'), after = describe('after');
  assert.ok(before.includes(snapshot.notes));
  assert.ok(after.includes(proposal));

  nodes.save.fire('click');
  await settle();
  assert.equal(nodes.result.textContent, 'Save not confirmed. It may have succeeded. Keep this review open. Do not resubmit. ' +
    'Check the saved details and purchase count for the same Release ID in a fresh Caskhead window on the same collection.');
  assert.equal(nodes.selected.textContent, releaseIdentity(snapshot, matchingReleaseId).join(' · '));
  assert.deepEqual(describe('before'), before);
  assert.deepEqual(describe('after'), after);
  assert.equal(heading.textContent, 'Shared release save not confirmed');
  assert.equal(heading.getAttribute('aria-describedby'), 'confirm-impact');
  assert.equal(nodes.impact.hidden, true, 'hide the old live purchase count');
  assert.equal(nodes['confirm-impact'].textContent, 'Purchases when opened: 37 (may be out of date).');
  assert.equal(form.dataset.draftState, 'uncertain');
  assert.equal(followCollection(), true, 'leaving an unconfirmed proposal requires consent');
  assert.equal(dialog.open, true);
  assert.equal(title.textContent, 'Save not confirmed');
  assert.equal(keep.textContent, 'Stay here');
  assert.equal(message.textContent, 'Leaving won’t cancel the save. It may have succeeded. Do not resubmit. Note the Release ID. Check the same collection.');
  assert.equal(leave.textContent, 'Leave page');
  keep.dispatchEvent(new Event('click'));
  assert.equal(state.focused, returnLink);
  assert.equal(review.hidden, false);
  assert.ok(fields.disabled && nodes.edit.disabled && nodes.save.disabled);
  nodes.edit.fire('click');
  nodes.save.fire('click');
  form.fire('submit');
  assert.equal(review.hidden, false);
  assert.deepEqual(describe('after'), after);
  assert.deepEqual(state.requests.map(({options}) => options.method), [undefined, 'POST']);
  assert.equal(JSON.parse(state.requests[1].options.body).release, matchingReleaseId);
  assert.deepEqual(state.navigation, [], 'checking another window is manual');
});

for (const outcome of ['native conflict', 'lost native reply']) {
  test(`Edit shared release: ${outcome} settling after Leave page does not update the departing review`, async () => {
    const reply = Promise.withResolvers();
    const ui = setup('shared', () => reply.promise, undefined, 0, undefined, nativeDataset);
    const {state, nodes, form, returnLink} = ui;
    const {followCollection, keep, leave, message} = guardOwnerDeparture(ui);
    await settle();
    form.fire('submit');
    nodes.save.fire('click');
    returnLink.focus();
    assert.equal(followCollection(), true);
    assert.equal(keep.textContent, 'Stay here');
    assert.match(message.textContent, /Do not resubmit\. Note the Release ID\. Check the same collection\./);
    assert.equal(leave.textContent, 'Leave page');
    leave.dispatchEvent(new Event('click'));
    assert.equal(form.isConnected, true, 'pagehide has not run yet');
    state.scrolls.length = 0;

    if (outcome === 'native conflict') reply.resolve({status: 409});
    else reply.reject(new Error('reply lost'));
    await settle();
    assert.equal(nodes.result.textContent, 'Saving…');
    assert.equal(nodes['before-title'].textContent, 'Current');
    assert.equal(nodes['after-title'].textContent, 'Proposed');
    assert.equal(nodes.impact.hidden, false);
    assert.equal(form.dataset.draftState, 'saving');
    assert.deepEqual(state.scrolls, []);
    assert.deepEqual(state.navigation, [returnLink.href]);
    assert.deepEqual(state.requests.map(({options}) => options.method), [undefined, 'POST']);
  });
}

test('Edit shared release: change guards incomplete input before review', async () => {
  const {state, form, nodes, review} = setup('shared');
  await settle();
  assert.equal(form.dataset.draftState, undefined);
  nodes.name.value = '';
  form.fire('change', nodes.name);
  assert.equal(form.dataset.draftState, 'dirty');
  assert.equal(review.hidden, true);
  assert.equal(state.requests.length, 1);
});

test('Edit shared release: a successful delayed load retains heading focus', async () => {
  let finish;
  const pending = new Promise(resolve => { finish = resolve; });
  const ui = setup('shared', undefined, original, 0, () => pending);
  finish({status: 200, json: async () => original});
  await settle();
  assert.equal(ui.state.focused, ui.title);
  assert.equal(ui.fields.disabled, false);
  assert.equal(ui.nodes.result.textContent, '');
  assert.equal(ui.state.requests.length, 1);
});

test('Edit shared release: a load detached while reading its body never mounts the draft', async () => {
  const body = Promise.withResolvers();
  let read = false;
  const ui = setup('shared', undefined, original, 0, () => ({status: 200, json() {
    read = true;
    return body.promise;
  }}));
  const {form, fields, nodes, review, state, window} = ui;
  await settle();
  assert.equal(read, true);
  window.fire('pagehide');
  body.resolve(original);
  await settle();
  assert.equal(fields.disabled, true);
  assert.equal(fields.hidden, true);
  assert.equal(nodes.name.value, '');
  assert.equal(nodes.result.textContent, 'Loading release…');
  form.fire('input', nodes.name);
  form.fire('submit');
  nodes.save.fire('click');
  assert.equal(review.hidden, true);
  assert.equal(form.dataset.draftState, undefined);
  assert.equal(state.requests.length, 1);
});

test('Edit shared release: valid review and Edit keep the draft guarded without a write', async () => {
  const {state, nodes, form, fields, review, heading} = setup('shared');
  await settle();
  assert.equal(form.dataset.draftState, undefined);
  nodes.name.value = 'Draft Rye';
  form.fire('submit');
  assert.equal(state.focused, heading);
  assert.equal(form.dataset.draftState, 'dirty', 'valid review marks the draft even without an input event');
  nodes.edit.fire('click');
  assert.equal(review.hidden, true);
  assert.equal(fields.disabled, false);
  assert.equal(nodes.name.value, 'Draft Rye');
  assert.equal(state.focused, nodes.name);
  assert.equal(form.dataset.draftState, 'dirty');
  assert.equal(state.requests.length, 1);
});

const browserReleaseUnconfirmed = 'Save not confirmed. Return to the collection, clear filters and check the release before editing again.';
const nativeReleaseUnconfirmed = /^Save not confirmed\..*Do not resubmit\. .*same Release ID in a fresh Caskhead window on the same collection\.$/;
for (const [outcome, response, message, draftState, dataset] of [
  ['success', saved, /^Release saved\./, undefined],
  ['native success', saved, /^Release saved\./, undefined, nativeDataset],
  ['stale response', {status: 409}, 'Release or purchase count changed. Return to the collection and review again.', 'uncertain'],
  ['native 409', {status: 409}, /Your proposal was not saved\./, 'dirty', nativeDataset],
  ['native 404', {status: 404}, 'Release or purchase count changed. Return to the collection and review again.', 'uncertain', nativeDataset],
  ['native timeout', {status: 408}, nativeReleaseUnconfirmed, 'uncertain', nativeDataset],
  ['native server error', {status: 500}, nativeReleaseUnconfirmed, 'uncertain', nativeDataset],
  ['network failure', new Error('network'), browserReleaseUnconfirmed, 'uncertain'],
  ['native network failure', new Error('network'), nativeReleaseUnconfirmed, 'uncertain', nativeDataset],
  ['nonredirect success status', {type: 'basic', status: 200}, browserReleaseUnconfirmed, 'uncertain'],
  ['native nonredirect success status', {type: 'basic', status: 200}, nativeReleaseUnconfirmed, 'uncertain', nativeDataset],
  ['browser 401', {status: 401}, browserRecovery, 'uncertain'],
  ['native 401', {status: 401}, nativeRecovery, 'uncertain', nativeDataset],
  ['rejected save', {status: 422}, browserReleaseUnconfirmed, 'uncertain'],
]) {
  const destinations = ['success', 'stale response', 'native 409', 'network failure', 'native network failure'].includes(outcome)
    ? ['status', 'Return', 'elsewhere', 'background tab', 'pagehide'] : ['Return'];
  for (const destination of destinations) {
    test(`Edit shared release: delayed save ${outcome} updates a live draft without moving focus (${destination})`, async () => {
      let finish;
      const pending = new Promise((resolve, reject) => {
        finish = () => response instanceof Error ? reject(response) : resolve(response);
      });
      let stateAtPost;
      const {state, nodes, form, fields, review, heading, title, window, returnLink} = setup('shared', () => {
        stateAtPost = form.dataset.draftState;
        return pending;
      }, undefined, 0, undefined, dataset);
      const {name, save, edit, result} = nodes;
      await settle();
      assert.equal(form.fire('submit'), true);
      assert.equal(state.requests.length, 1, 'review only reads');
      assert.equal(state.focused, heading);
      assert.deepEqual(state.scrolls, [[heading, {block: 'nearest'}]]);
      state.scrolls.length = 0;

      save.focus();
      const beforeSave = state.focusCalls;
      save.fire('click');
      assert.equal(result.textContent, 'Saving…');
      assert.equal(state.focused, result, 'focus the pending status');
      assert.equal(state.focusCalls, beforeSave + 1);
      assert.equal(save.disabled && edit.disabled, true);
      assert.equal(stateAtPost, 'saving', 'guard state is set before the POST');
      edit.fire('click');
      assert.equal(review.hidden, false, 'disabled Edit cannot reopen the form');
      assert.equal(fields.disabled, true);
      form.fire('input', name);
      form.fire('change', name);
      assert.equal(form.dataset.draftState, 'saving', 'disabled edits do not change the pending state');
      assert.equal(state.focused, result);
      save.fire('click');
      assert.deepEqual(state.requests.map(({options}) => options.method), [undefined, 'POST']);
      assert.deepEqual(state.scrolls, []);

      if (destination === 'Return' || destination === 'pagehide') returnLink.focus();
      if (destination === 'elsewhere') title.focus();
      if (destination === 'background tab') state.pageFocused = false;
      if (destination === 'pagehide') window.fire('pagehide');
      const {focused, focusCalls} = state;
      finish();
      await settle();

      if (destination === 'pagehide') {
        assert.equal(result.textContent, 'Saving…', 'do not update a detached result');
        assert.equal(form.dataset.draftState, 'saving', 'do not update a detached form');
      } else {
        if (typeof message === 'string') assert.equal(result.textContent, message);
        else assert.match(result.textContent, message);
        assert.equal(form.dataset.draftState, draftState);
        assert.equal(Object.hasOwn(form.dataset, 'draftState'), draftState !== undefined);
        form.fire('change', name);
        assert.equal(form.dataset.draftState, draftState, 'disabled edits cannot overwrite the settled state');
      }
      const conflictReview = outcome === 'native 409' && destination !== 'pagehide';
      const uncertainReview = message === nativeReleaseUnconfirmed && destination !== 'pagehide';
      assert.equal(nodes['before-title'].textContent,
        conflictReview || uncertainReview ? 'When opened (may be out of date)' : 'Current');
      assert.equal(nodes['after-title'].textContent,
        conflictReview ? 'Proposed (not saved)' : uncertainReview ? 'Proposed (save not confirmed)' : 'Proposed');
      assert.equal(state.focused, focused, 'a late reply must not move focus');
      assert.equal(state.focusCalls, focusCalls, 'do not refocus even when focus stayed on status');
      assert.deepEqual(state.scrolls, ['status', 'Return'].includes(destination) ? [[focused, {block: 'nearest'}]] : []);
      save.fire('click');
      assert.equal(state.requests.length, 2, 'do not resend the confirmed save');
      assert.deepEqual(state.navigation, []);
    });
  }
}

test('Edit shared release: move the linked alert to the late invalid field and reveal it on Review and link activation', async () => {
  const {state, nodes, form, fields, error, review, heading} = setup('shared');
  await settle();
  const populatedAfter = [], focusedOnReveal = [];
  const replaceChildren = error.replaceChildren.bind(error);
  error.replaceChildren = (...children) => {
    if (children.length) populatedAfter.push(fields.children[fields.children.indexOf(error) - 1]);
    replaceChildren(...children);
  };
  const scrollIntoView = error.scrollIntoView.bind(error);
  error.scrollIntoView = options => {
    focusedOnReveal.push(state.focused);
    scrollIntoView(options);
  };

  const {release_year: year, notes, cask} = nodes;
  const change = (field, value) => { field.value = value; form.fire('input', field); };
  const assertAdjacent = field => {
    assert.equal(fields.children.indexOf(error), fields.children.indexOf(field) + 1, 'alert directly follows ' + field.id);
    assert.equal(fields.children.filter(child => child === error).length, 1);
    assert.equal(form.children.includes(error), false, 'no alert left at the top of the form');
  };
  year.value = '0';
  notes.value = ' \t';
  cask.value = '  First fill\nOak  ';
  assert.equal(form.fire('submit'), true);
  assertAdjacent(year);
  assert.equal(state.focused, year);
  change(year, '2025');
  assert.equal(year.getAttribute('aria-describedby'), null);

  assert.equal(form.fire('submit'), true);
  assertAdjacent(notes);
  assert.deepEqual(populatedAfter, [year, notes], 'move the alert before inserting the link');
  assert.equal(state.focused, notes);
  assert.equal(notes.getAttribute('aria-describedby'), error.id);
  assert.equal(notes.getAttribute('aria-invalid'), 'true');
  assert.equal(error.children.length, 1);
  const [link] = error.children;
  assert.equal(link.href, '#notes');
  link.focus();
  assert.equal(link.fire('click'), true, 'prevent fragment navigation');
  assert.equal(state.focused, notes);
  assert.deepEqual(focusedOnReveal, [year, notes, notes]);
  assert.deepEqual(state.scrolls, [error, year, error, notes, error, notes].map(el => [el, {block: 'nearest'}]));

  const {focusCalls} = state;
  change(notes, '\u0085');
  assert.equal(error.children[0], link, 'still-invalid edits keep the link');
  change(notes, '  Draft notes\nSecond line  ');
  assert.deepEqual(error.children, []);
  assert.equal(notes.getAttribute('aria-describedby'), null);
  assert.equal(notes.getAttribute('aria-invalid'), null);
  assert.equal(state.focused, notes);
  assert.equal(state.focusCalls, focusCalls, 'typing does not call focus');
  assert.equal(state.scrolls.length, 6, 'typing does not scroll');
  assert.equal(review.hidden, true);
  assert.equal(form.fire('submit'), true);
  assert.equal(review.hidden, false);
  assert.equal(state.focused, heading);
  for (const [id, expected] of [['release_year', '2025'], ['cask', '  First fill\nOak  '], ['notes', '  Draft notes\nSecond line  ']]) {
    const terms = nodes.after.children;
    const index = terms.findIndex((term, i) => i % 2 === 0 && term.textContent === id);
    assert.notEqual(index, -1);
    assert.equal(terms[index + 1].textContent, expected);
  }
  assert.equal(state.requests.length, 1, 'review and correction do not write');
});

const maxReleaseNotes = '🥃'.repeat(4095) + '  \n ';
for (const [field, invalidValues, corrected] of [
  ['name', ['\u0085', '', ' \u2003\u0085', 'é'.repeat(257)], '\uFEFF'],
  ['brand', ['\uD800Oak', 'Oak\uDC00', 'Oak\0Rye', '\u0085'], ''],
  ['notes', [maxReleaseNotes + 'x', '\u0085'], maxReleaseNotes],
]) {
  test(`Edit shared release: ${field} errors stay linked until correction and save the exact reviewed text`, async () => {
    const ui = setup('shared');
    const {state, nodes, form, review, heading, csrf} = ui;
    await settle();
    assert.equal(state.requests.length, 1, 'initial release read only');
    const cask = '🥃'.repeat(128); // A supplementary character is four UTF-8 bytes.
    nodes.cask.value = cask;
    exerciseError(ui, nodes[field], invalidValues, corrected, nodes.batch);

    assert.equal(form.fire('submit'), true);
    assert.equal(review.hidden, false);
    assert.equal(state.focused, heading);
    const terms = nodes.after.children;
    const index = terms.findIndex((term, i) => i % 2 === 0 && term.textContent === field);
    assert.notEqual(index, -1);
    assert.equal(terms[index + 1].textContent, corrected || 'Unknown');
    assert.equal(state.requests.length, 1, 'review must not write');

    nodes.save.fire('click');
    nodes.save.fire('click');
    await settle();
    assert.equal(state.requests.length, 2);
    const {url, options} = state.requests[1];
    assert.equal(url, '/owner/release');
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), {
      ...original, batch: original.batch + ' updated', cask, [field]: corrected,
      csrf, release: releaseId, revision, confirm: true,
    });
  });
}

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
