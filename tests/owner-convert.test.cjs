// Simulates the wishlist/template/transport contract without a browser or database.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const origin = 'http://127.0.0.1:9090';
const csrf = 'a1'.repeat(32);
const releaseDraft = '00112233445546778899aabbccddeeff';
const bottleDraft = 'fedcba98765443219a109876543210ab';
const draft = releaseDraft + bottleDraft;
const id = '00'.repeat(15) + '0a';
const draftWish = {id, name: '  <i>Rye</i>\n& Malt  ', brand: null, release: null, revision: null,
  retired: false, bottle: null};
const catalogWish = {...draftWish, name: 'Release <Rye>\n& Malt', brand: 'Brand <B>\n& Co.',
  release: 'abcd'.repeat(8), revision: '9007199254740993'};
const blankActuals = {capacity_ml: 700, location: '', purchase_date: null, cost_minor: null, currency: null};
const scriptPath = `${__dirname}/../src/web/owner/convert.js`;
const priceSource = readFileSync(`${__dirname}/../src/web/price.js`, 'utf8');

const nativePage = {nativeDesktop: '',
  nativeRecovery: 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.'};

function setup({token = csrf, draftToken = draft, reply = async () => ({type: 'opaqueredirect'}), pageDataset = {}} = {}) {
  let focused, pageFocused = true;
  class Element extends EventTarget {
    constructor(tag, id) {
      super();
      Object.assign(this, {tag, id, children: [], value: '', attributes: {}, dataset: {}, text: '', validity: {valid: true}});
    }
    set innerHTML(_) { assert.fail('display user input as text, not parsed HTML'); }
    append(...nodes) {
      for (const node of nodes) {
        if (node.tag === 'fragment') {
          this.append(...node.children);
          node.children = [];
        } else {
          node.parent = this;
          this.children.push(node);
        }
      }
    }
    replaceChildren(...nodes) {
      for (const child of this.children) child.parent = null;
      this.children = [];
      this.text = '';
      this.append(...nodes);
    }
    replaceWith(node) {
      const siblings = this.parent.children;
      siblings.splice(siblings.indexOf(this), 1, node);
      node.parent = this.parent;
      this.parent = null;
    }
    set textContent(text) { this.replaceChildren(); this.text = String(text); }
    get textContent() { return this.text + this.children.map(node => node.textContent).join(''); }
    get isConnected() { return this === main || Boolean(this.parent?.isConnected); }
    get nextElementSibling() {
      const siblings = this.parent?.children;
      return siblings ? siblings[siblings.indexOf(this) + 1] ?? null : null;
    }
    focus() { focused = this; this.scrolled = false; }
    scrollIntoView({block}) { this.scrolled = block === 'nearest'; }
    setAttribute(key, value) { this.attributes[key] = value; }
    getAttribute(key) { return this.attributes[key] ?? null; }
    removeAttribute(key) { delete this.attributes[key]; }
    querySelectorAll(selector) {
      const match = node => selector.startsWith('#') ? node.id === selector.slice(1)
        : selector === '[name=csrf]' ? node.name === 'csrf' : node.tag === selector;
      return this.children.flatMap(node => [...(match(node) ? [node] : []), ...node.querySelectorAll(selector)]);
    }
    querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null; }
    fire(type) {
      const event = new Event(type, {cancelable: true});
      Object.defineProperty(event, 'target', {value: this});
      if (type === 'click' && this.disabled) return;
      this.dispatchEvent(event);
      if (type === 'input' || type === 'change') {
        for (let node = this.parent; node; node = node.parent) node.dispatchEvent(event);
      }
      return event;
    }
  }

  const main = new Element('main');
  const heading = new Element('h1'), selected = new Element('p', 'selected');
  const form = Object.assign(new Element('form'), {action: origin + '/owner/wishlist/convert'});
  const error = new Element('p', 'error');
  const fields = Object.assign(new Element('fieldset'), {hidden: true, disabled: true});
  const [capacity, shelf, date, amount] = ['capacity', 'location', 'date', 'amount'].map(id => new Element('input', id));
  capacity.setAttribute('aria-describedby', 'capacity-help');
  amount.setAttribute('aria-describedby', 'price-help');
  const currency = new Element('select', 'currency');
  currency.setAttribute('aria-describedby', 'price-help');
  currency.options = ['', 'USD', 'JPY', 'XCG'].map(value => ({value}));
  fields.append(capacity, shelf, date, amount, currency);
  form.append(error, fields);
  const review = Object.assign(new Element('section', 'review'), {hidden: true});
  const reviewHeading = new Element('h2'), after = new Element('dl', 'after');
  const bottleId = Object.assign(new Element('p', 'convert-bottle-id'), {hidden: true});
  const stale = Object.assign(new Element('p', 'convert-stale'), {hidden: true});
  const edit = new Element('button', 'edit'), save = new Element('button', 'save');
  review.append(reviewHeading, stale, bottleId, after, edit, save);
  const result = new Element('p', 'result');
  const returnLink = Object.assign(new Element('a'), {href: '/owner/collection', textContent: 'Return to collection'});
  const header = new Element('header');
  const collectionLink = Object.assign(new Element('a'), {href: '/owner/collection'});
  header.append(collectionLink);
  const fragment = new Element('fragment');
  fragment.append(header, heading, selected, form, review, result, returnLink);

  const template = Object.assign(new Element('template', 'convert-editor'), {
    dataset: {draft: draftToken}, content: {cloneNode(deep) { assert.equal(deep, true); return fragment; }},
  });
  const tokenField = Object.assign(new Element('input'), {name: 'csrf', value: token});
  main.append(template, tokenField);
  const document = {
    documentElement: Object.assign(new Element('html'), {dataset: {...pageDataset}}),
    querySelector: selector => selector === 'main' ? main : main.querySelector(selector),
    createElement: tag => new Element(tag),
    get activeElement() { return focused; },
    hasFocus: () => pageFocused,
  };
  const requests = [];
  const fetch = (url, options) => { requests.push({url, options}); return reply(); };
  const window = new EventTarget();
  const location = {origin, assign: () => assert.fail('unexpected navigation'), replace: () => assert.fail('unexpected navigation')};
  runInNewContext(priceSource + '\n' + readFileSync(scriptPath, 'utf8'), {document, fetch, location, TextEncoder, window});
  const open = (wish = draftWish) => window.dispatchEvent(new CustomEvent('caskhead:convert-wish', {detail: wish}));
  return {open, main, window, focus: () => focused, requests, tokenField, template, heading, selected,
    form, fields, error, capacity, shelf, date, amount, currency, review, reviewHeading, after, bottleId, stale,
    edit, save, result, returnLink, collectionLink, blurPage: () => { pageFocused = false; }};
}

