// Run with node --test tests/owner-metadata.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const root = resolve(__dirname, '..');
const script = readFileSync(resolve(root, 'src/web/owner/metadata.js'), 'utf8');
const html = readFileSync(resolve(root, 'src/web/owner/metadata.html'), 'utf8');
const history = readFileSync(resolve(root, 'src/web/history.js'), 'utf8');
const nativeRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
const nativeDataset = {nativeDesktop: '', nativeRecovery};
const browserRecovery = 'Session expired. Restart Caskhead to sign in.';

function setup(original = {tags: [], fields: []}, load = async () => ({status: 200, json: async () => original}),
    post = async () => ({type: 'opaqueredirect'}), dataset = {}, cards = null) {
  let active, pageFocused = true, focusCount = 0;
  class Element extends EventTarget {
    constructor(tag) { super(); this.tagName = tag.toLowerCase(); this.children = []; this.attributes = {}; this.dataset = {}; this.value = ''; }
    #value;
    get value() { return this.#value; }
    set value(value) {
      // A textarea exposes LF even when assigned CR or CRLF by the editor.
      this.#value = this.tagName === 'textarea' ? value.replace(/\r\n?/g, '\n') : value;
    }
    append(...children) { for (const child of children) { child.parent = this; this.children.push(child); } }
    replaceChildren(...children) { for (const c of this.children) c.parent = null; this.children = []; this.append(...children); }
    remove() {
      if (!this.parent) return;
      const siblings = this.parent.children;
      siblings.splice(siblings.indexOf(this), 1);
      this.parent = null;
    }
    after(child) {
      if (!this.parent || child === this) return;
      child.remove();
      child.parent = this.parent;
      const siblings = this.parent.children;
      siblings.splice(siblings.indexOf(this) + 1, 0, child);
    }
    get childElementCount() { return this.children.length; }
    get nextElementSibling() { return this.parent?.children[this.parent.children.indexOf(this) + 1] || null; }
    get elements() { return this.children.filter(c => ['textarea', 'select'].includes(c.tagName)); }
    setAttribute(name, value) { this.attributes[name] = value; }
    removeAttribute(name) { delete this.attributes[name]; }
    hasAttribute(name) { return Object.hasOwn(this.attributes, name); }
    get isConnected() { return this === body || !!this.parent?.isConnected; }
    focus() { active = this; focusCount++; }
    scrollCalls = [];
    get scrollBlock() { return this.scrollCalls.at(-1)?.[0]; }
    scrollIntoView({block}) { this.scrollCalls.push([block, active?.id]); }
    add(option) { this.append(option); }
    querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
    querySelectorAll(selector) {
      const matches = (el, part) => {
        if (part.startsWith('#')) return el.id === part.slice(1).replace(':not(:disabled)', '') && (!part.includes(':not(:disabled)') || !el.disabled);
        if (part === '[aria-invalid]') return el.hasAttribute('aria-invalid');
        return el.tagName === part;
      };
      const parts = selector.split(',').map(s => s.trim());
      const found = [];
      const walk = el => { for (const child of el.children) { if (parts.some(p => matches(child, p))) found.push(child); walk(child); } };
      walk(this); return found;
    }
    fire(type) {
      if (type === 'click' && this.disabled) return;
      const event = new Event(type, {cancelable: true});
      this.dispatchEvent(event);
      // Input and change events bubble to the form in browsers.
      if (type === 'input' || type === 'change') {
        Object.defineProperty(event, 'target', {value: this});
        for (let p = this.parent; p; p = p.parent) p.dispatchEvent(event);
      }
      return event;
    }
  }
  const el = (tag, id) => Object.assign(new Element(tag), {id});
  const body = el('body'), main = el('main');
  body.append(main);
  const heading = el('h1');
  const form = Object.assign(el('form'), {action: '/owner/metadata'});
  const editor = Object.assign(el('fieldset'), {hidden: true, disabled: true});
  const error = el('p', 'metadata-error');
  const tags = el('div', 'tags'), fields = el('div', 'fields');
  const addTag = el('button', 'add-tag'), addField = el('button', 'add-field');
  editor.append(tags, addTag, fields, addField);
  form.append(error, editor);
  const review = Object.assign(el('section', 'review'), {hidden: true});
  const beforeTitle = Object.assign(el('h3', 'metadata-before-title'), {textContent: 'Current'});
  const afterTitle = Object.assign(el('h3', 'metadata-after-title'), {textContent: 'Proposed'});
  review.append(el('h2'), beforeTitle, el('dl', 'before'), afterTitle, el('dl', 'after'), el('button', 'edit'), el('button', 'save'));
  const content = el('fragment');
  const result = Object.assign(el('p', 'result'), {textContent: 'Loading tags and fields…'});
  const back = Object.assign(el('a'), {href: '/owner/collection', textContent: 'Return to collection'});
  const reference = el('details'); reference.className = 'release-reference';
  reference.append(Object.assign(el('summary'), {textContent: 'Release ID'}), el('p', 'release-reference'));
  content.append(heading, el('strong', 'selected'), reference, form, review, result, back);
  const fixtures = cards || [{bottle: 'bottle-id', parts: ['Synthetic bottle']}];
  const buttons = fixtures.map(({bottle, parts, release}) => {
    const button = el('button');
    button.dataset = {metadata: bottle, revision: '9007199254740993'};
    const nodes = parts.map((text, i) => Object.assign(el(i ? 'p' : 'h2'), {textContent: text}));
    const releaseNode = release === undefined ? null : Object.assign(el('p'), {textContent: release});
    if (releaseNode) nodes.splice(1, 0, releaseNode);
    button.closest = () => ({
      querySelectorAll: () => nodes,
      querySelector: selector => selector === '[id^="release-"] .bottle-id' ? releaseNode : null,
    });
    return button;
  });
  const button = buttons[0];
  const template = {content};
  const document = {
    documentElement: {dataset},
    body,
    querySelector: selector => ({'[name=csrf]': {value: 'csrf-token'}, main, '#metadata-editor': template})[selector],
    querySelectorAll: selector => selector === 'button[data-metadata]' ? buttons : [],
    createElement: tag => el(tag),
    get activeElement() { return active?.isConnected ? active : body; },
    hasFocus: () => pageFocused,
  };
  const requests = [];
  const fetch = async (url, options) => {
    requests.push({url, options});
    return options.method === 'POST' ? post() : load();
  };
  const window = new EventTarget();
  const location = {origin: 'http://localhost', href: 'http://localhost/owner/collection'};
  runInNewContext(history, {window, document});
  runInNewContext(script, {window, document, fetch, TextEncoder, Option: class extends Element { constructor(text, value) { super('option'); this.textContent = text; this.value = value; } }, location});
  return {button, buttons, main, form, editor, review, tags, fields, error, requests, location, get: id => main.querySelector('#' + id), active: () => document.activeElement,
    focusCount: () => focusCount, blurPage: () => { pageFocused = false; },
    leave: () => window.dispatchEvent(new Event('pagehide'))};
}
const settle = () => new Promise(setImmediate);
async function open(original) { const ui = setup(original); ui.button.fire('click'); await settle(); return ui; }
test('same-name purchases retain their visible identity and isolate the release reference through review', async () => {
  assert.match(html, /<details class="release-reference">\s*<summary>Release ID<\/summary>/);
  assert.ok(html.indexOf('<details class="release-reference">') < html.indexOf('<form '));
  const release = 'Release ID: <release & full identifier>';
  const bottles = ['00000000000000000000000000000001', '00000000000000000000000000000002'];
  for (const [index, bottle] of bottles.entries()) {
    const parts = ['Same name', 'Brand Release ID: not an identifier', 'Open · 500 of 700 mL remaining',
      `Bottle ID: ${bottle}`, 'Location: Shelf <A> & B'];
    const cards = bottles.map(id => ({bottle: id, parts: parts.map(p => p.replace(bottle, id)), release}));
    const ui = setup({tags: ['oak'], fields: []}, undefined, undefined, {}, cards);
    ui.buttons[index].fire('click'); await settle();
    const reference = ui.get('release-reference');
    assert.equal(ui.get('selected').textContent, parts.join(' · '));
    assert.equal(reference.textContent, release);
    assert.equal(reference.parent.open, undefined, 'native details starts closed');
    assert.equal(ui.form.dataset.draftState, undefined);
    reference.parent.open = true;
    reference.parent.fire('toggle');
    assert.equal(ui.form.dataset.draftState, undefined);
    assertOnlyLoad(ui);
    ui.form.fire('submit');
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.get('selected').textContent, parts.join(' · '));
    reference.parent.open = false;
    reference.parent.fire('toggle');
    assert.equal(ui.form.dataset.draftState, 'dirty');
    assertOnlyLoad(ui);
    ui.get('save').fire('click'); await settle();
    assert.equal(JSON.parse(ui.requests[1].options.body).bottle, bottle);
  }
});

