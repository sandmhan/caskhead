// Run with node --test tests/owner-acquisition.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const script = ['price.js', 'owner/acquisition.js'].map(path =>
  readFileSync(resolve(__dirname, '../src/web', path), 'utf8')).join('\n');
const template = readFileSync(resolve(__dirname, '../src/web/owner/acquisition.html'), 'utf8');
const settle = () => new Promise(setImmediate);
const unknownPurchase = {purchase_date: '', cost_minor: '', currency: '', location: ''};
const loaded = original => ({status: 200, json: async () => original});
const firstPurchase = {
  name: 'Sample <Rye>\nReserve', brand: 'Brand  & Co.', status: 'Sealed · 700 of 700 mL remaining',
  bottle: '000000000000000000000000000000a1', release: 'Release ID: 11111111111111111111111111111111',
  location: 'Rack  B', revision: '9007199254740993',
};
const secondPurchase = {...firstPurchase, bottle: '000000000000000000000000000000a2'};
const identity = ({name, brand, status, bottle, location} = firstPurchase) =>
  [name, `${brand} · ${status}`, `Bottle ID: ${bottle}`, `Location: ${location}`];
const readIdentity = ui => ['selected', 'purchase-context', 'purchase-bottle-id', 'purchase-location']
  .map(id => ui.get(id).textContent);
const nativeRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
const nativeDataset = {nativeDesktop: '', nativeRecovery};
const browserRecovery = 'Session expired. Restart Caskhead to sign in.';

function start(load, save = () => ({type: 'opaqueredirect'}), dataset = {},
               {purchases = [firstPurchase], index = 0} = {}) {
  let active, pageFocused = true, inDocument = true;
  let focusCount = 0;
  class Element extends EventTarget {
    constructor(tag, id) {
      super();
      Object.assign(this, {tag, id, children: [], attributes: new Map(), dataset: {}, textContent: '', value: ''});
    }
    get isConnected() { return this === main ? inDocument : Boolean(this.parent?.isConnected); }
    set value(value) { this.rawValue = this.tag === 'textarea' ? value.replace(/\r\n?/g, '\n') : value; }
    get value() { return this.rawValue; }
    append(...children) {
      for (const child of children) { child.parent = this; this.children.push(child); }
    }
    replaceChildren(...children) {
      for (const child of this.children) child.parent = null;
      this.children = [];
      for (const child of children) this.append(...(child.tag === 'fragment' ? child.children.splice(0) : [child]));
    }
    after(node) {
      if (node.parent) node.parent.children.splice(node.parent.children.indexOf(node), 1);
      const index = this.parent.children.indexOf(this);
      this.parent.children.splice(index + 1, 0, node);
      node.parent = this.parent;
    }
    setAttribute(name, value) { this.attributes.set(name, value); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    hasAttribute(name) { return this.attributes.has(name); }
    removeAttribute(name) { this.attributes.delete(name); }
    matches(selector) {
      const prefix = selector.match(/^\[id\^="([^"]+)"\]$/)?.[1];
      return selector === this.tag || selector === '#' + this.id ||
        (selector.startsWith('.') && this.className?.split(/\s+/).includes(selector.slice(1))) ||
        (prefix && this.id?.startsWith(prefix)) ||
        (selector === '[aria-invalid]' && this.hasAttribute('aria-invalid'));
    }
    closest(selector) { return this.matches(selector) ? this : this.parent?.closest(selector); }
    querySelectorAll(selectors) {
      const patterns = selectors.split(',').map(selector => selector.trim().split(/\s+/));
      const matches = child => patterns.some(([outer, inner]) => inner
        ? child.matches(inner) && child.parent?.closest(outer)
        : child.matches(outer));
      const find = node => node.children.flatMap(child => [...(matches(child) ? [child] : []), ...find(child)]);
      return find(this);
    }
    querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null; }
    focus() {
      if (active !== this) active?.dispatchEvent(new Event('blur'));
      active = this;
      focusCount++;
    }
    scrollIntoView({block}) { error.scrolls.push({block, focused: active, field: this}); }
    fire(type) {
      const event = new Event(type, {cancelable: true});
      Object.defineProperty(event, 'target', {value: this});
      this.dispatchEvent(event);
      if (type === 'input' || type === 'change') {
        for (let parent = this.parent; parent; parent = parent.parent) parent.dispatchEvent(event);
      }
      return event;
    }
  }
  const el = (tag, id) => new Element(tag, id);
  const main = el('main'), content = el('fragment');
  const form = Object.assign(el('form'), {action: '/owner/acquisition'});
  const fields = Object.assign(el('fieldset'), {hidden: true, disabled: true});
  const error = el('p', 'purchase-error');
  error.scrolls = [];
  error.scrollIntoView = ({block}) => error.scrolls.push({block, focused: active});
  const date = el('input', 'purchased'), amount = el('input', 'amount');
  const currency = el('select', 'currency'), shelf = el('textarea', 'shelf');
  amount.setAttribute('aria-describedby', 'price-help');
  fields.append(date, amount, el('p', 'price-help'), currency, shelf);
  form.append(error, fields);
  const review = Object.assign(el('section', 'review'), {hidden: true});
  const reviewHeading = el('h2', template.match(/<h2 id="([^"]+)"/)?.[1]);
  reviewHeading.scrolls = [];
  reviewHeading.scrollIntoView = ({block}) => reviewHeading.scrolls.push([block, active === reviewHeading]);
  review.append(reviewHeading);
  for (const [, id, label, list] of template.matchAll(/<h3(?: id="([^"]+)")?>([^<]+)<\/h3>\s*<dl\b[^>]*id="(before|after)"/g)) {
    review.append(Object.assign(el('h3', id), {textContent: label}), el('dl', list));
  }
  review.append(el('button', 'edit'), el('button', 'save'));
  const heading = el('h1', template.match(/<h1 id="([^"]+)"/)?.[1]);
  const result = el('p', 'result'), returnLink = el('a');
  result.textContent = 'Loading purchase…';
  returnLink.href = '/owner/collection';
  returnLink.textContent = 'Return to collection';
  result.nextElementSibling = returnLink;
  returnLink.scrolls = [];
  returnLink.scrollIntoView = ({block}) => returnLink.scrolls.push(block);
  const nav = el('nav');
  const headerHtml = template.match(/<header\b[^>]*>([\s\S]*?)<\/header>/)?.[1] ?? '';
  for (const [, href, textContent] of headerHtml.matchAll(/<a\b[^>]*href="([^"]+)"[^>]*>([^<]+)<\/a>/g)) {
    nav.append(Object.assign(el('a'), {href, textContent}));
  }
  content.append(nav, heading, el('p', 'selected'), el('p', 'purchase-context'),
    el('p', 'purchase-location'), el('p', 'purchase-bottle-id'));
  const disclosure = template.match(/<details\b([^>]*)>([\s\S]*?)<\/details>/);
  if (disclosure) {
    const [, attrs, body] = disclosure;
    const reference = Object.assign(el('details'), {open: /(?:^|\s)open(?:[\s=]|$)/.test(attrs)});
    reference.append(Object.assign(el('summary'), {textContent: body.match(/<summary>([^<]*)<\/summary>/)?.[1]}),
      el('p', body.match(/<p id="([^"]+)"/i)?.[1]));
    content.append(reference);
  }
  content.append(form, review, result, returnLink);
  const text = (tag, textContent, className) => Object.assign(el(tag), {textContent, className});
  const buttons = purchases.map((purchase, n) => {
    const card = el('li'), release = el('div', `release-${n}`), details = el('div', `details-${n}`);
    const name = text('h2', purchase.name), brand = text('p', purchase.brand);
    const reference = text('p', purchase.release, 'bottle-id');
    release.append(name, ...(purchase.referenceBeforeBrand ? [reference, brand] : [brand, reference]));
    details.append(text('p', purchase.status), text('p', `Bottle ID: ${purchase.bottle}`, 'bottle-id'),
      text('p', `Location: ${purchase.location}`));
    const button = Object.assign(el('button'), {dataset: {purchase: purchase.bottle, revision: purchase.revision}});
    card.append(release, details, button);
    main.append(card);
    return button;
  });
  const document = {
    documentElement: {dataset},
    querySelector: selector => ({'[name=csrf]': {value: 'csrf-token'}, main, '#purchase-editor': {content}})[selector],
    querySelectorAll: selector => selector === 'button[data-purchase]' ? buttons : [],
    createElement: el,
    get activeElement() { return active; },
    hasFocus: () => pageFocused,
  };
  const window = new EventTarget();
  const location = {origin: 'http://localhost', href: 'http://localhost/owner/collection'};
  window.location = location;
  result.scrollIntoView = ({block}) => { result.scrollBlock = block; result.scrollCount = (result.scrollCount ?? 0) + 1; };
  // history.js clears the document on pagehide, detaching main and its descendants.
  window.addEventListener('pagehide', () => { inDocument = false; });
  const requests = [];
  const fetch = async (url, options) => {
    requests.push({url, options});
    return options.method === 'POST' ? save() : load();
  };
  runInNewContext(script, {document, window, fetch, TextEncoder, location});
  buttons[index].fire('click');
  return {form, fields, error, date, amount, currency, shelf, review, requests, heading, result, returnLink, window,
    get: id => main.querySelector('#' + id), reference: main.querySelector('details'),
    active: () => active, focusCount: () => focusCount,
    navLink: href => main.querySelector('nav')?.children.find(link => link.href === href),
    blurPage: () => { pageFocused = false; }};
}

