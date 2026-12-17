// Run with node --test tests/owner-tasting.test.cjs. Uses the editor template contract, not a real browser.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const nativePage = {nativeDesktop: '',
  nativeRecovery: 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.'};

function setup(reply = async () => ({type: 'opaqueredirect'}), selectedIndex = 1, pageDataset = {}) {
  let focused, documentFocused = true, visibilityState = 'visible', focusEffects = 0;
  class Element extends EventTarget {
    constructor(tag, id) {
      super();
      Object.assign(this, {tag, id, children: [], value: '', attributes: {}, dataset: {}, textContent: ''});
    }
    set innerHTML(_) { assert.fail('render tasting and bottle text without parsing markup'); }
    append(...children) {
      for (const child of children) { child.parent = this; this.children.push(child); }
    }
    replaceChildren(...children) {
      for (const child of this.children) child.parent = null;
      this.children = [];
      this.append(...children);
    }
    replaceWith(element) {
      const siblings = this.parent.children;
      siblings.splice(siblings.indexOf(this), 1, element);
      element.parent = this.parent;
      this.parent = null;
    }
    remove() {
      const siblings = this.parent.children;
      siblings.splice(siblings.indexOf(this), 1);
      this.parent = null;
    }
    get childElementCount() { return this.children.length; }
    get nextElementSibling() {
      const siblings = this.parent.children;
      return siblings[siblings.indexOf(this) + 1] ?? null;
    }
    get isConnected() { return this === main || Boolean(this.parent?.isConnected); }
    focus() { focused = this; this.scrolled = false; focusEffects++; }
    scrollIntoView({block}) { this.scrolled = block === 'nearest'; focusEffects++; }
    setAttribute(key, val) { this.attributes[key] = val; }
    getAttribute(key) { return this.attributes[key] ?? null; }
    removeAttribute(key) { delete this.attributes[key]; }
    querySelectorAll(selector) {
      if (selector === '[id^="release-"] .bottle-id') {
        return this.children.flatMap(child => [
          ...(child.id?.startsWith('release-') ? child.querySelectorAll('.bottle-id') : []),
          ...child.querySelectorAll(selector),
        ]);
      }
      const parts = selector.split(',').map(s => s.trim());
      return this.children.flatMap(child => [
        ...(parts.some(part => part.startsWith('#') ? child.id === part.slice(1) : part.startsWith('.') ? child.className === part.slice(1) : child.tag === part) ? [child] : []),
        ...child.querySelectorAll(selector),
      ]);
    }
    querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null; }
    fire(type) {
      if (type === 'click' && this.disabled) return;
      const event = new Event(type, {cancelable: true});
      Object.defineProperty(event, 'target', {value: this});
      this.dispatchEvent(event);
      if (type === 'input' || type === 'change') for (let node = this.parent; node; node = node.parent) node.dispatchEvent(event);
      return event;
    }
  }

  const main = new Element('main');
  const heading = new Element('h1'), selected = new Element('strong', 'selected');
  const selectedLabel = Object.assign(new Element('span', 'selected-label'), {textContent: 'Selected bottle:'});
  const selection = new Element('p');
  selection.append(selectedLabel, selected);
  const form = Object.assign(new Element('form'), {action: 'http://localhost:9090/owner/tastings'});
  const error = new Element('p', 'tasting-error'), tags = new Element('div', 'tags');
  const add = Object.assign(new Element('button', 'add-tag'), {type: 'button'});
  const date = new Element('input', 'date'), rating = new Element('input', 'rating');
  rating.setAttribute('aria-describedby', 'rating-help');
  const fields = Object.assign(new Element('fieldset'), {hidden: true, disabled: true});
  fields.append(date, rating, ...['nose', 'palate', 'finish', 'notes'].map(id => new Element('textarea', id)), tags, add);
  form.append(error, fields);
  const review = Object.assign(new Element('section', 'review'), {hidden: true});
  const reviewHeading = new Element('h2'), after = new Element('dl', 'after');
  const edit = new Element('button', 'edit'), save = new Element('button', 'save');
  const readback = Object.assign(new Element('div', 'tasting-readback'), {hidden: true});
  readback.append(new Element('code', 'tasting-readback-bottle'), new Element('code', 'tasting-readback-id'),
    Object.assign(new Element('p', 'tasting-readback-help'), {hidden: true}));
  review.append(reviewHeading, after, edit, save, readback);
  const result = new Element('p', 'result'), returnLink = new Element('a', 'return');
  const nav = new Element('nav');
  const collectionLink = new Element('a', 'collection-link');
  nav.append(collectionLink);
  const content = new Element('fragment');
  const reference = new Element('details', 'release-reference');
  reference.append(new Element('summary'), Object.assign(new Element('p', 'release-id'), {className: 'bottle-id'}));
  content.append(nav, heading, selection, reference, form, review, result, returnLink);
  const title = 'Sample <Rye> A & B';
  const buttons = ['1', '2'].map((digit, i) => {
    const card = new Element('li'), button = new Element('button');
    const release = new Element('div', `release-${i}`);
    release.append(Object.assign(new Element('h2'), {textContent: title}),
      Object.assign(new Element('p'), {textContent: 'Brand & Co.'}),
      Object.assign(new Element('p'), {className: 'bottle-id', textContent: 'Release ID: <shared&literal>'}));
    card.append(release, Object.assign(new Element('p'), {textContent: 'Open · 500 of 700 mL remaining'}),
      Object.assign(new Element('p'), {className: 'bottle-id', textContent: `Bottle ID: ${digit.repeat(32)}`}),
      Object.assign(new Element('p'), {textContent: `Location: Shelf ${digit}`}), button);
    main.append(card);
    button.dataset = {
      tasting: digit.repeat(32), revision: i ? '9007199254740993' : '1',
      draft: 'abcdef0123454abc8cdef0123456789' + digit,
    };
    button.closest = selector => selector === 'li' ? card : null;
    return button;
  });
  const document = {
    documentElement: Object.assign(new Element('html'), {dataset: {...pageDataset}}),
    querySelector: selector => ({main, '[name=csrf]': {value: 'synthetic-csrf'}, '#tasting-editor': {content}})[selector],
    querySelectorAll: selector => selector === 'button[data-tasting]' ? buttons : [],
    createElement: tag => new Element(tag),
    get activeElement() { return focused; },
    hasFocus: () => documentFocused,
    get visibilityState() { return visibilityState; },
  };
  const requests = [];
  const fetch = (url, options) => { requests.push({url, options}); return reply(); };
  const window = new EventTarget(), origin = 'http://localhost:9090';
  const unexpectedNavigation = () => assert.fail('unexpected navigation');
  const location = {origin, assign: unexpectedNavigation, replace: unexpectedNavigation,
    set href(_) { unexpectedNavigation(); }};
  const script = readFileSync(resolve(__dirname, '../src/web/owner/tasting.js'), 'utf8');
  runInNewContext(script, {document, fetch, location, TextEncoder, window});
  buttons[selectedIndex].fire('click');
  const get = id => main.querySelector('#' + id);
  return {buttons, heading, selected, form, date, rating, error, tags, add, review, reviewHeading, after,
    edit, save, result, returnLink, collectionLink, requests, window, get, focus: () => focused,
    focusEffects: () => focusEffects,
    setDocumentFocus: value => { documentFocused = value; },
    setVisibility: value => { visibilityState = value; }};
}
const settle = () => new Promise(setImmediate);
const input = row => row.querySelector('textarea');
const remove = row => row.querySelector('button').fire('click');
const submit = ui => assert.equal(ui.form.fire('submit').defaultPrevented, true);
function enter(el, value) { el.value = value; el.fire('input'); }
function reviewValues(ui) { return ui.after.querySelectorAll('dd').map(el => el.textContent); }
function addTag(ui, value) {
  ui.add.fire('click');
  const tag = input(ui.tags.children.at(-1));
  enter(tag, value);
  return tag;
}