const settle = () => new Promise(setImmediate);
const submit = ui => assert.equal(ui.form.fire('submit').defaultPrevented, true);
function enter(field, value, event = 'input') { field.value = value; field.fire(event); }
function focusIs(ui, element) {
  assert.equal(ui.focus(), element);
  assert.equal(element.scrolled, true, 'focus is scrolled into view');
}
function values(ui) { return ui.after.querySelectorAll('dd').map(el => el.textContent); }
function assertError(ui, field, previousHelp = '') {
  const link = ui.error.querySelector('a');
  assert.equal(link?.href, '#' + field.id);
  assert.equal(field.getAttribute('aria-invalid'), 'true');
  assert.equal(field.getAttribute('aria-describedby'), previousHelp + 'error');
  focusIs(ui, field);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.requests.length, 0);
  return link;
}
function startSave(ui, wish = draftWish) {
  ui.open(wish);
  enter(ui.capacity, '700');
  submit(ui);
  ui.save.fire('click');
  assert.equal(ui.requests.length, 1);
}

test('draft state protects editing, review and an unconfirmed conversion', async () => {
  let complete;
  const ui = setup({reply: () => new Promise(resolve => { complete = resolve; })});
  ui.open();
  assert.equal(ui.form.dataset.draftState, undefined);
  enter(ui.capacity, '700', 'change');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  enter(ui.capacity, '700');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  submit(ui);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  ui.save.fire('click');
  assert.equal(ui.form.dataset.draftState, 'saving');
  complete({status: 409});
  await settle();
  assert.equal(ui.form.dataset.draftState, 'uncertain');
});

test('late confirmed conversion clears only a live editor', async () => {
  for (const leave of [false, true]) {
    let complete;
    const ui = setup({reply: () => new Promise(resolve => { complete = resolve; })});
    startSave(ui);
    if (leave) ui.window.dispatchEvent(new Event('pagehide'));
    complete({type: 'opaqueredirect'});
    await settle();
    assert.equal(ui.form.dataset.draftState, leave ? 'saving' : undefined);
  }
});

