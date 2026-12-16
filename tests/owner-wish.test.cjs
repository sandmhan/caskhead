// Run with node --test tests/owner-wish.test.cjs. Simulates the owner's template contract.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const origin = 'http://localhost:9090';
const draft = '00112233445546778899aabbccddeeff';
const release = 'fedcba9876543210'.repeat(2);
const revision = '9007199254740993';
const nameDraft = {wish: '', draft};
const catalogDraft = {wish: release, draft, revision};
const selectedText = 'Sample <Rye>\n& Malt · Brand <B>';
const csrf = 'synthetic-csrf';
const priceSource = readFileSync(`${__dirname}/../src/web/price.js`, 'utf8');
const fieldsOnly = {name: null, release: null, revision: null, priority: 'normal', target_minor: null,
  currency: null, rarity: null, date: null, notes: null, links: []};

const nativePage = {nativeDesktop: '',
  nativeRecovery: 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.'};

function setup({dataset = nameDraft, reply = async () => ({type: 'opaqueredirect'}), token = csrf, pageDataset = {}} = {}) {
  let focused, pageFocused = true;
  class Element extends EventTarget {
    constructor(tag, id) {
      super();
      Object.assign(this, {tag, id, children: [], value: '', attributes: {}, dataset: {}, textContent: ''});
    }
    set innerHTML(_) { assert.fail('render all user text without parsing markup'); }
    append(...children) {
      for (const child of children) { child.parent = this; this.children.push(child); }
    }
    replaceChildren(...children) {
      for (const child of this.children) child.parent = null;
      this.children = [];
      this.append(...children);
    }
    replaceWith(element) {
      const siblings = this.parent.children;
      siblings.splice(siblings.indexOf(this), 1, element);
      element.parent = this.parent;
      this.parent = null;
    }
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
    matches(selector) { return selector.startsWith('#') ? this.id === selector.slice(1) : this.tag === selector; }
    closest(selector) { return this.matches(selector) ? this : this.parent?.closest(selector) ?? null; }
    querySelectorAll(selector) {
      const parts = selector.split(',').map(s => s.trim());
      return this.children.flatMap(child => [
        ...(parts.some(part => child.matches(part)) ? [child] : []), ...child.querySelectorAll(selector),
      ]);
    }
    querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null; }
    fire(type) {
      if (type === 'click' && this.disabled) return;
      const event = new Event(type, {cancelable: true});
      Object.defineProperty(event, 'target', {value: this});
      this.dispatchEvent(event);
      if (type === 'input' || type === 'change') {
        for (let node = this.parent; node; node = node.parent) node.dispatchEvent(event);
      }
      return event;
    }
  }
  const main = new Element('main');
  const heading = new Element('h1'), selected = new Element('p', 'selected');
  const form = Object.assign(new Element('form'), {action: origin + '/owner/wishlist'});
  const error = new Element('p', 'wish-error');
  const fields = Object.assign(new Element('fieldset'), {hidden: true, disabled: true});
  const nameRow = new Element('div', 'name-row'), name = new Element('textarea', 'name');
  nameRow.append(name);
  const priority = Object.assign(new Element('select', 'priority'), {value: 'normal'});
  const amount = new Element('input', 'amount'), currency = new Element('select', 'currency');
  currency.options = ['', 'JPY', 'USD', 'XCG'].map(value => ({value}));
  amount.setAttribute('aria-describedby', 'amount-help');
  currency.setAttribute('aria-describedby', 'amount-help');
  const date = Object.assign(new Element('input', 'date'), {validity: {badInput: false}});
  const [rarity, notes, links] = ['rarity', 'notes', 'links'].map(id => new Element('textarea', id));
  fields.append(nameRow, priority, amount, currency, rarity, date, notes, links);
  form.append(error, fields);
  const review = Object.assign(new Element('section', 'review'), {hidden: true});
  const reviewHeading = new Element('h2'), after = new Element('dl', 'after');
  const edit = new Element('button', 'edit'), save = new Element('button', 'save');
  const releaseWarning = Object.assign(new Element('p', 'wish-release-warning'), {hidden: true});
  const identity = Object.assign(new Element('p', 'wish-identity'), {hidden: true});
  const idLabel = new Element('span', 'wish-id-label'), wishId = new Element('code', 'wish-id');
  identity.append(idLabel, wishId);
  const readback = Object.assign(new Element('p', 'wish-readback'), {hidden: true});
  review.append(reviewHeading, releaseWarning, after, edit, save, identity, readback);
  const result = new Element('p', 'result');
  const returnLink = Object.assign(new Element('a'), {href: '/owner/collection', textContent: 'Return to collection'});
  const header = new Element('header');
  const ownerLink = Object.assign(new Element('a'), {href: '/owner'});
  header.append(ownerLink);
  const content = new Element('fragment');
  content.append(header, heading, selected, form, review, result, returnLink);

  const button = Object.assign(new Element('button'), {hidden: true, dataset: {...dataset}});
  if (dataset.wish) {
    const card = new Element('li'), identity = new Element('div'), details = new Element('div');
    const title = Object.assign(new Element('h2'), {textContent: 'Sample <Rye>\n& Malt'});
    const brand = Object.assign(new Element('p'), {textContent: 'Brand <B>'});
    identity.append(title, brand);
    details.append(Object.assign(new Element('p'), {textContent: 'Location: Not a wishlist target'}));
    card.append(identity, details, button);
    main.append(card);
  } else main.append(button);
  const document = {
    documentElement: Object.assign(new Element('html'), {dataset: {...pageDataset}}),
    querySelector: selector => ({main, '[name=csrf]': {value: token}, '#wish-editor': {content}})[selector],
    querySelectorAll: selector => selector === 'button[data-wish]' ? [button] : [],
    createElement: tag => new Element(tag),
    get activeElement() { return focused; },
    hasFocus: () => pageFocused,
  };
  const requests = [];
  const fetch = (url, options) => { requests.push({url, options}); return reply(); };
  const window = new EventTarget();
  const location = {origin, assign: () => assert.fail('unexpected navigation'), replace: () => assert.fail('unexpected navigation')};
  const script = readFileSync(`${__dirname}/../src/web/owner/wish.js`, 'utf8');
  runInNewContext(priceSource + '\n' + script, {document, fetch, location, TextEncoder, window});
  return {button, heading, selected, form, fields, nameRow, name, priority, amount, currency, rarity, date, notes, links,
    error, review, reviewHeading, after, edit, save, releaseWarning, identity, idLabel, wishId, readback,
    result, returnLink, ownerLink, requests, window,
    focus: () => focused, blurPage: () => { pageFocused = false; }};
}