const inputs = row => row.elements;
const labels = row => row.querySelectorAll('label');
const remove = row => row.children.at(-1).fire('click');

const assertOnlyLoad = ui => assert.deepEqual(ui.requests.map(({url, options}) => [url, options.method ?? 'GET']),
  [['/owner/metadata', 'GET']]);
function assertLoadBlocked(ui) {
  assert.equal(ui.editor.hidden, true);
  assert.equal(ui.editor.disabled, true);
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, true);
  ui.get('save').fire('click');
  assertOnlyLoad(ui);
}

for (const [reason, load, message, dataset] of [
  ['browser 401', () => ({status: 401}), browserRecovery],
  ['native 401', () => ({status: 401}), nativeRecovery, nativeDataset],
  ['missing bottle', () => ({status: 404}), /Bottle changed or unavailable/],
  ['stale selection', () => ({status: 409}), /Bottle changed or unavailable/],
  ['native stale selection', () => ({status: 409}), /Bottle changed or unavailable\. Return to the collection/, nativeDataset],
  ['server error', () => ({status: 500}), /Cannot load tags and fields/],
  ['network rejection', async () => { throw new Error('network'); }, /Cannot load tags and fields/],
  ['invalid JSON', () => ({status: 200, json: async () => { throw new SyntaxError(); }}), /Cannot load tags and fields/],
  ['invalid data', () => ({status: 200, json: async () => ({tags: [], fields: [['Batch', 'unknown', '001']]})}), /Cannot load tags and fields/],
]) {
  test(`${reason} brings the metadata load result into view if the heading still has focus`, async () => {
    const ui = setup(undefined, load, undefined, dataset);
    ui.button.fire('click');
    assert.equal(ui.active(), ui.main.querySelector('h1'));
    await settle();
    const result = ui.get('result');
    if (typeof message === 'string') assert.equal(result.textContent, message);
    else assert.match(result.textContent, message);
    assert.equal(ui.get('selected').textContent, 'Synthetic bottle');
    assert.equal(ui.form.dataset.draftState, undefined);
    assert.ok(ui.active() === result, 'focus the load result');
    assert.equal(result.scrollBlock, 'nearest');
    assertLoadBlocked(ui);
  });
}

test('a late metadata load failure leaves focus on Return to collection', async () => {
  let finish;
  const ui = setup(undefined, () => ({status: 200, json: () => new Promise(resolve => { finish = resolve; })}));
  ui.button.fire('click');
  await settle();
  const back = ui.main.querySelector('a');
  back.focus();
  finish(null);
  await settle();
  assert.match(ui.get('result').textContent, /Cannot load tags and fields/);
  assert.equal(ui.active(), back);
  assert.equal(ui.get('result').scrollBlock, undefined);
  assertLoadBlocked(ui);
});

test('a metadata load failure after leaving does not update or focus the discarded view', async () => {
  const ui = setup(undefined, () => ({status: 409}));
  ui.button.fire('click');
  const result = ui.get('result'), loading = result.textContent;
  ui.leave();
  assert.equal(result.isConnected, false);
  const focused = ui.active();
  await settle();
  assert.equal(result.textContent, loading);
  assert.equal(ui.active(), focused);
  assert.equal(result.scrollBlock, undefined);
  assertLoadBlocked(ui);
});

