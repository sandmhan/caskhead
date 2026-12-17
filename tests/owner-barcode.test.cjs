// Dependency-free form checks: node --test tests/owner-barcode.test.cjs
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {setImmediate: settled} = require('node:timers/promises');
const {runInNewContext} = require('node:vm');

const owner = resolve(__dirname, '../src/web/owner');
const read = name => readFileSync(resolve(owner, name), 'utf8');
const release = '00000000000040008000000000000021';
const revision = '9007199254740993';
const name = '<img src=x> Synthetic\n  rye';
const brand = 'Brand  & Co.';
const origin = 'http://127.0.0.1:9876';
const nativeRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
const nativeDataset = {nativeDesktop: '', nativeRecovery};
const browserRecovery = 'Session expired. Restart Caskhead to sign in.';
const browserUnconfirmed = 'Save not confirmed. Return to the collection before deciding whether to try again.';

function setup(reply = async () => ({type: 'opaqueredirect'}), dataset = {}, selectedRelease = release) {
  let active, pageFocused = true;
  const actions = [], navigation = [];
  class Element extends EventTarget {
    constructor(tag, id) {
      super();
      Object.assign(this, {tag, id, children: [], attributes: {}, dataset: {}, value: '', textContent: ''});
    }
    get isConnected() { return this.tag === 'body' || !!this.parent?.isConnected; }
    replaceChildren(...children) {
      for (const child of this.children) child.parent = null;
      this.children = children.flatMap(child => child.tag === 'fragment' ? child.children.splice(0) : [child]);
      for (const child of this.children) child.parent = this;
    }
    after(element) {
      if (element.parent) element.parent.children.splice(element.parent.children.indexOf(element), 1);
      const index = this.parent.children.indexOf(this);
      this.parent.children.splice(index + 1, 0, element);
      element.parent = this.parent;
    }
    get nextElementSibling() {
      return this.parent?.children[this.parent.children.indexOf(this) + 1] ?? null;
    }
    get firstElementChild() { return this.children[0] ?? null; }
    setAttribute(key, value) { this.attributes[key] = value; }
    removeAttribute(key) { delete this.attributes[key]; }
    hasAttribute(key) { return Object.hasOwn(this.attributes, key); }
    getAttribute(key) { return this.attributes[key] ?? null; }
    focus(options) { active = this; actions.push(['focus', this.id, {...options}]); }
    scrollIntoView(options) { actions.push(['scroll', this.id, options.block]); }
    querySelector(selector) {
      if (selector === '#barcode-check[aria-disabled="true"]') {
        const button = this.querySelector('#barcode-check');
        return button?.getAttribute('aria-disabled') === 'true' ? button : null;
      }
      if (selector === '#barcode-review #barcode-edit:disabled') {
        const review = this.id === 'barcode-review' ? this : this.querySelector('#barcode-review');
        const edit = review?.querySelector('#barcode-edit');
        return edit?.disabled ? edit : null;
      }
      for (const child of this.children) {
        if (selector === child.tag || selector === '#' + child.id) return child;
        const nested = child.querySelector(selector);
        if (nested) return nested;
      }
      return null;
    }
    fire(type) {
      const event = new Event(type, {cancelable: true});
      this.dispatchEvent(event);
      return event;
    }
  }
  const el = (tag, id) => new Element(tag, id);
  function anchor(id, href) {
    const link = el('a', id);
    link.setAttribute('href', href);
    link.href = new URL(href, origin + '/owner/collection').href;
    link.closest = selector => selector === 'a[href]' ? link : null;
    return link;
  }
  const card = el('li');
  const info = el('div');
  const title = el('h2'); title.textContent = name;
  const maker = el('p'); maker.textContent = brand;
  info.replaceChildren(title, maker);
  const bottleDetails = el('div');
  const bottleSize = el('p'); bottleSize.textContent = 'Sealed · 700 of 700 mL remaining';
  bottleDetails.replaceChildren(bottleSize);
  const button = el('button');
  button.dataset = {barcode: selectedRelease, revision};
  button.closest = selector => selector === 'li' ? card : null;
  card.replaceChildren(info, bottleDetails, button);

  const main = el('main');
  const body = el('body');
  body.replaceChildren(main);
  body.append = dialog => body.replaceChildren(main, dialog);
  const content = el('fragment');
  content.cloneNode = () => content; // Each setup opens this fixture exactly once.
  const header = el('header');
  const skip = anchor('skip', '#barcode-title');
  const collectionLink = anchor('collection', '/owner/collection');
  const ownerLink = anchor('owner', '/owner');
  header.replaceChildren(skip, collectionLink, ownerLink);
  const heading = el('h1', 'barcode-title');
  const target = el('bdi', 'barcode-release');
  const form = el('form'); form.action = origin + '/owner/barcode';
  const fields = Object.assign(el('fieldset'), {disabled: false});
  const format = el('select', 'barcode-format');
  const digits = el('input', 'barcode-digits');
  const size = el('input', 'barcode-size');
  fields.replaceChildren(format, digits, size);
  const error = el('p', 'barcode-error');
  form.replaceChildren(error, fields);
  const review = Object.assign(el('section', 'barcode-review'), {hidden: true});
  const reviewHeading = el('h2', 'barcode-confirm-heading');
  const conflictNote = Object.assign(el('p', 'barcode-conflict-note'), {hidden: true});
  const proposed = el('p', 'barcode-proposed');
  const unconfirmedNote = Object.assign(el('p', 'barcode-unconfirmed-note'), {hidden: true});
  const edit = Object.assign(el('button', 'barcode-edit'), {disabled: false});
  const save = el('button', 'barcode-save');
  const check = Object.assign(el('button', 'barcode-check'), {hidden: true});
  const checkResult = Object.assign(el('p', 'barcode-check-result'), {hidden: true});
  review.replaceChildren(reviewHeading, conflictNote, proposed, unconfirmedNote, edit, check, save, checkResult);
  const result = el('p', 'barcode-result');
  const returnLink = anchor('return', '/owner/collection');
  content.replaceChildren(header, heading, target, form, review, result, returnLink);
  const dialogContent = el('fragment');
  const dialogTemplate = el('dialog');
  dialogContent.replaceChildren(dialogTemplate);
  dialogTemplate.cloneNode = () => {
    const dialog = el('dialog');
    const keep = el('button', 'draft-links-keep');
    keep.textContent = 'Keep editing'; // Default from draft-links.html.
    dialog.replaceChildren(el('h2', 'draft-links-title'), el('p', 'draft-links-message'),
      keep, el('button', 'draft-links-leave'));
    dialog.showModal = () => { dialog.open = true; keep.focus(); };
    dialog.close = () => { dialog.open = false; };
    dialog.remove = () => body.replaceChildren(main);
    return dialog;
  };
  const document = Object.assign(new EventTarget(), {
    documentElement: {dataset, hasAttribute: name => name === 'data-native-desktop' && 'nativeDesktop' in dataset},
    body,
    hasFocus: () => pageFocused,
    querySelector: selector => ({'[name=csrf]': {value: 'test-csrf'}, main, '#barcode-form': {content},
      '#draft-links-template': {content: dialogContent}})[selector] ?? body.querySelector(selector),
    querySelectorAll: selector => {
      if (selector === 'form[data-draft-state], main[data-draft-state]') return form.isConnected && 'draftState' in form.dataset ? [form] : [];
      return selector === 'button[data-barcode]' ? [button] : [];
    },
    createElement: tag => el(tag),
  });
  Object.defineProperty(document, 'activeElement', {get: () => active});
  function activate(link) {
    const event = Object.assign(new Event('click', {cancelable: true}), {button: 0});
    Object.defineProperty(event, 'target', {value: link});
    document.dispatchEvent(event);
    return event.defaultPrevented;
  }
  const requests = [];
  const fetch = async (...args) => { requests.push(args); return reply(...args); };
  const location = {
    origin, assign: path => navigation.push(path), replace: path => navigation.push(path),
    set href(path) { navigation.push(path); },
    reload: () => navigation.push('reload'),
  };
  const window = new EventTarget();
  runInNewContext(read('barcode.js'), {document, window, location, fetch});
  runInNewContext(read('draft-links.js'), {
    document, window, location,
    // The guard's own tests cover its mutation observer; these clicks inspect the live form.
    MutationObserver: class { observe() {} disconnect() {} },
  });
  button.fire('click');
  return {skip, collectionLink, ownerLink, heading, target, form, fields, format, digits, size, error, review,
    reviewHeading, conflictNote, proposed, unconfirmedNote, edit, check, checkResult, save, result, returnLink,
    requests, actions, navigation, activate, pagehide: () => window.dispatchEvent(new Event('pagehide')),
    dialog: () => body.querySelector('dialog'),
    active: () => active, background: () => { pageFocused = false; }, discard: () => main.replaceChildren(),
    detach: node => main.replaceChildren(...main.children.filter(child => child !== node))};
}