const settle = () => new Promise(setImmediate);
const submit = ui => assert.equal(ui.form.fire('submit').defaultPrevented, true);
function enter(field, value, event = 'input') { field.value = value; field.fire(event); }
function focusIs(ui, element) {
  assert.equal(ui.focus(), element);
  assert.equal(element.scrolled, true, 'focus is scrolled into view');
}
function reviewValues(ui) { return ui.after.querySelectorAll('dd').map(el => el.textContent); }
function assertError(ui, field, hint = '') {
  const link = ui.error.querySelector('a');
  assert.equal(link?.href, '#' + field.id);
  assert.equal(field.getAttribute('aria-invalid'), 'true');
  assert.equal(field.getAttribute('aria-describedby'), `${hint}wish-error`);
  focusIs(ui, field);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.requests.length, 0);
  return link;
}

test('draft state protects editing, valid review and unconfirmed save', async () => {
  let complete;
  const ui = setup({dataset: catalogDraft, reply: () => new Promise(resolve => { complete = resolve; })});
  ui.button.fire('click');
  assert.equal(ui.form.dataset.draftState, undefined);
  submit(ui);
  assert.equal(ui.form.dataset.draftState, 'dirty', 'valid defaults are a draft');
  ui.edit.fire('click');
  ui.priority.fire('change');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  ui.priority.fire('input');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  submit(ui);
  ui.save.fire('click');
  assert.equal(ui.form.dataset.draftState, 'saving');
  complete({status: 409});
  await settle();
  assert.equal(ui.form.dataset.draftState, 'uncertain');
});

test('late confirmed wish save clears only a live editor', async () => {
  for (const leave of [false, true]) {
    let complete;
    const ui = setup({dataset: catalogDraft, reply: () => new Promise(resolve => { complete = resolve; })});
    ui.button.fire('click');
    submit(ui);
    ui.save.fire('click');
    if (leave) ui.window.dispatchEvent(new Event('pagehide'));
    complete({type: 'opaqueredirect'});
    await settle();
    assert.equal(ui.form.dataset.draftState, leave ? 'saving' : undefined);
  }
});