test('a successful metadata load enables the editor without moving focus or writing', async () => {
  const ui = await open({tags: ['oak'], fields: []});
  assert.equal(ui.active(), ui.main.querySelector('h1'));
  assert.equal(ui.get('result').textContent, '');
  assert.equal(ui.editor.hidden, false);
  assert.equal(ui.editor.disabled, false);
  assert.equal(ui.tags.children.length, 1);
  assertOnlyLoad(ui);
});

test('metadata draft tracks user edits, row changes and valid review without dirtying initial population', async () => {
  const ui = await open({tags: ['oak'], fields: [['Batch', 'text', 'one']]});
  assert.equal(ui.form.dataset.draftState, undefined);
  const tag = inputs(ui.tags.children[0])[0];
  tag.value = 'rye'; tag.fire('input');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  delete ui.form.dataset.draftState;
  inputs(ui.fields.children[0])[1].fire('change');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  for (const type of ['tag', 'field']) {
    delete ui.form.dataset.draftState;
    ui.get('add-' + type).fire('click');
    assert.equal(ui.form.dataset.draftState, 'dirty');
    delete ui.form.dataset.draftState;
    remove(ui[type + 's'].children.at(-1));
    assert.equal(ui.form.dataset.draftState, 'dirty');
  }
  delete ui.form.dataset.draftState;
  ui.form.fire('submit');
  assert.equal(ui.form.dataset.draftState, 'dirty', 'review itself creates a protected draft');
  assertOnlyLoad(ui);
});

for (const stage of ['headers', 'body']) {
  test(`late metadata ${stage} do not populate the discarded editor`, async () => {
    const reply = Promise.withResolvers();
    const fresh = {tags: ['oak'], fields: []};
    let reading = false;
    const response = {status: 200, json() {
      reading = true;
      return stage === 'body' ? reply.promise : fresh;
    }};
    const ui = setup(undefined, () => stage === 'headers' ? reply.promise : response);
    ui.button.fire('click');
    const result = ui.get('result');
    await settle();
    assert.equal(reading, stage === 'body');
    ui.leave();
    reply.resolve(stage === 'headers' ? response : fresh);
    await settle();
    assert.equal(reading, stage === 'body', 'do not start reading a response after leaving');
    assert.equal(ui.tags.children.length, 0);
    assert.equal(ui.editor.disabled, true);
    assert.equal(result.textContent, 'Loading tags and fields…');
    assert.equal(ui.form.dataset.draftState, undefined);
  });
}

async function startDelayedSave(dataset) {
  let finish, fail;
  const pending = new Promise((resolve, reject) => { finish = resolve; fail = reject; });
  const ui = setup(undefined, undefined, () => pending, dataset);
  ui.button.fire('click');
  await settle();
  ui.form.fire('submit');
  assertOnlyLoad(ui);
  const save = ui.get('save'), result = ui.get('result'), back = ui.main.querySelector('a');
  save.focus();
  const beforeSave = ui.focusCount();
  save.fire('click');
  assert.equal(result.textContent, 'Saving…');
  assert.equal(ui.form.dataset.draftState, 'saving');
  return {ui, save, result, back, finish, fail, beforeSave};
}

test('events from disabled metadata inputs cannot replace pending or cleared state', async () => {
  const {ui, finish} = await startDelayedSave();
  ui.form.fire('change');
  assert.equal(ui.form.dataset.draftState, 'saving');
  finish({type: 'opaqueredirect'});
  await settle();
  ui.form.fire('input');
  assert.equal(ui.form.dataset.draftState, undefined);
});

test('the focusable metadata status immediately precedes Return to collection', () => {
  assert.match(html, /<p id="result" role="status" tabindex="-1">[^<]*<\/p>\s*<a href="\/owner\/collection">Return to collection<\/a>/);
});

for (const [outcome, complete, message, dataset, state] of [
  ['success', ({finish}) => finish({type: 'opaqueredirect'}), /Tags and fields saved/],
  ['browser stale revision', ({finish}) => finish({status: 409}), /Bottle changed or unavailable/],
  ['native stale revision', ({finish}) => finish({status: 409}), /Your changes were not saved/, nativeDataset, 'dirty'],
  ['native missing bottle', ({finish}) => finish({status: 404}), /Bottle changed or unavailable/, nativeDataset],
  ['browser 401', ({finish}) => finish({status: 401}), browserRecovery],
  ['native 401', ({finish}) => finish({status: 401}), nativeRecovery, nativeDataset],
  ['server error', ({finish}) => finish({status: 500}), /Save not confirmed/],
  ['native timeout', ({finish}) => finish({status: 408}), /Save not confirmed.*do not resubmit.*fresh Caskhead window.*same collection.*same Bottle ID/i, nativeDataset],
  ['network failure', ({fail}) => fail(new Error('network')), /Save not confirmed.*check the bottle before editing again/],
]) {
  for (const moveToReturn of [false, true]) {
    test(`delayed metadata save ${outcome} keeps ${moveToReturn ? 'Return' : 'the status'} focused and in view`, async () => {
      const saving = await startDelayedSave(dataset);
      const {ui, save, result, back, beforeSave} = saving;
      const pendingFocus = ui.active(), pendingFocusCount = ui.focusCount();
      if (moveToReturn) back.focus();
      const target = moveToReturn ? back : result;
      const other = moveToReturn ? result : back;
      const beforeReply = ui.focusCount();
      assert.equal(target.scrollBlock, undefined, 'no corrective scroll while saving');
      save.fire('click');
      complete(saving);
      await settle();
      if (typeof message === 'string') assert.equal(result.textContent, message);
      else assert.match(result.textContent, message);
      assert.equal(ui.form.dataset.draftState, outcome === 'success' ? undefined : state ?? 'uncertain');
      if (state !== 'dirty') {
        assert.equal(ui.get('metadata-before-title').textContent,
          outcome === 'native timeout' ? 'When opened (may be out of date)' : 'Current');
        assert.equal(ui.get('metadata-after-title').textContent, 'Proposed');
      }
      assert.ok(ui.active() === target, 'the reply must not move focus');
      assert.equal(target.scrollBlock, 'nearest');
      assert.equal(other.scrollBlock, undefined);
      assert.ok(pendingFocus === result, 'focus the Saving… status');
      assert.equal(pendingFocusCount, beforeSave + 1, 'focus Saving… exactly once');
      assert.equal(ui.focusCount(), beforeReply, 'the reply must not call focus again');
      save.fire('click');
      assert.deepEqual(ui.requests.map(({options}) => options.method ?? 'GET'), ['GET', 'POST']);
    });
  }
}