function linked(ui, field, message) {
  const link = ui.error.firstElementChild;
  assert.equal(field.attributes['aria-invalid'], 'true');
  assert.equal(field.attributes['aria-describedby'], 'barcode-error');
  assert.equal(link.href, '#' + field.id);
  assert.match(link.textContent, message);
  return link;
}

function fill(ui, {format = 'EAN_8', digits = '00000116', size = '750'} = {}) {
  ui.format.value = format;
  ui.digits.value = digits;
  ui.size.value = size;
}

test('template has explicit formats, editable text inputs, and separate review and confirm controls', () => {
  const html = read('barcode.html');
  assert.deepEqual([...html.matchAll(/<option value="([^"]*)"/g)].map(match => match[1]),
    ['', 'UPC_A', 'UPC_E', 'EAN_8', 'EAN_13']);
  for (const [id, tag] of [['barcode-format', 'select'], ['barcode-digits', 'input'], ['barcode-size', 'input']]) {
    assert.match(html, new RegExp(`<label for="${id}"`));
    assert.match(html, new RegExp(`<${tag} id="${id}"`));
  }
  assert.doesNotMatch(html, /type="number"/);
  assert.match(html, /type="submit">Review barcode/);
  assert.match(html, /<section[^>]*id="barcode-review"[^>]*hidden/);
  assert.match(html, /<button type="button" id="barcode-check" hidden>Check saved mapping<\/button>\s*<button type="button" id="barcode-save"/);
  assert.match(html, /<p id="barcode-check-result" role="status" tabindex="-1" hidden><\/p>/);
  const recovery = html.match(/<p id="barcode-unconfirmed-note" hidden>([\s\S]*?)<\/p>/)?.[1];
  assert.match(recovery, /Check saved mapping/);
  assert.doesNotMatch(recovery, /phone|paired/i);
  assert.match(html, /choice/i);
  assert.match(html, /does not overwrite/i);
  assert.match(html, /cannot.*remove/i);
});

test('same-name releases retain their labelled full ID through edit, review and explicit confirmation', async () => {
  const ids = [release, '00000000000040008000000000000022'];
  for (const id of ids) {
    const ui = setup(undefined, {}, id);
    const identity = `${name} · ${brand} · Release ID: ${id}`;
    assert.equal(ui.target.textContent, identity);
    assert.doesNotMatch(ui.target.textContent, /Sealed|700 of 700/);
    fill(ui);
    ui.form.fire('submit');
    assert.equal(ui.target.textContent, identity, 'identity stays visible above review');
    assert.equal(ui.proposed.textContent, `${identity} · EAN-8 00000116 · 750 mL`);
    assert.doesNotMatch(ui.proposed.textContent, /Sealed|700 of 700/);
    assert.equal(ui.requests.length, 0);
    ui.edit.fire('click');
    assert.equal(ui.target.textContent, identity);
    assert.equal(ui.requests.length, 0);
    ui.form.fire('submit');
    assert.equal(ui.proposed.textContent, `${identity} · EAN-8 00000116 · 750 mL`);
    assert.equal(ui.requests.length, 0);
    ui.save.fire('click');
    await settled();
    assert.equal(ui.requests.length, 1);
    const [[url, options]] = ui.requests;
    assert.equal(url, `${origin}/owner/barcode`);
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), {
      csrf: 'test-csrf', confirm: true, release: id, revision, format: 'EAN_8', digits: '00000116', package_ml: 750,
    });
  }
});

test('Collection asks before losing unsaved digits, but leaves an untouched barcode editor alone', () => {
  const ui = setup();
  assert.equal(ui.activate(ui.collectionLink), false);
  assert.equal(ui.dialog(), null);
  ui.digits.value = '000001';
  ui.form.fire('input');
  assert.equal(ui.activate(ui.collectionLink), true);
  const keep = ui.dialog().querySelector('#draft-links-keep');
  assert.equal(ui.active(), keep);
  keep.fire('click');
  assert.equal(ui.active(), ui.collectionLink);
  assert.equal(ui.digits.value, '000001');
  assert.equal(ui.fields.disabled, false);
  assert.deepEqual(ui.navigation, []);
  assert.equal(ui.activate(ui.skip), false);
  assert.equal(ui.activate(ui.collectionLink), true);
  const leave = ui.dialog().querySelector('#draft-links-leave');
  assert.equal(leave.textContent, 'Discard draft');
  leave.fire('click');
  leave.fire('click');
  assert.deepEqual(ui.navigation, [origin + '/owner/collection']);
  assert.equal(ui.requests.length, 0);
});