test('draft wish shows the exact name, starts with blank actuals and confirms only the reviewed snapshot', async () => {
  let complete;
  const ui = setup({reply: () => new Promise(resolve => { complete = resolve; })});
  assert.equal(ui.heading.isConnected, false, 'editor is inert until the wishlist action');
  const wish = {...draftWish, target_minor: '500', currency: 'USD', date: '2020-02-01',
    capacity_ml: 750, location: 'Sample shelf', notes: '<note>'};
  ui.open(wish);
  focusIs(ui, ui.heading);
  assert.equal(ui.fields.disabled, false);
  assert.equal(ui.fields.hidden, false);
  assert.ok(ui.selected.textContent.includes(draftWish.name));
  for (const field of [ui.capacity, ui.shelf, ui.date, ui.amount, ui.currency]) assert.equal(field.value, '');
  ui.save.fire('click');
  assert.equal(ui.requests.length, 0);

  enter(ui.capacity, '700');
  submit(ui);
  assert.equal(ui.form.parent.hidden, true, 'hide the grid form through its wrapper');
  focusIs(ui, ui.reviewHeading);
  assert.equal(ui.requests.length, 0);
  assert.ok(values(ui).includes('Unknown'));
  ui.edit.fire('click');
  focusIs(ui, ui.capacity);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.form.parent.hidden, false);
  assert.equal(ui.capacity.value, '700');
  const shelf = '  <b>Oak</b> & Malt  ';
  enter(ui.capacity, '750');
  enter(ui.shelf, shelf);
  enter(ui.date, '2000-02-29');
  enter(ui.amount, '0');
  enter(ui.currency, 'JPY', 'change');
  submit(ui);
  for (const value of [draftWish.name, id, 'Sealed', '750 mL', shelf, '2000-02-29', '0 JPY (minor units)']) {
    assert.ok(values(ui).includes(value), value);
  }
  assert.equal(ui.requests.length, 0);
  wish.id = 'ff'.repeat(16);
  wish.name = 'Not reviewed';
  enter(ui.shelf, 'Not reviewed either');
  ui.save.fire('click');
  ui.save.fire('click');
  ui.open(catalogWish);
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.edit.disabled, true);
  assert.equal(ui.save.disabled, true);
  const [{url, options}] = ui.requests;
  assert.equal(new URL(url, origin).href, origin + '/owner/wishlist/convert');
  assert.equal(options.method, 'POST');
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.cache, 'no-store');
  assert.equal(options.redirect, 'manual');
  assert.equal(options.referrer, origin + '/');
  assert.equal(options.referrerPolicy, 'same-origin');
  assert.equal(options.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(options.body), {csrf, confirm: true, wish: id, draft, release: null, revision: null,
    capacity_ml: 750, location: shelf, purchase_date: '2000-02-29', cost_minor: '0', currency: 'JPY'});
  complete({type: 'opaqueredirect'});
  await settle();
  assert.equal(ui.result.textContent, `Bottle saved. Wish ID: ${id}`);
  assert.equal(ui.bottleId.hidden, true, 'the browser-service review remains unchanged');
  assert.equal(ui.returnLink.href, '/owner/collection');
  focusIs(ui, ui.result);
});

test('catalog conversion uses the cached draft and token, only the bottle UUID and the exact revision', async () => {
  const ui = setup();
  // Wishlist rendering may remove the token and inert template before dispatch.
  ui.main.replaceChildren();
  ui.open(catalogWish);
  assert.ok(ui.selected.textContent.includes(catalogWish.name));
  assert.ok(ui.selected.textContent.includes(catalogWish.brand));
  enter(ui.capacity, '700');
  submit(ui);
  for (const value of [catalogWish.name, catalogWish.brand, catalogWish.release, catalogWish.revision]) {
    assert.ok(values(ui).includes(value), value);
  }
  ui.save.fire('click');
  await settle();
  assert.equal(ui.requests.length, 1);
  assert.deepEqual(JSON.parse(ui.requests[0].options.body), {...blankActuals, csrf, confirm: true,
    wish: id, draft: bottleDraft, release: catalogWish.release, revision: catalogWish.revision});
});