test('metadata review headings label the loaded and proposed values', () => {
  assert.match(html, /<h3 id="metadata-before-title">Current<\/h3>\s*<dl\b[^>]*\bid="before"[^>]*>/);
  assert.match(html, /<h3 id="metadata-after-title">Proposed<\/h3>\s*<dl\b[^>]*\bid="after"[^>]*>/);
});

test('native metadata conflict retains a rejected draft and guides checking the same Bottle ID', async () => {
  const bottle = '00000000000000000000000000000002';
  const release = '00000000000000000000000000000003';
  const cards = [{bottle, parts: ['Synthetic bottle', `Bottle ID: ${bottle}`], release: `Release ID: ${release}`}];
  const original = {tags: ['oak'], fields: [['Batch', 'text', '001'], ['Gift', 'flag', 'false']]};
  const ui = setup(original, undefined, () => ({status: 409}), nativeDataset, cards);
  const url = ui.location.href;
  ui.button.fire('click');
  await settle();
  const editValue = (control, value) => { control.value = value; control.fire('input'); };
  editValue(inputs(ui.tags.children[0])[0], ' RYE ');
  editValue(inputs(ui.fields.children[0])[2], '002');
  editValue(inputs(ui.fields.children[1])[2], 'true');
  ui.form.fire('submit');
  assertOnlyLoad(ui);
  ui.get('save').fire('click');
  await settle();

  assert.equal(ui.review.hidden, false);
  assert.match(ui.get('metadata-before-title').textContent, /when opened.*may be out of date/i);
  assert.match(ui.get('metadata-after-title').textContent, /proposed.*not saved/i);
  const summary = id => ui.get(id).children.map(el => el.textContent);
  assert.deepEqual(summary('before'), ['Tag', 'oak', 'Batch (text)', '001', 'Gift (flag)', 'false']);
  assert.deepEqual(summary('after'), ['Tag', 'rye', 'Batch (text)', '002', 'Gift (flag)', 'true']);
  assert.ok(ui.get('selected').textContent.includes(`Bottle ID: ${bottle}`));
  const message = ui.get('result').textContent;
  assert.match(message, /Your changes were not saved/);
  assert.match(message, /keep this review open.*same Bottle ID.*fresh Caskhead window.*same collection/i);
  for (const value of [bottle, release, 'oak', 'rye', '001', '002', 'csrf-token', '9007199254740993']) {
    assert.ok(!message.includes(value), 'the status does not repeat private values');
  }

  assert.equal(ui.form.dataset.draftState, 'dirty', 'the departure guard must treat a rejection as an unsaved draft');
  assert.equal(ui.editor.hidden, true);
  assert.equal(ui.editor.disabled, true);
  for (const id of ['edit', 'save']) {
    const button = ui.get(id);
    assert.equal(button.disabled, true);
    button.fire('click');
  }
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.location.href, url);
  assert.deepEqual(ui.requests.map(({url, options}) => [url, options.method ?? 'GET']),
    [['/owner/metadata', 'GET'], ['/owner/metadata', 'POST']]);
  assert.deepEqual(JSON.parse(ui.requests[1].options.body), {
    tags: ['rye'], fields: [['Batch', 'text', '002'], ['Gift', 'flag', 'true']],
    csrf: 'csrf-token', bottle, revision: '9007199254740993', confirm: true,
  });
});

for (const [outcome, post] of [
  ['lost reply', async () => { throw new Error('network'); }],
  ['ambiguous server reply', async () => ({status: 500})],
]) {
  test(`native metadata ${outcome} retains a locked proposal for exact Bottle ID comparison`, async () => {
    const bottle = '00000000000000000000000000000002';
    const release = '00000000000000000000000000000003';
    const cards = ['00000000000000000000000000000001', bottle].map(id => ({
      bottle: id, parts: ['Same name', `Bottle ID: ${id}`], release: `Release ID: ${release}`,
    }));
    const original = {tags: ['oak'], fields: [['Batch', 'text', '001']]};
    const ui = setup(original, undefined, post, nativeDataset, cards);
    const url = ui.location.href;
    ui.buttons[1].fire('click');
    await settle();
    const tag = inputs(ui.tags.children[0])[0];
    tag.value = 'rye'; tag.fire('input');
    const field = inputs(ui.fields.children[0])[2];
    field.value = '002'; field.fire('input');
    ui.form.fire('submit');
    assertOnlyLoad(ui);
    ui.get('save').fire('click');
    await settle();

    const message = ui.get('result').textContent;
    assert.match(message, /^Save not confirmed\. Do not resubmit\./);
    assert.match(message, /keep this review open.*fresh Caskhead window.*same collection.*same Bottle ID/i);
    assert.doesNotMatch(message, /fail|not saved|rejected|return to the collection/i);
    for (const value of [bottle, release, 'oak', 'rye', '001', '002', 'csrf-token', '9007199254740993']) {
      assert.ok(!message.includes(value), 'the live status does not repeat private values');
    }
    assert.equal(ui.get('selected').textContent, `Same name · Bottle ID: ${bottle}`);
    assert.equal(ui.get('selected').isConnected, true);
    const summary = id => ui.get(id).children.map(el => el.textContent);
    assert.deepEqual(summary('before'), ['Tag', 'oak', 'Batch (text)', '001']);
    assert.deepEqual(summary('after'), ['Tag', 'rye', 'Batch (text)', '002']);
    assert.equal(ui.get('metadata-before-title').textContent, 'When opened (may be out of date)');
    assert.equal(ui.get('metadata-after-title').textContent, 'Proposed');
    assert.equal(ui.form.dataset.draftState, 'uncertain', 'retain the unconfirmed departure warning');
    assert.equal(ui.editor.hidden, true);
    assert.equal(ui.editor.disabled, true);
    for (const id of ['edit', 'save']) {
      const button = ui.get(id);
      assert.equal(button.disabled, true);
      button.fire('click');
    }
    ui.form.fire('submit');
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.location.href, url);
    assert.deepEqual(ui.requests.map(({url, options}) => [url, options.method ?? 'GET']),
      [['/owner/metadata', 'GET'], ['/owner/metadata', 'POST']]);
    assert.deepEqual(JSON.parse(ui.requests[1].options.body), {
      tags: ['rye'], fields: [['Batch', 'text', '002']],
      csrf: 'csrf-token', bottle, revision: '9007199254740993', confirm: true,
    });
  });
}

