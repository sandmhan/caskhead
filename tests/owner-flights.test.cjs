const test = require('node:test');
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const vm = require('node:vm');
const script = readFileSync(require.resolve('../src/web/owner/flights.js'), 'utf8');

function setup(status) {
  const calls = [];
  const host = '/owner/flights/00112233445546778899aabbccddeeff';
  const fields = { count: {valueAsNumber: 2}, search: {value: ''}, location: {value: '<Top>'}, kind: {value: ''}, tag: {value: ''} };
  const nodes = {};
  const reveals = [];
  let focus;
  // Model focus leaving the submit button when the form is hidden.
  let formHidden = true;
  const select = key => nodes[key] ??= {
    addEventListener(type, fn) { this[type] = fn; },
    focus() {
      if (this === heading && review.hidden) return;
      focus = key;
    },
    scrollIntoView(options) {
      reveals.push({target: key, focused: focus === key, visible: !review.hidden, formHidden, block: options.block});
    },
    querySelector: select,
  };
  const review = select('#review');
  review.hidden = true;
  const heading = select('#flight-review-title');
  nodes.h2 = heading;
  const form = select('#flight');
  Object.defineProperty(form, 'hidden', {
    get() { return formHidden; },
    set(value) {
      formHidden = value;
      if (value && focus === 'submit') focus = undefined;
    },
  });
  form.dataset = {csrf: 'fixture', draft: host.split('/').at(-1)};
  form.elements = {namedItem: key => Object.assign(select(key), fields[key])};
  select('a').href = host;
  select('#check').hidden = true;
  const location = {origin: 'http://127.0.0.1:1234', replace(url) { this.next = url; }};
  vm.runInNewContext(script, {
    document: {querySelector: select}, TextEncoder, location,
    async fetch(path, options) {
      calls.push({path, options});
      if (!status) throw Error('connection lost');
      return {status};
    },
  });
  return {calls, fields, nodes, host, location, reveals, focus: () => focus,
    review() {
      if (!form.hidden) select('submit').focus();
      form.submit({preventDefault() {}});
    },
    confirm: () => nodes['#confirm'].click()};
}

test('review reveals and brings its focused heading into view after hiding the form', () => {
  const app = setup(201);
  app.review();
  assert.equal(app.nodes['#flight'].hidden, true);
  assert.equal(app.nodes['#review'].hidden, false);
  assert.equal(app.focus(), '#flight-review-title');
  assert.deepEqual(app.reveals, [{target: '#flight-review-title', focused: true, visible: true, formHidden: true, block: 'start'}]);
  assert.equal(app.calls.length, 0);
});

test('review captures one draw and supplies WebKit a public same-origin referrer', async () => {
  const app = setup(201);
  app.review();
  assert.equal(app.focus(), '#flight-review-title');
  assert.match(app.nodes.p.textContent, /<Top>/);
  assert.equal(app.calls.length, 0);
  app.fields.location.value = 'changed after review';
  await Promise.all([app.confirm(), app.confirm()]);
  assert.equal(app.calls.length, 1);
  const [{path, options}] = app.calls;
  assert.equal(path, '/owner/flights');
  assert.equal(options.method, 'POST');
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.referrer, app.location.origin + '/');
  assert.equal(options.referrerPolicy, 'same-origin');
  assert.equal(options.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(options.body), {count: 2, csrf: 'fixture', draft: app.host.split('/').at(-1), search: '', kind: null, location: '<Top>', tag: null, confirm: true});
  assert.equal(app.location.next, app.host);
});

test('edit and filter validation return to the form; rejected draws remain editable', async () => {
  const app = setup(422);
  app.review();
  app.nodes['#edit'].click();
  app.fields.tag.value = 'é'.repeat(33);
  app.review();
  assert.equal(app.focus(), 'tag');
  await app.confirm();
  assert.equal(app.calls.length, 0);
  app.fields.tag.value = 'é'.repeat(32);
  app.review();
  await app.confirm();
  assert.equal(app.calls.length, 1);
  assert.equal(app.focus(), 'count');
  assert.equal(app.nodes['#flight'].hidden, false);
  assert.equal(app.nodes['#confirm'].disabled, false);
});

test('lost response or conflict never redraws and offers the original private flight', async () => {
  for (const status of [0, 409, 500, 401, 403]) {
    const app = setup(status);
    app.review();
    await app.confirm();
    app.review();
    await app.confirm();
    assert.equal(app.calls.length, 1);
    assert.equal(app.location.next, undefined);
    assert.equal(app.nodes['#check'].hidden, false);
    assert.equal(app.focus(), '#problem');
  }
});