function assertError(ui, target, extra = '') {
  const link = ui.error.children[0];
  assert.equal(link.href, '#' + target.id);
  assert.equal(target.getAttribute('aria-invalid'), 'true');
  assert.equal(target.getAttribute('aria-describedby'), `${extra}tasting-error`);
  assert.equal(ui.focus(), target);
  assert.equal(target.scrolled, true, 'show the full invalid control');
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.requests.length, 0);
  return link;
}

test('release reference is local and survives review for either same-name purchase', () => {
  for (const index of [0, 1]) {
    const ui = setup(undefined, index);
    const reference = ui.get('release-reference'), id = ui.get('release-id');
    assert.ok(!reference.open);
    assert.equal(id.textContent, 'Release ID: <shared&literal>');
    assert.equal(id.children.length, 0);
    const selected = ui.selected.textContent;
    reference.open = true;
    reference.fire('toggle');
    assert.equal(ui.form.dataset.draftState, undefined);
    assert.equal(ui.requests.length, 0);
    enter(ui.date, '2026-03-18');
    submit(ui);
    assert.equal(ui.selected.textContent, selected);
    assert.equal(id.textContent, 'Release ID: <shared&literal>');
    reference.open = false;
    reference.fire('toggle');
    assert.equal(ui.form.dataset.draftState, 'dirty');
    assert.equal(ui.requests.length, 0);
  }
});

