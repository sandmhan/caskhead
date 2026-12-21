// Run with node --test tests/owner-tasting-history.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const scriptPath = resolve(__dirname, '../src/web/owner/tasting-history.js');
const settle = () => new Promise(setImmediate);
const bottle = '0000000000000000000000000000002a';
const secondBottle = '0000000000000000000000000000002b';
const revision = '9007199254740993';
const cardName = 'Sample <Rye>\nReserve';
const cardBrand = 'Sample & Co.';
const sample = (n, fields = {}) => ({
  id: n.toString(16).padStart(32, '0'), date: '2026-01-04', rating: null,
  nose: null, palate: null, finish: null, notes: null, tags: [], ...fields,
});
const page = (notes, more = false) => ({status: 200, json: async () => ({notes, more})});

const nativePage = {nativeDesktop: '',
  nativeRecovery: 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.'};

function fixture({withHistoryGuard = false, brand = cardBrand, secondLocation = 'Shelf  A', pageDataset = {}} = {}) {
  let active;
  let windowFocused = true;
  let visibilityState = 'visible';
  let reloads = 0;
  let tree;
  class Element extends EventTarget {
    constructor(tag, id, text = '') {
      super();
      Object.assign(this, {tag, id, text, children: [], hidden: false, attributes: new Map()});
    }
    get isConnected() { return this === tree || !!this.parent?.isConnected; }
    get textContent() { return this.text + this.children.map(node => node.textContent).join(''); }
    set textContent(value) { this.replaceChildren(); this.text = String(value); }
    set innerHTML(_) { assert.fail('untrusted values must only be rendered as text'); }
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
      const copy = Object.assign(new Element(this.tag, this.id, this.text), {hidden: this.hidden, className: this.className});
      if (deep) copy.append(...this.children.map(node => node.cloneNode(true)));
      return copy;
    }
    querySelectorAll(selector) {
      if (selector === '[id^="release-"] .bottle-id') {
        return this.children.flatMap(node => [
          ...(node.id?.startsWith('release-') ? node.querySelectorAll('.bottle-id') : []),
          ...node.querySelectorAll(selector),
        ]);
      }
      const matches = node => selector.split(', ').some(part => part.startsWith('#')
        ? node.id === part.slice(1) : part.startsWith('.') ? node.className === part.slice(1) : node.tag === part);
      return this.children.flatMap(node => [...(matches(node) ? [node] : []), ...node.querySelectorAll(selector)]);
    }
    querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null; }
    closest(tag) { return this.tag === tag ? this : this.parent?.closest(tag); }
    setAttribute(name, value) { this.attributes.set(name, String(value)); }
    removeAttribute(name) { this.attributes.delete(name); }
    focus() { active = this; }
    scrollIntoView({block}) { this.scrollBlock = block; }
    click() { this.dispatchEvent(new Event('click')); }
  }

  tree = new Element('body');
  const main = new Element('main');
  const title = new Element('h1', '', 'Collection');
  const cards = new Element('ul');
  function addCard(index, tastingHistory, revision) {
    const card = new Element('li');
    const release = new Element('div', `release-${index}`);
    release.append(new Element('h2', '', cardName), new Element('p', '', brand),
      Object.assign(new Element('p', '', 'Release ID: <shared&literal>'), {className: 'bottle-id'}));
    const details = new Element('div', `details-${index}`);
    details.append(new Element('p', '', 'Sealed · 700 of 700 mL remaining'),
      new Element('p', '', `Bottle ID: ${tastingHistory}`),
      new Element('p', '', `Location: ${index === 0 ? 'Shelf  A' : secondLocation}`));
    const button = Object.assign(new Element('button', `tasting-history-${index}`), {
      dataset: {tastingHistory, revision},
    });
    card.append(release, details, button);
    cards.append(card);
    return button;
  }
  const button = addCard(0, bottle, revision);
  const second = addCard(1, secondBottle, '2');
  const unowned = new Element('button');
  button.parent.append(unowned);
  main.append(title, cards);
  tree.append(main);
  const content = new Element('fragment');
  const reference = new Element('details', 'release-reference');
  reference.append(new Element('summary', '', 'Release ID'),
    Object.assign(new Element('p', 'release-id'), {className: 'bottle-id'}));
  reference.append(new Element('p', 'tasting-location'));
  const selection = new Element('div');
  selection.append(new Element('p', 'history-bottle-label', 'Selected bottle:'), new Element('h2', 'selected'),
    new Element('p', 'tasting-bottle-context'), new Element('code', 'tasting-bottle-id'));
  content.append(new Element('h1', '', 'Tasting history'), selection, reference,
    new Element('p', 'history-status'), new Element('ol', 'history-notes'),
    Object.assign(new Element('button', 'older', 'Older notes'), {hidden: true}),
    new Element('a', 'return', 'Return to collection'));
  const document = {
    documentElement: Object.assign(new Element('html'), {dataset: {...pageDataset}}),
    body: tree,
    querySelector: selector => ({'[name=csrf]': {value: 'csrf-token'}, main, '#tasting-history': {content}})[selector],
    querySelectorAll: selector => selector === 'button[data-tasting-history]' ? [button, second] : [],
    createElement: tag => new Element(tag),
    get activeElement() { return active; },
    hasFocus: () => windowFocused,
    get visibilityState() { return visibilityState; },
  };
  const window = new EventTarget();
  const navigations = [];
  const location = {
    reload: () => { reloads++; navigations.push('reload'); },
    assign: url => navigations.push(url),
    replace: url => navigations.push(url),
    set href(url) { navigations.push(url); },
  };
  Object.defineProperty(window, 'location', {get: () => location, set: url => navigations.push(url)});
  window.open = url => navigations.push(url);
  const requests = [];
  const fetch = (url, options) => new Promise((resolve, reject) => requests.push({url, options, resolve, reject}));
  if (withHistoryGuard) {
    const guard = readFileSync(resolve(__dirname, '../src/web/history.js'), 'utf8');
    runInNewContext(guard, {document, window, location});
  }
  runInNewContext(readFileSync(scriptPath, 'utf8').replace(/^export /gm, ''), {document, window, location, fetch, AbortController});
  const get = id => main.querySelector('#' + id);
  return {main, title, button, second, unowned, requests, navigations, get, active: () => active,
    setWindowFocus(focused) {
      // An inactive WebKit window can still report the previously focused control.
      windowFocused = focused;
      window.dispatchEvent(new Event(focused ? 'focus' : 'blur'));
    },
    setVisibility: value => { visibilityState = value; },
    leave: () => window.dispatchEvent(new Event('pagehide')),
    restore: persisted => window.dispatchEvent(Object.assign(new Event('pageshow'), {persisted})),
    reloads: () => reloads};
}

