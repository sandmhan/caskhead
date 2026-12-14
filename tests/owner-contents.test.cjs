// Run with node --test tests/owner-contents.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const script = readFileSync(resolve(__dirname, '../src/web/owner/contents.js'), 'utf8');

function setup() {
  let active;
  class Element extends EventTarget {
    constructor(tag, id) { super(); Object.assign(this, {tag, id, children: [], attributes: {}, value: ''}); }
    append(...children) { for (const child of children) { child.parent = this; this.children.push(child); } }
    replaceChildren(...children) { this.children = []; this.append(...children); }
    get firstElementChild() { return this.children[0] || null; }
    setAttribute(name, value) { this.attributes[name] = value; }
    removeAttribute(name) { delete this.attributes[name]; }
    hasAttribute(name) { return Object.hasOwn(this.attributes, name); }
    focus() { active = this; }
    querySelector(selector) {
      const matches = el => selector.startsWith('#') ? el.id === selector.slice(1) :
        selector === '[aria-invalid]' ? el.hasAttribute('aria-invalid') : el.tag === selector;
      for (const child of this.children) { if (matches(child)) return child; const found = child.querySelector(selector); if (found) return found; }
      return null;
    }
    fire(type) {
      const event = new Event(type, {cancelable: true});
      this.dispatchEvent(event);
      if (type === 'input' || type === 'change') {
        Object.defineProperty(event, 'target', {value: this});
        for (let p = this.parent; p; p = p.parent) p.dispatchEvent(event);
      }
      return event;
    }
  }
  const el = (tag, id) => new Element(tag, id);
  const main = el('main'), content = el('fragment'), form = el('form'), fields = el('fieldset');
  form.action = '/owner/contents';
  const size = el('input', 'capacity'), left = el('input', 'remaining'), state = el('select', 'state');
  state.selectedOptions = [{textContent: 'Opened'}];
  fields.append(size, state, left);
  const error = el('p', 'contents-error'); form.append(error, fields);
  const review = Object.assign(el('section', 'review'), {hidden: true});
  review.append(el('h2'), el('p', 'proposed'), el('button', 'edit'), el('button', 'save'));
  content.append(el('h1'), el('strong', 'current-bottle'), form, review, el('p', 'result'));
  const button = el('button');
  button.dataset = {contents: 'bottle', revision: '1', status: 'opened', capacity: '700', remaining: '300'};
  button.closest = () => ({querySelectorAll: () => [{textContent: 'Synthetic bottle'}]});
  const document = {
    querySelector: selector => ({'[name=csrf]': {value: 'token'}, main, '#contents': {content}})[selector],
    querySelectorAll: () => [button], createElement: tag => el(tag),
  };
  const requests = [];
  const fetch = async (...args) => { requests.push(args); return {type: 'opaqueredirect'}; };
  runInNewContext(script, {document, location: {origin: 'http://localhost'}, fetch});
  button.fire('click');
  return {form, fields, size, left, state, error, review, save: review.querySelector('#save'), requests, active: () => active};
}

function linked(ui, field, message) {
  assert.equal(field.attributes['aria-invalid'], 'true');
  assert.equal(field.attributes['aria-describedby'], 'contents-error');
  assert.equal(ui.error.children.length, 1);
  assert.equal(ui.error.children[0].href, '#' + field.id);
  assert.match(ui.error.children[0].textContent, message);
}
function quiet(ui, focused) {
  assert.equal(ui.active(), focused);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.fields.disabled, undefined);
  assert.equal(ui.requests.length, 0);
}

test('capacity warning survives invalid and unrelated edits until valid, without implicit review', () => {
  const ui = setup();
  ui.size.value = '00'; ui.form.fire('submit');
  linked(ui, ui.size, /Capacity/); assert.equal(ui.active(), ui.size);
  ui.size.value = '0'; ui.size.fire('input'); linked(ui, ui.size, /Capacity/); quiet(ui, ui.size);
  ui.left.focus(); ui.left.value = '250'; ui.left.fire('input'); linked(ui, ui.size, /Capacity/); quiet(ui, ui.left);
  const link = ui.error.children[0]; link.focus();
  assert.equal(link.fire('click').defaultPrevented, true); assert.equal(ui.active(), ui.size);
  ui.size.value = '700'; ui.size.fire('input');
  assert.equal(ui.error.children.length, 0); assert.equal(ui.size.hasAttribute('aria-invalid'), false);
  assert.equal(ui.size.hasAttribute('aria-describedby'), false); quiet(ui, ui.size);
  ui.save.fire('click'); assert.equal(ui.requests.length, 0);
  ui.form.fire('submit'); assert.equal(ui.review.hidden, false); assert.equal(ui.requests.length, 0);
  ui.save.fire('click');
  assert.equal(ui.requests.length, 1);
  const [[url, request]] = ui.requests;
  assert.equal(url, '/owner/contents');
  assert.equal(request.method, 'POST');
  assert.deepEqual(JSON.parse(request.body), {
    csrf: 'token', bottle: 'bottle', revision: '1', capacity_ml: 700, remaining_ml: 250,
    status: 'opened', confirm: true,
  });
});

test('remaining feedback revalidates against capacity and status without moving focus', () => {
  const ui = setup();
  ui.left.value = '00'; ui.form.fire('submit'); linked(ui, ui.left, /0 to 700/);
  const link = ui.error.firstElementChild;
  ui.left.value = '800'; ui.left.fire('input'); linked(ui, ui.left, /0 to 700/); quiet(ui, ui.left);
  ui.size.focus(); ui.size.value = '600'; ui.size.fire('input'); linked(ui, ui.left, /0 to 600/); quiet(ui, ui.size);
  assert.equal(ui.error.firstElementChild, link);
  ui.left.value = '500'; ui.left.fire('input'); assert.equal(ui.error.children.length, 0); quiet(ui, ui.size);
  assert.equal(ui.left.hasAttribute('aria-invalid'), false);
  assert.equal(ui.left.hasAttribute('aria-describedby'), false);
  ui.state.value = 'sealed'; ui.form.fire('submit'); linked(ui, ui.left, /equal capacity/);
  ui.state.focus(); ui.state.value = 'finished'; ui.state.fire('change'); linked(ui, ui.left, /must be 0/); quiet(ui, ui.state);
  ui.state.value = 'opened'; ui.state.fire('input'); assert.equal(ui.error.children.length, 0); quiet(ui, ui.state);
  ui.left.value = '0'; ui.form.fire('submit'); linked(ui, ui.left, /at least 1/);
  ui.state.focus(); ui.state.value = 'finished'; ui.state.fire('change'); assert.equal(ui.error.children.length, 0); quiet(ui, ui.state);
});

test('invalid capacity does not dismiss an existing remaining warning', () => {
  const ui = setup();
  ui.left.value = '800'; ui.form.fire('submit'); linked(ui, ui.left, /0 to 700/);
  ui.size.focus(); ui.size.value = '0'; ui.size.fire('input');
  linked(ui, ui.left, /enter a valid capacity/); quiet(ui, ui.size);
  ui.size.value = '900'; ui.size.fire('input');
  assert.equal(ui.error.children.length, 0); assert.equal(ui.left.hasAttribute('aria-invalid'), false); quiet(ui, ui.size);
});