test('named wish opens locally, reviews literal text and sends the reviewed snapshot only once', async () => {
  const ui = setup();
  assert.equal(ui.fields.disabled, true);
  assert.equal(ui.button.hidden, false, 'reveal the action only after wiring its handler');
  assert.equal(ui.button.isConnected, true, 'never open without activation');
  assert.equal(ui.requests.length, 0);
  ui.button.fire('click');
  focusIs(ui, ui.heading);
  assert.equal(ui.fields.disabled, false);
  assert.equal(ui.fields.hidden, false);
  assert.equal(ui.nameRow.hidden, false);
  assert.equal(ui.selected.hidden, true);
  assert.equal(ui.priority.value, 'normal');
  ui.save.fire('click');
  assert.equal(ui.requests.length, 0);

  const name = '  <i>Rye</i>\n& Malt  ';
  const rarity = '  Limited <500  ';
  const notes = '  <b>Check stock</b>\nLater  ';
  const link = 'https://EXAMPLE.test:8443/é/@tag?q=a%20b@c#@fragment';
  const other = 'http://[::1]:8080/<literal>';
  const links = [link, other, link];
  for (const [field, value] of [[ui.name, name], [ui.amount, '0'], [ui.currency, 'JPY'],
    [ui.rarity, rarity], [ui.date, '2000-02-29'], [ui.links, links.join('\n')]]) enter(field, value);
  submit(ui);
  assert.equal(ui.form.parent.hidden, true, 'hide the grid form through its wrapper');
  assert.equal(ui.review.hidden, false);
  focusIs(ui, ui.reviewHeading);
  assert.equal(ui.requests.length, 0);

  ui.edit.fire('click');
  focusIs(ui, ui.name);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.form.parent.hidden, false);
  assert.equal(ui.name.value, name);
  assert.equal(ui.links.value, links.join('\n'));
  enter(ui.priority, 'high');
  enter(ui.notes, notes);
  submit(ui);
  const values = reviewValues(ui);
  for (const value of [name, '0 JPY (minor units)', rarity, notes, '2000-02-29']) assert.ok(values.includes(value), value);
  assert.deepEqual(values.filter(value => links.includes(value)), links);
  assert.equal(ui.after.querySelectorAll('a').length, 0, 'references are not navigable');
  assert.equal(ui.requests.length, 0);
  enter(ui.notes, 'Not reviewed');
  ui.save.fire('click');
  ui.save.fire('click');
  await settle();
  assert.equal(ui.requests.length, 1);
  const [{url, options}] = ui.requests;
  assert.equal(url, origin + '/owner/wishlist');
  assert.equal(options.method, 'POST');
  assert.equal(options.redirect, 'manual');
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.cache, 'no-store');
  assert.equal(options.referrer, origin + '/');
  assert.equal(options.referrerPolicy, 'same-origin');
  assert.equal(options.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(options.body), {...fieldsOnly, csrf, confirm: true, draft, name, priority: 'high',
    target_minor: '0', currency: 'JPY', rarity, date: '2000-02-29', notes, links});
  assert.match(ui.result.textContent, /wish saved/i);
  assert.ok(ui.result.textContent.includes(draft));
  focusIs(ui, ui.result);
  assert.equal(ui.edit.disabled, true);
  assert.equal(ui.save.disabled, true);
});

test('matching catalog names and brands show the validated release ID in selection and review', () => {
  const ids = [release, '0123456789abcdef'.repeat(2)];
  for (const id of ids) {
    const ui = setup({dataset: {...catalogDraft, wish: id}});
    ui.button.fire('click');
    assert.equal(ui.selected.textContent, `${selectedText} · Release ID: ${id}`);
    submit(ui);
    assert.ok(reviewValues(ui).includes(`${selectedText} · Release ID: ${id}`));
    assert.equal(ui.requests.length, 0);
  }
  const named = setup();
  named.button.fire('click');
  enter(named.name, 'Draft by name');
  submit(named);
  assert.ok(reviewValues(named).includes('Draft by name'));
  assert.ok(reviewValues(named).every(value => !value.includes('Release ID:')));
});

