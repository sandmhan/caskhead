// Run with node --test tests/owner-wishlist.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const scriptPath = resolve(__dirname, '../src/web/owner/wishlist.js');
const priceSource = readFileSync(resolve(__dirname, '../src/web/price.js'), 'utf8');
const settle = () => new Promise(setImmediate);
const id = n => n.toString(16).padStart(32, '0');
const sample = (n, fields = {}) => ({
  id: id(n), name: 'Sample Rye', release: null, brand: null, revision: null, retired: false,
  bottle: null, priority: 'normal', target_minor: null, currency: null, rarity: null, date: null,
  notes: null, links: [], ...fields,
});
const page = (wishes, more = false) => ({status: 200, json: async () => ({wishes, more})});

const nativePage = {nativeDesktop: '',
  nativeRecovery: 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.'};

function fixture({csrf = 'csrf-token', withTemplate = true, withHistoryGuard = false, pageDataset = {}} = {}) {
  let active;
  let pageFocused = true;
  let focusEffects = 0;
  let reloads = 0;
  let body;
  class Element extends EventTarget {
    constructor(tag, id = '', text = '') {
      super();
      Object.assign(this, {tag, id, text, children: [], hidden: false, attributes: new Map()});
    }
    get isConnected() { return this === body || !!this.parent?.isConnected; }
    get textContent() { return this.text + this.children.map(node => node.textContent).join(''); }
    set textContent(value) { this.replaceChildren(); this.text = String(value); }
    set innerHTML(_) { assert.fail('render wishlist values only as text'); }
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
      for (const node of this.children) node.parent = null;
      this.children = [];
      this.text = '';
      this.append(...nodes);
    }
    cloneNode(deep) {
      const copy = Object.assign(new Element(this.tag, this.id, this.text), {hidden: this.hidden, href: this.href});
      if (deep) copy.append(...this.children.map(node => node.cloneNode(true)));
      return copy;
    }
    querySelectorAll(selector) {
      const [tag, id] = selector.split('#');
      return this.children.flatMap(node => [
        ...((!tag || node.tag === tag) && (!id || node.id === id) ? [node] : []),
        ...node.querySelectorAll(selector),
      ]);
    }
    querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null; }
    setAttribute(name, value) { this.attributes.set(name, String(value)); }
    removeAttribute(name) { this.attributes.delete(name); }
    focus() { active = this; focusEffects++; }
    scrollIntoView({block}) { this.scrollBlock = block; focusEffects++; }
    click() { this.dispatchEvent(new Event('click')); }
  }

  body = new Element('body');
  const main = new Element('main');
  const collection = new Element('h1', '', 'Collection');
  const opener = Object.assign(new Element('button', 'show-wishlist', 'View wishlist'), {hidden: true});
  main.append(collection, opener);
  body.append(main);
  const content = new Element('fragment');
  content.append(new Element('h1', '', 'Wishlist'), new Element('p', 'wishlist-status'),
    new Element('ol', 'wishes'),
    Object.assign(new Element('button', 'older-wishes', 'Show next page of wishes'), {hidden: true}),
    Object.assign(new Element('a', '', 'Return to collection'), {href: '/owner/collection'}));
  const document = {
    documentElement: Object.assign(new Element('html'), {dataset: {...pageDataset}}),
    body,
    querySelector: selector => selector === '[name=csrf]' ? {value: csrf} :
      selector === '#wishlist-view' ? (withTemplate ? {content} : null) : body.querySelector(selector),
    createElement: tag => new Element(tag),
    get activeElement() { return active; },
    hasFocus: () => pageFocused,
    visibilityState: 'visible',
  };
  const window = new EventTarget();
  const requests = [];
  const fetch = (url, options) => new Promise((resolve, reject) => requests.push({url, options, resolve, reject}));
  if (withHistoryGuard) {
    const guard = readFileSync(resolve(__dirname, '../src/web/history.js'), 'utf8');
    runInNewContext(guard, {document, window, location: {reload: () => { reloads++; }}});
  }
  const selections = [];
  window.addEventListener('caskhead:convert-wish', event => selections.push({...event.detail}));
  runInNewContext(priceSource + '\n' + readFileSync(scriptPath, 'utf8'), {document, window, fetch, AbortController, CustomEvent});
  return {main, collection, opener, requests, selections, get: selector => main.querySelector(selector),
    active: () => active, focusEffects: () => focusEffects,
    setPageState({focused = true, visibility = 'visible'} = {}) {
      document.visibilityState = visibility;
      if (focused === pageFocused) return;
      pageFocused = focused;
      window.dispatchEvent(new Event(focused ? 'focus' : 'blur'));
    },
    leave: () => window.dispatchEvent(new Event('pagehide')),
    restore: () => window.dispatchEvent(Object.assign(new Event('pageshow'), {persisted: true})),
    reloads: () => reloads};
}

