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
const name = '<img src=x> Synthetic rye';
const brand = 'Brand & Co.';
const origin = 'http://127.0.0.1:9876';

function setup(reply = async () => ({type: 'opaqueredirect'})) {
  let active;
  const actions = [];
  class Element extends EventTarget {
    constructor(tag, id) {
      super();
      Object.assign(this, {tag, id, children: [], attributes: {}, value: '', textContent: '', scrolls: [], isConnected: true});
    }
    replaceChildren(...children) {
      for (const child of this.children) child.parent = null;
      this.children = children;
      for (const child of children) child.parent = this;
    }
    after(element) {
      if (element.parent) element.parent.children.splice(element.parent.children.indexOf(element), 1);
      const index = this.parent.children.indexOf(this);
      this.parent.children.splice(index + 1, 0, element);
      element.parent = this.parent;
    }
    get nextElementSibling() {
      return this._next ?? this.parent?.children[this.parent.children.indexOf(this) + 1] ?? null;
    }
    set nextElementSibling(value) { this._next = value; }
    get firstElementChild() { return this.children[0] ?? null; }
    setAttribute(key, value) { this.attributes[key] = value; }
    removeAttribute(key) { delete this.attributes[key]; }
    focus() { active = this; actions.push(['focus', this.id]); }
    scrollIntoView(options) { this.scrolls.push(options); actions.push(['scroll', this.id, options.block]); }
    querySelector(selector) {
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
  const card = el('li');
  const info = el('div');
  const title = el('h2'); title.textContent = name;
  const maker = el('p'); maker.textContent = brand;
  info.replaceChildren(title, maker);
  const bottleDetails = el('div');
  const bottleSize = el('p'); bottleSize.textContent = 'Sealed · 700 of 700 mL remaining';
  bottleDetails.replaceChildren(bottleSize);
  const button = el('button');
  button.dataset = {barcode: release, revision};
  button.closest = selector => selector === 'li' ? card : null;
  card.replaceChildren(info, bottleDetails, button);

  const main = el('main');
  const content = el('fragment');
  content.cloneNode = () => content; // Each setup opens this fixture exactly once.
  const heading = el('h1');
  const target = el('bdi', 'barcode-release');
  const form = el('form'); form.action = origin + '/owner/barcode';
  const fields = el('fieldset');
  const format = el('select', 'barcode-format');
  const digits = el('input', 'barcode-digits');
  const size = el('input', 'barcode-size');
  fields.replaceChildren(format, digits, size);
  const error = el('p', 'barcode-error');
  form.replaceChildren(error, fields);
  const review = Object.assign(el('section', 'barcode-review'), {hidden: true});
  const reviewHeading = el('h2');
  const proposed = el('p', 'barcode-proposed');
  const edit = el('button', 'barcode-edit');
  const save = el('button', 'barcode-save');
  review.replaceChildren(reviewHeading, proposed, edit, save);
  const result = el('p', 'barcode-result');
  const returnLink = el('a');
  result.nextElementSibling = returnLink;
  content.replaceChildren(heading, target, form, review, result, returnLink);
  const document = {
    get activeElement() { return active; },
    querySelector: selector => ({'[name=csrf]': {value: 'test-csrf'}, main, '#barcode-form': {content}})[selector],
    querySelectorAll: selector => selector === 'button[data-barcode]' ? [button] : [],
    createElement: tag => el(tag),
  };
  const requests = [];
  const fetch = async (...args) => { requests.push(args); return reply(); };
  runInNewContext(read('barcode.js'), {document, location: {origin}, fetch});
  button.fire('click');
  return {heading, target, form, fields, format, digits, size, error, review, reviewHeading,
    proposed, edit, save, result, returnLink, requests, actions, active: () => active};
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
  assert.match(html, /type="button" id="barcode-save"/);
  assert.match(html, /choice/i);
  assert.match(html, /does not overwrite/i);
  assert.match(html, /cannot.*remove/i);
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
    assert.deepEqual(ui.actions, [['focus', field.id], ['scroll', 'barcode-error', 'nearest'], ['scroll', field.id, 'nearest']]);
    ui.heading.focus();
    ui.actions.length = 0;
    link.fire('click');
    assert.deepEqual(ui.actions, [['focus', field.id], ['scroll', 'barcode-error', 'nearest'], ['scroll', field.id, 'nearest']]);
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

test('server rejection reveals the linked alert at digits, and editing does not refocus or scroll', async () => {
  const ui = setup(async () => ({status: 422}));
  fill(ui, {digits: '00000117'});
  ui.form.fire('submit');
  ui.save.fire('click');
  ui.actions.length = 0;
  await settled();
  const link = linked(ui, ui.digits, /check digit/i);
  assert.equal(ui.digits.nextElementSibling, ui.error);
  assert.deepEqual(ui.actions, [['focus', 'barcode-digits'], ['scroll', 'barcode-error', 'nearest'], ['scroll', 'barcode-digits', 'nearest']]);
  ui.heading.focus();
  ui.actions.length = 0;
  link.fire('click');
  assert.deepEqual(ui.actions, [['focus', 'barcode-digits'], ['scroll', 'barcode-error', 'nearest'], ['scroll', 'barcode-digits', 'nearest']]);
  ui.actions.length = 0;
  ui.size.value = '700'; ui.form.fire('input');
  linked(ui, ui.digits, /check digit/i);
  ui.digits.value = '00000116'; ui.form.fire('input');
  assert.equal(ui.error.firstElementChild, null);
  assert.deepEqual(ui.actions, []);
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.review.hidden, true);
});

test('only separate confirmation sends the exact reviewed release, format, original digits and size', async () => {
  const ui = setup();
  fill(ui);
  ui.form.fire('input');
  ui.form.fire('submit');
  assert.equal(ui.active(), ui.reviewHeading);
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.fields.hidden, true);
  assert.equal(ui.fields.disabled, true);
  assert.match(ui.proposed.textContent, /Synthetic rye/);
  assert.ok(ui.proposed.textContent.includes(release));
  assert.match(ui.proposed.textContent, /EAN-8.*00000116.*750 mL/);
  ui.edit.fire('click');
  assert.equal(ui.active(), ui.format);
  assert.equal(ui.fields.disabled, false);
  fill(ui, {format: 'UPC_E', size: '4294967295'});
  ui.form.fire('submit');
  assert.match(ui.proposed.textContent, /UPC-E.*00000116.*4294967295 mL/);
  // Subsequent field changes do not alter the reviewed snapshot.
  fill(ui, {size: '1'});
  ui.form.fire('submit');
  assert.equal(ui.requests.length, 0);
  ui.save.fire('click');
  ui.save.fire('click');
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
  assert.equal(ui.active(), ui.result);
});

test('server validation returns to the draft with a linked, focused error and requires a new review', async () => {
  const ui = setup(async () => ({status: 422}));
  fill(ui, {digits: '00000117'});
  ui.form.fire('submit');
  ui.save.fire('click');
  await settled();
  linked(ui, ui.digits, /format|check digit/i);
  assert.equal(ui.active(), ui.digits);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.fields.disabled, false);
  assert.equal(ui.digits.value, '00000117');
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
  assert.equal(ui.requests.length, 1);
});