test('a lost native metadata reply cannot update the review after choosing Leave page but before pagehide', async () => {
  const {ui, result, back, fail} = await startDelayedSave(nativeDataset);
  back.focus();
  const focusCount = ui.focusCount();
  ui.form.dataset.leaveRequested = 'true'; // The shared draft link guard sets this before navigating.
  fail(new Error('network'));
  await settle();
  assert.equal(result.isConnected, true, 'navigation has not yet removed the review');
  assert.equal(result.textContent, 'Saving…');
  assert.equal(ui.get('metadata-before-title').textContent, 'Current');
  assert.equal(ui.form.dataset.draftState, 'saving');
  assert.equal(ui.active(), back);
  assert.equal(ui.focusCount(), focusCount);
  assert.equal(back.scrollBlock, undefined);
  assert.deepEqual(ui.requests.map(({options}) => options.method ?? 'GET'), ['GET', 'POST']);
});

for (const destination of ['unrelated controls', 'a background tab', 'a discarded editor']) {
  test(`a delayed metadata reply does not scroll or focus ${destination}`, async () => {
    const {ui, result, back, finish} = await startDelayedSave();
    const heading = ui.main.querySelector('h1');
    if (destination === 'a discarded editor') { back.focus(); ui.leave(); }
    else if (destination === 'a background tab') ui.blurPage();
    else heading.focus();
    const active = ui.active(), beforeReply = ui.focusCount();
    finish({type: 'opaqueredirect'});
    await settle();
    if (destination === 'a discarded editor') {
      assert.equal(result.textContent, 'Saving…');
      assert.equal(ui.form.dataset.draftState, 'saving');
    }
    assert.ok(ui.active() === active, 'leave keyboard focus alone');
    assert.equal(ui.focusCount(), beforeReply, 'no focus call after settlement');
    for (const element of [active, heading, result, back]) assert.equal(element.scrollBlock, undefined);
    assert.deepEqual(ui.requests.map(({options}) => options.method ?? 'GET'), ['GET', 'POST']);
  });
}

for (const [outcome, settleReply, dataset] of [
  ['lost reply', ({fail}) => fail(new Error('network'))],
  ['lost native reply', ({fail}) => fail(new Error('network')), nativeDataset],
  ['native conflict', ({finish}) => finish({status: 409}), nativeDataset],
]) {
  test(`a metadata ${outcome} after exit does not update the discarded editor`, async () => {
    const pending = await startDelayedSave(dataset);
    const {ui, result} = pending;
    const titles = ['metadata-before-title', 'metadata-after-title'].map(ui.get);
    const focusCount = ui.focusCount();
    ui.leave();
    settleReply(pending);
    await settle();
    assert.equal(result.textContent, 'Saving…');
    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.deepEqual(titles.map(title => title.textContent), ['Current', 'Proposed']);
    assert.equal(ui.focusCount(), focusCount);
    assert.deepEqual(ui.requests.map(({options}) => options.method ?? 'GET'), ['GET', 'POST']);
  });
}

for (const type of ['tag', 'field']) {
  test(`${type} rows keep stable numbered labels and restore focus on removal`, async () => {
    const ui = await open();
    const list = ui[type + 's'], add = ui.get('add-' + type);
    add.fire('click'); const first = list.children[0];
    assert.equal(ui.active(), inputs(first)[0]);
    add.fire('click'); const second = list.children[1];
    const survivorIds = inputs(second).map(control => control.id);
    remove(first); assert.equal(ui.active(), inputs(second)[0]);
    add.fire('click'); const third = list.children[1];
    remove(third); assert.equal(ui.active(), add);
    add.fire('click');
    assert.equal(ui.active(), inputs(list.children[1])[0]);
    assert.deepEqual(inputs(second).map(control => control.id), survivorIds);
    const rowLabels = list.children.flatMap(labels);
    const controls = list.children.flatMap(inputs);
    assert.equal(new Set(controls.map(c => c.id)).size, controls.length);
    assert.deepEqual(rowLabels.map(l => l.htmlFor), controls.map(c => c.id));
    assert.deepEqual(rowLabels.map(l => l.textContent), type === 'tag' ? ['Tag 2', 'Tag 4'] : [
      'Name for field 2', 'Type for field 2', 'Value for field 2',
      'Name for field 4', 'Type for field 4', 'Value for field 4',
    ]);
    assert.equal(new Set(list.children.map(row => row.children[0].textContent)).size, list.children.length);
  });
  test(`${type} rows stop at 32 and can be added after removal`, async () => {
    const ui = await open(); const list = ui[type + 's'], add = ui.get('add-' + type);
    for (let i = 0; i < 32; i++) add.fire('click');
    assert.equal(list.children.length, 32); assert.equal(add.disabled, true);
    add.fire('click'); assert.equal(list.children.length, 32);
    remove(list.children[10]); assert.equal(add.disabled, false);
    add.fire('click'); assert.equal(list.children.length, 32); assert.equal(add.disabled, true);
  });
}