async function open(original = unknownPurchase, save, dataset, collection) {
  const ui = start(() => loaded(original), save, dataset, collection);
  await settle();
  assert.equal(ui.fields.disabled, false, 'the editor loaded');
  return ui;
}

test('purchase identity and a closed native Release ID disclosure precede the form and review', () => {
  assert.match(template, /<div class="record-panel">[\s\S]*id="selected"[\s\S]*id="purchase-context"[\s\S]*id="purchase-location"[\s\S]*id="purchase-bottle-id" class="bottle-id"[\s\S]*<details class="release-reference"><summary>Release ID<\/summary>\s*<p id="purchase-release-id" class="bottle-id"><\/p>\s*<\/details>\s*<\/div>\s*<form\b/);
});

for (const [index, purchase] of [firstPurchase, secondPurchase].entries()) {
  test(`same-name purchase ${index + 1} keeps its full distinct Bottle ID and context during edit and review`, async () => {
    const ui = await open({...unknownPurchase, location: purchase.location}, undefined, undefined,
      {purchases: [firstPurchase, secondPurchase], index});
    assert.deepEqual(readIdentity(ui), identity(purchase));
    assert.equal(ui.reference?.open, false);
    assert.equal(ui.reference.querySelector('p').textContent, purchase.release);
    assert.equal(ui.requests[0].options.headers['X-Caskhead-Bottle'], purchase.bottle);
    update(ui.shelf, 'Draft shelf');
    ui.form.fire('submit');
    assert.equal(ui.review.hidden, false);
    assert.deepEqual(readIdentity(ui), identity(purchase));
    assert.equal(ui.reference.open, false);
    assert.equal(ui.get('after').children.at(-1).textContent, 'Draft shelf');
    assert.equal(ui.requests.length, 1, 'review does not send a request');
  });
}

