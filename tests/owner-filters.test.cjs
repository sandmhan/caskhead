// Run with node --test tests/owner-filters.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');
const { test } = require('node:test');
const { runInNewContext } = require('node:vm');

const source = (name) => readFileSync(resolve(__dirname, '../src/web/owner', name), 'utf8');
const script = source('filters.js');
const origin = 'http://localhost:8080';
const csrf = 'a'.repeat(64);
const settle = () => new Promise(setImmediate);

function setup({ restoredTag } = {}) {
  const document = {activeElement: null};
  class Element extends EventTarget {
    attributes = new Map();
    children = [];
    textContent = '';
    disabled = false;
    setAttribute(name, value) { this.attributes.set(name, value); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    hasAttribute(name) { return this.attributes.has(name); }
    removeAttribute(name) { this.attributes.delete(name); }
    append(child) { this.children.push(child); }
    replaceChildren() { this.children = []; this.textContent = ''; }
    focus() { document.activeElement = this; }
    fire(type, props) {
      const event = new Event(type, {cancelable: true});
      for (const [name, value] of Object.entries(props ?? {})) {
        Object.defineProperty(event, name, {value});
      }
      this.dispatchEvent(event);
      return event;
    }
  }
  const element = (props) => Object.assign(new Element(), props);
  const input = (name, value, props) => element({name, value, defaultValue: value, ...props});
  const text = (name, value, label, maxBytes = '512') => input(name, value, {
    id: `filter-${name}`, dataset: {maxBytes}, labels: [{textContent: label}],
  });
  const search = text('search', '', 'Search name or brand');
  const tag = text('tag', 'malt', 'Tag', '64');
  if (restoredTag !== undefined) tag.value = restoredTag;
  const status = element({name: 'status', options: [
    {value: '', defaultSelected: false}, {value: 'sealed', defaultSelected: true},
  ], selectedIndex: 1});
  Object.defineProperty(status, 'selectedOptions', {get: () => [status.options[status.selectedIndex]]});
  const newest = input('sort', 'newest', {type: 'radio', checked: true, defaultChecked: true});
  const byName = input('sort', 'name', {type: 'radio', checked: false, defaultChecked: false});
  const archived = input('archived', 'on', {type: 'checkbox', checked: true, defaultChecked: true});
  const textInputs = [search, text('kind', '', 'Type'), text('location', '', 'Location'), tag];
  const inputs = [input('csrf', csrf), ...textInputs, status, newest, byName, archived];
  const fields = element();
  const alert = element({id: 'filter-error'});
  const filters = element({
    action: `${origin}/owner/filters`,
    elements: {namedItem: (name) => inputs.find((input) => input.name === name)},
    querySelector: (selector) => ({
      '#filter-error': alert,
      fieldset: fields,
      '[aria-invalid="true"]': inputs.find((input) => input.getAttribute('aria-invalid') === 'true'),
    })[selector] ?? null,
    querySelectorAll: (selector) => ({
      'input[data-max-bytes]': textInputs, 'input, select': inputs,
    })[selector],
  });
  const raw = element({checked: false});
  const download = element();
  const result = element({id: 'csv-result'});
  const csv = element({
    dataset: {filterVersion: '17'},
    querySelector: (selector) => ({'#csv-raw': raw, '#csv-download': download, '#csv-result': result})[selector],
  });
  document.querySelector = (selector) => ({form: filters, '#csv': csv})[selector];
  document.createElement = (name) => element({localName: name});

  const requests = [];
  const navigations = [];
  runInNewContext(script, {
    document, window: element(), TextEncoder,
    location: {origin, assign: (url) => navigations.push(url)},
    FormData: function (form) {
      assert.equal(form, filters);
      return inputs.filter((input) => !['checkbox', 'radio'].includes(input.type) || input.checked)
        .map((input) => [input.name, input.selectedOptions?.[0]?.value ?? input.value]);
    },
    fetch: (url, options) => new Promise((reply) => requests.push({url, options, reply})),
  }, {filename: 'filters.js'});

  function edit(input, value) {
    input.value = value;
    filters.fire('input', {target: input});
  }
  return {
    document, tag, status, archived, fields, alert, download, result, requests, navigations,
    sortByName(on) { byName.checked = on; newest.checked = !on; },
    apply(name = '') {
      const event = filters.fire('submit', {submitter: {name}});
      assert.equal(event.defaultPrevented, true, 'do not fall back to native form submission');
    },
    editSearch(value) { edit(search, value); },
    editTag(value) { edit(tag, value); },
  };
}

function assertPost(request, payload) {
  assert.equal(request.url, `${origin}/owner/filters`);
  assert.equal(request.options.method, 'POST');
  assert.equal(request.options.mode, 'same-origin');
  assert.equal(request.options.redirect, 'manual');
  assert.equal(request.options.referrer, `${origin}/`);
  assert.equal(request.options.referrerPolicy, 'same-origin');
  assert.equal(request.options.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(request.options.body), payload);
}

function assertCleared({tag, alert}) {
  assert.equal(tag.getAttribute('aria-invalid'), null);
  assert.equal(tag.getAttribute('aria-describedby'), null);
  assert.equal(alert.children.length, 0);
  assert.equal(alert.textContent, '');
}

function assertCsvBlocked(ui, expectedRequests = 0) {
  ui.download.focus();
  ui.download.fire('click');
  assert.equal(ui.requests.length, expectedRequests);
  assert.match(ui.result.textContent, /apply filters.*reload/i);
  assert.equal(ui.document.activeElement, ui.result);
}

test('collection renders the filter script and accessible targets used by its handlers', () => {
  const form = source('filters.rs');
  const collection = source('collection.rs');
  assert.match(collection, /<script defer src="\/owner\/filters\.js"><\/script>/);
  assert.match(form, /<form[^>]+action="\/owner\/filters"/);
  assert.match(form, /<label>Tag<input id="filter-tag"[^>]*data-max-bytes="64"[^>]*><\/label>/);
  assert.doesNotMatch(form.match(/<input id="filter-tag"[^>]*>/)[0], /\bmaxlength\b/);
  assert.match(form, /<p\b[^>]*id="filter-error"[^>]*role="alert"/);
  assert.match(form, /<button\b[^>]*name="clear"[^>]*formnovalidate/);
  assert.match(collection, /<button\b[^>]*id="csv-download"/);
  assert.match(collection, /<p\b[^>]*id="csv-result"[^>]*aria-live="polite"[^>]*tabindex="-1"/);
});

for (const [name, value] of [
  ['a 66-byte tag with only 33 characters', 'é'.repeat(33)],
  ['a whitespace-only tag', ' \u00a0\u0085'],
  ['a 65-character ASCII tag', 'x'.repeat(65)],
]) {
  test(`${name} stops before POST and links the alert to the focused tag`, () => {
    const ui = setup();
    ui.editTag(value);
    ui.apply();
    assert.equal(ui.requests.length, 0);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.document.activeElement, ui.tag);
    assert.equal(ui.tag.getAttribute('aria-invalid'), 'true');
    assert.equal(ui.tag.getAttribute('aria-describedby'), ui.alert.id);
    assert.equal(ui.alert.children.length, 1);
    const [link] = ui.alert.children;
    assert.equal(link.localName, 'a');
    assert.equal(link.href, '#filter-tag');
    assert.match(link.textContent, /Tag:.*64 UTF-8 bytes.*leave blank.*spaces alone/i);
    link.focus();
    assert.equal(link.fire('click').defaultPrevented, true, 'keep the fragment out of the URL');
    assert.equal(ui.document.activeElement, ui.tag);
  });
}