test('loaded and newly added tag and field labels stay unique across both lists', async () => {
  const ui = await open({tags: ['one'], fields: [['Batch', 'text', '001']]});
  ui.get('add-tag').fire('click'); ui.get('add-field').fire('click');
  const rows = [...ui.tags.children, ...ui.fields.children];
  const controls = rows.flatMap(inputs);
  const rowLabels = rows.flatMap(labels);
  assert.equal(new Set(controls.map(c => c.id)).size, controls.length);
  assert.deepEqual(rowLabels.map(l => l.htmlFor), controls.map(c => c.id));
  const labelTexts = rowLabels.map(l => l.textContent);
  assert.deepEqual(labelTexts, [
    'Tag 1', 'Tag 3',
    'Name for field 2', 'Type for field 2', 'Value for field 2',
    'Name for field 4', 'Type for field 4', 'Value for field 4',
  ]);
  assert.equal(new Set(labelTexts).size, labelTexts.length);
});

test('the linked error survives invalid edits and unrelated removal without moving focus', async () => {
  const ui = await open({tags: ['one', 'two'], fields: []});
  ui.get('add-field').fire('click');
  const [name, type, value] = inputs(ui.fields.children[0]);
  ui.form.fire('submit');
  const link = ui.error.children[0];
  name.value = ' '; name.fire('input');
  assert.equal(name.attributes['aria-invalid'], 'true');
  assert.equal(name.attributes['aria-describedby'], 'metadata-error');
  remove(ui.tags.children[0]);
  assert.equal(ui.error.children[0], link);
  assert.equal(ui.active(), inputs(ui.tags.children[0])[0]);
  name.value = 'Batch'; name.fire('input');
  assert.equal(ui.error.children.length, 0);
  type.value = 'integer'; value.value = '01'; ui.form.fire('submit');
  value.value = '02'; value.fire('input');
  assert.equal(value.attributes['aria-invalid'], 'true');
  type.focus(); type.value = 'flag'; type.fire('input');
  assert.match(ui.error.children[0].textContent, /true or false/);
  assert.equal(ui.active(), type);
  type.value = 'text'; type.fire('input');
  assert.equal(ui.error.children.length, 0);
  assert.equal(value.hasAttribute('aria-invalid'), false);
  assert.equal(ui.requests.length, 1);
});

test('a reported name stays linked when its conflict moves to a later row', async () => {
  const ui = await open({tags: [], fields: [['A', 'text', 'one'], ['B', 'text', 'two'], ['AB', 'text', 'three']]});
  const [, second, third] = ui.fields.children.map(row => inputs(row)[0]);
  second.value = 'A'; ui.form.fire('submit');
  const link = ui.error.children[0];
  assert.equal(ui.active(), second);
  second.value = 'AB'; second.fire('input');
  assert.equal(second.attributes['aria-invalid'], 'true');
  assert.equal(second.attributes['aria-describedby'], 'metadata-error');
  assert.equal(ui.error.children[0], link);
  assert.equal(link.href, '#' + second.id);
  third.value = ' AB '; third.fire('input');
  assert.equal(ui.error.children[0], link);
  third.value = 'C'; third.fire('input');
  assert.equal(ui.error.children.length, 0);
  assert.equal(second.hasAttribute('aria-invalid'), false);
  assert.equal(ui.requests.length, 1);
});

test('duplicate name error clears when the conflicting row changes or is removed', async () => {
  const ui = await open({tags: [], fields: [['Batch', 'text', 'one'], ['Batch 2', 'text', 'two']]});
  const [first, second] = ui.fields.children.map(row => inputs(row)[0]);
  second.value = ' Batch '; ui.form.fire('submit');
  assert.equal(ui.active(), second);
  first.value = 'Other'; first.fire('input');
  assert.equal(ui.error.children.length, 0);
  first.value = 'Batch'; ui.form.fire('submit');
  assert.equal(second.attributes['aria-invalid'], 'true');
  remove(ui.fields.children[0]);
  assert.equal(ui.error.children.length, 0);
  assert.equal(second.hasAttribute('aria-invalid'), false);
  second.value = ''; ui.form.fire('submit');
  assert.equal(second.attributes['aria-invalid'], 'true');
  remove(ui.fields.children[0]);
  assert.equal(ui.error.children.length, 0);
  assert.equal(ui.active(), ui.get('add-field'));
});

test('late metadata errors appear directly after the invalid input and follow the next invalid input', async () => {
  const ui = await open({tags: Array.from({length: 32}, (_, i) => `tag-${i + 1}`), fields: [['Batch', 'integer', '7']]});
  const [name, type, value] = inputs(ui.fields.children[0]);
  name.value = ''; value.value = '01';
  ui.form.fire('submit');
  assert.ok(name.nextElementSibling === ui.error, 'move the existing alert immediately after the invalid name');
  assert.equal(ui.form.querySelectorAll('#metadata-error').length, 1);
  assert.equal(ui.active(), name);
  assert.equal(ui.review.hidden, true);
  name.value = 'Count'; name.fire('input');
  assert.equal(ui.error.children.length, 0);
  assert.equal(name.hasAttribute('aria-describedby'), false);
  assert.equal(ui.active(), name);
  assert.equal(value.value, '01', 'correction must preserve the remaining draft');
  assert.equal(type.value, 'integer');
  ui.form.fire('submit');
  assert.ok(value.nextElementSibling === ui.error, 'reuse the alert after the invalid value in the same row');
  assert.equal(ui.form.querySelectorAll('#metadata-error').length, 1);
  assert.equal(value.attributes['aria-describedby'], 'metadata-error');
  assert.equal(ui.error.children[0].href, '#' + value.id);
  assert.equal(ui.active(), value);
  assertOnlyLoad(ui);
});