function fields(item) {
  assert.equal(item.tag, 'li');
  const result = {};
  let term;
  for (const row of item.querySelectorAll('dl').flatMap(list => list.children)) {
    if (row.tag === 'dt') {
      term = row.textContent;
      result[term] = [];
    } else {
      assert.equal(row.tag, 'dd');
      assert.equal(row.children.length, 0, 'render values as literal text nodes without links');
      result[term].push(row.textContent);
    }
  }
  return result;
}

function assertGet({url, options}, before) {
  assert.equal(url, '/owner/wishlist');
  assert.equal(options.method ?? 'GET', 'GET');
  assert.equal(options.body, undefined);
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.cache, 'no-store');
  assert.equal(options.redirect, 'error');
  assert.deepEqual({...options.headers}, {
    'X-Caskhead-Csrf': 'csrf-token',
    ...(before === undefined ? {} : {'X-Caskhead-Before': before}),
  });
}

test('without owner CSRF or a wishlist template the action stays hidden and cannot fetch', () => {
  for (const ui of [fixture({csrf: ''}), fixture({withTemplate: false})]) {
    assert.equal(ui.opener.hidden, true);
    ui.opener.click();
    assert.equal(ui.requests.length, 0);
    assert.equal(ui.collection.isConnected, true);
  }
});

test('opens on activation only; renders exact catalog and draft details and inert duplicate references', async () => {
  const ui = fixture();
  assert.equal(ui.opener.hidden, false);
  assert.equal(ui.requests.length, 0);
  ui.opener.click();
  ui.opener.click();
  assert.equal(ui.collection.isConnected, false);
  assert.equal(ui.active(), ui.get('h1'));
  assert.equal(ui.active().scrollBlock, 'nearest');
  assert.match(ui.get('#wishlist-status').textContent, /loading/i);
  assert.equal(ui.get('#older-wishes').hidden, true);
  assert.equal(ui.get('a').href, '/owner/collection');
  assert.equal(ui.requests.length, 1);
  assertGet(ui.requests[0]);

  const ref = 'https://example.invalid/a?x=y&z=%3C';
  const retired = sample(3, {name: '<em>Retired Rye</em>\nReserve', release: id(64), brand: 'Two  & Co.',
    revision: '9007199254740993', retired: true, bottle: id(77), priority: 'high', target_minor: '0',
    currency: 'JPY', rarity: '<rare>', date: '2026-02-04', notes: '<b>Exact & private</b>\n  Next line',
    links: [ref, 'http://example.invalid/<old>', ref]});
  const active = sample(2, {name: 'Active catalog', release: id(66), revision: '1',
    target_minor: '9223372036854775807', currency: 'USD'});
  const draft = sample(1, {name: '  <Draft>\nUnknown', priority: 'low', bottle: id(88)});
  ui.requests[0].resolve(page([retired, active, draft]));
  await settle();

  const list = ui.get('#wishes');
  assert.equal(list.tag, 'ol');
  assert.equal(list.querySelectorAll('a').length, 0);
  assert.deepEqual(list.children.map(item => item.querySelector('h2').textContent),
    [retired.name, active.name, draft.name]);
  for (const item of list.children) {
    const details = item.querySelector('details');
    assert.ok(details && !details.open, 'full record details start collapsed');
    assert.equal(details.querySelector('summary').textContent, 'Wish details');
    assert.ok(details.querySelectorAll('dd').some(value => /^[0-9a-f]{32}$/.test(value.textContent)));
    assert.ok(item.querySelector('dl').children.some(term => term.textContent === 'Priority'));
    assert.ok(!item.querySelector('dl').children.some(term => term.textContent === 'Wish ID'));
  }
  assert.deepEqual(fields(list.children[0]), {
    'Wish ID': [retired.id], 'Release ID': [retired.release], Brand: [retired.brand],
    'Release revision': [retired.revision], 'Release status': ['Retired'], Conversion: ['Converted'],
    'Bottle ID': [retired.bottle], Priority: ['High'], 'Target price': ['0 JPY (minor units)'],
    Rarity: [retired.rarity], Date: [retired.date], Notes: [retired.notes], References: retired.links,
  });
  const activeFields = fields(list.children[1]);
  assert.deepEqual(activeFields['Wish ID'], [active.id]);
  assert.deepEqual(activeFields['Release status'], ['Active']);
  assert.deepEqual(activeFields.Conversion, ['Not converted']);
  assert.deepEqual(activeFields['Target price'], ['$92233720368547758.07']);
  assert.deepEqual(fields(list.children[2]), {
    'Wish ID': [draft.id], 'Release ID': ['Not specified'], Brand: ['Not specified'],
    'Release revision': ['Not specified'], 'Release status': ['Draft name'], Conversion: ['Converted'],
    'Bottle ID': [draft.bottle], Priority: ['Low'], 'Target price': ['Not specified'],
    Rarity: ['Not specified'], Date: ['Not specified'], Notes: ['Not specified'], References: ['None'],
  });
  assert.match(ui.get('#wishlist-status').textContent, /3 wishes/i);
  assert.equal(ui.active(), ui.get('h1'));
  assert.equal(ui.requests.length, 1);
});