test('catalog wish uses release summary and exact revision, never a draft name', async () => {
  const ui = setup({dataset: catalogDraft});
  ui.button.fire('click');
  assert.equal(ui.selected.textContent, `${selectedText} · Release ID: ${release}`);
  assert.equal(ui.nameRow.hidden, true);
  assert.equal(ui.name.disabled, true);
  assert.equal(ui.requests.length, 0);
  enter(ui.name, 'Hidden value');
  submit(ui);
  assert.ok(reviewValues(ui).includes(`${selectedText} · Release ID: ${release}`));
  ui.edit.fire('click');
  focusIs(ui, ui.priority);
  submit(ui);
  ui.save.fire('click');
  await settle();
  assert.deepEqual(JSON.parse(ui.requests[0].options.body), {...fieldsOnly, csrf, confirm: true, draft, release, revision});
});

test('malformed or mixed target metadata and a missing token cannot start a save', () => {
  for (const dataset of [
    {...nameDraft, wish: undefined}, {...nameDraft, revision: '1'}, {...nameDraft, draft: undefined},
    {...nameDraft, draft: draft.toUpperCase()}, {...nameDraft, draft: draft + '\n'},
    {...catalogDraft, wish: release.toUpperCase()}, {...catalogDraft, wish: release.slice(1)},
    {...catalogDraft, wish: release + '\n'}, {...catalogDraft, wish: `${release}<script>`},
    ...[undefined, '0', '01', '-1', '1\n', '1e2', '9223372036854775808'].map(revision => ({...catalogDraft, revision})),
  ]) {
    const ui = setup({dataset});
    ui.button.fire('click');
    assert.equal(ui.fields.disabled, true, JSON.stringify(dataset));
    assert.equal(ui.review.hidden, true);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 0);
  }
  const ui = setup({token: ''});
  ui.button.fire('click');
  assert.equal(ui.fields.disabled, true);
  focusIs(ui, ui.result);
  ui.save.fire('click');
  assert.equal(ui.requests.length, 0);
});

test('target price must pair a supported currency and canonical i64 minor units', async () => {
  const ui = setup({dataset: catalogDraft});
  ui.button.fire('click');
  for (const value of ['00', '01', '+1', '-1', '1.001', '1e2', '1\n', '１２', '9223372036854775808']) {
    enter(ui.amount, value);
    submit(ui);
    assertError(ui, ui.amount, 'amount-help ');
  }
  enter(ui.amount, '');
  enter(ui.currency, 'USD', 'change');
  submit(ui);
  const link = assertError(ui, ui.amount, 'amount-help ');
  assert.ok(link.fire('click').defaultPrevented);
  focusIs(ui, ui.amount);
  enter(ui.currency, '', 'change');
  assert.equal(ui.error.children.length, 0, 'clearing the paired currency corrects the amount error');
  assert.equal(ui.amount.getAttribute('aria-describedby'), 'amount-help');
  enter(ui.amount, '9223372036854775807');
  submit(ui);
  assertError(ui, ui.currency, 'amount-help ');
  enter(ui.currency, 'XXX', 'change');
  assertError(ui, ui.currency, 'amount-help ');
  enter(ui.amount, '');
  enter(ui.currency, 'XCG', 'change');
  enter(ui.amount, '1.0');
  submit(ui);
  assertError(ui, ui.amount, 'amount-help ');
  enter(ui.amount, '9223372036854775807');
  assert.equal(ui.error.children.length, 0);
  assert.equal(ui.review.hidden, true);
  submit(ui);
  assert.ok(reviewValues(ui).includes('9223372036854775807 XCG (minor units)'));
  ui.save.fire('click');
  await settle();
  assert.equal(JSON.parse(ui.requests[0].options.body).target_minor, '9223372036854775807');
});