test('ignores ineligible or ambiguous identity, and never enables a malformed draft or missing token', () => {
  const ui = setup();
  for (const wish of [null, {...draftWish, name: ''}, {...draftWish, id: id.toUpperCase()}, {...draftWish, id: id + '\n'},
    {...draftWish, retired: true}, {...draftWish, retired: undefined}, {...draftWish, bottle: bottleDraft},
    {...draftWish, bottle: undefined}, {...draftWish, release: catalogWish.release}, {...draftWish, revision: '1'},
    {...catalogWish, release: catalogWish.release.toUpperCase()},
    ...[null, 1, '0', '01', '-1', '1e1', '1\n', '9223372036854775808'].map(revision => ({...catalogWish, revision})),
  ]) {
    ui.open(wish);
    assert.equal(ui.heading.isConnected, false, JSON.stringify(wish));
    assert.equal(ui.requests.length, 0);
  }
  ui.open(draftWish);
  assert.equal(ui.heading.isConnected, true, 'invalid events do not consume the valid action');
  for (const settings of [{token: ''}, {draftToken: draft.toUpperCase()}, {draftToken: draft + '\n'},
    {draftToken: releaseDraft + '0'.repeat(32)}, {draftToken: '0'.repeat(32) + bottleDraft}]) {
    const denied = setup(settings);
    denied.open(draftWish);
    assert.equal(denied.fields.disabled, true);
    assert.equal(denied.requests.length, 0);
  }
});

test('invalid capacity, location and date give linked errors and editing clears only corrected errors', async () => {
  const ui = setup();
  ui.open();
  for (const value of ['', '0', '0700', '-1', '1e2', '1.1', '7\n', '4294967296']) {
    enter(ui.capacity, value);
    submit(ui);
    assertError(ui, ui.capacity, 'capacity-help ');
  }
  const locationLimit = 'é'.repeat(256);
  enter(ui.capacity, '4294967295');
  assert.equal(ui.capacity.getAttribute('aria-describedby'), 'capacity-help');
  for (const value of ['\u0085\t', 'a\0b', 'a\nb', 'a\rb', '\ud800', locationLimit + 'a']) {
    enter(ui.shelf, value);
    submit(ui);
    assertError(ui, ui.shelf);
  }
  enter(ui.shelf, locationLimit);
  assert.equal(ui.error.children.length, 0);
  ui.date.validity = {valid: false, badInput: true};
  submit(ui);
  const link = assertError(ui, ui.date);
  ui.amount.focus();
  enter(ui.amount, '');
  assert.equal(ui.error.querySelector('a'), link, 'unrelated edits do not clear a linked error');
  assert.ok(link.fire('click').defaultPrevented);
  focusIs(ui, ui.date);
  ui.date.validity = {valid: true};
  for (const value of ['0000-01-01', '1900-02-29', '2024-04-31', '2024-13-01', '2024-02-29\n', '10000-01-01']) {
    enter(ui.date, value);
    submit(ui);
    assertError(ui, ui.date);
  }
  ui.capacity.focus();
  enter(ui.date, '0001-01-01');
  assert.equal(ui.error.children.length, 0);
  assert.equal(ui.date.getAttribute('aria-invalid'), null);
  assert.equal(ui.focus(), ui.capacity, 'correcting a value does not move focus');
  submit(ui);
  ui.save.fire('click');
  await settle();
  const body = JSON.parse(ui.requests[0].options.body);
  assert.equal(body.capacity_ml, 4294967295);
  assert.equal(body.location, locationLimit);
  assert.equal(body.purchase_date, '0001-01-01');
});

test('actual price is canonical i64 minor units paired with a supported currency', async () => {
  const ui = setup();
  ui.open();
  enter(ui.capacity, '700');
  for (const value of ['00', '-1', '+1', '1.001', '1e2', '1\n', '１２', '9223372036854775808']) {
    enter(ui.amount, value);
    submit(ui);
    assertError(ui, ui.amount, 'price-help ');
  }
  enter(ui.amount, '9223372036854775807');
  submit(ui);
  assertError(ui, ui.currency, 'price-help ');
  enter(ui.currency, 'XXX', 'change');
  assertError(ui, ui.currency, 'price-help ');
  enter(ui.amount, '');
  enter(ui.currency, 'XCG', 'change');
  submit(ui);
  assertError(ui, ui.amount, 'price-help ');
  enter(ui.amount, '1.0');
  submit(ui);
  assertError(ui, ui.amount, 'price-help ');
  enter(ui.amount, '9223372036854775807');
  assert.equal(ui.error.children.length, 0);
  submit(ui);
  assert.ok(values(ui).includes('9223372036854775807 XCG (minor units)'));
  ui.save.fire('click');
  await settle();
  assert.equal(JSON.parse(ui.requests[0].options.body).cost_minor, '9223372036854775807');
});