function fields(item) {
  assert.equal(item.tag, 'li');
  const data = item.querySelector('dl');
  const result = {
    ID: [item.querySelector('.bottle-id').textContent.replace(/^Tasting ID: /, '')],
    Date: [item.querySelector('time').dateTime],
    Rating: [item.querySelector('.tasting-rating').textContent],
  };
  for (const group of data.children) {
    const [name, value] = group.children;
    assert.equal(name.tag, 'dt');
    assert.equal(value.tag, 'dd');
    assert.equal(value.children.length, 0, 'literal text, not parsed markup');
    result[name.textContent] = [value.textContent];
  }
  const chips = item.querySelector('ul');
  assert.equal(item.querySelectorAll('button').length, 0, 'history tags are read-only');
  const paragraphs = item.querySelectorAll('p');
  assert.equal(paragraphs.at(-1).className, 'bottle-id', 'keep recovery identity after the tasting');
  result.Tags = chips ? chips.children.map(chip => chip.querySelector('span').textContent) :
    [paragraphs.find(node => node.className === 'tasting-muted').textContent];
  return result;
}

function assertGet(request, before) {
  assert.equal(request.url, '/owner/tastings');
  assert.equal(request.options.method ?? 'GET', 'GET');
  assert.equal(request.options.body, undefined);
  assert.equal(request.options.mode, 'same-origin');
  assert.equal(request.options.cache, 'no-store');
  assert.equal(request.options.redirect, 'error');
  assert.deepEqual({...request.options.headers}, {
    'X-Caskhead-Csrf': 'csrf-token', 'X-Caskhead-Bottle': bottle, 'X-Caskhead-Revision': revision,
    ...(before === undefined ? {} : {'X-Caskhead-Before': before}),
  });
}