test('USD target prices review as dollars and save as exact minor-unit strings', async () => {
  for (const [value, minor, label] of [
    ['49', '4900', '$49.00'], ['0', '0', '$0.00'], ['0.05', '5', '$0.05'], ['12.5', '1250', '$12.50'],
    ['92233720368547758.07', '9223372036854775807', '$92233720368547758.07'], ['', null, 'Unknown'],
  ]) {
    const ui = setup({dataset: catalogDraft});
    ui.button.fire('click');
    const currency = minor === null ? null : 'USD';
    enter(ui.amount, value);
    if (value === '12.5') {
      submit(ui);
      assert.match(assertError(ui, ui.currency, 'amount-help ').textContent, /choose.*currency/i);
    }
    enter(ui.currency, currency ?? '', 'change');
    assert.equal(ui.currency.getAttribute('aria-describedby'), 'amount-help');
    submit(ui);
    assert.equal(ui.review.hidden, false, value);
    assert.ok(reviewValues(ui).includes(label), label);
    assert.equal(ui.requests.length, 0, 'review does not submit the draft');
    if (value === '49') ui.amount.value = '777'; // Save only the reviewed amount.
    ui.save.fire('click');
    await settle();
    assert.deepEqual(JSON.parse(ui.requests[0].options.body), {
      ...fieldsOnly, csrf, confirm: true, draft, release, revision, target_minor: minor, currency,
    });
  }
});

test('invalid USD target prices stay in the editor without rounding, truncation or a write', () => {
  const ui = setup({dataset: catalogDraft});
  ui.button.fire('click');
  enter(ui.currency, 'USD', 'change');
  for (const value of ['92233720368547758.08', '92233720368547759', '49.001', '49.000', '0,05', '$49', '1\n']) {
    enter(ui.amount, value);
    submit(ui);
    assert.match(assertError(ui, ui.amount, 'amount-help ').textContent, /USD.*decimal/i);
    assert.equal(ui.amount.value, value);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 0);
  }
});

test('changing the target price currency after review cannot reinterpret the unchanged digits', () => {
  const ui = setup({dataset: catalogDraft});
  ui.button.fire('click');
  enter(ui.currency, 'USD', 'input');
  enter(ui.amount, '49', 'change');
  submit(ui);
  assert.ok(reviewValues(ui).includes('$49.00'));
  ui.edit.fire('click');
  enter(ui.currency, 'JPY', 'change');
  submit(ui);
  assert.match(assertError(ui, ui.amount, 'amount-help ').textContent, /clear.*restore/i);
  assert.equal(ui.amount.value, '49');
  ui.currency.focus();
  enter(ui.currency, 'USD', 'input');
  assert.equal(ui.error.children.length, 0);
  assert.equal(ui.focus(), ui.currency, 'restoring the currency does not steal focus');
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.requests.length, 0);
  submit(ui);
  assert.ok(reviewValues(ui).includes('$49.00'));
});

test('the target price binds on a change event for either field without a prior review or warning', () => {
  for (const currencyFirst of [true, false]) {
    const ui = setup({dataset: catalogDraft});
    ui.button.fire('click');
    const selectCurrency = () => enter(ui.currency, 'USD', 'change');
    if (currencyFirst) selectCurrency();
    enter(ui.amount, '49', 'change');
    if (!currencyFirst) selectCurrency();
    enter(ui.currency, 'JPY', 'input');
    submit(ui);
    assert.match(assertError(ui, ui.amount, 'amount-help ').textContent, /clear.*restore/i);
  }
});

test('text limits count UTF-8 bytes; linked errors persist until corrected without focus jumps', async () => {
  const ui = setup();
  ui.button.fire('click');
  submit(ui);
  assertError(ui, ui.name);
  for (const [field, limit] of [[ui.name, 512], [ui.rarity, 512], [ui.notes, 16384]]) {
    const valid = 'é'.repeat(limit / 2);
    for (const value of ['\u0085\t\n', 'x\0y', '\ud800', valid + 'x']) {
      enter(field, value);
      submit(ui);
      assertError(ui, field);
    }
    const link = ui.error.querySelector('a');
    ui.date.focus();
    enter(ui.date, '9999-12-31');
    assert.equal(ui.error.querySelector('a'), link);
    assert.equal(ui.focus(), ui.date);
    enter(field, valid);
    assert.equal(ui.error.children.length, 0);
    assert.equal(field.getAttribute('aria-invalid'), null);
    assert.equal(ui.focus(), ui.date);
    assert.equal(ui.review.hidden, true);
  }
  enter(ui.priority, 'urgent');
  submit(ui);
  assertError(ui, ui.priority);
  enter(ui.priority, 'low');
  submit(ui);
  ui.save.fire('click');
  await settle();
  const body = JSON.parse(ui.requests[0].options.body);
  for (const [field, limit] of [[ui.name, 512], [ui.rarity, 512], [ui.notes, 16384]]) {
    assert.equal(Buffer.byteLength(body[field.id]), limit);
  }
  assert.equal(body.priority, 'low');
});

