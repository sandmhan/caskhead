// Run the shipped module against simulated controls and transport; no server or browser.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const path = `${__dirname}/../src/web/owner/flight_actions.js`;
const origin = 'http://127.0.0.1:9090';
const flight = '0123456789abcdef'.repeat(2);
const revision = '9223372036854775807';
const csrf = 'a1'.repeat(32);
const flightPath = `/owner/flights/${flight}`;
const desktopRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';

function setup({reply = async () => ({status: 204}), metadata = {}, scoring = true, count = 24, nativeRecovery} = {}) {
  let focused, documentFocused = true;
  class Element extends EventTarget {
    parentElement = null;
    hidden = false;
    disabled = false;
    isConnected = true;
    textContent = '';
    children = {};
    attributes = new Map();
    querySelector(selector) { return this.children[selector] ?? null; }
    set innerHTML(_) { assert.fail('use literal text'); }
    append(child) { child.parentElement = this; }
    replaceWith(next) { next.parentElement = this.parentElement; this.parentElement = null; }
    focus() { focused = this; this.scrolled = false; }
    scrollIntoView({block}) { this.scrolled = block === 'nearest'; }
    getAttribute(key) { return this.attributes.get(key) ?? null; }
    setAttribute(key, value) { this.attributes.set(key, value); }
    removeAttribute(key) { this.attributes.delete(key); }
    fire(type) {
      const event = new Event(type, {cancelable: true});
      // Dispatch even on hidden or disabled controls to check the JS guards.
      this.dispatchEvent(event);
      return event;
    }
  }
  const form = new Element();
  new Element().append(form);
  form.dataset = {csrf, flight, revision, ...metadata};
  const slot = Object.assign(new Element(), {
    value: '1', options: Array.from({length: count}, (_, i) => ({value: String(i + 1)})),
  });
  const rating = Object.assign(new Element(), {value: ''});
  rating.setAttribute('aria-describedby', 'rating-help');
  const score = new Element(), clear = new Element(), reveal = new Element();
  form.children = {'[name=slot]': slot, '[name=rating]': rating, '#score': score, '#clear': clear, '#reveal': reveal};
  const heading = new Element(), summary = new Element(), edit = new Element(), confirm = new Element();
  const review = Object.assign(new Element(), {
    hidden: true, children: {h2: heading, p: summary, '#flight-edit': edit, '#flight-confirm': confirm},
  });
  const problem = Object.assign(new Element(), {id: 'flight-problem'}), progress = new Element();
  const reload = Object.assign(new Element(), {hidden: true, href: flightPath});
  const page = {'#scoring': scoring ? form : null, '#flight-review': review, '#flight-problem': problem,
    '#flight-progress': progress, '#flight-reload': reload};
  const collection = Object.assign(new Element(), {href: '/owner/collection'});
  const document = {
    documentElement: {dataset: nativeRecovery === undefined ? {} : {nativeRecovery}},
    querySelector: selector => page[selector] ?? null,
    createElement: () => new Element(),
    hasFocus: () => documentFocused,
    // Hiding the review removes its heading from the document's active focus.
    get activeElement() { return focused === heading && review.hidden ? null : focused; },
  };
  const requests = [];
  const fetch = (url, options) => { requests.push({url, options, draftState: form.dataset.draftState}); return reply(); };
  let reloads = 0;
  const location = {origin, reload() { reloads += 1; }};
  const window = new EventTarget();
  runInNewContext(readFileSync(path, 'utf8'), {document, fetch, location, window});
  return {form, slot, rating, score, clear, reveal, review, heading, summary, edit, confirm, problem, progress, reload,
    requests, window, collection, deactivate: () => { documentFocused = false; },
    reloads: () => reloads, focused: () => document.activeElement};
}

function focusIs(ui, element) {
  assert.equal(ui.focused(), element);
  assert.equal(element.scrolled, true);
}

function body(ui) {
  return JSON.parse(ui.requests[0].options.body);
}