test('delayed save updates status without stealing focus and keeps the focused status or return visible', async () => {
  for (const [reply, message] of [
    [{type: 'opaqueredirect'}, /mapping saved/i],
    [{status: 409}, /release changed/i],
    [{status: 401}, /session expired/i],
    [{status: 500}, /save not confirmed/i],
    [new Error('offline'), /save not confirmed/i],
  ]) {
    for (const target of ['result', 'returnLink', 'heading']) {
      let resolveReply, rejectReply;
      const pending = new Promise((resolve, reject) => { resolveReply = resolve; rejectReply = reject; });
      const ui = setup(() => pending);
      fill(ui);
      ui.form.fire('submit');
      ui.save.fire('click');
      assert.equal(ui.active(), ui.result);
      assert.match(ui.result.textContent, /saving/i);
      ui[target].focus();
      if (reply instanceof Error) rejectReply(reply); else resolveReply(reply);
      await settled();
      assert.match(ui.result.textContent, message);
      assert.equal(ui.active(), ui[target]);
      assert.equal(ui[target].scrolls.length, target === 'heading' ? 0 : 1);
      if (target !== 'heading') assert.equal(ui[target].scrolls[0].block, 'nearest');
      assert.equal(ui.requests.length, 1);
    }
  }
});

test('delayed validation response explicitly returns focus to the rejected digits', async () => {
  let resolveReply;
  const ui = setup(() => new Promise(resolve => { resolveReply = resolve; }));
  fill(ui, {digits: '00000117'});
  ui.form.fire('submit');
  ui.save.fire('click');
  ui.returnLink.focus();
  resolveReply({status: 422});
  await settled();
  linked(ui, ui.digits, /check digit/i);
  assert.equal(ui.active(), ui.digits);
  assert.equal(ui.fields.disabled, false);
  assert.equal(ui.review.hidden, true);
});

test('stale and uncertain replies focus recovery text without retrying', async () => {
  for (const [reply, message] of [
    [async () => ({status: 409}), /release changed or is unavailable/i],
    [async () => ({status: 401}), /session expired/i],
    [async () => { throw new Error('offline'); }, /save not confirmed/i],
  ]) {
    const ui = setup(reply);
    fill(ui);
    ui.form.fire('submit');
    ui.save.fire('click');
    await settled();
    assert.match(ui.result.textContent, message);
    assert.equal(ui.active(), ui.result);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 1);
  }
});
