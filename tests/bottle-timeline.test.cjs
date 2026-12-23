// Run with node --test tests/bottle-timeline.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const owner = join(__dirname, '../src/web/owner');
const markup = readFileSync(join(owner, 'tasting-history.html'), 'utf8');
const script = readFileSync(join(owner, 'tasting-history.js'), 'utf8').replace(/^export /gm, '');
const settle = () => new Promise(setImmediate);
const note = date => ({id: date.replace(/-/g, '').padStart(32, '0'), date, tags: []});

function fixture(selected) {
  let active;
  class Node extends EventTarget {
    constructor(tag, text = '') {
      super();
      Object.assign(this, {tag, textContent: text, children: [], isConnected: true});
    }
    append(...nodes) { this.children.push(...nodes); }
    replaceChildren(...nodes) { this.children = nodes; }
    focus() { active = this; }
    scrollIntoView() {}
    setAttribute() {}
    removeAttribute() {}
    set innerHTML(_) { assert.fail('timeline values must be rendered as text'); }
  }
  const nodes = Object.fromEntries([...markup.matchAll(/<(\w+)\b[^>]*\bid="([\w-]+)"/g)]
    .map(([, tag, id]) => ['#' + id, new Node(tag)]));
  nodes.h1 = nodes['#tasting-history-title'];
  nodes['#older'].hidden = true;
  nodes['#tasting-history'].content = {cloneNode: () => new Node('fragment')};
  const main = new Node('main');
  main.querySelector = key => nodes[key];
  const button = new Node('button');
  button.dataset = {tastingHistory: selected, revision: '3'};
  const card = {
    querySelector: () => null,
    querySelectorAll: () => ['Shared Rye', 'Sample', 'Opened', selected, 'Same shelf'].map(text => new Node('p', text)),
  };
  button.closest = () => card;
  const requests = [];
  const document = {
    querySelector: key => ({main, '[name=csrf]': {value: 'owner-csrf'}, ...nodes})[key],
    querySelectorAll: () => [button],
    createElement: tag => new Node(tag),
    get activeElement() { return active; },
    hasFocus: () => true,
    visibilityState: 'visible',
  };
  const fetch = (url, options) => new Promise(resolve => requests.push({url, options, resolve}));
  runInNewContext(script, {document, window: new EventTarget(), fetch, AbortController});
  button.dispatchEvent(new Event('click'));
  return {
    requests,
    async reply(body, status = 200) {
      requests.at(-1).resolve({status, json: async () => body});
      await settle();
    },
    next: () => nodes['#older'].dispatchEvent(new Event('click')),
    older: nodes['#older'],
    status: nodes['#history-status'],
    events() {
      const contents = item => [item, ...item.children.flatMap(contents)];
      return nodes['#history-notes'].children.map(item => {
        const leaf = contents(item);
        const date = leaf.find(node => node.tag === 'time');
        assert.equal(date.textContent, date.dateTime);
        return [leaf.some(node => /\bpurchase\b/i.test(node.textContent)) ? 'Purchase' : 'Tasting', date.dateTime];
      });
    },
  };
}

test('merges the recorded purchase into tasting dates, placing it before same-day notes', async () => {
  assert.match(markup, /<h2\b[^>]*>Bottle timeline<\/h2>/);
  const ui = fixture('00000000000000000000000000000001');
  await ui.reply({notes: [note('2024-03-10'), note('2024-02-29'), note('2024-02-28')],
    more: false, purchase_date: '2024-02-29'});
  assert.deepEqual(ui.events(), [
    ['Tasting', '2024-03-10'], ['Purchase', '2024-02-29'], ['Tasting', '2024-02-29'], ['Tasting', '2024-02-28'],
  ]);
});

test('an older purchase appears once, on its chronological page; paging still uses tasting IDs', async () => {
  const ui = fixture('00000000000000000000000000000001');
  const recent = Array.from({length: 10}, (_, i) => note(`2024-03-${20 - i}`));
  await ui.reply({notes: recent, more: true, purchase_date: '2024-02-29'});
  assert.deepEqual(ui.events(), recent.map(({date}) => ['Tasting', date]));
  ui.next();
  assert.equal(ui.requests[1].options.headers['X-Caskhead-Before'], recent.at(-1).id);
  const middle = Array.from({length: 10}, (_, i) => note(i ? `2024-02-${29 - i}` : '2024-03-01'));
  await ui.reply({notes: middle, more: true});
  assert.deepEqual(ui.events(), [
    ['Tasting', middle[0].date], ['Purchase', '2024-02-29'], ...middle.slice(1).map(({date}) => ['Tasting', date]),
  ]);
  ui.next();
  assert.equal(ui.requests[2].options.headers['X-Caskhead-Before'], middle.at(-1).id);
  await ui.reply({notes: [note('2024-02-18')], more: false});
  assert.deepEqual(ui.events(), [['Tasting', '2024-02-18']]);
  assert.equal(ui.older.hidden, true);
});

test('a purchase older than every tasting follows the final tasting', async () => {
  const ui = fixture('00000000000000000000000000000001');
  await ui.reply({notes: [note('2024-03-01')], more: true, purchase_date: '2024-01-31'});
  assert.deepEqual(ui.events(), [['Tasting', '2024-03-01']]);
  ui.next();
  await ui.reply({notes: [note('2024-02-29')], more: false});
  assert.deepEqual(ui.events(), [['Tasting', '2024-02-29'], ['Purchase', '2024-01-31']]);
});

test('identical releases use only their selected purchase data, including when no tastings are saved', async () => {
  const cases = [['00000000000000000000000000000001', '2024-01-31'],
    ['00000000000000000000000000000002', undefined]];
  for (const [bottle, date] of cases) {
    const ui = fixture(bottle);
    assert.equal(ui.requests[0].url, '/owner/tastings');
    assert.equal(ui.requests[0].options.headers['X-Caskhead-Bottle'], bottle);
    assert.equal(ui.requests[0].options.headers['X-Caskhead-Revision'], '3');
    assert.equal(ui.requests[0].options.cache, 'no-store');
    await ui.reply({notes: [], more: false, ...(date ? {purchase_date: date} : {})});
    assert.deepEqual(ui.events(), date ? [['Purchase', date]] : []);
    assert.match(ui.status.textContent, /no tasting notes/i);
  }
});

test('a rejected older-page read clears the displayed purchase event and disables paging', async () => {
  const ui = fixture('00000000000000000000000000000001');
  await ui.reply({notes: [note('2024-02-29')], more: true, purchase_date: '2024-03-01'});
  assert.deepEqual(ui.events()[0], ['Purchase', '2024-03-01']);
  ui.next();
  await ui.reply(undefined, 401);
  assert.deepEqual(ui.events(), []);
  assert.equal(ui.older.hidden, true);
  assert.match(ui.status.textContent, /session expired/i);
});
