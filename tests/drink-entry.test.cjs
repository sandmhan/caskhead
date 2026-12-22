const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const owner = file => readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
const settle = () => new Promise(setImmediate);

class Element extends EventTarget {
  attrs = new Map();
  children = [];
  dataset = {};
  textContent = '';
  isConnected = true;
  setAttribute(key, value) { this.attrs.set(key, value); }
  getAttribute(key) { return this.attrs.get(key) ?? null; }
  hasAttribute(key) { return this.attrs.has(key); }
  removeAttribute(key) { this.attrs.delete(key); }
  append(...nodes) { this.children.push(...nodes); }
  replaceChildren(...nodes) { this.children = nodes; }
  after() {}
  scrollIntoView() {}
  fire(type, target = this) {
    const event = new Event(type, {cancelable: true});
    Object.defineProperty(event, 'target', {value: target});
    this.dispatchEvent(event);
  }
}

function setup(surface, current = '') {
  const shared = surface === 'release';
  const html = owner(`${surface}.html`);
  const kindId = shared ? 'kind' : 'entry-kind';
  const suggestionsId = shared ? 'kind-suggestions' : 'entry-kind-suggestions';
  const categoryMarkup = html.match(new RegExp(`<(?:input|textarea) [^>]*id="${kindId}"[^>]*>`))?.[0];
  assert.ok(categoryMarkup, 'category is a real text control');
  assert.doesNotMatch(categoryMarkup, /\brequired\b/);
  if (!shared) assert.match(categoryMarkup, /\bname="kind"/);
  assert.match(html, new RegExp(`<label for="${kindId}">[^<]+</label>`));
  const hint = categoryMarkup.match(/aria-describedby="([^"]+)"/)?.[1];
  assert.ok(hint && html.includes(`id="${hint}"`));
  const suggestions = html.match(new RegExp(`<details id="${suggestionsId}">([\\s\\S]+?)</details>`))?.[1] ?? '';
  const options = Array.from(suggestions.matchAll(/<button type="button" data-category="([^"]+)"/g), match => match[1]);
  for (const value of ['Wine', 'Beer', 'Spirits']) assert.ok(options.includes(value), value);

  let active;
  const element = props => Object.assign(new Element(), {focus() { active = this; }}, props);
  const field = (id, name = id, value = '') => element({id, name, value, labels: [{textContent: id}], validity: {valid: true}});
  const kind = field(kindId, 'kind');
  kind.setAttribute('aria-describedby', hint);
  const capacity = field('capacity', 'capacity_ml', '330');
  const form = element({action: shared ? '/owner/release' : '/owner/new'});
  const original = {purchases: '1', name: 'Sample', brand: 'Example', kind: current};
  const inputs = shared ? [field('name'), field('brand'), kind] : [field('release-name', 'name', 'Sample'),
    field('brand', 'brand', 'Example'), kind, capacity, field('entry-date', 'purchase_date'),
    field('entry-amount', 'cost_minor'), field('location')];
  const currency = field('entry-currency', 'currency');
  const fields = element({
    hidden: shared, disabled: shared, querySelectorAll: () => inputs,
    querySelector: query => query === 'input' ? inputs[0] : inputs.find(input => input.hasAttribute('aria-invalid')),
  });
  form.querySelector = () => fields;
  const before = element(), after = element(), kindReview = element({id: 'entry-kind-review'});
  if (!shared) assert.match(html, /<dt>Type<\/dt>\s*<dd id="entry-kind-review"><\/dd>/);
  const values = [element(), element(), kindReview, ...Array.from({length: 4}, () => element())];
  const heading = element();
  const review = element({hidden: true, querySelector: () => heading, querySelectorAll: () => values});
  const error = element({id: shared ? 'release-error' : 'error'});
  const save = element(), edit = element(), suggestionList = element();
  const nodes = {
    ...Object.fromEntries(inputs.map(input => [input.id, input])),
    review, save, edit, before, after, error, 'release-error': error, 'entry-kind-review': kindReview,
    [suggestionsId]: suggestionList, 'entry-currency': currency,
  };
  for (const id of ['result', 'save-next', 'entry-readback', 'entry-readback-id', 'selected', 'release-reference', 'impact', 'confirm-impact']) {
    nodes[id] = element();
  }
  const query = selector => ({form, h1: heading})[selector] ?? nodes[selector.slice(1)] ?? null;
  const main = {querySelector: query, replaceChildren() {}};
  const card = {querySelectorAll: () => []};
  const button = element({dataset: {shared: 'release-id', revision: '1'}, closest: () => card});
  const document = Object.assign(new Element(), {
    querySelector: selector => ({main, '[name=csrf]': {value: 'token'}, '#release-editor': {content: {}}})[selector] ?? query(selector),
    querySelectorAll: () => shared ? [button] : [], createElement: () => element(), hasFocus: () => true,
  });
  const posts = [];
  const price = readFileSync(join(__dirname, '../src/web/price.js'), 'utf8');
  runInNewContext(`${price}\n${owner(`${surface}.js`)}`, {
    document, window: new Element(), location: {origin: 'http://localhost'}, TextEncoder,
    FormData: function () {
      const data = new FormData();
      for (const input of [...inputs, currency]) data.set(input.name, input.value);
      return data;
    },
    fetch: async (_, request) => {
      if (request.method !== 'POST') return {status: 200, json: async () => original};
      posts.push(JSON.parse(request.body));
      return {type: 'opaqueredirect'};
    },
  }, {filename: `${surface}.js`});
  if (shared) button.fire('click');
  return {
    form, kind, hint, review, save, edit, posts, kindReview, before, after, error,
    choose(value) {
      assert.ok(options.includes(value));
      suggestionList.fire('click', element({dataset: {category: value}}));
    },
    change(value) { kind.value = value; form.fire('input', kind); },
    focused: () => active,
  };
}