test('adding a flavor tag row is a draft change before typing or review', () => {
  const ui = setup();
  assert.equal(ui.form.dataset.draftState, undefined);
  ui.add.fire('click');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.equal(ui.tags.childElementCount, 1);
  assert.deepEqual(ui.requests, []);
});

test('draft state protects editing, review, pending and unconfirmed saves', async () => {
  let complete;
  const ui = setup(() => new Promise(resolve => { complete = resolve; }));
  assert.equal(ui.form.dataset.draftState, undefined);
  ui.date.fire('change');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  enter(ui.date, '2026-03-18');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  submit(ui);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  ui.save.fire('click');
  assert.equal(ui.form.dataset.draftState, 'saving');
  complete({status: 409});
  await settle();
  assert.equal(ui.form.dataset.draftState, 'uncertain');
});

test('late confirmed save clears state only while the editor remains live', async () => {
  for (const leave of [false, true]) {
    let complete;
    const ui = setup(() => new Promise(resolve => { complete = resolve; }));
    enter(ui.date, '2026-03-18');
    submit(ui);
    ui.save.fire('click');
    if (leave) ui.window.dispatchEvent(new Event('pagehide'));
    complete({type: 'opaqueredirect'});
    await settle();
    assert.equal(ui.form.dataset.draftState, leave ? 'saving' : undefined);
  }
});

test('opening either purchase is local; back to edit, then save sends only the reviewed draft once', async () => {
  const first = setup(undefined, 0);
  assert.equal(first.selected.textContent, `Sample <Rye> A & B · Brand & Co. · Open · 500 of 700 mL remaining · Bottle ID: ${'1'.repeat(32)} · Location: Shelf 1`);
  assert.equal(first.requests.length, 0);
  const ui = setup();
  assert.equal(ui.focus(), ui.heading);
  assert.equal(ui.form.querySelector('fieldset').hidden, false);
  assert.equal(ui.form.querySelector('fieldset').disabled, false);
  assert.equal(ui.selected.textContent, `Sample <Rye> A & B · Brand & Co. · Open · 500 of 700 mL remaining · Bottle ID: ${'2'.repeat(32)} · Location: Shelf 2`);
  assert.equal(ui.requests.length, 0);
  ui.save.fire('click');
  assert.equal(ui.requests.length, 0);

  enter(ui.date, '2000-02-29');
  enter(ui.rating, '0');
  const nose = ui.get('nose'), notes = ui.get('notes');
  const literal = '  <em>Rye</em>\n& smoke  ';
  enter(nose, literal);
  enter(notes, 'First draft');
  addTag(ui, '\u0085ZEST\u00a0');
  addTag(ui, 'zest');
  addTag(ui, ' É<Z> ');
  addTag(ui, 'é');
  addTag(ui, '\u{10000}');
  addTag(ui, '\ue000');
  submit(ui);
  // The collection CSS sets .session form to display:grid, which overrides hidden on the form itself.
  assert.equal(ui.form.parent.hidden, true);
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.focus(), ui.reviewHeading);
  for (const val of [literal, '2000-02-29', '0', 'É<z>', 'zest']) assert.ok(reviewValues(ui).includes(val), val);
  assert.equal(ui.requests.length, 0);

  ui.edit.fire('click');
  assert.equal(ui.form.parent.hidden, false);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.focus(), ui.date);
  assert.equal(nose.value, literal);
  enter(notes, 'Revised\nnotes');
  submit(ui);
  assert.equal(ui.requests.length, 0);
  enter(notes, 'Not reviewed');
  ui.save.fire('click');
  ui.save.fire('click');
  await settle();
  assert.equal(ui.requests.length, 1);
  const [{url, options}] = ui.requests;
  assert.equal(new URL(url, 'http://localhost:9090').href, 'http://localhost:9090/owner/tastings');
  assert.equal(options.method, 'POST');
  assert.equal(options.redirect, 'manual');
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.cache, 'no-store');
  assert.equal(options.referrer, 'http://localhost:9090/');
  assert.equal(options.referrerPolicy, 'same-origin');
  assert.equal(options.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(options.body), {
    csrf: 'synthetic-csrf', confirm: true, draft: ui.buttons[1].dataset.draft, bottle: '2'.repeat(32),
    revision: '9007199254740993', date: '2000-02-29', rating: '0', nose: literal, palate: null,
    finish: null, notes: 'Revised\nnotes', tags: ['zest', 'É<z>', 'é', '\ue000', '\u{10000}'],
  });
  assert.equal(ui.result.textContent, 'Tasting saved.');
  assert.equal(ui.focus(), ui.result);
});