test('a change event alone protects the edited draft', () => {
  const ui = setup();
  ui.format.value = 'UPC_E';
  ui.form.fire('change');
  assert.equal(ui.activate(ui.ownerLink), true);
  assert.equal(ui.dialog().querySelector('#draft-links-leave').textContent, 'Discard draft');
  assert.equal(ui.requests.length, 0);
});

test('validation links and focuses invalid fields without sending or inferring the format', () => {
  const ui = setup();
  assert.equal(ui.active(), ui.heading);
  assert.ok(ui.target.textContent.includes(name));
  assert.ok(ui.target.textContent.includes(brand));
  assert.ok(ui.target.textContent.includes(release));
  assert.equal(ui.target.children.length, 0);
  assert.equal(ui.size.value, '');
  fill(ui, {format: ''});
  assert.equal(ui.form.fire('submit').defaultPrevented, true);
  const link = linked(ui, ui.format, /format/i);
  assert.equal(ui.active(), ui.format);
  assert.equal(ui.activate(ui.collectionLink), false, 'invalid review alone is not an edit');
  ui.digits.focus();
  assert.equal(link.fire('click').defaultPrevented, true);
  assert.equal(ui.active(), ui.format);
  fill(ui, {format: 'UPC_E', digits: '0000011６'});
  ui.form.fire('change');
  assert.equal(ui.format.attributes['aria-invalid'], undefined);
  ui.form.fire('submit');
  linked(ui, ui.digits, /8 ASCII digits/i);
  assert.equal(ui.active(), ui.digits);
  for (const size of ['0', '4294967296', '1e3', '750.5']) {
    fill(ui, {size});
    ui.form.fire('submit');
    linked(ui, ui.size, /whole mL/i);
    assert.equal(ui.active(), ui.size);
  }
  ui.save.fire('click');
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.requests.length, 0);
});

test('invalid review and warning link place and reveal the alert beside each field without disturbing correction', () => {
  for (const [values, fieldName] of [
    [{format: ''}, 'format'], [{digits: '12'}, 'digits'], [{size: '0'}, 'size'],
  ]) {
    const ui = setup();
    fill(ui, values);
    ui.actions.length = 0;
    ui.form.fire('submit');
    const field = ui[fieldName];
    const link = linked(ui, field, /.+/);
    assert.equal(field.nextElementSibling, ui.error);
    const reveal = [['focus', field.id, {preventScroll: true}], ['scroll', 'barcode-error', 'nearest'], ['scroll', field.id, 'nearest']];
    assert.deepEqual(ui.actions, reveal);
    link.focus();
    ui.actions.length = 0;
    assert.equal(link.fire('click').defaultPrevented, true);
    assert.deepEqual(ui.actions, reveal);
    ui.actions.length = 0;
    ui.form.fire('input');
    ui.form.fire('change');
    assert.deepEqual(ui.actions, []);
    assert.equal(ui.active(), field);
    fill(ui);
    ui.form.fire('input');
    assert.equal(ui.error.firstElementChild, null);
    assert.deepEqual(ui.actions, []);
    assert.equal(ui.requests.length, 0);
  }
});

for (const dataset of [undefined, nativeDataset]) {
  test(`${dataset ? 'native' : 'browser'} server rejection reveals the linked alert at digits, and editing does not refocus or scroll`, async () => {
    await checkRejectedDigits(dataset);
  });
}

async function checkRejectedDigits(dataset) {
  const ui = setup(async () => ({status: 422}), dataset);
  fill(ui, {digits: '00000117'});
  ui.form.fire('submit');
  ui.save.fire('click');
  ui.actions.length = 0;
  await settled();
  assert.equal(ui.unconfirmedNote.hidden, true);
  const link = linked(ui, ui.digits, /check digit/i);
  assert.equal(ui.digits.nextElementSibling, ui.error);
  const reveal = [['focus', 'barcode-digits', {preventScroll: true}], ['scroll', 'barcode-error', 'nearest'], ['scroll', 'barcode-digits', 'nearest']];
  assert.deepEqual(ui.actions, reveal);
  link.focus();
  ui.actions.length = 0;
  assert.equal(link.fire('click').defaultPrevented, true);
  assert.deepEqual(ui.actions, reveal);
  ui.actions.length = 0;
  ui.size.value = '700'; ui.form.fire('input');
  linked(ui, ui.digits, /check digit/i);
  ui.digits.value = '00000116'; ui.form.fire('input');
  assert.equal(ui.error.firstElementChild, null);
  assert.deepEqual(ui.actions, []);
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.review.hidden, true);
}