test('purchase selects the release reference by card structure and copies literal text intact', async () => {
  const purchase = {...firstPurchase, brand: 'Release ID: <Brand  & Co.>',
    release: 'Reference: <synthetic>&\n  11111111111111111111111111111111', referenceBeforeBrand: true};
  const ui = await open(unknownPurchase, undefined, undefined, {purchases: [purchase]});
  assert.deepEqual(readIdentity(ui), identity(purchase));
  const reference = ui.reference.querySelector('p');
  assert.equal(reference.textContent, purchase.release);
  assert.equal(reference.innerHTML, undefined, 'the simulator did not receive an HTML assignment');
});

test('toggling Release ID leaves the pristine form, edited inputs and reviewed draft unchanged', async () => {
  const original = {...unknownPurchase, location: firstPurchase.location};
  const ui = await open(original);
  const toggle = () => {
    // Model the native disclosure change without claiming browser keyboard coverage.
    for (const open of [true, false]) {
      ui.reference.open = open;
      ui.reference.fire('toggle');
      assert.equal(ui.reference.open, open);
      assert.equal(ui.requests.length, 1, 'toggle sends no request');
    }
  };
  assert.ok(ui.reference);
  toggle();
  stillEditing(ui);
  assert.equal(ui.form.dataset.draftState, undefined);
  assert.equal(ui.shelf.value, original.location);
  update(ui.shelf, 'Draft  shelf');
  toggle();
  stillEditing(ui);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.equal(ui.shelf.value, 'Draft  shelf');
  ui.form.fire('submit');
  toggle();
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.equal(ui.get('after').children.at(-1).textContent, 'Draft  shelf');
  ui.get('save').fire('click');
  await settle();
  assert.equal(ui.requests.length, 2);
  assert.deepEqual(JSON.parse(ui.requests[1].options.body), {
    ...original, location: 'Draft  shelf', csrf: 'csrf-token', bottle: firstPurchase.bottle,
    revision: firstPurchase.revision, confirm: true,
  });
});

function assertReadOnly(ui) {
  assert.equal(ui.fields.hidden, true);
  assert.equal(ui.fields.disabled, true);
  ui.form.fire('submit');
  ui.get('save').fire('click');
  assert.equal(ui.review.hidden, true);
  assert.deepEqual(ui.requests.map(({url, options}) => [url, options.method ?? 'GET']), [['/owner/acquisition', 'GET']]);
}

for (const [reason, load, message, dataset] of [
  ['stale revision', () => ({status: 409}), /Bottle changed or unavailable/],
  ['native stale revision', () => ({status: 409}), /Bottle changed or unavailable/, nativeDataset],
  ['missing bottle', () => ({status: 404}), /Bottle changed or unavailable/],
  ['browser 401', () => ({status: 401}), browserRecovery],
  ['native 401', () => ({status: 401}), nativeRecovery, nativeDataset],
  ['unexpected status', () => ({status: 503}), /Cannot load this purchase/],
  ['network error', () => Promise.reject(new TypeError('offline')), /Cannot load this purchase/],
  ['invalid purchase data', () => loaded({...unknownPurchase, cost_minor: 1}), /Cannot load this purchase/],
]) {
  test(`purchase load focuses the error for ${reason} if the heading still has focus`, async () => {
    const ui = start(load, undefined, dataset);
    assert.equal(ui.active(), ui.heading);
    await settle();
    if (typeof message === 'string') assert.equal(ui.result.textContent, message);
    else assert.match(ui.result.textContent, message);
    assert.deepEqual(readIdentity(ui), identity());
    assert.equal(ui.form.dataset.draftState, undefined);
    assertReadOnly(ui);
    assert.ok(ui.active() === ui.result, 'the load error receives focus');
    assert.equal(ui.result.scrollBlock, 'nearest');
  });
}

test('purchase load failure preserves focus on Return to collection', async () => {
  const ui = start(() => ({status: 409}));
  ui.returnLink.focus();
  await settle();
  assert.match(ui.result.textContent, /Bottle changed or unavailable/);
  assert.equal(ui.active(), ui.returnLink);
  assert.equal(ui.result.scrollBlock, undefined);
  assertReadOnly(ui);
});

for (const [href, response] of [['/owner/collection', loaded(unknownPurchase)], ['/owner', {status: 409}]]) {
  test(`delayed purchase load leaves focus and scroll on the header link to ${href}`, async () => {
    const reply = Promise.withResolvers();
    const ui = start(() => reply.promise);
    const link = ui.navLink(href);
    assert.ok(link, 'header link is available during loading');
    link.focus();
    const focusCount = ui.focusCount();
    assert.deepEqual({...ui.requests[0].options.headers}, {
      'X-Caskhead-Csrf': 'csrf-token', 'X-Caskhead-Bottle': firstPurchase.bottle, 'X-Caskhead-Revision': firstPurchase.revision,
    });
    reply.resolve(response);
    await settle();
    assert.equal(ui.active(), link);
    assert.equal(ui.focusCount(), focusCount);
    assert.equal(ui.result.scrollCount, undefined);
    assert.deepEqual(ui.error.scrolls, []);
    if (response.status === 200) assert.equal(ui.fields.disabled, false);
    else {
      assertReadOnly(ui);
      assert.match(ui.result.textContent, /Bottle changed or unavailable/);
    }
  });
}

for (const [action, move] of [
  ['leaving the document active in the background', ui => ui.blurPage()],
  ['returning to the heading via Skip to content', ui => {
    const skip = ui.navLink('#' + ui.heading.id);
    assert.ok(skip, 'skip link points at the focused editor heading');
    skip.focus();
    // Model the fragment navigation's native transfer to its heading target.
    ui.heading.focus();
  }],
]) {
  test(`delayed purchase load failure honors ${action}`, async () => {
    const reply = Promise.withResolvers();
    const ui = start(() => reply.promise);
    move(ui);
    const focusCount = ui.focusCount();
    reply.resolve({status: 409});
    await settle();
    assert.ok(ui.active() === ui.heading, 'settlement does not take focus from the heading');
    assert.equal(ui.focusCount(), focusCount);
    assert.equal(ui.result.scrollCount, undefined);
    assert.match(ui.result.textContent, /Bottle changed or unavailable/);
    assertReadOnly(ui);
  });
}