test('removing the invalid row clears its error and the next review can show the same alert in another row', async () => {
  const ui = await open({tags: ['oak'], fields: [['Count', 'integer', '1'], ['Gift', 'flag', 'false']]});
  const [removed, remaining] = ui.fields.children;
  const [, , count] = inputs(removed), [gift, , flag] = inputs(remaining);
  count.value = '01'; flag.value = 'maybe';
  const tag = inputs(ui.tags.children[0])[0];
  tag.value = ' GIFT ';
  ui.form.fire('submit');
  assert.equal(ui.active(), count);
  const beforeRemoval = ui.error.scrollCalls.length;
  remove(removed);
  assert.equal(ui.error.children.length, 0);
  assert.equal(count.hasAttribute('aria-invalid'), false);
  assert.equal(count.hasAttribute('aria-describedby'), false);
  assert.equal(ui.active(), gift);
  assert.equal(ui.error.scrollCalls.length, beforeRemoval, 'removal does not reveal the old error again');

  ui.form.fire('submit');
  assert.ok(flag.nextElementSibling === ui.error, 'reinsert the existing alert after the next invalid control');
  assert.equal(ui.form.querySelectorAll('#metadata-error').length, 1);
  assert.equal(ui.active(), flag);
  assert.equal(flag.attributes['aria-invalid'], 'true');
  assert.equal(flag.attributes['aria-describedby'], 'metadata-error');
  assert.equal(ui.error.children[0].href, '#' + flag.id);
  assert.equal(flag.value, 'maybe');
  assert.equal(tag.value, ' GIFT ');
  assertOnlyLoad(ui);
});

test('invalid rows reveal the linked error on submit and activation, clear on correction, and require explicit save', async () => {
  const ui = await open({tags: ['existing'], fields: []});
  assert.match(html, /<p id="metadata-error" role="alert">/);
  assert.match(html, /<button id="save">Save changes<\/button>/);
  ui.get('add-field').fire('click');
  const [name, type, value] = inputs(ui.fields.children[0]);
  ui.form.fire('submit');
  assert.equal(ui.active(), name); assert.equal(name.attributes['aria-invalid'], 'true');
  assert.equal(name.attributes['aria-describedby'], 'metadata-error');
  const link = ui.error.children[0]; assert.equal(link.href, '#' + name.id);
  const reveal = ['nearest', name.id];
  assert.deepEqual(ui.error.scrollCalls, [reveal], 'reveal the alert after focusing the invalid input');
  link.focus();
  assert.equal(link.fire('click').defaultPrevented, true, 'do not navigate to the URL fragment');
  assert.equal(ui.active(), name);
  assert.deepEqual(ui.error.scrollCalls, [reveal, reveal], 'reveal the alert again after returning focus');
  assert.deepEqual(name.scrollCalls, [reveal, reveal], 'keep the focus outline visible on submit and link activation');
  const tag = inputs(ui.tags.children[0])[0];
  tag.focus();
  const beforeCorrection = ui.focusCount();
  name.value = 'Batch'; name.fire('input');
  assert.equal(ui.active(), tag, 'live correction must not steal focus');
  assert.equal(ui.focusCount(), beforeCorrection);
  assert.deepEqual(ui.error.scrollCalls, [reveal, reveal], 'live correction must not scroll');
  assert.equal(name.hasAttribute('aria-invalid'), false);
  assert.equal(name.hasAttribute('aria-describedby'), false);
  assert.equal(ui.error.children.length, 0);
  type.value = 'integer'; value.value = '01'; ui.form.fire('submit');
  assert.equal(ui.active(), value); assert.equal(value.attributes['aria-invalid'], 'true');
  assert.equal(ui.error.children[0].href, '#' + value.id);
  value.value = '1'; value.fire('input'); ui.form.fire('submit');
  assert.equal(ui.review.hidden, false); assert.equal(ui.active(), ui.review.querySelector('h2'));
  assert.equal(ui.active().scrollBlock, 'nearest');
  assert.deepEqual(ui.get('after').children.map(el => el.textContent), ['Tag', 'existing', 'Batch (integer)', '1']);
  assert.equal(ui.requests.length, 1, 'loading and reviewing do not persist');
  ui.get('edit').fire('click');
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.active(), inputs(ui.tags.children[0])[0]);
  assert.equal(ui.requests.length, 1);
  value.value = '2'; ui.form.fire('submit'); assert.equal(ui.requests.length, 1);
  ui.get('save').fire('click'); await settle();
  assert.equal(ui.requests.length, 2);
  const req = ui.requests[1]; assert.equal(req.url, '/owner/metadata'); assert.equal(req.options.method, 'POST');
  assert.deepEqual(JSON.parse(req.options.body), {tags: ['existing'], fields: [['Batch', 'integer', '2']], csrf: 'csrf-token', bottle: 'bottle-id', revision: '9007199254740993', confirm: true});
  assert.equal(ui.active(), ui.get('result'));
});

// The owner GET after logical JSON transfer returns raw text and string-encoded typed values.
const transferredMetadata = {tags: ['oak'], fields: [
  ['Batch\r雪\r\nCode', 'text', ' 001\r\n雪\rLabel '],
  ['Offset', 'integer', '-9223372036854775808'],
  ['Signed', 'flag', 'false'],
]};
const describedFields = fields => fields.flatMap(([name, type, value]) => [`${name} (${type})`, value]);