test('opens just the chosen bottle and renders exact note values, including ID and zero', async () => {
  const ui = fixture();
  ui.unowned.click();
  assert.equal(ui.requests.length, 0);
  ui.button.click();
  assert.equal(ui.title.isConnected, false);
  assert.equal(ui.active(), ui.main.querySelector('h1'));
  assert.equal(ui.active().scrollBlock, 'nearest');
  assert.equal(ui.get('selected').textContent, cardName);
  assert.equal(ui.get('tasting-bottle-context').textContent, `${cardBrand} · Sealed · 700 of 700 mL remaining`);
  assert.equal(ui.get('tasting-bottle-id').textContent, bottle);
  assert.equal(ui.get('tasting-location').textContent, 'Location: Shelf  A');
  assert.match(ui.get('history-status').textContent, /loading/i);
  assert.equal(ui.get('older').hidden, true);
  assert.equal(ui.requests.length, 1);
  assertGet(ui.requests[0]);

  const notes = '<img src=x onerror=alert(1)>\n  exact & text';
  const scored = sample(1, {rating: '0', nose: '  Oak\nOak', palate: '', finish: 'Tea & rye',
    notes, tags: ['<dry>', 'A, B', 'two  spaces']});
  const unscored = sample(2);
  delete unscored.nose;
  ui.requests[0].resolve(page([scored, unscored]));
  await settle();
  const list = ui.get('history-notes');
  assert.equal(list.tag, 'ol');
  assert.equal(list.children.length, 2, 'separate notes on the same date');
  assert.deepEqual(fields(list.children[0]), {
    ID: [scored.id], Date: ['2026-01-04'], Rating: ['Rating: 0 / 10'], Nose: ['  Oak\nOak'], Palate: [''],
    Finish: ['Tea & rye'], Notes: [notes], Tags: ['<dry>', 'A, B', 'two  spaces'],
  });
  assert.deepEqual(fields(list.children[1]), {
    ID: [unscored.id], Date: ['2026-01-04'], Rating: ['Unrated'], Nose: ['Not specified'],
    Palate: ['Not specified'], Finish: ['Not specified'], Notes: ['Not specified'], Tags: ['None'],
  });
  assert.match(ui.get('history-status').textContent, /2 tasting notes/i);
  assert.equal(ui.get('older').hidden, true);
  assert.equal(ui.active(), ui.main.querySelector('h1'));
});

test('otherwise identical purchases use the exact selection and a detached action cannot replace it', async () => {
  const ui = fixture();
  ui.second.click();
  ui.button.click();
  assert.equal(ui.requests.length, 1);
  const {headers} = ui.requests[0].options;
  assert.equal(headers['X-Caskhead-Bottle'], secondBottle);
  assert.equal(headers['X-Caskhead-Revision'], '2');
  assert.equal(ui.get('selected').textContent, cardName);
  assert.equal(ui.get('tasting-bottle-id').textContent, secondBottle);
  ui.requests[0].resolve(page([]));
  await settle();
});

test('the selected summary uses the second purchase’s own location', () => {
  const ui = fixture({secondLocation: 'Shelf B'});
  ui.second.click();
  assert.equal(ui.get('tasting-location').textContent, 'Location: Shelf B');
});

for (const [action, selected] of [['button', bottle], ['second', secondBottle]]) {
  test(`preserves an ID-shaped brand as text when selecting ${action === 'button' ? 'its matching' : 'a different'} bottle`, () => {
    const brand = `Bottle ID: ${bottle}`;
    const ui = fixture({brand});
    ui[action].click();
    assert.equal(ui.get('tasting-bottle-context').textContent, `${brand} · Sealed · 700 of 700 mL remaining`);
    assert.equal(ui.get('tasting-bottle-id').textContent, selected);
    assert.equal(ui.requests[0].options.headers['X-Caskhead-Bottle'], selected);
  });
}