test('purchase load failure does not move focus after page exit', async () => {
  const ui = start(() => Promise.reject(new TypeError('offline')));
  assert.equal(ui.active(), ui.heading);
  ui.window.dispatchEvent(new Event('pagehide'));
  await settle();
  assert.equal(ui.focusCount(), 1, 'no focus call after pagehide');
  assert.equal(ui.result.textContent, 'Loading purchase…');
  assertReadOnly(ui);
});

test('successful purchase load leaves focus on the heading and enables the editor without a draft', async () => {
  const reply = Promise.withResolvers();
  const ui = start(() => reply.promise);
  assert.equal(ui.form.dataset.draftState, undefined, 'loading is not an edit');
  reply.resolve(loaded({purchase_date: '2024-02-29', cost_minor: '0', currency: 'JPY', location: 'Shelf A'}));
  await settle();
  assert.equal(ui.active(), ui.heading);
  assert.equal(ui.fields.hidden, false);
  assert.equal(ui.fields.disabled, false);
  assert.equal(ui.result.textContent, '');
  assert.equal(ui.shelf.value, 'Shelf A');
  assert.equal(ui.form.dataset.draftState, undefined, 'initial values are not edits');
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.requests[0].options.method ?? 'GET', 'GET');
});

test('a purchase body received after page exit does not populate or enable the editor', async () => {
  const body = Promise.withResolvers();
  let reading = false;
  const ui = start(() => ({status: 200, json() { reading = true; return body.promise; }}));
  await settle();
  assert.equal(reading, true);
  ui.window.dispatchEvent(new Event('pagehide'));
  body.resolve({...unknownPurchase, location: 'Late location'});
  await settle();
  assert.equal(ui.shelf.value, '');
  assert.equal(ui.result.textContent, 'Loading purchase…');
  assert.equal(ui.form.dataset.draftState, undefined);
  assert.equal(ui.focusCount(), 1);
  assertReadOnly(ui);
});

for (const event of ['input', 'change']) {
  test(`purchase ${event} marks the live editing form dirty without reviewing or writing`, async () => {
    const ui = await open();
    update(ui.shelf, 'New shelf', event);
    assert.equal(ui.form.dataset.draftState, 'dirty');
    stillEditing(ui);
  });
}

test('only valid purchase review marks a pristine form dirty and Edit keeps it dirty', async () => {
  const ui = await open();
  ui.date.value = '2024-02-30'; // No input event, so only review can mark the form.
  ui.form.fire('submit');
  assert.equal(ui.form.dataset.draftState, undefined);
  stillEditing(ui);
  ui.date.value = '2024-02-29';
  ui.form.fire('submit');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.active(), ui.review.querySelector('h2'));
  assert.equal(ui.requests.length, 1);
  ui.get('edit').fire('click');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  stillEditing(ui);
});

for (const [name, response, message, dataset] of [
  ['success', {type: 'opaqueredirect'}, 'Purchase saved. Return to the collection and clear filters if needed.'],
  ['browser stale', {status: 409}, 'Bottle changed or unavailable. Return to the collection and check the current bottle.'],
  ['native missing', {status: 404}, 'Bottle changed or unavailable. Return to the collection and check the current bottle.', nativeDataset],
  ['browser 401', {status: 401}, browserRecovery],
  ['native 401', {status: 401}, nativeRecovery, nativeDataset],
  ['unexpected success status', {status: 200}, 'Save not confirmed. Return to the collection, clear filters and check the purchase before editing again.'],
  ['network failure', null, 'Save not confirmed. Return to the collection, clear filters and check the purchase before editing again.'],
  ['native network failure', null, 'Save not confirmed. It may have succeeded. Do not resubmit. Keep this review open. Compare purchase details for the same Bottle ID in a fresh Caskhead window on the same collection.', nativeDataset],
]) {
  for (const focusMoves of [true, false]) {
    test(`delayed purchase save ${name} ${focusMoves ? 'preserves Return focus' : 'keeps status focused'}`, async () => {
      let resolveSave, rejectSave;
      const pending = new Promise((resolve, reject) => { resolveSave = resolve; rejectSave = reject; });
      let stateAtSend;
      const ui = await open(unknownPurchase, () => {
        stateAtSend = ui.form.dataset.draftState;
        return pending;
      }, dataset);
      ui.form.fire('submit');
      ui.get('save').fire('click');
      assert.equal(ui.result.textContent, 'Saving…');
      assert.equal(stateAtSend, 'saving', 'the form is guarded before the request is sent');
      assert.equal(ui.active(), ui.result, 'Saving status receives focus immediately');
      assert.equal(ui.get('save').disabled, true);
      assert.equal(ui.get('edit').disabled, true);
      ui.shelf.fire('change');
      assert.equal(ui.form.dataset.draftState, 'saving', 'disabled fields cannot replace the pending state');
      ui.get('save').fire('click');
      assert.equal(ui.requests.length, 2, 'only one POST while pending');
      if (focusMoves) ui.returnLink.focus();
      const focusCount = ui.focusCount();
      if (response) resolveSave(response);
      else rejectSave(new TypeError('offline'));
      await settle();
      assert.equal(ui.result.textContent, message);
      assert.equal(ui.review.querySelector('h3').textContent,
        name === 'native network failure' ? 'When opened (may be out of date)' : 'Current');
      assert.equal(ui.form.dataset.draftState, name === 'success' ? undefined : 'uncertain');
      assert.equal(ui.active(), focusMoves ? ui.returnLink : ui.result);
      assert.equal(ui.focusCount(), focusCount, 'settlement never calls focus');
      assert.equal(ui.result.scrollCount ?? 0, focusMoves ? 0 : 1);
      assert.deepEqual(ui.returnLink.scrolls, focusMoves ? ['nearest'] : []);
      if (!focusMoves) assert.equal(ui.result.scrollBlock, 'nearest');
      ui.get('save').fire('click');
      assert.equal(ui.requests.length, 2, 'no retry after settlement');
      assert.equal(ui.requests[1].options.method, 'POST');
      assert.deepEqual(JSON.parse(ui.requests[1].options.body), {
        ...unknownPurchase, csrf: 'csrf-token', bottle: firstPurchase.bottle,
        revision: firstPurchase.revision, confirm: true,
      });
    });
  }
}