test('only separate confirmation sends the exact reviewed release, format, original digits and size', async () => {
  let stateAtPost;
  const ui = setup(() => {
    stateAtPost = ui.form.dataset.draftState;
    return {type: 'opaqueredirect'};
  });
  fill(ui); // No input or change event before this review.
  ui.actions.length = 0;
  ui.form.fire('submit');
  assert.equal(ui.active(), ui.reviewHeading);
  assert.deepEqual(ui.actions, [
    ['focus', 'barcode-confirm-heading', {preventScroll: true}], ['scroll', 'barcode-confirm-heading', 'nearest'],
  ]);
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.fields.hidden, true);
  assert.equal(ui.fields.disabled, true);
  assert.equal(ui.proposed.textContent, `${name} · ${brand} · Release ID: ${release} · EAN-8 00000116 · 750 mL`);
  assert.equal(ui.activate(ui.skip), false, 'skip remains native');
  for (const link of [ui.collectionLink, ui.returnLink, ui.ownerLink]) {
    assert.equal(ui.activate(link), true);
    ui.dialog().querySelector('#draft-links-keep').fire('click');
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.requests.length, 0);
  }
  ui.edit.fire('click');
  assert.equal(ui.active(), ui.format);
  assert.equal(ui.fields.disabled, false);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  fill(ui, {format: 'UPC_E', size: '4294967295'});
  ui.form.fire('submit');
  assert.match(ui.proposed.textContent, /UPC-E.*00000116.*4294967295 mL/);
  // Subsequent field changes do not alter the reviewed snapshot.
  fill(ui, {size: '1'});
  ui.form.fire('submit');
  assert.equal(ui.requests.length, 0);
  ui.save.fire('click');
  ui.save.fire('click');
  assert.equal(stateAtPost, 'saving', 'the guard sees saving before POST');
  assert.equal(ui.active(), ui.result);
  ui.form.fire('input');
  ui.form.fire('change');
  assert.equal(ui.form.dataset.draftState, 'saving');
  assert.equal(ui.activate(ui.returnLink), true);
  assert.equal(ui.dialog().querySelector('#draft-links-leave').textContent, 'Leave page');
  ui.dialog().querySelector('#draft-links-keep').fire('click');
  await settled();
  assert.equal(ui.requests.length, 1);
  const [[url, request]] = ui.requests;
  assert.equal(new URL(url, origin).pathname, '/owner/barcode');
  assert.equal(request.method, 'POST');
  assert.equal(request.mode, 'same-origin');
  assert.equal(request.redirect, 'manual');
  assert.equal(request.referrer, origin + '/');
  assert.equal(request.referrerPolicy, 'same-origin');
  assert.equal(request.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(request.body), {
    csrf: 'test-csrf', confirm: true, release, revision,
    format: 'UPC_E', digits: '00000116', package_ml: 4294967295,
  });
  assert.match(ui.result.textContent, /mapping saved/i);
  assert.equal(ui.active(), ui.returnLink);
  ui.form.fire('input');
  ui.form.fire('change');
  assert.equal(Object.hasOwn(ui.form.dataset, 'draftState'), false);
  assert.equal(ui.activate(ui.returnLink), false);
});

test('server validation returns to a guarded draft and correction requires review and confirmation again', async () => {
  const ui = setup(async () => ui.requests.length === 1 ? {status: 422} : {type: 'opaqueredirect'});
  fill(ui, {digits: '00000117'});
  ui.form.fire('submit');
  ui.save.fire('click');
  await settled();
  linked(ui, ui.digits, /format|check digit/i);
  assert.equal(ui.active(), ui.digits);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.unconfirmedNote.hidden, true);
  assert.equal(ui.fields.disabled, false);
  assert.equal(ui.digits.value, '00000117');
  assert.equal(ui.format.value, 'EAN_8');
  assert.equal(ui.size.value, '750');
  assert.equal(ui.activate(ui.collectionLink), true);
  assert.equal(ui.dialog().querySelector('#draft-links-leave').textContent, 'Discard draft');
  ui.dialog().querySelector('#draft-links-keep').fire('click');
  ui.save.fire('click');
  ui.size.value = '700';
  ui.form.fire('input');
  linked(ui, ui.digits, /check digit/i);
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, true);
  fill(ui);
  ui.form.fire('input');
  assert.equal(ui.error.firstElementChild, null);
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.requests.length, 1);
  ui.save.fire('click');
  ui.save.fire('click');
  await settled();
  assert.equal(ui.requests.length, 2);
  assert.equal(JSON.parse(ui.requests[1][1].body).digits, '00000116');
  assert.equal(ui.activate(ui.collectionLink), false, 'the confirmed correction no longer needs a prompt');
});

const readbackPath = '/owner/barcode/check';
const readback = matched => ({status: 200, json: async () => ({matched})});
const mapping = {csrf: 'test-csrf', release, format: 'UPC_E', digits: '00000116', package_ml: 4294967295};

function expectCheck(request, expected = mapping) {
  const [url, options] = request;
  assert.equal(new URL(url, origin).href, origin + readbackPath);
  assert.equal(options.method, 'POST');
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.redirect, 'manual');
  assert.equal(options.referrer, origin + '/');
  assert.equal(options.referrerPolicy, 'same-origin');
  assert.equal(options.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(options.body), expected);
}

function assertPrivateStatus(ui) {
  for (const value of [release, revision, name, brand, 'UPC-E', '00000116', '750', '4294967295', 'test-csrf']) {
    for (const status of [ui.result, ui.checkResult]) {
      assert.ok(!status.textContent.includes(value), `status omits ${value}`);
    }
  }
}

test('native readback before save is explicit, uses only the reviewed tuple, and leaves save separate', async () => {
  const pending = Promise.withResolvers();
  const ui = setup(url => new URL(url, origin).pathname === readbackPath
    ? pending.promise : {type: 'opaqueredirect'}, nativeDataset);
  assert.equal(ui.check.hidden, true);
  ui.check.fire('click');
  fill(ui, {format: 'UPC_E', size: '4294967295'});
  ui.form.fire('submit');
  assert.equal(ui.check.hidden, false);
  assert.equal(ui.checkResult.hidden, false);
  fill(ui, {digits: '00000123', size: '700'});
  assert.equal(ui.requests.length, 0, 'editing and opening review never check or save');
  ui.check.focus();
  ui.check.fire('click');
  ui.check.fire('click');
  assert.equal(ui.check.getAttribute('aria-disabled'), 'true');
  assert.equal(ui.requests.length, 1);
  expectCheck(ui.requests[0]);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.equal(ui.active(), ui.check);
  ui.returnLink.focus();
  ui.actions.length = 0;
  pending.resolve(readback(true));
  await settled();
  assert.equal(ui.checkResult.textContent, 'This mapping was present when checked.');
  assertPrivateStatus(ui);
  assert.equal(ui.result.textContent, '');
  assert.equal(ui.check.getAttribute('aria-disabled'), null);
  assert.equal(ui.active(), ui.returnLink);
  assert.deepEqual(ui.actions, []);
  assert.deepEqual(ui.navigation, []);
  assert.equal(ui.activate(ui.returnLink), true);
  assert.equal(ui.dialog().querySelector('#draft-links-leave').textContent, 'Discard draft');
  ui.dialog().querySelector('#draft-links-keep').fire('click');
  assert.equal(ui.requests.length, 1);
  ui.save.fire('click');
  await settled();
  assert.equal(ui.check.hidden, true);
  assert.equal(ui.requests.length, 2);
  assert.equal(ui.requests[1][0], origin + '/owner/barcode');
  assert.deepEqual(JSON.parse(ui.requests[1][1].body), {...mapping, confirm: true, revision});
});