test('release reference is local and preserves selected purchase across paging', async () => {
  for (const action of ['button', 'second']) {
    const ui = fixture();
    ui[action].click();
    const reference = ui.get('release-reference'), id = ui.get('release-id');
    const selected = ui.get('selected').textContent;
    assert.ok(!reference.open);
    assert.equal(id.textContent, 'Release ID: <shared&literal>');
    assert.equal(id.children.length, 0);
    reference.open = true;
    reference.dispatchEvent(new Event('toggle'));
    assert.equal(ui.requests.length, 1);
    ui.requests[0].resolve(page([sample(10)], true));
    await settle();
    ui.get('older').click();
    ui.requests[1].resolve(page([sample(9)]));
    await settle();
    reference.open = false;
    reference.dispatchEvent(new Event('toggle'));
    assert.equal(ui.requests.length, 2);
    assert.equal(ui.get('selected').textContent, selected);
    assert.equal(id.textContent, 'Release ID: <shared&literal>');
  }
});

test('older sends the last displayed ID once, replaces the page, and puts focus before the results', async () => {
  const ui = fixture();
  ui.button.click();
  const first = Array.from({length: 11}, (_, index) => sample(42 - index));
  ui.requests[0].resolve(page(first, true));
  await settle();
  const list = ui.get('history-notes');
  assert.deepEqual(list.children.map(item => fields(item).ID[0]), first.slice(0, 10).map(note => note.id));
  const older = ui.get('older');
  assert.equal(older.hidden, false);
  older.focus();
  older.click();
  older.click();
  assert.equal(ui.requests.length, 2);
  assertGet(ui.requests[1], first[9].id);
  assert.match(ui.get('history-status').textContent, /loading/i);
  assert.equal(list.children.length, 10);

  const next = [first[10], sample(31, {rating: '7.0'})];
  ui.requests[1].resolve(page(next, true));
  await settle();
  assert.deepEqual(list.children.map(item => fields(item).ID[0]), next.map(note => note.id));
  assert.deepEqual(fields(list.children[1]).Rating, ['Rating: 7.0 / 10']);
  const status = ui.get('history-status');
  assert.equal(ui.active(), status);
  assert.equal(status.scrollBlock, 'nearest');
  assert.equal(older.hidden, false);
  older.focus();
  older.click();
  assertGet(ui.requests[2], next[1].id);
  ui.requests[2].resolve(page([sample(30)]));
  await settle();
  assert.deepEqual(list.children.map(item => fields(item).ID[0]), [sample(30).id]);
  assert.match(status.textContent, /1 tasting note\b/i);
  assert.equal(older.hidden, true);
  assert.equal(ui.active(), status);
  older.click();
  assert.equal(ui.requests.length, 3, 'the hidden pagination control cannot request a page');
});

for (const [name, response, message, pageDataset] of [
  ['empty', page([]), /no tasting notes/i],
  ['expired browser session', {status: 401}, 'Session expired. Restart Caskhead to sign in.'],
  ['disconnected desktop', {status: 401}, nativePage.nativeRecovery, nativePage],
  ['missing', {status: 404}, /bottle changed or unavailable/i],
  ['missing desktop bottle', {status: 404}, /bottle changed or unavailable/i, nativePage],
  ['stale', {status: 409}, /bottle changed or unavailable/i],
  ['server error', {status: 500}, /cannot load/i],
  ['incomplete page', {status: 200, json: async () => ({notes: []})}, /cannot load/i],
  ['ill-typed note', page([sample(1), sample(2, {rating: 0})]), /cannot load/i],
  ['ill-typed tags', page([sample(1, {tags: ['valid', {}]})]), /cannot load/i],
]) {
  test(`${name} shows feedback without a page cursor`, async () => {
    const ui = fixture({pageDataset});
    ui.button.click();
    ui.requests[0].resolve(response);
    await settle();
    const status = ui.get('history-status');
    if (typeof message === 'string') assert.equal(status.textContent, message);
    else assert.match(status.textContent, message);
    assert.equal(ui.get('history-bottle-label').textContent, 'Selected bottle:');
    assert.doesNotMatch(status.textContent, /fresh Caskhead window/i);
    assert.equal(ui.get('tasting-bottle-id').textContent, bottle);
    assert.equal(ui.get('history-notes').children.length, 0);
    const older = ui.get('older');
    assert.equal(older.hidden, true);
    assert.equal(older.attributes.has('aria-disabled'), false);
    older.click();
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.active(), name === 'empty' ? ui.main.querySelector('h1') : status);
    assert.equal(status.scrollBlock, name === 'empty' ? undefined : 'nearest');
  });
}