test('only Gregorian dates pass; linked date error survives unrelated and still-invalid edits', async () => {
  const ui = setup();
  for (const value of ['', '0000-01-01', '1900-02-29', '2024-04-31', '2024-01-00', '2024-13-01',
    '2024-2-29', '2024-02-29\n', '10000-01-01', '２０２４-02-29']) {
    enter(ui.date, value);
    submit(ui);
    assertError(ui, ui.date);
  }
  const link = ui.error.children[0];
  link.focus();
  assert.equal(link.fire('click').defaultPrevented, true);
  assert.equal(ui.focus(), ui.date);
  enter(ui.date, '2100-02-29');
  ui.rating.focus();
  enter(ui.rating, '9.9');
  assert.equal(ui.error.children[0], link);
  assert.equal(ui.focus(), ui.rating);
  enter(ui.date, '0001-01-01');
  assert.equal(ui.date.getAttribute('aria-invalid'), null);
  assert.equal(ui.error.children.length, 0);
  assert.equal(ui.focus(), ui.rating, 'correction does not steal focus');
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.requests.length, 0);
  enter(ui.rating, '');
  submit(ui);
  ui.save.fire('click');
  await settle();
  const body = JSON.parse(ui.requests[0].options.body);
  assert.equal(body.date, '0001-01-01');
  assert.equal(body.rating, null);
  assert.deepEqual(body.tags, []);
});

test('ratings reject non-decimal, overprecise and out-of-range input without losing the existing hint', () => {
  const ui = setup();
  enter(ui.date, '9999-12-31');
  for (const value of [' ', ' 7.5', '7.5\n', '.5', '7.', '+7', '-0', '1e0', '0x7', '7,5', '７', '9.90', '10.1', '11']) {
    enter(ui.rating, value);
    submit(ui);
    assertError(ui, ui.rating, 'rating-help ');
  }
  for (const value of ['000.0', '07.5', '9.9', '10', '0010.0']) {
    enter(ui.rating, value);
    assert.equal(ui.rating.getAttribute('aria-describedby'), 'rating-help');
    assert.equal(ui.rating.getAttribute('aria-invalid'), null);
    assert.equal(ui.error.children.length, 0);
    submit(ui);
    assert.equal(ui.review.hidden, false, value);
    ui.edit.fire('click');
  }
  assert.equal(ui.requests.length, 0);
});

test('every optional observation enforces its UTF-8 limit and preserves all valid bytes', async () => {
  const ui = setup();
  enter(ui.date, '2024-02-29');
  const atLimit = 'é'.repeat(8192);
  for (const id of ['nose', 'palate', 'finish', 'notes']) {
    const field = ui.get(id);
    for (const value of [atLimit + 'x', '\u0085\n ', 'a\0b', '\ud800']) {
      enter(field, value);
      submit(ui);
      assertError(ui, field);
    }
    enter(field, atLimit);
    assert.equal(field.getAttribute('aria-invalid'), null);
  }
  submit(ui);
  assert.ok(reviewValues(ui).includes(atLimit));
  ui.save.fire('click');
  await settle();
  const body = JSON.parse(ui.requests[0].options.body);
  for (const id of ['nose', 'palate', 'finish', 'notes']) assert.equal(body[id], atLimit);
});