test('native readback after a lost save preserves the locked proposal and uncertain guard on match and absence', async () => {
  const saveReply = Promise.withResolvers();
  let matched = true;
  const ui = setup(url => new URL(url, origin).pathname === readbackPath
    ? readback(matched) : saveReply.promise, nativeDataset);
  fill(ui, {format: 'UPC_E', size: '4294967295'});
  ui.form.fire('submit');
  const proposal = ui.proposed.textContent;
  ui.save.fire('click');
  assert.equal(ui.check.hidden, true);
  ui.check.fire('click');
  assert.equal(ui.requests.length, 1, 'pending save cannot be checked');
  saveReply.reject(new Error('lost response'));
  await settled();
  assert.equal(ui.check.hidden, false);
  assert.equal(ui.requests.length, 1, 'uncertainty does not start a check');
  assert.equal(ui.unconfirmedNote.hidden, false);
  const saveStatus = ui.result.textContent;
  assert.match(saveStatus, /save not confirmed.*do not resubmit/i);
  for (const [found, message] of [[true, /does not confirm this save/i], [false, /no exact mapping.*can change/i]]) {
    matched = found;
    ui.check.fire('click');
    await settled();
    expectCheck(ui.requests.at(-1));
    assert.match(ui.checkResult.textContent, message);
    assertPrivateStatus(ui);
    assert.equal(ui.result.textContent, saveStatus);
    assert.equal(ui.proposed.textContent, proposal);
    assert.equal(ui.form.dataset.draftState, 'uncertain');
    assert.equal(ui.activate(ui.returnLink), true);
    assert.equal(ui.dialog().querySelector('#draft-links-leave').textContent, 'Leave page');
    ui.dialog().querySelector('#draft-links-keep').fire('click');
    ui.save.fire('click');
    ui.edit.fire('click');
  }
  assert.equal(ui.review.hidden, false);
  assert.deepEqual(ui.requests.map(([url]) => new URL(url, origin).pathname), ['/owner/barcode', readbackPath, readbackPath]);
  assert.deepEqual(ui.navigation, []);
});

for (const status of [401, 409, 422]) {
  test(`native save ${status} never enables readback on the rejected or disconnected review`, async () => {
    const ui = setup(async () => ({status}), nativeDataset);
    fill(ui, {digits: '00000117'});
    ui.form.fire('submit');
    ui.save.fire('click');
    await settled();
    assert.equal(ui.check.hidden, true);
    ui.check.fire('click');
    assert.equal(ui.requests.length, 1);
  });
}

test('browser does not offer or send readback even on an unconfirmed save', async () => {
  const ui = setup(async () => ({status: 408}));
  fill(ui);
  ui.form.fire('submit');
  assert.equal(ui.check.hidden, true);
  assert.equal(ui.checkResult.hidden, true);
  ui.check.fire('click');
  ui.save.fire('click');
  await settled();
  assert.equal(ui.check.hidden, true);
  ui.check.fire('click');
  assert.equal(ui.result.textContent, browserUnconfirmed);
  assert.equal(ui.requests.length, 1);
});

for (const [label, reply, message] of [
  ['422', () => ({status: 422}), /could not check.*format.*digits/i],
  ['invalid JSON', () => ({status: 200, json: async () => { throw new Error(release); }}), /could not check/i],
  ['nonboolean', () => ({status: 200, json: async () => ({matched: 'false'})}), /could not check/i],
  ['unexpected fields', () => ({status: 200, json: async () => ({matched: true, release})}), /could not check/i],
  ['network error', () => { throw new Error(release); }, /could not check/i],
]) {
  test(`native readback ${label} is not absence, a save, or an automatic retry`, async () => {
    const ui = setup(reply, nativeDataset);
    fill(ui);
    ui.form.fire('submit');
    const proposal = ui.proposed.textContent;
    ui.check.fire('click');
    await settled();
    assert.match(ui.checkResult.textContent, message);
    assertPrivateStatus(ui);
    assert.equal(ui.result.textContent, '');
    assert.equal(ui.check.hidden, false);
    assert.equal(ui.check.getAttribute('aria-disabled'), null);
    assert.equal(ui.form.dataset.draftState, 'dirty');
    assert.equal(ui.proposed.textContent, proposal);
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.requests.length, 1);
  });
}

for (const afterSave of [false, true]) {
  test(`native readback 401 hides the check without dropping the ${afterSave ? 'uncertain' : 'unsaved'} guard`, async () => {
    const ui = setup(url => ({status: new URL(url, origin).pathname === readbackPath ? 401 : 408}), nativeDataset);
    fill(ui);
    ui.form.fire('submit');
    if (afterSave) {
      ui.save.fire('click');
      await settled();
    }
    const saveStatus = ui.result.textContent;
    ui.check.focus();
    ui.check.fire('click');
    await settled();
    assert.equal(ui.check.hidden, true);
    assert.equal(ui.checkResult.textContent, nativeRecovery);
    assert.equal(ui.active(), ui.checkResult, 'focus is not stranded on the now hidden check');
    assert.equal(ui.result.textContent, saveStatus);
    assert.equal(ui.unconfirmedNote.hidden, true);
    assert.equal(ui.form.dataset.draftState, afterSave ? 'uncertain' : 'dirty');
    assert.equal(ui.activate(ui.returnLink), true);
    ui.dialog().querySelector('#draft-links-keep').fire('click');
    ui.check.fire('click');
    ui.edit.fire('click');
    ui.save.fire('click');
    assert.equal(ui.requests.length, afterSave ? 2 : 1);
  });
}

for (const superseded of ['new review', 'save', 'discard draft', 'leave unconfirmed save', 'pagehide', 'unmounted']) {
  test(`native readback ignores a reply after ${superseded}, including after JSON parsing has started`, async () => {
    const pending = Promise.withResolvers();
    let parsing = false;
    const ui = setup(url => new URL(url, origin).pathname === readbackPath
      ? {status: 200, json: () => { parsing = true; return pending.promise; }} : {status: 408}, nativeDataset);
    fill(ui);
    ui.form.fire('submit');
    const afterSave = superseded === 'leave unconfirmed save';
    if (afterSave) {
      ui.save.fire('click');
      await settled();
    }
    ui.check.fire('click');
    await settled();
    assert.equal(parsing, true);
    if (superseded === 'new review') {
      ui.edit.fire('click');
      fill(ui, {size: '700'});
      ui.form.fire('submit');
    } else if (superseded === 'save') {
      ui.save.fire('click');
      await settled();
      assert.equal(ui.check.hidden, false, 'the newer uncertain review has its own check');
    } else if (superseded === 'discard draft' || afterSave) {
      assert.equal(ui.activate(ui.returnLink), true);
      const leave = ui.dialog().querySelector('#draft-links-leave');
      assert.equal(leave.textContent, afterSave ? 'Leave page' : 'Discard draft');
      leave.fire('click');
      assert.equal(ui.form.dataset.leaveRequested, 'true');
      assert.deepEqual(ui.navigation, [origin + '/owner/collection']);
    } else if (superseded === 'pagehide') ui.pagehide();
    else ui.discard();
    const status = ui.checkResult.textContent;
    const ariaDisabled = ui.check.getAttribute('aria-disabled');
    ui.actions.length = 0;
    pending.resolve({matched: true});
    await settled();
    assert.equal(ui.checkResult.textContent, status);
    assert.equal(ui.check.getAttribute('aria-disabled'), ariaDisabled);
    assert.deepEqual(ui.actions, []);
    assert.equal(ui.requests.length, superseded === 'save' || afterSave ? 2 : 1);
  });
}