function assertNativeConflict(ui) {
  const status = ui.get('history-status');
  assert.match(ui.get('history-bottle-label').textContent, /may be out of date/i);
  assert.match(ui.get('tasting-bottle-context').textContent, /700 of 700 mL remaining/);
  assert.equal(ui.get('tasting-bottle-id').textContent, bottle);
  assert.match(status.textContent, /bottle changed/i);
  assert.match(status.textContent, /fresh Caskhead window on the same collection/i);
  assert.match(status.textContent, /Include archived bottles/);
  assert.match(status.textContent, /same Bottle ID/);
  assert.ok(!status.textContent.includes(bottle), 'do not announce the private ID in the live status');
  assert.equal(ui.get('history-notes').children.length, 0);
  assert.equal(ui.get('older').hidden, true);
  assert.equal(ui.get('older').attributes.has('aria-disabled'), false);
  assert.deepEqual(ui.navigations, []);
}

test('a native revision conflict on open marks the earlier bottle details and focuses private recovery guidance', async () => {
  const ui = fixture({pageDataset: nativePage});
  ui.button.click();
  assertGet(ui.requests[0]);
  assert.equal(ui.get('history-bottle-label').textContent, 'Selected bottle:');
  let parsed = false;
  ui.requests[0].resolve({status: 409, json: async () => { parsed = true; }});
  await settle();
  assert.equal(parsed, false);
  assertNativeConflict(ui);
  const status = ui.get('history-status');
  assert.equal(ui.active(), status);
  assert.equal(status.scrollBlock, 'nearest');
  ui.get('older').click();
  assert.equal(ui.requests.length, 1, 'no readback or retry after opening conflict');
});

for (const focus of ['pagination', 'return link', 'unfocused window', 'hidden document']) {
  test(`a native revision conflict on the next page clears notes with focus on ${focus}`, async () => {
    const ui = fixture({pageDataset: nativePage});
    ui.button.click();
    const first = sample(10, {notes: 'Private note from the earlier page'});
    ui.requests[0].resolve(page([first], true));
    await settle();
    assert.match(ui.main.textContent, /Private note from the earlier page/);
    assert.equal(ui.get('history-bottle-label').textContent, 'Selected bottle:');
    const older = ui.get('older');
    older.click();
    assertGet(ui.requests[1], first.id);
    if (focus === 'return link') ui.get('return').focus();
    else if (focus === 'unfocused window') ui.setWindowFocus(false);
    else if (focus === 'hidden document') ui.setVisibility('hidden');
    const active = ui.active();
    ui.requests[1].resolve({status: 409});
    await settle();
    assertNativeConflict(ui);
    assert.doesNotMatch(ui.main.textContent, /Private note from the earlier page/);
    const status = ui.get('history-status');
    assert.equal(ui.active(), focus === 'pagination' ? status : active);
    assert.equal(status.scrollBlock, focus === 'pagination' ? 'nearest' : undefined);
    if (focus === 'unfocused window') ui.setWindowFocus(true);
    else if (focus === 'hidden document') ui.setVisibility('visible');
    await settle();
    assert.equal(ui.active(), focus === 'pagination' ? status : active);
    assert.equal(status.scrollBlock, focus === 'pagination' ? 'nearest' : undefined);
    older.click();
    assert.equal(ui.requests.length, 2, 'the outdated cursor cannot be replayed');
    assert.deepEqual(ui.navigations, []);
  });
}

test('browser revision conflict on the next page keeps existing feedback and clears notes', async () => {
  const ui = fixture();
  ui.button.click();
  ui.requests[0].resolve(page([sample(10)], true));
  await settle();
  ui.get('older').click();
  ui.requests[1].resolve({status: 409});
  await settle();
  assert.equal(ui.get('history-status').textContent, 'Bottle changed or unavailable. Return to the collection and check the current bottle.');
  assert.equal(ui.get('history-bottle-label').textContent, 'Selected bottle:');
  assert.equal(ui.get('history-notes').children.length, 0);
  assert.equal(ui.get('older').hidden, true);
  ui.get('older').click();
  assert.equal(ui.requests.length, 2);
  assert.deepEqual(ui.navigations, []);
});