test('tag rows have unique labels, a 32-row cap, and predictable focus and error recovery', () => {
  const ui = setup();
  enter(ui.date, '2024-03-01');
  const boundary = 'é'.repeat(32);
  const first = addTag(ui, boundary);
  assert.equal(ui.focus(), first);
  const second = addTag(ui, ' ' + boundary);
  const third = addTag(ui, 'OK');
  submit(ui);
  const link = assertError(ui, second);
  enter(second, '\u0085');
  assert.equal(ui.error.children[0], link);
  remove(ui.tags.children[0]);
  assert.equal(ui.focus(), second);
  assert.equal(ui.error.children[0], link);
  remove(ui.tags.children[0]);
  assert.equal(ui.focus(), third);
  assert.equal(ui.error.children.length, 0);
  assert.equal(second.getAttribute('aria-invalid'), null);
  remove(ui.tags.children[0]);
  assert.equal(ui.focus(), ui.add);
  const all = [first, second, third];
  for (let i = 0; i < 32; i++) all.push(addTag(ui, boundary));
  assert.equal(ui.tags.childElementCount, 32);
  assert.equal(ui.add.disabled, true);
  ui.add.fire('click');
  assert.equal(ui.tags.childElementCount, 32);
  for (const row of ui.tags.children) {
    assert.equal(row.querySelector('label').htmlFor, input(row).id);
    assert.equal(row.querySelector('button').type, 'button');
  }
  assert.equal(new Set(all.map(el => el.id)).size, all.length);
  remove(ui.tags.children[31]);
  assert.equal(ui.add.disabled, false);
  assert.equal(ui.focus(), ui.add);
  addTag(ui, '\ufeff'); // Rust whitespace excludes BOM; do not use JS String.trim().
  submit(ui);
  assert.equal(ui.review.hidden, false);
  assert.deepEqual(reviewValues(ui).filter(value => [boundary, '\ufeff'].includes(value)), [boundary, '\ufeff']);
  assert.equal(ui.requests.length, 0);
});

for (const [description, response, message] of [
  ['non-redirect success', async () => ({type: 'basic', status: 200}), /Save not confirmed.*Do not resubmit.*Keep this tasting ID/i],
  ['lost response', async () => { throw new Error('synthetic transport failure'); }, /Save not confirmed.*Do not resubmit.*Keep this tasting ID/i],
  ['stale or replayed draft', async () => ({status: 409}), /changed|already saved/i],
  ['missing bottle', async () => ({status: 404}), /unavailable/i],
  ['expired session', async () => ({status: 401}), 'Session expired. Restart Caskhead to sign in.'],
]) {
  test(`browser ${description} retains recovery and does not offer a duplicate save`, async () => {
    const ui = setup(response);
    enter(ui.date, '2026-03-18');
    submit(ui);
    const selection = ui.selected.textContent;
    ui.save.fire('click');
    assert.equal(ui.get('tasting-readback').hidden, true, 'no native ID display while saving in the browser');
    await settle();
    assert.equal(ui.form.dataset.draftState, 'uncertain');
    const tastingId = ui.buttons[1].dataset.draft;
    if (typeof message === 'string') {
      assert.equal(ui.result.textContent, message);
    } else {
      assert.match(ui.result.textContent, message);
      assert.ok(ui.result.textContent.includes(tastingId));
      assert.match(ui.result.textContent, /Tasting history/);
    }
    assert.equal(ui.selected.textContent, selection);
    assert.equal(ui.get('selected-label').textContent, 'Selected bottle:');
    assert.equal(ui.get('tasting-readback').hidden, true);
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.focus(), ui.result);
    assert.equal(ui.edit.disabled, true);
    assert.equal(ui.save.disabled, true);
    ui.edit.fire('click');
    submit(ui);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 1);
  });
}