for (const [outcome, status, moveFocus] of [
  ['stale', 409, false], ['stale', 409, true],
  ['lost', null, false], ['lost', null, true],
  ['timed out', 408, false], ['unexpected 200', 200, true],
]) {
  test(`native ${outcome} purchase save keeps a locked review with ${moveFocus ? 'Return' : 'status'} focused`, async () => {
    const original = {purchase_date: '2024-02-29', cost_minor: '4900', currency: 'USD', location: 'Old shelf'};
    const draft = {purchase_date: '2025-03-01', cost_minor: '1250', currency: 'USD', location: 'Proposed <shelf>'};
    const reply = Promise.withResolvers();
    const ui = await open(original, () => reply.promise, nativeDataset,
      {purchases: [firstPurchase, secondPurchase], index: 1});
    update(ui.date, draft.purchase_date);
    update(ui.amount, '12.50');
    update(ui.shelf, draft.location);
    ui.form.fire('submit');
    ui.get('save').fire('click');
    const [current, proposed] = ui.review.querySelectorAll('h3');
    assert.equal(current.textContent, 'Current');
    const page = ui.window.location.href;
    const focusTarget = moveFocus ? ui.returnLink : ui.result;
    if (moveFocus) focusTarget.focus();
    const focusCount = ui.focusCount();

    if (status === null) reply.reject(new TypeError('offline'));
    else reply.resolve({status});
    await settle();

    assert.match(current.textContent, /when opened.*may be out of date/i);
    if (status === 409) {
      assert.equal(proposed.textContent, 'Proposed (not saved)');
      assert.match(ui.result.textContent, /not saved/i);
      assert.equal(ui.form.dataset.draftState, 'dirty', 'departure treats a rejected proposal as an unsaved draft');
    } else {
      assert.equal(proposed.textContent, 'Proposed');
      assert.match(ui.result.textContent, /^Save not confirmed\. It may have succeeded\./);
      assert.match(ui.result.textContent, /do not resubmit/i);
      assert.doesNotMatch(ui.result.textContent, /not saved|failed|return to the collection/i);
      assert.equal(ui.form.dataset.draftState, 'uncertain', 'departure still guards the unconfirmed write');
    }
    const reviewedValues = id => ui.get(id).querySelectorAll('dd').map(value => value.textContent);
    const originalValues = [original.purchase_date, '$49.00', original.location];
    const proposedValues = [draft.purchase_date, '$12.50', draft.location];
    assert.deepEqual(reviewedValues('before'), originalValues);
    assert.deepEqual(reviewedValues('after'), proposedValues);
    assert.equal(ui.review.hidden, false);
    assert.deepEqual(readIdentity(ui), identity(secondPurchase));
    assert.match(ui.result.textContent, /keep this review open.*same Bottle ID.*fresh Caskhead window.*same collection/i);
    for (const value of [...originalValues, ...proposedValues, secondPurchase.bottle, 'csrf-token', secondPurchase.revision]) {
      assert.ok(!ui.result.textContent.includes(value), 'the status does not repeat private values');
    }
    assert.equal(ui.active(), focusTarget);
    assert.equal(ui.focusCount(), focusCount);
    assert.equal(ui.result.scrollCount ?? 0, moveFocus ? 0 : 1);
    assert.deepEqual(ui.returnLink.scrolls, moveFocus ? ['nearest'] : []);
    assert.equal(ui.window.location.href, page, 'no automatic navigation');
    assert.equal(ui.get('save').disabled, true);
    assert.equal(ui.get('edit').disabled, true);
    ui.get('save').fire('click');
    ui.get('edit').fire('click');
    ui.form.fire('submit');
    assert.equal(ui.fields.disabled, true);
    assert.deepEqual(ui.requests.map(({url, options}) => [url, options.method ?? 'GET']),
      [['/owner/acquisition', 'GET'], ['/owner/acquisition', 'POST']]);
    assert.deepEqual(JSON.parse(ui.requests[1].options.body), {
      ...draft, csrf: 'csrf-token', bottle: secondPurchase.bottle, revision: secondPurchase.revision, confirm: true,
    });
  });
}

test('purchase review retains identity and navigation; a lost save reply does not move Owner session focus', async () => {
  const reply = Promise.withResolvers();
  const ui = await open(unknownPurchase, () => reply.promise);
  assert.deepEqual(readIdentity(ui), identity());
  const owner = ui.navLink('/owner');
  assert.ok(owner, 'Owner session is available before review');
  ui.form.fire('submit');
  assert.equal(ui.active(), ui.review.querySelector('h2'));
  assert.deepEqual(ui.active().scrolls, [['nearest', true]]);
  assert.deepEqual(readIdentity(ui), identity());
  assert.equal(ui.navLink('/owner'), owner);
  assert.equal(ui.requests.length, 1, 'review does not write');
  ui.get('save').fire('click');
  owner.focus();
  const focusCount = ui.focusCount();
  reply.reject(new TypeError('offline'));
  await settle();
  assert.match(ui.result.textContent, /Save not confirmed/);
  assert.equal(ui.active(), owner);
  assert.equal(ui.focusCount(), focusCount);
  assert.equal(ui.result.scrollCount, undefined);
  assert.deepEqual(ui.error.scrolls, []);
  ui.get('save').fire('click');
  assert.equal(ui.requests.length, 2, 'lost reply does not enable another POST');
});