test('tag error stays while an edit is invalid and clears when corrected to 64 UTF-8 bytes', () => {
  const ui = setup();
  ui.editTag('é'.repeat(34));
  ui.apply();
  const [link] = ui.alert.children;
  ui.editTag('é'.repeat(33));
  assert.equal(ui.tag.getAttribute('aria-invalid'), 'true');
  assert.equal(ui.tag.getAttribute('aria-describedby'), ui.alert.id);
  assert.equal(ui.alert.children[0], link, 'retain the alert link without announcing it again');
  const corrected = 'é'.repeat(32);
  ui.editTag(corrected);
  assertCleared(ui);
  assert.equal(ui.requests.length, 0, 'editing does not apply filters');
  ui.apply();
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {
    csrf, search: '', kind: '', location: '', tag: corrected,
    status: 'sealed', sort: 'newest', archived: true,
  });
});

test('a linked whitespace error survives edits elsewhere and clears for an empty tag', () => {
  const ui = setup();
  ui.editTag(' ');
  ui.apply();
  const [link] = ui.alert.children;
  ui.editSearch('Rye');
  ui.editTag('\u0085');
  assert.equal(ui.tag.getAttribute('aria-invalid'), 'true');
  assert.equal(ui.tag.getAttribute('aria-describedby'), ui.alert.id);
  assert.equal(ui.alert.children[0], link);
  ui.editTag('');
  assertCleared(ui);
  assert.equal(ui.requests.length, 0);
  ui.apply();
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {
    csrf, search: 'Rye', kind: '', location: '', tag: '',
    status: 'sealed', sort: 'newest', archived: true,
  });
});

test('Clear filters bypasses invalid input and sends only the reset payload', async () => {
  const ui = setup();
  ui.editTag('x'.repeat(65));
  ui.apply();
  assert.equal(ui.requests.length, 0);
  assert.equal(ui.tag.getAttribute('aria-invalid'), 'true');
  ui.apply('clear');
  assertCleared(ui);
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {csrf, clear: true});
  ui.requests[0].reply({type: 'opaqueredirect'});
  await settle();
  assert.deepEqual(ui.navigations, ['/owner/collection']);
});

test('CSV blocks restored and edited values, then allows export at the rendered defaults', () => {
  const ui = setup({restoredTag: ''});
  assertCsvBlocked(ui);
  ui.editTag(ui.tag.defaultValue);
  ui.status.selectedIndex = 0;
  assertCsvBlocked(ui);
  ui.status.selectedIndex = 1;
  ui.sortByName(true);
  assertCsvBlocked(ui);
  ui.sortByName(false);
  ui.archived.checked = false;
  assertCsvBlocked(ui);
  ui.archived.checked = true;
  ui.download.fire('click');
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.requests[0].url, '/owner/export.csv');
  assert.equal(ui.requests[0].options.headers['X-Caskhead-Csrf'], csrf);
  assert.equal(ui.requests[0].options.headers['X-Caskhead-Filters'], '17');
});

test('CSV waits for the collection to reload even if a filter request sends unchanged values', () => {
  const ui = setup();
  ui.apply();
  assert.equal(ui.requests.length, 1);
  assertCsvBlocked(ui, 1);
});