test('optional dates require real Gregorian days, including when the control reports incomplete input', () => {
  const ui = setup({dataset: catalogDraft});
  ui.button.fire('click');
  ui.date.validity.badInput = true;
  submit(ui);
  assertError(ui, ui.date);
  ui.date.validity.badInput = false;
  for (const value of ['0000-01-01', '1900-02-29', '2024-04-31', '2024-13-01', '2024-2-29', '2024-02-29\n', '10000-01-01']) {
    enter(ui.date, value);
    submit(ui);
    assertError(ui, ui.date);
  }
  for (const value of ['', '0001-01-01', '2000-02-29', '9999-12-31']) {
    enter(ui.date, value);
    submit(ui);
    assert.equal(ui.review.hidden, false);
    ui.edit.fire('click');
  }
  assert.equal(ui.requests.length, 0);
});

test('reference lines enforce inert domain rules, no blank rows, and UTF-8/count limits', () => {
  const ui = setup({dataset: catalogDraft});
  ui.button.fire('click');
  const base = 'https://example.test/a';
  const limit = base + 'é'.repeat((2048 - base.length) / 2);
  assert.equal(Buffer.byteLength(limit), 2048);
  for (const value of [' ', `${base}\n`, `\n${base}`, `${base}\n\n${base}`, 'HTTP://example.test',
    'https:///item', 'https://#item', 'https://?item', 'https://user@host/item', 'https://bad\\host/item',
    `${base} `, `${base}\u0085b`, `${base}\u0001`, `${base}\u007f`, `${base}\u009f`, `${base}\ud800`,
    limit + 'x', Array(17).fill(base).join('\n')]) {
    enter(ui.links, value);
    submit(ui);
    const error = assertError(ui, ui.links);
    assert.doesNotMatch(error.textContent, /example\.test|user@host/);
  }
  const treatedAsText = 'https://example.test?user=a@b\\c\ufeff';
  enter(ui.links, [limit, treatedAsText, ...Array(14).fill(base)].join('\n'));
  assert.equal(ui.error.children.length, 0);
  submit(ui);
  const values = reviewValues(ui);
  assert.ok(values.includes(limit));
  assert.ok(values.includes(treatedAsText));
  assert.equal(values.filter(value => value === base).length, 14);
  assert.equal(ui.after.querySelectorAll('a').length, 0);
  assert.equal(ui.requests.length, 0);
});

for (const [description, reply, message] of [
  ['unexpected non-redirect success', async () => ({status: 200}), /save not confirmed/i],
  ['lost response', async () => { throw new Error('synthetic transport failure'); }, /save not confirmed/i],
  ['conflict', async () => ({status: 409}), /changed|already saved/i],
  ['missing release', async () => ({status: 404}), /unavailable/i],
  ['expired session', async () => ({status: 401}), 'Session expired. Restart Caskhead to sign in.'],
]) {
  test(`browser ${description} keeps the wish ID and points to the wishlist without offering a retry`, async () => {
    const ui = setup({dataset: catalogDraft, reply});
    ui.button.fire('click');
    submit(ui);
    const selection = ui.selected.textContent;
    ui.save.fire('click');
    assert.equal(ui.result.textContent, `Saving… Wish ID: ${draft}`);
    await settle();
    assert.equal(ui.form.dataset.draftState, 'uncertain');
    assert.equal(ui.identity.hidden, true);
    assert.equal(ui.readback.hidden, true);
    assert.equal(ui.releaseWarning.hidden, true);
    if (typeof message === 'string') {
      assert.equal(ui.result.textContent, `${message} Do not resubmit. Use Return to collection, then View wishlist to check this wish ID: ${draft}`);
    } else {
      assert.match(ui.result.textContent, message);
      assert.match(ui.result.textContent, /do not resubmit/i);
      assert.ok(ui.result.textContent.includes(draft));
      assert.match(ui.result.textContent, /return to collection.*wishlist/i);
    }
    assert.equal(ui.selected.textContent, selection);
    assert.equal(ui.review.hidden, false);
    assert.doesNotMatch(ui.result.textContent, /history/i);
    focusIs(ui, ui.result);
    assert.equal(ui.save.disabled, true);
    assert.equal(ui.edit.disabled, true);
    ui.edit.fire('click');
    submit(ui);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 1);
  });
}