test('USD conversion prices review as dollars and save as exact minor-unit strings', async () => {
  for (const [value, minor, label] of [
    ['49', '4900', '$49.00'], ['0', '0', '$0.00'], ['0.05', '5', '$0.05'], ['12.5', '1250', '$12.50'],
    ['92233720368547758.07', '9223372036854775807', '$92233720368547758.07'], ['', null, 'Unknown'],
  ]) {
    const ui = setup();
    ui.open({...draftWish, target_minor: '1250', currency: 'USD'});
    enter(ui.capacity, '700');
    const currency = minor === null ? null : 'USD';
    enter(ui.amount, value);
    if (value === '12.5') {
      submit(ui);
      assert.match(assertError(ui, ui.currency, 'price-help ').textContent, /choose.*currency/i);
    }
    enter(ui.currency, currency ?? '', 'change');
    assert.equal(ui.currency.getAttribute('aria-describedby'), 'price-help');
    submit(ui);
    assert.equal(ui.review.hidden, false, value);
    assert.equal(values(ui).at(-1), label);
    assert.equal(ui.requests.length, 0, 'review does not submit the draft');
    if (value === '49') ui.amount.value = '777'; // Save only the reviewed amount.
    ui.save.fire('click');
    await settle();
    assert.deepEqual(JSON.parse(ui.requests[0].options.body), {
      ...blankActuals, csrf, confirm: true, wish: id, draft, release: null, revision: null, cost_minor: minor, currency,
    });
  }
});

test('invalid USD conversion prices stay in the editor without rounding, truncation or a write', () => {
  const ui = setup();
  ui.open();
  enter(ui.capacity, '700');
  enter(ui.currency, 'USD', 'change');
  for (const value of ['92233720368547758.08', '92233720368547759', '49.001', '49.000', '0,05', '$49', '1\n']) {
    enter(ui.amount, value);
    submit(ui);
    assert.match(assertError(ui, ui.amount, 'price-help ').textContent, /USD.*decimal/i);
    assert.equal(ui.amount.value, value);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 0);
  }
});

test('conversion rechecks the original currency before review and requires clearing before re-entry', async () => {
  const ui = setup();
  ui.open();
  enter(ui.capacity, '700');
  enter(ui.currency, 'JPY', 'change');
  enter(ui.amount, '49');
  ui.currency.value = 'USD'; // Review must catch changes that did not dispatch an event.
  submit(ui);
  assert.match(assertError(ui, ui.amount, 'price-help ').textContent, /clear.*restore/i);
  enter(ui.amount, '50');
  submit(ui);
  assert.match(assertError(ui, ui.amount, 'price-help ').textContent, /clear.*restore/i);
  enter(ui.amount, '', 'change');
  enter(ui.amount, '49');
  assert.equal(ui.error.children.length, 0);
  assert.equal(ui.amount.getAttribute('aria-describedby'), 'price-help');
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.requests.length, 0);
  submit(ui);
  assert.equal(values(ui).at(-1), '$49.00');
  ui.save.fire('click');
  await settle();
  const {cost_minor, currency} = JSON.parse(ui.requests[0].options.body);
  assert.deepEqual({cost_minor, currency}, {cost_minor: '4900', currency: 'USD'});
});