test('wishlist formats known USD minor-unit strings as exact dollars, including zero and small cents', async () => {
  const ui = fixture();
  ui.opener.click();
  const minor = ['4900', '0', '5', '1250'];
  ui.requests[0].resolve(page(minor.map((target_minor, index) => sample(4 - index, {target_minor, currency: 'USD'}))));
  await settle();
  assert.deepEqual(ui.get('#wishes').children.map(item => fields(item)['Target price'][0]),
    ['$49.00', '$0.00', '$0.05', '$12.50']);
  assert.equal(ui.requests.length, 1);
});

test('only available wishes open a purchase review, without copying private wish details', async () => {
  const ui = fixture();
  const active = sample(2, {name: '<Sample>', brand: 'Rye', release: id(7), revision: '9007199254740993',
    notes: 'Private', currency: 'USD', target_minor: '4000'});
  const draft = sample(3);
  ui.opener.click();
  ui.requests[0].resolve(page([sample(4, {bottle: id(8)}), draft, active,
    {...active, id: id(1), retired: true}], true));
  await settle();
  const items = ui.get('#wishes').children;
  assert.deepEqual(items.map(item => item.querySelectorAll('button').length), [0, 1, 1, 0]);
  for (const [index, wish] of [[1, draft], [2, active]]) {
    const action = items[index].querySelector('button');
    const name = items[index].querySelector('h2');
    assert.ok(action.id && name.id);
    assert.equal(action.attributes.get('aria-labelledby'), `${action.id} ${name.id}`);
    assert.match(action.textContent, /Convert wish/);
    action.click();
    const {id, name: title, brand, release, revision, retired, bottle} = wish;
    assert.deepEqual(ui.selections.pop(), {id, name: title, brand, release, revision, retired, bottle});
  }
  assert.equal(ui.requests.length, 1);
  ui.get('#older-wishes').click();
  ui.requests[1].resolve(page([]));
  await settle();
  items[1].querySelector('button').click();
  assert.equal(ui.selections.length, 0);
});

test('next page sends the last displayed ID once, replaces results, and focuses visible status', async () => {
  const ui = fixture();
  ui.opener.click();
  const first = Array.from({length: 10}, (_, index) => sample(42 - index));
  ui.requests[0].resolve(page(first, true));
  await settle();
  const list = ui.get('#wishes');
  const shownIds = () => list.children.map(item => fields(item)['Wish ID'][0]);
  assert.deepEqual(shownIds(), first.map(wish => wish.id));
  assert.equal(ui.requests.length, 1, 'no prefetch');
  const older = ui.get('#older-wishes');
  const status = ui.get('#wishlist-status');
  assert.equal(older.hidden, false);
  older.click();
  older.click();
  assert.equal(ui.requests.length, 2);
  assertGet(ui.requests[1], first.at(-1).id);
  assert.equal(ui.active(), older);
  assert.equal(older.attributes.get('aria-disabled'), 'true');
  assert.match(status.textContent, /loading/i);
  assert.deepEqual(shownIds(), first.map(wish => wish.id));

  const next = Array.from({length: 10}, (_, index) => sample(32 - index));
  ui.requests[1].resolve(page(next, true));
  await settle();
  assert.deepEqual(shownIds(), next.map(wish => wish.id));
  assert.equal(ui.active(), status);
  assert.equal(status.scrollBlock, 'nearest');
  assert.equal(older.attributes.has('aria-disabled'), false);
  older.click();
  assertGet(ui.requests[2], next.at(-1).id);
  ui.requests[2].resolve(page([sample(22)]));
  await settle();
  assert.deepEqual(shownIds(), [id(22)]);
  assert.match(status.textContent, /1 wish\b/i);
  assert.equal(ui.active(), status);
  assert.equal(older.hidden, true);
  older.click();
  assert.equal(ui.requests.length, 3);
});