const settle = () => new Promise(setImmediate);
const base = {csrf, confirm: true, flight, revision};

function pendingChange(action) {
  let respond, disconnect;
  const ui = setup({reply: () => new Promise((resolve, reject) => {
    respond = status => resolve({status});
    disconnect = () => reject(new Error('lost reply after sending the confirmed change'));
  })});
  ui.slot.value = '2';
  ui.rating.value = '7.5';
  ui[action].fire('click');
  ui.confirm.fire('click');
  return {ui, respond, disconnect};
}

for (const [name, source, reviewId, buttons] of [
  ['draw', 'flights.html', 'review', [
    '<button type="button" id="edit">Edit choices</button>',
    '<button type="button" id="confirm">Draw and save flight</button>',
  ]],
  ['host score, clear and reveal', 'flight_controls.rs', 'flight-review', [
    '<button type="button" id="flight-edit">Edit</button>',
    '<button type="button" id="flight-confirm" aria-describedby="flight-summary">Confirm</button>',
  ]],
]) {
  test(`${name} review groups only Edit then confirmation for focus spacing`, () => {
    const markup = readFileSync(`${__dirname}/../src/web/owner/${source}`, 'utf8').replaceAll('\\"', '"');
    const review = markup.match(new RegExp(`<section id="${reviewId}"[^>]*>([\\s\\S]*?)</section>`));
    assert.ok(review, 'missing review section');
    const actions = review[1].match(/<\/p>\s*<div class="review-actions">([\s\S]*?)<\/div>\s*$/);
    assert.ok(actions, 'missing review-actions wrapper after the summary');
    assert.equal(actions[1].trim().replace(/>\s+</g, '><'), buttons.join(''));
  });
}

test('owner CSS hides the recovery link until the script offers manual reload', () => {
  const css = readFileSync(`${__dirname}/../src/web/owner/collection.css`, 'utf8');
  // The owner stylesheet sets display on all links, overriding the browser's hidden default.
  assert.match(css, /#flight-reload\[hidden\]\s*\{\s*display:\s*none;\s*\}/);
});

for (const [field, event, value] of [['slot', 'change', '2'], ['rating', 'input', '7.5']]) {
  test(`editing the ${field} marks a pristine scoring form dirty without writing`, () => {
    const ui = setup();
    assert.equal(ui.form.dataset.draftState, undefined);
    ui[field].value = value;
    ui[field].fire(event);
    assert.equal(ui.form.dataset.draftState, 'dirty');
    assert.equal(ui.requests.length, 0);
  });
}

test('score reviews and edits without writes, then confirms the reviewed zero once and reloads on 204', async () => {
  let respond;
  const ui = setup({reply: () => new Promise(resolve => { respond = resolve; })});
  assert.equal(ui.form.fire('submit').defaultPrevented, true);
  ui.confirm.fire('click');
  ui.slot.value = '5';
  ui.rating.value = '7.5';
  ui.score.fire('click');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.form.parentElement.hidden, true);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.match(ui.summary.textContent, /slot 5\b.*7\.5/i);
  focusIs(ui, ui.heading);
  assert.equal(ui.requests.length, 0);

  ui.edit.fire('click');
  focusIs(ui, ui.score);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.form.parentElement.hidden, false);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.equal(ui.rating.value, '7.5');
  ui.confirm.fire('click');
  assert.equal(ui.requests.length, 0);
  ui.slot.value = '24';
  ui.rating.value = '0';
  ui.score.fire('click');
  assert.match(ui.summary.textContent, /slot 24\b.*0\.0/i);
  ui.slot.value = '1';
  ui.rating.value = '10.0';
  ui.clear.fire('click');
  ui.reveal.fire('click');
  ui.confirm.fire('click');
  ui.confirm.fire('click');
  ui.edit.fire('click');
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.confirm.disabled, true);
  assert.equal(ui.edit.disabled, true);
  focusIs(ui, ui.heading);
  assert.match(ui.progress.textContent, /saving/i);
  assert.equal(ui.reload.hidden, true);
  assert.equal(ui.reloads(), 0);

  const [{url, options, draftState}] = ui.requests;
  assert.equal(draftState, 'saving');
  ui.rating.fire('input');
  assert.equal(ui.form.dataset.draftState, 'saving');
  assert.equal(url, '/owner/flights/change');
  assert.equal(options.method, 'POST');
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.credentials, 'same-origin');
  assert.equal(options.cache, 'no-store');
  assert.equal(options.redirect, 'manual');
  assert.equal(options.referrer, origin + '/');
  assert.equal(options.referrerPolicy, 'same-origin');
  assert.equal(options.headers['Content-Type'], 'application/json');
  assert.deepEqual(body(ui), {...base, action: 'score', slot: 24, rating: '0.0'});
  respond({status: 204});
  await settle();
  assert.equal(ui.form.dataset.draftState, undefined);
  assert.equal(ui.reloads(), 1);
  assert.equal(ui.requests.length, 1);
});