for (const [name, reply, message] of [
  ['lost response', async () => { throw new Error('synthetic transport failure'); }, /save not confirmed/i],
  ['timeout', async () => ({status: 408}), /save not confirmed/i],
  ['unexpected non-redirect success', async () => ({status: 200}), /save not confirmed/i],
  ['conflict', async () => ({status: 409}), /changed|already converted/i],
  ['missing wish', async () => ({status: 404}), /unavailable/i],
  ['expired browser session', async () => ({status: 401}), 'Session expired. Restart Caskhead to sign in.'],
  ['denied browser save', async () => ({status: 403}), 'Save not authorized. Check your owner session.'],
]) {
  test(`${name} offers the wishlist and original wish ID without enabling a retry in the browser service`, async () => {
    const ui = setup({reply});
    startSave(ui, catalogWish);
    const selection = ui.selected.textContent;
    await settle();
    assert.equal(ui.form.dataset.draftState, 'uncertain');
    if (typeof message === 'string') {
      assert.equal(ui.result.textContent, `${message} Do not resubmit. Use Return to collection, then View wishlist to check this wish ID: ${id}`);
    } else {
      assert.match(ui.result.textContent, message);
      assert.match(ui.result.textContent, /do not resubmit/i);
      assert.ok(ui.result.textContent.includes(id));
      assert.match(ui.result.textContent, /Return to collection, then View wishlist/);
    }
    assert.equal(ui.selected.textContent, selection);
    assert.equal(ui.review.hidden, false);
    assert.ok(!ui.result.textContent.includes(bottleDraft));
    assert.equal(ui.returnLink.href, '/owner/collection');
    assert.ok(!ui.result.querySelector('a'), 'the JSON read route requires CSRF headers');
    focusIs(ui, ui.result);
    assert.equal(ui.save.disabled, true);
    assert.equal(ui.edit.disabled, true);
    ui.open(catalogWish);
    ui.edit.fire('click');
    submit(ui);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 1);
  });
}

function assertNativeReview(ui, label) {
  assert.equal(ui.review.hidden, false);
  assert.ok(values(ui).includes(id), 'review retains the Wish ID');
  assert.equal(ui.bottleId.hidden, false);
  assert.equal(ui.bottleId.textContent, `${label}: ${bottleDraft}`);
}

for (const [target, wish] of [['draft name', draftWish], ['catalog', catalogWish]]) {
  test(`native ${target} review keeps the proposed ID during the POST and labels it saved on confirmation`, async () => {
    let complete;
    const ui = setup({pageDataset: nativePage, reply: () => new Promise(resolve => { complete = resolve; })});
    ui.open(wish);
    enter(ui.capacity, '700');
    submit(ui);
    assertNativeReview(ui, 'Proposed Bottle ID');
    assert.equal(ui.requests.length, 0);
    ui.save.fire('click');
    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.equal(ui.result.textContent, 'Saving…');
    assertNativeReview(ui, 'Proposed Bottle ID');
    assert.equal(ui.stale.hidden, true);
    const body = JSON.parse(ui.requests[0].options.body);
    assert.equal(body.wish, id);
    assert.equal(body.draft, wish.release === null ? draft : bottleDraft);
    assert.equal(body.draft.slice(-32), bottleDraft);
    complete({type: 'opaqueredirect'});
    await settle();
    assert.equal(ui.form.dataset.draftState, undefined);
    assert.equal(ui.result.textContent, 'Bottle saved.');
    assertNativeReview(ui, 'Saved Bottle ID');
    assert.equal(ui.stale.hidden, true);
    focusIs(ui, ui.result);
    assert.deepEqual(ui.requests.map(({options}) => options.method), ['POST']);
  });
}

for (const [name, reply, message, wish, state = 'uncertain'] of [
  ['conflict', async () => ({status: 409}), /submission was rejected.*already.*converted/i, catalogWish, 'dirty'],
  ['missing wish', async () => ({status: 404}), /submission was rejected.*unavailable/i, draftWish, 'dirty'],
  ['lost response', async () => { throw new Error('synthetic transport failure'); }, /save not confirmed/i, draftWish],
  ['timeout', async () => ({status: 408}), /save not confirmed/i, catalogWish],
  ['disconnection', async () => ({status: 401}), nativePage.nativeRecovery, draftWish],
  ['denial', async () => ({status: 403}), /^Save not authorized\./, catalogWish, 'dirty'],
]) {
  test(`native ${name} keeps a locked review for comparing both IDs without exposing them in the status`, async () => {
    const ui = setup({pageDataset: nativePage, reply});
    startSave(ui, wish);
    const proposal = values(ui);
    await settle();
    assert.equal(ui.form.dataset.draftState, state);
    assert.equal(ui.stale.hidden, false, 'earlier details are marked as potentially stale');
    assertNativeReview(ui, 'Proposed Bottle ID');
    assert.deepEqual(values(ui), proposal);
    if (typeof message === 'string') assert.ok(ui.result.textContent.startsWith(message));
    else assert.match(ui.result.textContent, message);
    assert.match(ui.result.textContent, /Do not resubmit\./);
    assert.match(ui.result.textContent, /See the review\.$/);
    assert.doesNotMatch(ui.result.textContent, /[0-9a-f]{32}/);
    assert.equal(ui.returnLink.href, '/owner/collection');
    focusIs(ui, ui.result);
    assert.equal(ui.edit.disabled, true);
    assert.equal(ui.save.disabled, true);
    ui.edit.fire('click');
    submit(ui);
    ui.save.fire('click');
    ui.open();
    assert.deepEqual(ui.requests.map(({options}) => options.method), ['POST']);
  });
}