test('empty wishlist has feedback and nothing to paginate', async () => {
  const ui = fixture();
  ui.opener.click();
  ui.requests[0].resolve(page([]));
  await settle();
  assert.match(ui.get('#wishlist-status').textContent, /no wishes/i);
  assert.equal(ui.get('#wishes').children.length, 0);
  assert.equal(ui.get('#older-wishes').hidden, true);
  assert.equal(ui.active(), ui.get('h1'));
});

for (const [name, response, message, pageDataset] of [
  ['expired browser session', {status: 401}, 'Session expired. Restart Caskhead to sign in.'],
  ['disconnected desktop', {status: 401}, nativePage.nativeRecovery, nativePage],
  ['server error', {status: 500}, /cannot load/i],
  ['invalid JSON', {status: 200, json() { throw new Error('Private detail'); }}, /cannot load/i],
  ['missing more flag', {status: 200, json: async () => ({wishes: []})}, /cannot load/i],
  ['empty page claiming more', page([], true), /cannot load/i],
  ['bad wish ID', page([sample(1), sample(2, {id: 'A'.repeat(32)})], true), /cannot load/i],
  ['bad release ID', page([sample(1, {release: 'wrong', revision: '1'})]), /cannot load/i],
  ['noncanonical revision', page([sample(1, {release: id(42), revision: '01'})]), /cannot load/i],
  ['retired draft', page([sample(1, {retired: true})]), /cannot load/i],
  ['bad bottle ID', page([sample(1, {bottle: id(42) + '\n'})]), /cannot load/i],
  ['numeric minor units', page([sample(1, {target_minor: 0, currency: 'USD'})]), /cannot load/i],
  ['noncanonical minor units', page([sample(1, {target_minor: '01', currency: 'USD'})]), /cannot load/i],
  ['incomplete price', page([sample(1, {currency: 'USD'})]), /cannot load/i],
  ['malformed references', page([sample(1, {links: [{}]})]), /cannot load/i],
]) {
  test(`${name} gives safe feedback without rendering a page or enabling paging`, async () => {
    const ui = fixture({pageDataset});
    ui.opener.click();
    let readErrorBody = false;
    ui.requests[0].resolve(response.status === 200 ? response : {
      ...response, json: async () => { readErrorBody = true; },
    });
    await settle();
    const status = ui.get('#wishlist-status');
    assert.equal(readErrorBody, false);
    if (typeof message === 'string') assert.equal(status.textContent, message);
    else assert.match(status.textContent, message);
    assert.equal(ui.get('h1').textContent, 'Wishlist');
    assert.doesNotMatch(ui.main.textContent, /Private detail/);
    assert.equal(ui.get('#wishes').children.length, 0);
    assert.equal(ui.get('#older-wishes').hidden, true);
    assert.equal(ui.active(), status);
    assert.equal(status.scrollBlock, 'nearest');
    assert.equal(ui.requests.length, 1);
  });
}

for (const [name, state, deliver] of [
  ['unfocused window', {focused: false}, request => request.resolve({status: 500})],
  ['hidden tab', {focused: false, visibility: 'hidden'}, request => request.reject(new Error('Lost reply'))],
]) {
  test(`delayed initial error (${name}) updates status without moving focus or scrolling`, async () => {
    const ui = fixture();
    ui.opener.click();
    const heading = ui.get('h1');
    ui.setPageState(state);
    assert.equal(ui.active(), heading, 'the inactive document still remembers its focused heading');
    const effects = ui.focusEffects();
    deliver(ui.requests[0]);
    await settle();

    assert.match(ui.get('#wishlist-status').textContent, /cannot load/i);
    assert.equal(ui.focusEffects(), effects, 'the error must not call focus or scroll');
    assert.equal(ui.active(), heading);
    assert.equal(ui.get('#older-wishes').hidden, true);
    assert.equal(ui.get('#older-wishes').attributes.has('aria-disabled'), false);
    ui.setPageState();
    await settle();
    assert.equal(ui.focusEffects(), effects, 'returning does not replay focus or scroll');
    assert.equal(ui.requests.length, 1, 'returning does not retry the failed read');
  });
}

test('delayed initial error in the foreground keeps focus on the return link', async () => {
  const ui = fixture();
  ui.opener.click();
  const back = ui.get('a');
  back.focus();
  const effects = ui.focusEffects();
  ui.requests[0].resolve({status: 500});
  await settle();
  assert.match(ui.get('#wishlist-status').textContent, /cannot load/i);
  assert.equal(ui.active(), back);
  assert.equal(ui.focusEffects(), effects);
  assert.equal(ui.requests.length, 1);
});