test('clear reviews the selected slot and removes its rating, not the input rating or zero', async () => {
  const ui = setup();
  ui.slot.value = '2';
  ui.rating.value = '7.5';
  ui.clear.fire('click');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.match(ui.summary.textContent, /clear.*slot 2\b/i);
  assert.match(ui.summary.textContent, /no rating/i);
  assert.doesNotMatch(ui.summary.textContent, /7\.5/);
  focusIs(ui, ui.heading);
  assert.equal(ui.requests.length, 0);
  ui.confirm.fire('click');
  assert.deepEqual(body(ui), {...base, action: 'clear', slot: 2});
  await settle();
  assert.equal(ui.reloads(), 1);
});

test('revealing explicitly warns that scoring closes permanently and sends neither slot nor rating', async () => {
  const ui = setup();
  ui.slot.value = '';
  ui.rating.value = 'not a score';
  ui.reveal.fire('click');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.match(ui.summary.textContent, /reveal/i);
  assert.match(ui.summary.textContent, /permanently closes scoring/i);
  focusIs(ui, ui.heading);
  assert.equal(ui.requests.length, 0);
  ui.confirm.fire('click');
  assert.deepEqual(body(ui), {...base, action: 'reveal'});
  await settle();
  assert.equal(ui.reloads(), 1);
});

test('invalid slot or score stays in the editor with linked field focus; exact decimals need no rounding', async () => {
  const ui = setup({count: 3});
  ui.rating.value = '10.0';
  for (const value of ['', '0', '25', '4', '01', '1e0', '1\n']) {
    ui.slot.value = value;
    ui.clear.fire('click');
    assert.match(ui.problem.textContent, /slot/i);
    assert.equal(ui.slot.getAttribute('aria-invalid'), 'true');
    assert.equal(ui.slot.getAttribute('aria-describedby'), 'flight-problem');
    focusIs(ui, ui.slot);
    assert.equal(ui.review.hidden, true);
  }
  ui.slot.value = '3';
  ui.slot.fire('change');
  assert.equal(ui.slot.getAttribute('aria-describedby'), null);
  assert.equal(ui.problem.textContent, '');
  for (const value of ['', ' 7.0', '7.0\n', '1e1', '+1', '-0', '1,5', '.5', '1.', '1.50', '10.1', '11']) {
    ui.rating.value = value;
    ui.score.fire('click');
    assert.match(ui.problem.textContent, /rating/i);
    assert.equal(ui.rating.getAttribute('aria-invalid'), 'true');
    assert.equal(ui.rating.getAttribute('aria-describedby'), 'rating-help flight-problem');
    focusIs(ui, ui.rating);
    assert.equal(ui.review.hidden, true);
  }
  ui.slot.fire('change');
  ui.rating.value = '010.1';
  ui.rating.fire('input');
  assert.equal(ui.rating.getAttribute('aria-invalid'), 'true');
  assert.equal(ui.requests.length, 0);
  ui.rating.value = '010.0';
  ui.rating.fire('input');
  assert.equal(ui.problem.textContent, '');
  assert.equal(ui.rating.getAttribute('aria-invalid'), null);
  assert.equal(ui.rating.getAttribute('aria-describedby'), 'rating-help');
  ui.score.fire('click');
  assert.match(ui.summary.textContent, /slot 3\b.*10\.0/i);
  ui.confirm.fire('click');
  assert.deepEqual(body(ui), {...base, action: 'score', slot: 3, rating: '10.0'});
  await settle();
});