for (const changeFields of [false, true]) {
  test(`metadata after JSON transfer ${changeFields ? 'submits deliberate field changes' : 'preserves untouched fields when editing a tag'}`, async () => {
    const original = transferredMetadata;
    const ui = await open(structuredClone(original));
    const [tag] = inputs(ui.tags.children[0]);
    const [[name, , text], [, , integer], [, , flag]] = ui.fields.children.map(inputs);
    assert.equal(name.value, 'Batch\n雪\nCode');
    assert.equal(text.value, ' 001\n雪\nLabel ');
    assert.equal(integer.value, '-9223372036854775808');
    assert.equal(flag.value, 'false');
    const edit = (control, value) => { control.value = value; control.fire('input'); };
    const summary = id => ui.get(id).children.map(el => el.textContent);

    edit(tag, ' GIFT ');
    ui.form.fire('submit');
    assert.equal(ui.review.hidden, false);
    assert.deepEqual(summary('before'), ['Tag', 'oak', ...describedFields(original.fields)]);
    assert.deepEqual(summary('after'), ['Tag', 'gift', ...describedFields(original.fields)]);
    assertOnlyLoad(ui);

    ui.get('edit').fire('click');
    assert.equal(ui.review.hidden, true);
    assert.equal(ui.active(), tag);
    ui.get('save').fire('click');
    assertOnlyLoad(ui);
    edit(tag, ' SAMPLE ');
    let fields = original.fields;
    if (changeFields) {
      edit(name, 'New\nBatch');
      edit(text, ' 002\nSnow ');
      edit(integer, '9223372036854775807');
      edit(flag, 'true');
      fields = [
        ['New\nBatch', 'text', ' 002\nSnow '],
        ['Offset', 'integer', '9223372036854775807'],
        ['Signed', 'flag', 'true'],
      ];
    }
    ui.form.fire('submit');
    assert.equal(ui.review.hidden, false);
    assert.deepEqual(summary('before'), ['Tag', 'oak', ...describedFields(original.fields)]);
    assert.deepEqual(summary('after'), ['Tag', 'sample', ...describedFields(fields)]);
    assertOnlyLoad(ui);

    ui.get('save').fire('click'); await settle();
    assert.equal(ui.requests.length, 2);
    const {url, options} = ui.requests[1];
    assert.equal(url, '/owner/metadata');
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), {
      tags: ['sample'], fields, csrf: 'csrf-token', bottle: 'bottle-id', revision: '9007199254740993', confirm: true,
    });
  });
}

const metadataTextInputs = [
  ['tag', ui => inputs(ui.tags.children[0])[0]],
  ['field name', ui => inputs(ui.fields.children[0])[0]],
  ['text value', ui => inputs(ui.fields.children[0])[2]],
];
for (const [label, control] of metadataTextInputs) {
  for (const [character, invalid, stillInvalid] of [
    ['lone surrogate', 'Oak\ud800😀', 'Oak😀\udfff'],
    ['NUL', 'Oak\0Rye', 'Oak😀\0'],
  ]) {
    test(`${label} with ${character} requires linked correction before review and explicit save`, async () => {
      const ui = await open({tags: ['oak😀\uFFFD'], fields: [['Batch🧪\uFFFD', 'text', '001']]});
      const input = control(ui);
      const [tag, name, value] = metadataTextInputs.map(([, find]) => find(ui));
      tag.value = ' OAK😀\uFFFD '; name.value = ' Batch🧪\uFFFD '; value.value = ' 001😀\uFFFD ';
      const corrected = input.value;
      input.value = invalid;
      ui.form.fire('submit');
      assert.equal(ui.review.hidden, true, 'invalid text must not enter review');
      assert.equal(ui.active(), input);
      assert.equal(input.value, invalid, 'do not silently replace invalid characters');
      const link = ui.error.children[0];
      assert.match(link.textContent, new RegExp(`retype the ${label}.*invalid characters`, 'i'));
      assert.equal(link.href, '#' + input.id);
      assert.equal(input.attributes['aria-invalid'], 'true');
      assert.equal(input.attributes['aria-describedby'], 'metadata-error');

      const unrelated = input === tag ? value : tag;
      unrelated.focus(); unrelated.fire('input');
      assert.equal(ui.active(), unrelated);
      assert.equal(ui.error.children[0], link);
      assert.equal(link.fire('click').defaultPrevented, true);
      assert.equal(ui.active(), input);
      input.value = stillInvalid; input.fire('input');
      assert.equal(ui.error.children[0], link);
      assert.equal(input.attributes['aria-invalid'], 'true');
      assert.equal(ui.active(), input);
      ui.get('save').fire('click');
      assert.equal(ui.requests.length, 1, 'an invalid draft only makes the initial GET');

      input.value = corrected; input.fire('input');
      assert.equal(ui.error.children.length, 0);
      assert.equal(input.hasAttribute('aria-invalid'), false);
      assert.equal(input.hasAttribute('aria-describedby'), false);
      assert.equal(ui.active(), input);
      assert.equal(ui.review.hidden, true);
      assert.equal(ui.requests.length, 1);

      ui.form.fire('submit');
      assert.equal(ui.review.hidden, false);
      assert.equal(ui.active(), ui.review.querySelector('h2'));
      assert.deepEqual(ui.get('after').children.map(el => el.textContent), [
        'Tag', 'oak😀\uFFFD', 'Batch🧪\uFFFD (text)', ' 001😀\uFFFD ',
      ]);
      assert.equal(ui.requests.length, 1, 'review does not persist');
      ui.get('save').fire('click'); await settle();
      assert.equal(ui.requests.length, 2);
      const {url, options} = ui.requests[1];
      assert.equal(url, '/owner/metadata');
      assert.equal(options.method, 'POST');
      assert.deepEqual(JSON.parse(options.body), {
        tags: ['oak😀\uFFFD'], fields: [['Batch🧪\uFFFD', 'text', ' 001😀\uFFFD ']],
        csrf: 'csrf-token', bottle: 'bottle-id', revision: '9007199254740993', confirm: true,
      });
    });
  }
}

test('metadata still rejects Unicode whitespace and enforces UTF-8 byte limits', async () => {
  const ui = await open({tags: ['oak'], fields: [['Batch', 'text', '001']]});
  for (const [label, control] of metadataTextInputs) {
    const max = label === 'text value' ? 1024 : 64;
    const input = control(ui);
    input.value = '\u0085 \t';
    ui.form.fire('submit');
    assert.equal(ui.review.hidden, true);
    assert.equal(ui.active(), input);
    assert.match(ui.error.children[0].textContent, new RegExp(`${max} UTF-8 bytes`));
    const atLimit = '😀'.repeat(max / 4);
    input.value = atLimit + ' '; input.fire('input');
    assert.equal(input.attributes['aria-invalid'], 'true', 'check bytes before trimming');
    input.value = atLimit; input.fire('input');
    assert.equal(input.hasAttribute('aria-invalid'), false);
  }
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.requests.length, 1);
});