for (const [name, reply, message, hidden] of [
  ['stale response', request => request.resolve({status: 409}), /bottle changed or unavailable/i],
  ['lost response', request => request.reject(new Error('connection closed')), /cannot load/i],
  // Visibility alone must suppress focus even when the document still reports focus.
  ['stale response', request => request.resolve({status: 409}), /bottle changed or unavailable/i, true],
]) {
  const inactive = hidden ? 'a hidden tab' : 'an unfocused window';
  test(`initial ${name} in ${inactive} updates status without focus or scroll`, async () => {
    const ui = fixture();
    ui.button.click();
    const heading = ui.main.querySelector('h1');
    const status = ui.get('history-status');
    if (hidden) ui.setVisibility('hidden');
    else ui.setWindowFocus(false);
    assert.equal(ui.active(), heading);
    reply(ui.requests[0]);
    await settle();
    assert.match(status.textContent, message);
    assert.equal(ui.active(), heading);
    assert.equal(status.scrollBlock, undefined);
    assert.equal(ui.get('older').hidden, true);
    assert.equal(ui.get('older').attributes.has('aria-disabled'), false);

    if (hidden) ui.setVisibility('visible');
    else ui.setWindowFocus(true);
    await settle();
    assert.equal(ui.active(), heading, 'returning to the window does not replay reply focus');
    assert.equal(status.scrollBlock, undefined);
    assert.equal(ui.requests.length, 1);
  });
}

test('an initial failure updates the status without stealing focus from navigation', async () => {
  const ui = fixture();
  ui.button.click();
  const back = ui.get('return');
  back.focus();
  ui.requests[0].resolve({status: 500});
  await settle();
  const status = ui.get('history-status');
  assert.match(status.textContent, /cannot load/i);
  assert.equal(ui.active(), back);
  assert.equal(status.scrollBlock, undefined);
  assert.equal(ui.requests.length, 1);
});

test('older notes replace the page without focusing or scrolling if the window blurs during JSON decoding', async () => {
  const ui = fixture();
  ui.button.click();
  ui.requests[0].resolve(page([sample(10)], true));
  await settle();
  const older = ui.get('older');
  const status = ui.get('history-status');
  const list = ui.get('history-notes');
  older.click();
  assertGet(ui.requests[1], sample(10).id);
  let finish;
  ui.requests[1].resolve({status: 200, json: () => new Promise(resolve => { finish = resolve; })});
  await settle();
  ui.setWindowFocus(false);
  assert.equal(ui.active(), older);
  finish({notes: [sample(9), sample(8)], more: true});
  await settle();
  assert.match(status.textContent, /2 tasting notes/i);
  assert.deepEqual(list.children.map(item => fields(item).ID[0]), [sample(9).id, sample(8).id]);
  assert.equal(ui.active(), older);
  assert.equal(status.scrollBlock, undefined);
  assert.equal(older.hidden, false);
  assert.equal(older.attributes.has('aria-disabled'), false);

  ui.setWindowFocus(true);
  await settle();
  assert.equal(ui.active(), older, 'returning to the window does not replay reply focus');
  assert.equal(status.scrollBlock, undefined);
  assert.equal(ui.requests.length, 2);
  older.click();
  assert.equal(ui.requests.length, 3);
  assertGet(ui.requests[2], sample(8).id);
  ui.requests[2].resolve(page([sample(7)]));
  await settle();
  assert.equal(ui.active(), status, 'an explicit next request can still focus its foreground reply');
  assert.equal(status.scrollBlock, 'nearest');
});