for (const [description, respond, status] of [
  ['409 conflict', complete => complete({status: 409}), /changed|already saved/i],
  ['404 missing bottle', complete => complete({status: 404}), /unavailable/i],
  ['lost reply', (_, reject) => reject(new Error('synthetic lost reply')), /Save not confirmed/],
  ['unexpected reply', complete => complete({status: 200}), /Save not confirmed/],
  ['401 disconnect', complete => complete({status: 401}), /^Desktop disconnected\./],
]) {
  test(`native ${description} keeps the exact proposed tasting ID in the locked review, not the status`, async () => {
    let complete, reject;
    let atSend;
    const ui = setup(() => {
      atSend = {hidden: readback.hidden, tasting: id.textContent, bottle: bottleId.textContent};
      return new Promise((resolve, fail) => { complete = resolve; reject = fail; });
    }, 1, nativePage);
    enter(ui.date, '2026-03-18');
    enter(ui.get('notes'), 'Synthetic reviewed notes');
    submit(ui);
    const selection = ui.selected.textContent;
    const values = reviewValues(ui);
    const readback = ui.review.querySelector('#tasting-readback');
    const id = readback.querySelector('#tasting-readback-id');
    const bottleId = readback.querySelector('#tasting-readback-bottle');
    const help = readback.querySelector('#tasting-readback-help');
    assert.equal(readback.hidden, true, 'do not show a proposal before Save tasting');
    ui.save.fire('click');
    const {draft, bottle} = JSON.parse(ui.requests[0].options.body);
    assert.deepEqual(atSend, {hidden: false, tasting: draft, bottle}, 'show both submitted IDs before dispatch');
    assert.equal(help.hidden, true, 'do not show uncertainty guidance while saving');
    assert.equal(ui.result.textContent, 'Saving…');
    assert.equal(ui.get('selected-label').textContent, 'Selected bottle:');
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.edit.disabled, true);
    assert.equal(ui.save.disabled, true);
    assert.equal(ui.focus(), ui.result);
    const effects = ui.focusEffects();
    respond(complete, reject);
    await settle();
    assert.match(ui.result.textContent, status);
    assert.ok(!ui.result.textContent.includes(draft), 'do not announce the proposed tasting ID');
    assert.ok(!ui.result.textContent.includes(bottle), 'do not announce the selected Bottle ID');
    assert.match(ui.result.textContent, /Do not resubmit.*review/i);
    if (description === '401 disconnect') assert.ok(ui.result.textContent.startsWith(nativePage.nativeRecovery));
    assert.match(draft, /^[a-f0-9]{32}$/);
    assert.equal(draft, ui.buttons[1].dataset.draft);
    assert.equal(id.textContent, draft);
    assert.equal(bottleId.textContent, bottle);
    assert.equal(readback.hidden, false);
    assert.equal(help.hidden, false, 'show manual history guidance for the unconfirmed save');
    assert.equal(ui.get('selected-label').textContent, 'Bottle when opened (may be out of date):');
    assert.equal(ui.selected.textContent, selection);
    assert.deepEqual(reviewValues(ui), values);
    assert.equal(ui.form.dataset.draftState, 'uncertain');
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.focus(), ui.result);
    assert.equal(ui.focusEffects(), effects + 1, 'keep the focused status visible without refocusing');
    assert.equal(ui.edit.disabled, true);
    assert.equal(ui.save.disabled, true);
    ui.edit.fire('click');
    submit(ui);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 1, 'do not replay the write or fetch history automatically');
  });
}

function checkBothModes(name, run) {
  test(`browser: ${name}`, () => run(undefined));
  test(`native: ${name}`, () => run(nativePage));
}

checkBothModes('a delayed tasting save does not take focus from cellar navigation', async page => {
  let complete;
  const ui = setup(() => new Promise(resolve => { complete = resolve; }), 1, page);
  enter(ui.date, '2026-03-18');
  submit(ui);
  ui.save.fire('click');
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.result.textContent, 'Saving…');
  assert.ok(ui.focus() === ui.result, 'announce the pending save');
  ui.collectionLink.focus();
  complete({type: 'opaqueredirect'});
  await settle();
  assert.equal(ui.result.textContent, 'Tasting saved.');
  assert.equal(ui.get('tasting-readback').hidden, true);
  assert.equal(ui.get('tasting-readback-id').textContent, '');
  assert.equal(ui.get('tasting-readback-bottle').textContent, '');
  assert.equal(ui.get('tasting-readback-help').hidden, true);
  assert.equal(ui.get('selected-label').textContent, 'Selected bottle:');
  assert.ok(ui.focus() === ui.collectionLink, 'leave focus on the collection link');
  assert.equal(ui.collectionLink.scrolled, false);
});