test('desktop new release reviews the edited category and sends it only on confirmation', () => {
  const ui = setup('entry');
  assert.equal(ui.kind.value, '');
  ui.choose('Beer');
  assert.equal(ui.kind.value, 'Beer');
  assert.equal(ui.focused(), ui.kind);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.kindReview.textContent, 'Beer');
  ui.edit.fire('click');
  assert.equal(ui.kind.value, 'Beer');
  ui.change('Bière <house style>');
  ui.form.fire('submit');
  assert.equal(ui.kindReview.textContent, 'Bière <house style>');
  ui.choose('Spirits');
  assert.equal(ui.kind.value, 'Bière <house style>', 'review locks the input');
  assert.equal(ui.posts.length, 0);
  ui.save.fire('click');
  assert.equal(ui.posts.length, 1);
  assert.equal(ui.posts[0].kind, 'Bière <house style>');
  assert.equal(ui.posts[0].capacity_ml, 330);
  assert.equal(ui.posts[0].confirm, true);
});

test('desktop new release can leave Type blank and rejects invalid text before review', () => {
  const ui = setup('entry');
  for (const value of ['   ', 'é'.repeat(257), 'Beer\u0001']) {
    ui.change(value);
    ui.form.fire('submit');
    assert.equal(ui.review.hidden, true);
    assert.equal(ui.kind.getAttribute('aria-describedby'), `${ui.hint} ${ui.error.id}`);
    assert.equal(ui.focused(), ui.kind);
  }
  ui.change('');
  assert.equal(ui.kind.getAttribute('aria-describedby'), ui.hint);
  ui.form.fire('submit');
  assert.equal(ui.kindReview.textContent, 'Unknown');
  ui.save.fire('click');
  assert.equal(ui.posts.length, 1);
  assert.equal(Object.hasOwn(ui.posts[0], 'kind'), false);
});

test('shared release keeps the stored type until edited and a suggestion can be cleared', async () => {
  const ui = setup('release', 'Custom rye\r\nLimited');
  await settle();
  assert.equal(ui.kind.value, 'Custom rye\r\nLimited');
  ui.choose('Wine');
  assert.equal(ui.kind.value, 'Wine');
  assert.equal(ui.focused(), ui.kind);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  ui.form.fire('submit');
  assert.equal(ui.before.children.at(-1).textContent, 'Custom rye\r\nLimited');
  assert.equal(ui.after.children.at(-1).textContent, 'Wine');
  ui.edit.fire('click');
  ui.change(' ');
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.kind.getAttribute('aria-describedby'), `${ui.hint} ${ui.error.id}`);
  ui.change('');
  assert.equal(ui.kind.getAttribute('aria-describedby'), ui.hint);
  ui.form.fire('submit');
  assert.equal(ui.after.children.at(-1).textContent, 'Unknown');
  assert.equal(ui.posts.length, 0);
  ui.save.fire('click');
  assert.equal(ui.posts.length, 1);
  assert.equal(ui.posts[0].kind, '');
});

test('Add another bottle does not offer to change the shared Type', () => {
  assert.doesNotMatch(owner('another.html'), /data-category=|name="kind"/);
});