for (const native of [false, true]) test(`${native ? 'desktop disconnection' : 'session expiry'} in an inactive window clears prior notes without focusing or scrolling the status`, async () => {
  const ui = native ? fixture({pageDataset: nativePage}) : fixture();
  ui.button.click();
  ui.requests[0].resolve(page([sample(10)], true));
  await settle();
  const older = ui.get('older');
  const status = ui.get('history-status');
  older.click();
  ui.setWindowFocus(false);
  assert.equal(ui.active(), older);
  ui.requests[1].resolve({status: 401});
  await settle();
  if (native) assert.equal(status.textContent, nativePage.nativeRecovery);
  else assert.match(status.textContent, /session expired/i);
  assert.equal(ui.get('history-bottle-label').textContent, 'Selected bottle:');
  assert.equal(ui.get('history-notes').children.length, 0);
  assert.equal(older.hidden, true);
  assert.equal(older.attributes.has('aria-disabled'), false);
  assert.notEqual(ui.active(), status);
  assert.equal(status.scrollBlock, undefined);

  ui.setWindowFocus(true);
  await settle();
  assert.notEqual(ui.active(), status);
  assert.equal(status.scrollBlock, undefined);
  older.click();
  assert.equal(ui.requests.length, 2, 'returning to the window or activating the old control does not replay the read');
});

test('expiry during pagination clears prior notes without stealing focus from the return link', async () => {
  const ui = fixture();
  ui.button.click();
  ui.requests[0].resolve(page([sample(10)], true));
  await settle();
  ui.get('older').click();
  const back = ui.get('return');
  back.focus();
  ui.requests[1].resolve({status: 401});
  await settle();
  assert.match(ui.get('history-status').textContent, /session expired/i);
  assert.equal(ui.get('history-notes').children.length, 0);
  assert.equal(ui.get('older').hidden, true);
  assert.equal(ui.active(), back);
  assert.equal(ui.get('history-status').scrollBlock, undefined);
  assert.equal(ui.requests.length, 2);
});

test('page exit aborts and ignores a late network response before reading its body', async () => {
  const ui = fixture();
  ui.button.click();
  const status = ui.get('history-status');
  const snapshot = status.textContent;
  const back = ui.get('return');
  back.focus();
  ui.leave();
  assert.equal(ui.requests[0].options.signal.aborted, true);
  let parsed = false;
  ui.requests[0].resolve({status: 200, json: async () => { parsed = true; return {notes: [sample(1)], more: false}; }});
  await settle();
  assert.equal(parsed, false);
  assert.equal(status.textContent, snapshot);
  assert.equal(ui.get('history-notes').children.length, 0);
  assert.equal(ui.active(), back);
});

for (const exit of ['pagehide', 'main replacement']) {
  test(`${exit} prevents late updates after JSON parsing has begun`, async () => {
    const ui = fixture();
    ui.button.click();
    let finish;
    ui.requests[0].resolve({status: 200, json: () => new Promise(resolve => { finish = resolve; })});
    await settle();
    assert.equal(typeof finish, 'function');
    const status = ui.get('history-status');
    const snapshot = status.textContent;
    const list = ui.get('history-notes');
    const focused = ui.active();
    if (exit === 'pagehide') ui.leave();
    else ui.main.replaceChildren(ui.title);
    finish({notes: [sample(2)], more: true});
    await settle();
    assert.equal(list.children.length, 0);
    assert.equal(status.textContent, snapshot);
    assert.equal(ui.active(), focused);
  });
}

test('the collection history guard clears displayed private notes and reloads on Back', async () => {
  const ui = fixture({withHistoryGuard: true});
  ui.button.click();
  ui.requests[0].resolve(page([sample(2, {notes: 'Private note'})], true));
  await settle();
  assert.match(ui.main.textContent, /Private note/);
  ui.get('older').click();

  ui.leave();
  assert.equal(ui.main.isConnected, false);
  assert.equal(ui.requests[1].options.signal.aborted, true);
  ui.requests[1].resolve(page([sample(1, {notes: 'Late note'})]));
  await settle();
  assert.doesNotMatch(ui.main.textContent, /Late note/);
  ui.restore(false);
  assert.equal(ui.reloads(), 0);
  ui.restore(true);
  assert.equal(ui.reloads(), 1);
});

test('a late abort rejection does not turn page exit into a displayed load error', async () => {
  const ui = fixture();
  ui.button.click();
  const before = ui.get('history-status').textContent;
  ui.leave();
  ui.requests[0].reject(new Error('aborted'));
  await settle();
  assert.equal(ui.get('history-status').textContent, before);
});