for (const [name, response, message, ids, more, state, pageDataset] of [
  ['next page', page([sample(2)], true), /1 wish\b/i, [id(2)], true, {focused: false}],
  // Visibility alone must suppress focus, even when document focus is still reported.
  ['last page', page([sample(2)]), /1 wish\b/i, [id(2)], false, {visibility: 'hidden'}],
  ['session expired', {status: 401}, /session expired/i, [], false, {focused: false}],
  ['disconnected desktop', {status: 401}, nativePage.nativeRecovery, [], false, {focused: false}, nativePage],
]) {
  test(`inactive pagination (${name}) updates the live view without moving focus or scrolling`, async () => {
    const ui = fixture({pageDataset});
    ui.opener.click();
    const first = sample(3);
    ui.requests[0].resolve(page([first], true));
    await settle();
    const older = ui.get('#older-wishes');
    older.click();
    assertGet(ui.requests[1], first.id);
    ui.setPageState(state);
    assert.equal(ui.active(), older);
    const effects = ui.focusEffects();
    ui.requests[1].resolve(response);
    await settle();

    const text = ui.get('#wishlist-status').textContent;
    if (typeof message === 'string') assert.equal(text, message);
    else assert.match(text, message);
    assert.deepEqual(ui.get('#wishes').children.map(item => fields(item)['Wish ID'][0]), ids);
    assert.equal(ui.focusEffects(), effects, 'the paging result must not call focus or scroll');
    assert.equal(older.hidden, !more);
    assert.equal(older.attributes.has('aria-disabled'), false);
    ui.setPageState();
    await settle();
    assert.equal(ui.focusEffects(), effects, 'returning does not replay focus or scroll');
    assert.equal(ui.requests.length, 2, 'returning does not replay the read');
    older.click();
    assert.equal(ui.requests.length, more ? 3 : 2);
    if (more) {
      assertGet(ui.requests[2], ids.at(-1));
      ui.requests[2].resolve(page([]));
      await settle();
      const status = ui.get('#wishlist-status');
      assert.match(status.textContent, /no older wishes/i);
      assert.equal(ui.active(), status);
      assert.equal(status.scrollBlock, 'nearest');
    }
  });
}

test('failed pagination clears private results and keeps focus on the return link', async () => {
  const ui = fixture();
  ui.opener.click();
  ui.requests[0].resolve(page([sample(2)], true));
  await settle();
  ui.get('#older-wishes').click();
  const back = ui.get('a');
  back.focus();
  ui.requests[1].reject(new Error('Private detail'));
  await settle();
  assert.match(ui.get('#wishlist-status').textContent, /cannot load/i);
  assert.doesNotMatch(ui.main.textContent, /Private detail/);
  assert.equal(ui.get('#wishes').children.length, 0);
  assert.equal(ui.get('#older-wishes').hidden, true);
  assert.equal(ui.active(), back);
  assert.equal(ui.requests.length, 2);
});

test('leaving aborts a pending page, history clears private wishes, and late replies are not parsed', async () => {
  const ui = fixture({withHistoryGuard: true});
  ui.opener.click();
  ui.requests[0].resolve(page([sample(2, {notes: 'Private note'})], true));
  await settle();
  assert.match(ui.main.textContent, /Private note/);
  ui.get('#older-wishes').click();
  ui.leave();
  assert.equal(ui.main.isConnected, false);
  assert.equal(ui.requests[1].options.signal.aborted, true);
  let parsed = false;
  ui.requests[1].resolve({status: 200, json: async () => { parsed = true; return {wishes: [], more: false}; }});
  await settle();
  assert.equal(parsed, false);
  ui.restore();
  assert.equal(ui.reloads(), 1);
});

for (const exit of ['pagehide', 'main replacement']) {
  test(`${exit} prevents late rendering or focus changes after JSON parsing starts`, async () => {
    const ui = fixture();
    ui.opener.click();
    let finish;
    ui.requests[0].resolve({status: 200, json: () => new Promise(resolve => { finish = resolve; })});
    await settle();
    assert.equal(typeof finish, 'function');
    const status = ui.get('#wishlist-status');
    const loading = status.textContent;
    const list = ui.get('#wishes');
    if (exit === 'pagehide') ui.leave();
    else ui.main.replaceChildren(ui.collection);
    ui.collection.focus();
    finish({wishes: [sample(2)], more: true});
    await settle();
    assert.equal(list.children.length, 0);
    assert.equal(status.textContent, loading);
    assert.equal(ui.active(), ui.collection);
  });
}