test('empty 422 focuses the error, preserves the draft and requires a new review before another write', async () => {
  const ui = setup({reply: async () => ({status: ui.requests.length === 1 ? 422 : 204})});
  ui.rating.value = '7.5';
  ui.score.fire('click');
  ui.confirm.fire('click');
  ui.form.dataset.leaveRequested = 'true'; // Simulate departure requested, but not completed.
  await settle();
  focusIs(ui, ui.problem);
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.match(ui.problem.textContent, /invalid/i);
  assert.equal(ui.progress.textContent, '');
  assert.equal(ui.reloads(), 0);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.rating.value, '7.5');
  ui.confirm.fire('click');
  assert.equal(ui.requests.length, 1);
  ui.rating.value = '7.6';
  ui.score.fire('click');
  assert.match(ui.summary.textContent, /7\.6/);
  assert.equal(ui.requests.length, 1);
  ui.confirm.fire('click');
  assert.equal(ui.requests.length, 2);
  await settle();
  assert.equal(ui.reloads(), 1);
});

test('only private native reviews retain the Flight ID outside live feedback after a lost reply', async () => {
  for (const action of ['score', 'clear', 'reveal']) for (const native of [true, false]) {
    const ui = setup({nativeRecovery: native ? 'Reopen Caskhead.' : undefined,
      reply: async () => { throw new Error('lost reply'); }});
    ui.rating.value = '8';
    ui[action].fire('click');
    const review = ui.summary.textContent;
    assert.equal(review.includes(`Flight ID: ${flight}`), native);
    ui.confirm.fire('click');
    assert.equal(ui.summary.textContent, review);
    await settle();
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.summary.textContent, review);
    assert.equal(ui.problem.textContent.includes(flight), false);
    assert.equal(ui.progress.textContent.includes(flight), false);
    assert.equal(ui.reload.href, flightPath);
    ui.confirm.fire('click');
    assert.equal(ui.requests.length, 1);
    assert.equal(body(ui).flight, flight);
  }
});

test('session failures retain browser wording and native recovery without disguising denial', async () => {
  for (const native of [false, true]) for (const status of [401, 403]) {
    const ui = setup({reply: async () => ({status}), nativeRecovery: native ? desktopRecovery : undefined});
    ui.reveal.fire('click');
    ui.confirm.fire('click');
    await settle();
    const message = ui.problem.textContent;
    const disconnected = native && status === 401;
    if (disconnected) {
      assert.equal(message, `${desktopRecovery} Do not resubmit. Note the saved Flight ID before closing. After reopening, check Saved flights for that exact ID in the same collection.`);
      assert.ok(ui.summary.textContent.includes(`Saved Flight ID: ${flight}`));
      assert.ok(!message.includes(flight));
    } else {
      if (status === 401) assert.ok(message.startsWith('Your owner session expired.'));
      else assert.match(message, /not authorized/i);
      assert.match(message, /reload the flight to check its current state/i);
    }
    assert.equal(ui.form.dataset.draftState, 'uncertain');
    assert.equal(ui.reload.hidden, disconnected, 'only offer in-window readback when not disconnected');
    focusIs(ui, ui.problem);
    ui.confirm.fire('click');
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.reloads(), 0);
  }
});