test('delayed purchase save does not scroll an unfocused document', async () => {
  const reply = Promise.withResolvers();
  const ui = await open(unknownPurchase, () => reply.promise);
  ui.form.fire('submit');
  ui.get('save').fire('click');
  assert.equal(ui.active(), ui.result);
  ui.blurPage();
  const focusCount = ui.focusCount();
  reply.resolve({type: 'opaqueredirect'});
  await settle();
  assert.match(ui.result.textContent, /Purchase saved/);
  assert.equal(ui.active(), ui.result);
  assert.equal(ui.focusCount(), focusCount);
  assert.equal(ui.result.scrollCount, undefined);
});

for (const [name, settleReply, dataset, beforePagehide] of [
  ['confirmed', reply => reply.resolve({type: 'opaqueredirect'})],
  ['lost', reply => reply.reject(new TypeError('offline'))],
  ['native stale', reply => reply.resolve({status: 409}), nativeDataset],
  ['native lost', reply => reply.reject(new TypeError('offline')), nativeDataset],
  ['native lost after Leave page', reply => reply.reject(new TypeError('offline')), nativeDataset, true],
]) {
  test(`delayed ${name} purchase save does not update the departing editor`, async () => {
    const reply = Promise.withResolvers();
    const ui = await open(unknownPurchase, () => reply.promise, dataset);
    ui.form.fire('submit');
    ui.get('save').fire('click');
    const stateAtExit = ui.form.dataset.draftState;
    if (beforePagehide) {
      // The shared departure guard sets this when the owner chooses Leave page.
      ui.form.dataset.leaveRequested = 'true';
    } else ui.window.dispatchEvent(new Event('pagehide'));
    const focusCount = ui.focusCount();
    settleReply(reply);
    await settle();
    assert.equal(ui.result.textContent, 'Saving…');
    assert.equal(ui.review.querySelector('h3').textContent, 'Current');
    assert.equal(stateAtExit, 'saving');
    assert.equal(ui.form.dataset.draftState, stateAtExit);
    assert.equal(ui.focusCount(), focusCount);
    assert.equal(ui.result.scrollCount ?? 0, 0);
    assert.equal(ui.requests.length, 2);
  });
}

function update(field, value, event = 'input') { field.value = value; field.fire(event); }

function linkedError(ui, field, message) {
  assert.equal(ui.error.children.length, 1, 'exactly one linked error');
  assert.equal(ui.error.parent, field.parent, 'error shares the invalid input parent');
  assert.equal(field.parent.children[field.parent.children.indexOf(field) + 1], ui.error, 'error follows the invalid input');
  const [link] = ui.error.children;
  assert.equal(link.tag, 'a');
  assert.equal(link.href, '#' + field.id);
  assert.match(link.textContent, message);
  assert.equal(field.getAttribute('aria-invalid'), 'true');
  const describedBy = field.getAttribute('aria-describedby').split(/\s+/);
  assert.ok(describedBy.includes(ui.error.id));
  if (field === ui.amount) assert.ok(describedBy.includes('price-help'));
  return link;
}

function unmarked(ui, field) {
  assert.equal(field.getAttribute('aria-invalid'), null);
  assert.equal(field.getAttribute('aria-describedby'), field === ui.amount ? 'price-help' : null);
}

function stillEditing(ui) {
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.fields.disabled, false);
  assert.equal(ui.requests.length, 1, 'no write before explicit review and save');
}

test('late validation and link activation reveal the adjacent alert; live correction never scrolls or steals focus', async () => {
  const ui = await open();
  update(ui.date, '2024-02-29');
  update(ui.amount, '0');
  update(ui.currency, 'JPY', 'change');
  update(ui.shelf, ' ');
  ui.form.fire('submit');
  const link = linkedError(ui, ui.shelf, /512 UTF-8 bytes/);
  assert.equal(ui.active(), ui.shelf);
  const reveal = [{block: 'nearest', focused: ui.shelf}, {block: 'nearest', focused: ui.shelf, field: ui.shelf}];
  assert.deepEqual(ui.error.scrolls, reveal);
  ui.date.focus();
  assert.equal(link.fire('click').defaultPrevented, true);
  assert.equal(ui.active(), ui.shelf);
  assert.deepEqual(ui.error.scrolls, [...reveal, ...reveal]);
  ui.date.focus();
  const focusCount = ui.focusCount();
  update(ui.shelf, '  ');
  assert.equal(linkedError(ui, ui.shelf, /512 UTF-8 bytes/), link);
  update(ui.shelf, 'Shelf A');
  assert.equal(ui.error.children.length, 0);
  assert.equal(ui.focusCount(), focusCount);
  assert.equal(ui.active(), ui.date);
  assert.equal(ui.error.scrolls.length, 4);
  assert.deepEqual([ui.date.value, ui.amount.value, ui.currency.value, ui.shelf.value], ['2024-02-29', '0', 'JPY', 'Shelf A']);
  unmarked(ui, ui.shelf);
  stillEditing(ui);
});