for (const dataset of [nameDraft, catalogDraft]) {
  test(`native ${dataset.wish ? 'catalog' : 'named'} wishes keep the exact pending and saved ID outside the live status`, async () => {
    let complete;
    const ui = setup({dataset, pageDataset: nativePage, reply: () => new Promise(resolve => { complete = resolve; })});
    ui.button.fire('click');
    if (!dataset.wish) enter(ui.name, 'Private draft name');
    submit(ui);
    assert.equal(ui.identity.hidden, true);
    assert.equal(ui.requests.length, 0);
    ui.save.fire('click');
    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.equal(ui.result.textContent, 'Saving…');
    focusIs(ui, ui.result);
    assert.equal(ui.identity.hidden, false);
    assert.equal(ui.idLabel.textContent, 'Proposed Wish ID:');
    assert.equal(ui.wishId.textContent, draft);
    assert.equal(ui.readback.hidden, true);
    ui.save.fire('click');
    complete({type: 'opaqueredirect'});
    await settle();
    assert.equal(ui.form.dataset.draftState, undefined);
    assert.equal(ui.result.textContent, 'Wish saved.');
    focusIs(ui, ui.result);
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.identity.hidden, false);
    assert.equal(ui.idLabel.textContent, 'Saved Wish ID:');
    assert.equal(ui.wishId.textContent, draft);
    assert.equal(ui.readback.hidden, true);
    assert.equal(ui.releaseWarning.hidden, true);
    assert.equal(ui.save.disabled, true);
    assert.equal(ui.edit.disabled, true);
    assert.deepEqual(ui.requests.map(({options}) => [options.method, JSON.parse(options.body).draft]), [['POST', draft]]);
  });
}

for (const [description, reply, dataset, stale, outcome = 'Save not confirmed.', state = 'uncertain'] of [
  ['lost reply', async () => { throw new Error('synthetic transport failure'); }, catalogDraft, false],
  ['timeout', async () => ({status: 408}), catalogDraft, false],
  ['unexpected reply', async () => ({status: 200}), nameDraft, false],
  ['catalog conflict', async () => ({status: 409}), catalogDraft, true, 'This submission was rejected.', 'dirty'],
  ['missing release', async () => ({status: 404}), catalogDraft, true, 'This submission was rejected.', 'dirty'],
  ['named wish conflict', async () => ({status: 409}), nameDraft, false, 'This submission was rejected.', 'dirty'],
  ['denial', async () => ({status: 403}), catalogDraft, false, 'Save not authorized.', 'dirty'],
  ['disconnect', async () => ({status: 401}), catalogDraft, false, nativePage.nativeRecovery],
]) {
  test(`native ${description} retains the locked proposal and requires manual wishlist readback`, async () => {
    const ui = setup({dataset, reply, pageDataset: nativePage});
    ui.button.fire('click');
    if (!dataset.wish) enter(ui.name, 'Private draft name');
    submit(ui);
    const values = reviewValues(ui);
    ui.save.fire('click');
    await settle();
    assert.equal(ui.form.dataset.draftState, state);
    assert.equal(ui.result.textContent, `${outcome} Do not resubmit. See the review.`);
    focusIs(ui, ui.result);
    assert.equal(ui.review.hidden, false);
    assert.deepEqual(reviewValues(ui), values);
    assert.equal(ui.identity.hidden, false);
    assert.equal(ui.idLabel.textContent, 'Proposed Wish ID:');
    assert.equal(ui.wishId.textContent, draft);
    assert.equal(ui.readback.hidden, false);
    assert.equal(ui.releaseWarning.hidden, !stale);
    assert.equal(ui.save.disabled, true);
    assert.equal(ui.edit.disabled, true);
    ui.edit.fire('click');
    submit(ui);
    ui.save.fire('click');
    assert.deepEqual(ui.requests.map(({options}) => options.method), ['POST']);
  });
}