test('an older readback cannot replace the result of a newer check for the same proposal', async () => {
  const older = Promise.withResolvers(), newer = Promise.withResolvers();
  const ui = setup(() => ui.requests.length === 1 ? older.promise : newer.promise, nativeDataset);
  fill(ui);
  ui.form.fire('submit');
  ui.check.fire('click');
  ui.edit.fire('click');
  ui.form.fire('submit');
  ui.check.fire('click');
  older.resolve({status: 401});
  await settled();
  assert.equal(ui.check.hidden, false);
  assert.equal(ui.check.getAttribute('aria-disabled'), 'true');
  assert.match(ui.checkResult.textContent, /checking/i);
  newer.resolve(readback(false));
  await settled();
  assert.match(ui.checkResult.textContent, /no exact mapping/i);
  assert.equal(ui.check.getAttribute('aria-disabled'), null);
  assert.equal(ui.requests.length, 2);
});

for (const dataset of [undefined, nativeDataset]) {
  test(`${dataset ? 'native' : 'browser'} barcode 422 invalidates leave consent and keeps the draft editable`, async () => {
    const pending = Promise.withResolvers();
    const ui = setup(() => pending.promise, dataset);
    fill(ui, {digits: '00000117'});
    ui.form.fire('submit');
    ui.save.fire('click');
    assert.equal(ui.activate(ui.returnLink), true);
    const pendingKeep = ui.dialog().querySelector('#draft-links-keep');
    const staleLeave = ui.dialog().querySelector('#draft-links-leave');
    assert.equal(staleLeave.textContent, 'Leave page');

    pending.resolve({status: 422});
    await settled();
    linked(ui, ui.digits, /check digit/i);
    assert.equal(ui.active(), pendingKeep, 'the delayed field warning does not steal dialog focus');
    // If the observer has not run yet, the button must still recheck consent.
    staleLeave.fire('click');
    assert.equal(ui.dialog(), null);
    assert.equal(ui.active(), ui.returnLink);
    assert.deepEqual(ui.navigation, []);
    assert.equal(ui.digits.value, '00000117');
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.activate(ui.returnLink), true);
    const keep = ui.dialog().querySelector('#draft-links-keep');
    assert.equal(keep.textContent, 'Keep editing');
    assert.equal(ui.dialog().querySelector('#draft-links-leave').textContent, 'Discard draft');
    assert.equal(ui.active(), keep);
    keep.fire('click');
    assert.equal(ui.dialog(), null);
    assert.equal(ui.active(), ui.returnLink);
    assert.equal(ui.review.hidden, true);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.digits.value, '00000117');
    ui.save.fire('click');
    assert.deepEqual(ui.navigation, []);
    assert.equal(ui.requests.length, 1);
  });
}

test('native barcode conflict template labels the rejected proposal without changing the save status target', () => {
  const html = read('barcode.html');
  assert.match(html, /<p id="barcode-conflict-note" hidden>Proposed mapping \(not saved\)<\/p>\s*<p id="barcode-proposed"><\/p>/);
  assert.match(html, /<p id="barcode-result" role="status" tabindex="-1"><\/p>\s*<a href="\/owner\/collection">Return to collection<\/a>/);
});

test('native barcode conflict retains the locked, unsaved proposal and gives private, focused recovery', async () => {
  const ui = setup(async () => ({status: 409}), nativeDataset);
  fill(ui);
  ui.form.fire('submit');
  const proposal = ui.proposed.textContent;
  assert.equal(ui.conflictNote.hidden, true);
  ui.save.fire('click');
  await settled();

  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.conflictNote.hidden, false);
  assert.equal(ui.proposed.textContent, proposal);
  assert.match(proposal, new RegExp(`${release} · EAN-8 00000116 · 750 mL`));
  assert.equal(ui.fields.hidden, true);
  assert.equal(ui.fields.disabled, true);
  assert.equal(ui.edit.disabled, true);
  assert.equal(ui.save.disabled, true);
  assert.equal(ui.active(), ui.result);
  assert.match(ui.result.textContent, /release changed or is unavailable/i);
  assert.match(ui.result.textContent, /mapping was not saved/i);
  assert.match(ui.result.textContent, /keep this review open/i);
  assert.match(ui.result.textContent, /same Release ID in a fresh Caskhead window on the same collection before leaving/i);
  for (const value of [release, revision, name, brand, 'EAN-8', '00000116', '750', 'test-csrf']) {
    assert.ok(!ui.result.textContent.includes(value), `status omits ${value}`);
  }
  assert.deepEqual(ui.navigation, []);
  assert.equal(ui.activate(ui.returnLink), true);
  assert.equal(ui.dialog().querySelector('#draft-links-leave').textContent, 'Discard draft');
  ui.dialog().querySelector('#draft-links-keep').fire('click');
  assert.equal(ui.active(), ui.returnLink);
  ui.edit.fire('click');
  ui.form.fire('submit');
  ui.save.fire('click');
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.requests[0][0], origin + '/owner/barcode');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.proposed.textContent, proposal);
  assert.equal(ui.activate(ui.returnLink), true);
  ui.dialog().querySelector('#draft-links-leave').fire('click');
  assert.deepEqual(ui.navigation, [origin + '/owner/collection']);
  assert.equal(ui.requests.length, 1);
});