test('typing a third leading zero keeps linked amount feedback and price help until corrected', async () => {
  const ui = await open();
  update(ui.currency, 'USD', 'change');
  update(ui.amount, '00');
  assert.equal(ui.error.children.length, 0, 'no feedback before submit');
  ui.form.fire('submit');
  assert.equal(ui.active(), ui.amount);
  const link = ui.error.children[0];
  const beforeTyping = ui.focusCount();
  update(ui.amount, '000');
  assert.equal(linkedError(ui, ui.amount, /without leading zeros/), link);
  assert.equal(ui.focusCount(), beforeTyping);
  ui.date.focus();
  update(ui.date, 'invalid');
  assert.equal(linkedError(ui, ui.amount, /without leading zeros/), link);
  assert.equal(ui.active(), ui.date);
  assert.equal(link.fire('click').defaultPrevented, true);
  assert.equal(ui.active(), ui.amount);
  const beforeCorrection = ui.focusCount();
  update(ui.amount, '0');
  assert.equal(ui.error.children.length, 0);
  unmarked(ui, ui.amount);
  unmarked(ui, ui.date);
  assert.equal(ui.focusCount(), beforeCorrection);
  stillEditing(ui);
});

test('clearing either side of a reported incomplete price pair resolves it without moving focus', async () => {
  const ui = await open();
  update(ui.amount, '0');
  ui.form.fire('submit');
  assert.equal(ui.active(), ui.currency);
  linkedError(ui, ui.currency, /Choose a currency/);
  ui.amount.focus();
  const beforeClearAmount = ui.focusCount();
  update(ui.amount, '');
  assert.equal(ui.error.children.length, 0);
  unmarked(ui, ui.currency);
  assert.equal(ui.focusCount(), beforeClearAmount);
  update(ui.currency, 'USD', 'change');
  assert.equal(ui.error.children.length, 0);
  ui.form.fire('submit');
  assert.equal(ui.active(), ui.amount);
  linkedError(ui, ui.amount, /Enter a price or choose Unknown/);
  ui.currency.focus();
  const beforeClearCurrency = ui.focusCount();
  update(ui.currency, '', 'change');
  assert.equal(ui.error.children.length, 0);
  unmarked(ui, ui.amount);
  assert.equal(ui.focusCount(), beforeClearCurrency);
  stillEditing(ui);
});

test('editing a reported price pair updates the link and ARIA if the invalid field changes', async () => {
  const ui = await open();
  update(ui.amount, '00');
  ui.form.fire('submit');
  const link = linkedError(ui, ui.amount, /without leading zeros/);
  ui.currency.focus();
  const beforeCurrency = ui.focusCount();
  update(ui.currency, 'JPY', 'change');
  assert.equal(linkedError(ui, ui.amount, /without leading zeros/), link);
  update(ui.currency, '', 'change');
  assert.equal(ui.focusCount(), beforeCurrency);
  ui.amount.focus();
  const beforeTyping = ui.focusCount();
  update(ui.amount, '0');
  linkedError(ui, ui.currency, /Choose a currency/);
  assert.equal(ui.error.scrolls.length, 2, 'moving feedback on live input does not scroll');
  unmarked(ui, ui.amount);
  update(ui.amount, '9223372036854775808');
  linkedError(ui, ui.amount, /without leading zeros/);
  unmarked(ui, ui.currency);
  update(ui.amount, '9223372036854775807');
  linkedError(ui, ui.currency, /Choose a currency/);
  unmarked(ui, ui.amount);
  assert.equal(ui.focusCount(), beforeTyping);
  ui.currency.focus();
  const beforeCorrection = ui.focusCount();
  update(ui.currency, 'JPY', 'change');
  assert.equal(ui.error.children.length, 0);
  unmarked(ui, ui.currency);
  assert.equal(ui.focusCount(), beforeCorrection);
  stillEditing(ui);
});

test('reported date and location errors stay linked through still-invalid edits', async () => {
  const ui = await open();
  update(ui.date, '2024-02-30');
  update(ui.shelf, ' ');
  ui.form.fire('submit');
  assert.equal(ui.active(), ui.date);
  const dateLink = linkedError(ui, ui.date, /real date/);
  const beforeDate = ui.focusCount();
  update(ui.date, '2024-02-3');
  assert.equal(linkedError(ui, ui.date, /real date/), dateLink);
  update(ui.date, '2024-02-29');
  assert.equal(ui.error.children.length, 0, 'do not surface the unrelated location error yet');
  unmarked(ui, ui.date);
  unmarked(ui, ui.shelf);
  assert.equal(ui.focusCount(), beforeDate);
  ui.form.fire('submit');
  assert.equal(ui.active(), ui.shelf);
  const locationLink = linkedError(ui, ui.shelf, /512 UTF-8 bytes/);
  const beforeLocation = ui.focusCount();
  update(ui.shelf, 'é'.repeat(257));
  assert.equal(linkedError(ui, ui.shelf, /512 UTF-8 bytes/), locationLink);
  update(ui.shelf, 'é'.repeat(256));
  assert.equal(ui.error.children.length, 0);
  unmarked(ui, ui.shelf);
  assert.equal(ui.focusCount(), beforeLocation);
  stillEditing(ui);
});

for (const [name, invalid, message] of [
  ['U+0085 alone', '\u0085', /512 UTF-8 bytes/],
  ['a lone high surrogate', 'Shelf \uD800', /invalid characters/],
  ['a lone low surrogate', '\uDFFF Shelf', /invalid characters/],
  ['a null character', 'Shelf\0A', /invalid characters/],
  ['513 UTF-8 bytes', '🪵'.repeat(128) + ' ', /512 UTF-8 bytes/],
]) {
  test(`Location rejects ${name} before review and keeps its error linked until correction`, async () => {
    const ui = await open();
    update(ui.shelf, invalid);
    ui.form.fire('submit');
    stillEditing(ui);
    assert.equal(ui.active(), ui.shelf);
    const link = linkedError(ui, ui.shelf, message);

    ui.date.focus();
    update(ui.date, '2024-02-29');
    assert.equal(linkedError(ui, ui.shelf, message), link);
    assert.equal(ui.active(), ui.date);
    assert.equal(link.fire('click').defaultPrevented, true);
    assert.equal(ui.active(), ui.shelf);
    const beforeCorrection = ui.focusCount();
    update(ui.shelf, ' \t\u0085\n\u2003');
    assert.equal(linkedError(ui, ui.shelf, /512 UTF-8 bytes/), link);
    update(ui.shelf, '\uFEFF');
    assert.equal(ui.error.children.length, 0);
    unmarked(ui, ui.shelf);
    assert.equal(ui.focusCount(), beforeCorrection);
    ui.get('save').fire('click');
    stillEditing(ui);
  });
}