test('delayed native wishlist readback guidance does not move focus from a header link', async () => {
  let complete;
  const ui = setup({dataset: catalogDraft, pageDataset: nativePage,
    reply: () => new Promise(resolve => { complete = resolve; })});
  ui.button.fire('click');
  submit(ui);
  ui.save.fire('click');
  ui.ownerLink.focus();
  ui.result.scrolled = false;
  complete({status: 409});
  await settle();
  assert.equal(ui.readback.hidden, false);
  assert.equal(ui.releaseWarning.hidden, false);
  assert.equal(ui.focus(), ui.ownerLink);
  assert.equal(ui.result.scrolled, false);
  assert.equal(ui.ownerLink.scrolled, false);
});

test('a delayed wish save updates the result without taking focus from cellar navigation', async () => {
  let complete;
  const ui = setup({dataset: catalogDraft, reply: () => new Promise(resolve => { complete = resolve; })});
  ui.button.fire('click');
  submit(ui);
  assert.equal(ui.ownerLink.isConnected, true);
  assert.equal(ui.requests.length, 0);
  ui.save.fire('click');
  ui.ownerLink.focus();
  complete({type: 'opaqueredirect'});
  await settle();
  assert.match(ui.result.textContent, /wish saved/i);
  assert.equal(ui.focus(), ui.ownerLink);
  assert.equal(ui.ownerLink.scrolled, false);
  assert.equal(ui.requests.length, 1);
});

for (const target of ['result', 'returnLink']) {
  for (const foreground of [true, false]) {
    test(`a delayed wish save reveals ${target} only in the foreground (${foreground ? 'foreground' : 'background'})`, async () => {
      let complete;
      const ui = setup({dataset: catalogDraft, reply: () => new Promise(resolve => { complete = resolve; })});
      ui.button.fire('click');
      submit(ui);
      ui.save.fire('click');
      focusIs(ui, ui.result);
      assert.match(ui.result.textContent, /saving/i);
      if (target === 'returnLink') ui.returnLink.focus();
      if (!foreground) ui.blurPage();
      assert.equal(ui.focus(), ui[target], 'the active element is retained even in the background');
      ui.result.scrolled = ui.returnLink.scrolled = false;
      complete({type: 'opaqueredirect'});
      await settle();
      assert.match(ui.result.textContent, /wish saved/i);
      assert.equal(ui.focus(), ui[target]);
      assert.equal(ui.result.scrolled, foreground && target === 'result');
      assert.equal(ui.returnLink.scrolled, foreground && target === 'returnLink');
      assert.deepEqual(ui.requests.map(({options}) => options.method), ['POST']);
    });
  }
}

test('page exit prevents idle activation and suppresses late save updates and focus', async () => {
  const idle = setup();
  idle.window.dispatchEvent(new Event('pagehide'));
  idle.button.fire('click');
  assert.equal(idle.button.isConnected, true);
  assert.equal(idle.requests.length, 0);

  let complete;
  const ui = setup({dataset: catalogDraft, reply: () => new Promise(resolve => { complete = resolve; })});
  ui.button.fire('click');
  submit(ui);
  ui.save.fire('click');
  assert.equal(ui.requests.length, 1);
  const pending = ui.result.textContent;
  ui.window.dispatchEvent(new Event('pagehide'));
  complete({type: 'opaqueredirect'});
  await settle();
  assert.equal(ui.result.textContent, pending);
  focusIs(ui, ui.result);
});

for (const departure of ['pagehide', 'Leave page before pagehide']) {
  test(`native wish ignores a late save result after ${departure}`, async () => {
    let complete;
    const ui = setup({dataset: catalogDraft, pageDataset: nativePage,
      reply: () => new Promise(resolve => { complete = resolve; })});
    ui.button.fire('click');
    submit(ui);
    ui.save.fire('click');
    if (departure === 'pagehide') ui.window.dispatchEvent(new Event('pagehide'));
    else ui.form.dataset.leaveRequested = 'true';
    ui.result.scrolled = false;
    complete({type: 'opaqueredirect'});
    await settle();
    assert.equal(ui.result.textContent, 'Saving…');
    assert.equal(ui.idLabel.textContent, 'Proposed Wish ID:');
    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.equal(ui.result.scrolled, false);
    assert.deepEqual(ui.requests.map(({options}) => options.method), ['POST']);
  });
}