test('native barcode 409 invalidates leave consent and offers Stay here for the locked draft', async () => {
  const pending = Promise.withResolvers();
  const ui = setup(() => pending.promise, nativeDataset);
  fill(ui);
  ui.form.fire('submit');
  const proposal = ui.proposed.textContent;
  ui.save.fire('click');
  assert.equal(ui.activate(ui.returnLink), true);
  const pendingKeep = ui.dialog().querySelector('#draft-links-keep');
  const staleLeave = ui.dialog().querySelector('#draft-links-leave');
  assert.equal(staleLeave.textContent, 'Leave page');

  pending.resolve({status: 409});
  await settled();
  assert.equal(ui.active(), pendingKeep, 'the delayed conflict does not steal dialog focus');
  staleLeave.fire('click');
  assert.equal(ui.dialog(), null);
  assert.equal(ui.active(), ui.returnLink);
  assert.deepEqual(ui.navigation, []);
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.activate(ui.returnLink), true);
  const keep = ui.dialog().querySelector('#draft-links-keep');
  assert.equal(ui.dialog().querySelector('#draft-links-leave').textContent, 'Discard draft');
  assert.equal(keep.textContent, 'Stay here');
  assert.equal(ui.active(), keep);
  keep.fire('click');
  assert.equal(ui.dialog(), null);
  assert.equal(ui.active(), ui.returnLink);
  ui.edit.fire('click');
  ui.save.fire('click');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.conflictNote.hidden, false);
  assert.equal(ui.edit.disabled, true);
  assert.equal(ui.save.disabled, true);
  assert.equal(ui.proposed.textContent, proposal);
  assert.deepEqual(ui.navigation, []);
  assert.equal(ui.requests.length, 1);
});

test('native lost reply preserves the exact proposal for private readback without resubmitting', async () => {
  const pending = Promise.withResolvers();
  const ui = setup(() => pending.promise, nativeDataset);
  fill(ui, {format: 'UPC_E', digits: '00000116', size: '750'});
  ui.form.fire('submit');
  const proposal = `${name} · ${brand} · Release ID: ${release} · UPC-E 00000116 · 750 mL`;
  assert.equal(ui.proposed.textContent, proposal);
  assert.equal(ui.unconfirmedNote.hidden, true);
  ui.save.fire('click');
  assert.equal(ui.unconfirmedNote.hidden, true, 'no recovery advice while still saving');
  fill(ui, {format: 'EAN_8', digits: '00000123', size: '700'});
  pending.reject(new Error(`lost reply for ${release} · UPC-E 00000116 · 750 mL`));
  await settled();

  assert.equal(ui.form.dataset.draftState, 'uncertain');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.proposed.textContent, proposal);
  assert.equal(ui.conflictNote.hidden, true, 'a lost reply is not a rejection');
  assert.equal(ui.unconfirmedNote.hidden, false);
  assert.equal(ui.fields.hidden, true);
  assert.equal(ui.fields.disabled, true);
  assert.equal(ui.edit.disabled, true);
  assert.equal(ui.save.disabled, true);
  assert.equal(ui.active(), ui.result);
  assert.match(ui.result.textContent, /^Save not confirmed\. Do not resubmit\. See the review\b/i);
  for (const value of [release, revision, name, brand, 'UPC-E', '00000116', '750', 'test-csrf']) {
    assert.ok(!ui.result.textContent.includes(value), `status omits ${value}`);
  }
  assert.doesNotMatch(ui.result.textContent, /return to the collection/i);
  assert.deepEqual(ui.navigation, []);
  assert.equal(ui.activate(ui.returnLink), true);
  assert.equal(ui.dialog().querySelector('#draft-links-leave').textContent, 'Leave page');
  ui.dialog().querySelector('#draft-links-keep').fire('click');
  assert.equal(ui.active(), ui.returnLink);
  ui.edit.fire('click');
  ui.form.fire('submit');
  ui.save.fire('click');
  assert.equal(ui.proposed.textContent, proposal);
  assert.equal(ui.review.hidden, false);
  assert.deepEqual(ui.requests.map(([url]) => url), [origin + '/owner/barcode']);
  assert.deepEqual(ui.navigation, []);
  assert.equal(ui.activate(ui.returnLink), true);
  ui.dialog().querySelector('#draft-links-leave').fire('click');
  assert.deepEqual(ui.navigation, [origin + '/owner/collection']);
  assert.equal(ui.requests.length, 1);
});

for (const reply of [{type: 'opaqueredirect'}, {status: 409}, {status: 422}, new Error('connection dropped')]) {
  test(`native barcode departure ignores ${reply.type ?? reply.status ?? reply.message} before pagehide`, async () => {
    const pending = Promise.withResolvers();
    const ui = setup(() => pending.promise, nativeDataset);
    fill(ui);
    ui.form.fire('submit');
    ui.save.fire('click');
    assert.equal(ui.activate(ui.ownerLink), true);
    ui.dialog().querySelector('#draft-links-leave').fire('click');
    assert.equal(ui.form.dataset.leaveRequested, 'true');
    assert.equal(ui.form.isConnected, true, 'the next page has not mounted yet');
    ui.actions.length = 0;

    if (reply instanceof Error) pending.reject(reply); else pending.resolve(reply);
    await settled();

    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.equal(ui.result.textContent, 'Saving…');
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.unconfirmedNote.hidden, true);
    assert.equal(ui.conflictNote.hidden, true);
    assert.deepEqual(ui.actions, []);
    assert.deepEqual(ui.navigation, [origin + '/owner']);
    assert.equal(ui.requests.length, 1);
  });
}

test('delayed save updates status without stealing focus and keeps the focused status or return visible', async () => {
  for (const [reply, message, dataset, state = 'uncertain', showReadback = false] of [
    [{type: 'opaqueredirect'}, /mapping saved/i],
    [{type: 'opaqueredirect'}, /mapping saved/i, nativeDataset],
    [{status: 409}, 'Release changed or is unavailable. Return to the collection to check the current release.'],
    [{status: 409}, /mapping was not saved/i, nativeDataset, 'dirty'],
    [{status: 401}, browserRecovery],
    [{status: 401}, nativeRecovery, nativeDataset],
    [{status: 408}, /save not confirmed/i, nativeDataset, 'uncertain', true],
    [{status: 500}, /save not confirmed/i, nativeDataset, 'uncertain', true],
    [new Error('connection dropped'), /save not confirmed/i, nativeDataset, 'uncertain', true],
    [{status: 200, ok: true}, browserUnconfirmed],
    [{status: 500}, browserUnconfirmed],
    [new Error('offline'), browserUnconfirmed],
  ]) {
    for (const target of ['result', 'returnLink', 'skip', 'collectionLink', 'ownerLink', 'heading']) {
      let resolveReply, rejectReply;
      const pending = new Promise((resolve, reject) => { resolveReply = resolve; rejectReply = reject; });
      const ui = setup(() => pending, dataset);
      fill(ui);
      ui.form.fire('submit');
      ui.save.fire('click');
      assert.equal(ui.active(), ui.result);
      assert.match(ui.result.textContent, /saving/i);
      ui[target].focus();
      ui.actions.length = 0;
      if (reply instanceof Error) rejectReply(reply); else resolveReply(reply);
      await settled();
      if (typeof message === 'string') assert.equal(ui.result.textContent, message);
      else assert.match(ui.result.textContent, message);
      assert.equal(ui.active(), ui[target]);
      const keepVisible = target === 'result' || target === 'returnLink';
      assert.deepEqual(ui.actions, keepVisible ? [['scroll', ui[target].id, 'nearest']] : []);
      assert.deepEqual(ui.navigation, []);
      assert.equal(ui.requests.length, 1);
      ui.form.fire('input');
      ui.form.fire('change');
      assert.equal(ui.form.dataset.draftState, reply.type === 'opaqueredirect' ? undefined : state);
      assert.equal(ui.conflictNote.hidden, state !== 'dirty');
      assert.equal(ui.unconfirmedNote.hidden, !showReadback);
    }
  }
});