test('native Leave page consent suppresses a completion before pagehide', async () => {
  let complete;
  const ui = setup({pageDataset: nativePage, reply: () => new Promise(resolve => { complete = resolve; })});
  startSave(ui);
  const pending = ui.result.textContent;
  // The shared guard sets this before navigating away from a pending save.
  ui.form.dataset.leaveRequested = 'true';
  ui.returnLink.focus();
  complete({status: 409});
  await settle();
  assert.equal(ui.result.textContent, pending);
  assert.equal(ui.form.dataset.draftState, 'saving');
  assertNativeReview(ui, 'Proposed Bottle ID');
  assert.equal(ui.stale.hidden, true);
  assert.equal(ui.focus(), ui.returnLink);
  assert.equal(ui.returnLink.scrolled, false);
  assert.equal(ui.requests.length, 1);
});

for (const pageDataset of [undefined, nativePage]) {
  test(`a delayed ${pageDataset ? 'native' : 'browser'} conversion result does not take focus from cellar navigation`, async () => {
    let complete;
    const ui = setup({pageDataset, reply: () => new Promise(resolve => { complete = resolve; })});
    startSave(ui);
    assert.equal(ui.collectionLink.isConnected, true);
    ui.collectionLink.focus();
    complete({status: 409});
    await settle();
    assert.match(ui.result.textContent, /do not resubmit/i);
    if (pageDataset) assertNativeReview(ui, 'Proposed Bottle ID');
    else assert.ok(ui.result.textContent.includes(id));
    assert.equal(ui.focus(), ui.collectionLink);
    assert.equal(ui.collectionLink.scrolled, false);
    assert.equal(ui.requests.length, 1);
  });
}

for (const target of ['result', 'returnLink']) {
  for (const foreground of [true, false]) {
    test(`a delayed conversion reveals ${target} only in the foreground (${foreground ? 'foreground' : 'background'})`, async () => {
      let complete;
      const ui = setup({reply: () => new Promise(resolve => { complete = resolve; })});
      startSave(ui);
      focusIs(ui, ui.result);
      assert.match(ui.result.textContent, /saving/i);
      if (target === 'returnLink') ui.returnLink.focus();
      if (!foreground) ui.blurPage();
      assert.equal(ui.focus(), ui[target], 'the active element is retained even in the background');
      ui.result.scrolled = ui.returnLink.scrolled = false;
      complete({status: 409});
      await settle();
      assert.match(ui.result.textContent, /already converted/i);
      assert.equal(ui.focus(), ui[target]);
      assert.equal(ui.result.scrolled, foreground && target === 'result');
      assert.equal(ui.returnLink.scrolled, foreground && target === 'returnLink');
      assert.deepEqual(ui.requests.map(({options}) => options.method), ['POST']);
    });
  }
}

test('page exit prevents idle activation and late results cannot update an exited or replaced editor', async () => {
  const idle = setup();
  idle.window.dispatchEvent(new Event('pagehide'));
  idle.open();
  assert.equal(idle.heading.isConnected, false);
  for (const leave of [ui => ui.window.dispatchEvent(new Event('pagehide')), ui => ui.main.replaceChildren()]) {
    let complete;
    const ui = setup({reply: () => new Promise(resolve => { complete = resolve; })});
    startSave(ui);
    const pending = ui.result.textContent;
    const focusBeforeLeaving = ui.focus();
    leave(ui);
    complete({type: 'opaqueredirect'});
    await settle();
    assert.equal(ui.result.textContent, pending);
    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.equal(ui.focus(), focusBeforeLeaving);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 1);
  }
});