test('native score, clear and reveal keep the exact saved Flight ID in pending and unconfirmed reviews only', async () => {
  for (const action of ['score', 'clear', 'reveal']) for (const native of [false, true]) {
    let loseReply;
    const ui = setup({nativeRecovery: native ? desktopRecovery : undefined,
      reply: () => new Promise((_, reject) => { loseReply = reject; })});
    ui.rating.value = '7.5';
    ui[action].fire('click');
    const reviewed = ui.summary.textContent;
    assert.equal(reviewed.includes(`Saved Flight ID: ${flight}`), native);
    assert.equal(ui.requests.length, 0);
    ui.confirm.fire('click');
    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.equal(ui.summary.textContent, reviewed);
    assert.equal(ui.progress.textContent.includes(flight), false);
    assert.equal(body(ui).flight, flight);
    loseReply(new Error('lost reply'));
    await settle();
    assert.equal(ui.form.dataset.draftState, 'uncertain');
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.summary.textContent, reviewed);
    assert.equal(ui.problem.textContent.includes(flight), false);
    assert.equal(ui.reload.hidden, false);
    assert.equal(ui.reload.href, flightPath);
    ui.edit.fire('click');
    ui.confirm.fire('click');
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.reloads(), 0);
  }
});

for (const [name, reply, message] of [
  ['stale or revealed', async () => ({status: 409}), /changed.*revealed/i],
  ['missing', async () => ({status: 404}), /not found/i],
  ['expired session', async () => ({status: 401}), /session expired/i],
  ['unauthorized', async () => ({status: 403}), /not authorized/i],
  ['lost reply', async () => { throw new Error('transport failure'); }, /not confirmed.*may have been saved/i],
  ['timeout', async () => ({status: 408}), /not confirmed.*may have been saved/i],
  ['server error', async () => ({status: 500}), /not confirmed.*may have been saved/i],
  ['unexpected success', async () => ({status: 200}), /not confirmed.*may have been saved/i],
  ['unexpected redirect', async () => ({status: 0, type: 'opaqueredirect'}), /not confirmed.*may have been saved/i],
]) {
  test(`${name} focuses the error and offers only manual reload`, async () => {
    const ui = setup({reply});
    ui.reveal.fire('click');
    ui.confirm.fire('click');
    await settle();
    focusIs(ui, ui.problem);
    assert.equal(ui.form.dataset.draftState, 'uncertain');
    assert.match(ui.problem.textContent, message);
    assert.match(ui.problem.textContent, /reload the flight/i);
    assert.equal(ui.progress.textContent, '');
    assert.equal(ui.reload.href, flightPath);
    assert.equal(ui.reload.hidden, false);
    assert.equal(ui.reloads(), 0);
    assert.equal(ui.confirm.disabled, true);
    assert.equal(ui.edit.disabled, true);
    ui.edit.fire('click');
    ui.clear.fire('click');
    ui.reveal.fire('click');
    ui.confirm.fire('click');
    assert.equal(ui.requests.length, 1);
  });
}

for (const [result, action, finish, message, editable] of [
  ['rejected score', 'score', ({respond}) => respond(422), /rejected as invalid/i, true],
  ['conflicting clear', 'clear', ({respond}) => respond(409), /changed.*revealed/i, false],
  ['lost reveal reply', 'reveal', ({disconnect}) => disconnect(), /may have been saved.*do not resubmit/i, false],
]) {
  for (const moveToCollection of [true, false]) {
    const context = moveToCollection ? 'focus moves to Collection' : 'the window becomes inactive';
    test(`delayed ${result} updates recovery without moving focus or scrolling when ${context}`, async () => {
      const pending = pendingChange(action);
      const {ui} = pending;
      focusIs(ui, ui.heading);
      if (moveToCollection) ui.collection.focus();
      else ui.deactivate();
      finish(pending);
      await settle();

      assert.equal(ui.problem.scrolled, undefined, 'must not scroll to the late warning');
      assert.ok(ui.focused() !== ui.problem, 'must not focus the late warning');
      if (moveToCollection) {
        assert.equal(ui.focused(), ui.collection);
        assert.equal(ui.collection.scrolled, false);
      }
      assert.match(ui.problem.textContent, message);
      assert.equal(ui.progress.textContent, '');
      assert.equal(ui.review.hidden, editable);
      assert.equal(ui.form.parentElement.hidden, !editable);
      assert.equal(ui.reload.hidden, editable);
      assert.equal(ui.slot.value, '2');
      assert.equal(ui.rating.value, '7.5');
      assert.equal(ui.reloads(), 0);
      ui.confirm.fire('click');
      assert.equal(ui.requests.length, 1);
    });
  }
}