for (const target of ['returnLink', 'skip', 'collectionLink', 'ownerLink', 'heading', 'background']) {
  test(`delayed rejection keeps the linked digits warning without taking focus from ${target}`, async () => {
    const pending = Promise.withResolvers();
    const ui = setup(() => pending.promise);
    fill(ui, {digits: '00000117'});
    ui.form.fire('submit');
    ui.save.fire('click');
    if (target === 'background') ui.background();
    else ui[target].focus(); // The heading also represents having activated Skip.
    const focused = ui.active();
    ui.actions.length = 0;
    pending.resolve({status: 422});
    await settled();
    linked(ui, ui.digits, /check digit/i);
    assert.equal(ui.error, ui.digits.nextElementSibling);
    assert.equal(ui.active()?.id, focused.id);
    assert.deepEqual(ui.actions, target === 'returnLink' ? [['scroll', 'return', 'nearest']] : []);
    assert.deepEqual(ui.navigation, []);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.review.hidden, true);
    assert.equal(ui.digits.value, '00000117');
    assert.match(ui.result.textContent, /barcode digits/i);
    ui.save.fire('click');
    ui.actions.length = 0;
    ui.digits.value = '00000116';
    ui.form.fire('input');
    assert.equal(ui.error.firstElementChild, null);
    assert.equal(ui.result.textContent, '');
    assert.equal(ui.review.hidden, true);
    assert.deepEqual(ui.actions, []);
    assert.equal(ui.requests.length, 1);
  });
}

for (const [reply, message, dataset, showReadback = false] of [
  [{type: 'opaqueredirect'}, /mapping saved/i],
  [{status: 409}, /mapping was not saved/i, nativeDataset],
  [new Error('offline'), /save not confirmed/i],
  [new Error('connection dropped'), /do not resubmit/i, nativeDataset, true],
]) {
  test(`a background save still reports ${message} without scrolling to the retained active element`, async () => {
    for (const target of ['result', 'returnLink']) {
      const pending = Promise.withResolvers();
      const ui = setup(() => pending.promise, dataset);
      fill(ui);
      ui.form.fire('submit');
      ui.save.fire('click');
      ui[target].focus();
      ui.background();
      ui.actions.length = 0;
      if (reply instanceof Error) pending.reject(reply); else pending.resolve(reply);
      await settled();
      assert.match(ui.result.textContent, message);
      assert.equal(ui.unconfirmedNote.hidden, !showReadback);
      assert.equal(ui.active(), ui[target]);
      assert.deepEqual(ui.actions, []);
      assert.deepEqual(ui.navigation, []);
      assert.equal(ui.requests.length, 1);
    }
  });
}

for (const [reply, dataset] of [
  [{type: 'opaqueredirect'}], [{status: 422}], [{status: 409}, nativeDataset],
  [new Error('offline')], [new Error('connection dropped'), nativeDataset],
]) {
  test(`a discarded barcode editor ignores a late ${reply.type ?? reply.status ?? reply.message} reply`, async () => {
    const pending = Promise.withResolvers();
    const ui = setup(() => pending.promise, dataset);
    fill(ui);
    ui.form.fire('submit');
    ui.save.fire('click');
    ui.discard();
    assert.equal(ui.result.isConnected, false);
    ui.actions.length = 0;
    if (reply instanceof Error) pending.reject(reply); else pending.resolve(reply);
    await settled();
    assert.match(ui.result.textContent, /saving/i);
    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.equal(ui.conflictNote.hidden, true);
    assert.equal(ui.unconfirmedNote.hidden, true);
    assert.equal(ui.error.firstElementChild, null);
    assert.deepEqual(ui.actions, []);
    assert.deepEqual(ui.navigation, []);
    assert.equal(ui.requests.length, 1);
  });
}

for (const detached of ['review', 'form']) {
  test(`a barcode confirmation cannot send after its ${detached} is detached`, async () => {
    const ui = setup();
    fill(ui);
    ui.form.fire('submit');
    assert.equal(ui.review.hidden, false);
    ui.detach(ui[detached]);
    assert.equal(ui[detached].isConnected, false);
    assert.equal(ui.result.isConnected, true, 'a live status alone is not a live review');
    ui.actions.length = 0;
    ui.save.fire('click');
    await settled();
    assert.equal(ui.requests.length, 0);
    assert.deepEqual(ui.actions, []);
  });
}

for (const [outcome, reply, message, dataset] of [
  ['stale', async () => ({status: 409}), /release changed or is unavailable/i],
  ['browser 401', async () => ({status: 401}), browserRecovery],
  ['native 401', async () => ({status: 401}), nativeRecovery, nativeDataset],
  ['lost', async () => { throw new Error('offline'); }, /save not confirmed/i],
]) {
  test(`barcode ${outcome} reply keeps recovery focused and departure guarded without retrying`, async () => {
    const ui = setup(reply, dataset);
    fill(ui);
    ui.form.fire('submit');
    ui.save.fire('click');
    await settled();
    if (typeof message === 'string') assert.equal(ui.result.textContent, message);
    else assert.match(ui.result.textContent, message);
    assert.equal(ui.active(), ui.result);
    assert.equal(ui.target.textContent, `${name} · ${brand} · Release ID: ${release}`);
    assert.equal(ui.activate(ui.returnLink), true);
    assert.equal(ui.dialog().querySelector('#draft-links-leave').textContent, 'Leave page');
    ui.dialog().querySelector('#draft-links-keep').fire('click');
    ui.save.fire('click');
    assert.equal(ui.requests.length, 1);
    assert.deepEqual(ui.navigation, []);
  });
}