for (const [name, location] of [
  ['U+FEFF alone', '\uFEFF'],
  ['edited multiline text at 512 UTF-8 bytes', ' \u0085\uFEFF\n' + '🪵'.repeat(126) + ' '],
  ['an empty location clearing the saved value', ''],
]) {
  test(`Location reviews and explicitly saves ${name} without rewriting it`, async () => {
    const original = {purchase_date: '2024-02-29', cost_minor: '0', currency: 'JPY', location: 'Old shelf'};
    const ui = await open(original);
    update(ui.shelf, location);
    ui.get('save').fire('click');
    stillEditing(ui);
    ui.form.fire('submit');
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.active(), ui.review.querySelector('h2'));
    assert.equal(ui.get('after').children.at(-1).textContent, location || 'Unknown');
    assert.equal(ui.requests.length, 1);
    ui.get('save').fire('click');
    await settle();
    assert.equal(ui.requests.length, 2);
    const {url, options} = ui.requests[1];
    assert.equal(url, '/owner/acquisition');
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), {
      ...original, location, csrf: 'csrf-token', bottle: firstPurchase.bottle,
      revision: firstPurchase.revision, confirm: true,
    });
  });
}

test('purchase price hints distinguish USD from whole minor units', () => {
  assert.match(template, /id="amount" inputmode="decimal" aria-describedby="price-help"/);
  assert.match(template, /id="price-help">[^<]*USD[^<]*49\.00[^<]*whole minor units/);
  assert.doesNotMatch(template, /Price in minor units/);
});

for (const [typed, display, minor] of [
  ['49', '$49.00', '4900'], ['12.5', '$12.50', '1250'], ['0', '$0.00', '0'],
  ['0.05', '$0.05', '5'], ['92233720368547758.07', '$92233720368547758.07', '9223372036854775807'],
]) {
  test(`stored USD 4900 loads as 49.00 and ${typed} saves exactly`, async () => {
    const ui = await open({...unknownPurchase, cost_minor: '4900', currency: 'USD'});
    assert.equal(ui.amount.value, '49.00');
    update(ui.amount, typed);
    ui.form.fire('submit');
    assert.equal(ui.get('before').children[3].textContent, '$49.00');
    assert.equal(ui.get('after').children[3].textContent, display);
    assert.equal(ui.requests.length, 1);
    ui.get('save').fire('click');
    await settle();
    assert.equal(JSON.parse(ui.requests[1].options.body).cost_minor, minor);
    const reopened = await open({...unknownPurchase, cost_minor: minor, currency: 'USD'});
    assert.equal(reopened.amount.value, display.slice(1));
  });
}

test('purchase rejects excess USD precision and overflow and never reinterprets a draft', async () => {
  const ui = await open({...unknownPurchase, cost_minor: '4900', currency: 'USD'});
  for (const invalid of ['1.001', '92233720368547758.08']) {
    update(ui.amount, invalid);
    ui.form.fire('submit');
    linkedError(ui, ui.amount, /decimal/);
    stillEditing(ui);
  }
  update(ui.amount, '49');
  update(ui.currency, 'JPY', 'change');
  ui.form.fire('submit');
  linkedError(ui, ui.currency, /Clear the amount/);
  update(ui.currency, 'USD', 'change');
  unmarked(ui, ui.currency);
  update(ui.amount, '');
  update(ui.currency, 'JPY', 'change');
  update(ui.amount, '49');
  ui.form.fire('submit');
  assert.equal(ui.get('after').children[3].textContent, '49 JPY (minor units)');
  assert.equal(ui.requests.length, 1);
});

test('review and explicit save preserve exact minor units and untouched location bytes', async () => {
  const original = {purchase_date: '2000-02-29', cost_minor: '9007199254740993', currency: 'JPY', location: ' Shelf A\r\nShelf B\rShelf C '};
  const ui = await open(original);
  assert.equal(ui.amount.value, original.cost_minor);
  assert.equal(ui.shelf.value, ' Shelf A\nShelf B\nShelf C ');
  update(ui.amount, '9223372036854775807');
  ui.get('save').fire('click');
  stillEditing(ui);
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.active(), ui.review.querySelector('h2'));
  const proposed = ui.get('after').children.filter(child => child.tag === 'dd');
  assert.deepEqual(proposed.map(child => child.textContent), [original.purchase_date, '9223372036854775807 JPY (minor units)', original.location]);
  ui.get('edit').fire('click');
  stillEditing(ui);
  ui.form.fire('submit');
  assert.equal(ui.requests.length, 1);
  ui.get('save').fire('click');
  await settle();
  assert.equal(ui.requests.length, 2);
  const {url, options} = ui.requests[1];
  assert.equal(url, '/owner/acquisition');
  assert.equal(options.method, 'POST');
  assert.deepEqual(JSON.parse(options.body), {
    ...original, cost_minor: '9223372036854775807', csrf: 'csrf-token', bottle: firstPurchase.bottle,
    revision: firstPurchase.revision, confirm: true,
  });
});