test('leaving a pending flight change takes priority over reloading the saved flight before pagehide', async () => {
  const {ui, respond} = pendingChange('score');
  ui.form.dataset.leaveRequested = 'true'; // The guard sets this before navigating.
  respond(204);
  await settle();
  assert.equal(ui.reloads(), 0);
  assert.equal(ui.form.dataset.draftState, undefined);
  assert.equal(ui.reload.hidden, false);
  assert.equal(ui.reload.href, flightPath);
  ui.confirm.fire('click');
  assert.equal(ui.requests.length, 1);
});

test('a delayed 204 still reloads the live host page after focus moves to Collection', async () => {
  const {ui, respond} = pendingChange('reveal');
  ui.collection.focus();
  respond(204);
  await settle();
  assert.equal(ui.reloads(), 1);
  assert.equal(ui.focused(), ui.collection);
  assert.equal(ui.problem.scrolled, undefined);
  assert.equal(ui.requests.length, 1);
});

test('no scoring form or malformed server-supplied identity never enables a write', () => {
  assert.equal(setup({scoring: false}).requests.length, 0);
  for (const metadata of [{csrf: ''}, {flight: flight.toUpperCase()}, {flight: flight + '\n'}, {flight: 'xyz'},
    ...['0', '01', '1\n', '-1', '1e5', '9223372036854775808', undefined].map(revision => ({revision}))]) {
    const ui = setup({metadata});
    assert.equal(ui.form.fire('submit').defaultPrevented, true);
    ui.clear.fire('click');
    ui.reveal.fire('click');
    ui.confirm.fire('click');
    assert.equal(ui.requests.length, 0);
    assert.equal(ui.review.hidden, true);
    assert.equal(ui.reveal.disabled, true);
    assert.match(ui.problem.textContent, /scoring is unavailable/i);
  }
});

test('pagehide before confirmation prevents a write', () => {
  const ui = setup();
  ui.reveal.fire('click');
  ui.window.dispatchEvent(new Event('pagehide'));
  ui.confirm.fire('click');
  assert.equal(ui.requests.length, 0);
});

test('pagehide ignores late success, rejection, conflict and lost replies', async () => {
  for (const finish of [({respond}) => respond(204), ({respond}) => respond(422),
    ({respond}) => respond(409), ({disconnect}) => disconnect()]) {
    const pending = pendingChange('reveal');
    const {ui} = pending;
    const progress = ui.progress.textContent;
    ui.window.dispatchEvent(new Event('pagehide'));
    finish(pending);
    await settle();
    assert.equal(ui.progress.textContent, progress);
    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.equal(ui.problem.textContent, '');
    assert.equal(ui.problem.scrolled, undefined);
    assert.equal(ui.focused(), ui.heading);
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.reload.hidden, true);
    assert.equal(ui.reloads(), 0);
    ui.confirm.fire('click');
    assert.equal(ui.requests.length, 1);
  }
});

test('a detached scoring form ignores even a successful reply', async () => {
  const {ui, respond} = pendingChange('reveal');
  ui.form.isConnected = false;
  respond(204);
  await settle();
  assert.equal(ui.form.dataset.draftState, 'saving');
  assert.equal(ui.reloads(), 0);
  ui.confirm.fire('click');
  assert.equal(ui.requests.length, 1);
});