for (const target of ['result', 'returnLink']) {
  for (const inactive of ['unfocused', 'hidden']) {
    checkBothModes(`lost save response updates ${inactive} page without scrolling ${target}`, async page => {
      let reject;
      const ui = setup(() => new Promise((_, fail) => { reject = fail; }), 1, page);
      enter(ui.date, '2026-03-18');
      submit(ui);
      ui.save.fire('click');
      if (target === 'returnLink') ui.returnLink.focus();
      assert.equal(ui.focus(), ui[target]);
      const effects = ui.focusEffects();
      if (inactive === 'unfocused') ui.setDocumentFocus(false);
      else ui.setVisibility('hidden');
      reject(new Error('synthetic lost response'));
      await settle();
      assert.match(ui.result.textContent, /Save not confirmed.*Do not resubmit/);
      const id = ui.buttons[1].dataset.draft;
      assert.equal(ui.result.textContent.includes(id), !page);
      assert.equal(ui.get('tasting-readback-id').textContent, page ? id : '');
      assert.equal(ui.focus(), ui[target]);
      assert.equal(ui.focusEffects(), effects, 'the reply must not call focus or scroll');
      ui.save.fire('click');
      assert.equal(ui.requests.length, 1);
    });
  }
  checkBothModes(`foreground lost response keeps ${target} visible`, async page => {
    let reject;
    const ui = setup(() => new Promise((_, fail) => { reject = fail; }), 1, page);
    enter(ui.date, '2026-03-18');
    submit(ui);
    ui.save.fire('click');
    if (target === 'returnLink') ui.returnLink.focus();
    assert.equal(ui.focus(), ui[target]);
    const effects = ui.focusEffects();
    reject(new Error('synthetic lost response'));
    await settle();
    assert.match(ui.result.textContent, /Save not confirmed/);
    assert.equal(ui.focus(), ui[target]);
    assert.equal(ui.focusEffects(), effects + 1, 'the reply scrolls once without refocusing');
    assert.equal(ui[target].scrolled, true);
    assert.equal(ui.requests.length, 1);
  });
}

for (const outcome of ['saved', 'lost']) {
  for (const departure of ['pagehide', 'Leave page before pagehide']) {
    checkBothModes(`${departure} suppresses late ${outcome} updates and scroll`, async page => {
      let complete, reject;
      const ui = setup(() => new Promise((resolve, fail) => { complete = resolve; reject = fail; }), 1, page);
      enter(ui.date, '2026-03-18');
      submit(ui);
      ui.save.fire('click');
      assert.equal(ui.requests.length, 1);
      const review = () => ({
        hidden: ui.get('tasting-readback').hidden,
        tasting: ui.get('tasting-readback-id').textContent,
        bottle: ui.get('tasting-readback-bottle').textContent,
        helpHidden: ui.get('tasting-readback-help').hidden,
        label: ui.get('selected-label').textContent,
      });
      const pendingReview = review();
      ui.returnLink.focus(); // Normally the reply would keep this focused link in view.
      const effects = ui.focusEffects();
      if (departure === 'pagehide') ui.window.dispatchEvent(new Event('pagehide'));
      else ui.form.dataset.leaveRequested = 'true'; // Shared link guard sets this before navigating.
      if (outcome === 'saved') complete({type: 'opaqueredirect'});
      else reject(new Error('synthetic lost response'));
      await settle();
      assert.equal(ui.form.dataset.draftState, 'saving');
      assert.equal(ui.result.textContent, 'Saving…');
      assert.deepEqual(review(), pendingReview);
      assert.equal(ui.focus(), ui.returnLink);
      assert.equal(ui.focusEffects(), effects, 'no late focus or scroll');
      ui.save.fire('click');
      assert.equal(ui.requests.length, 1);
    });
  }
}
