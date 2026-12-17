const test = require('node:test');
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const vm = require('node:vm');
const script = readFileSync(require.resolve('../src/web/owner/flights.js'), 'utf8');
const desktopRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';

function setup(status, deferred = false, nativeRecovery) {
  const calls = [];
  let resolveFetch, rejectFetch;
  let pagehide, focused = true;
  const host = '/owner/flights/00112233445546778899aabbccddeeff';
  const fields = { count: {valueAsNumber: 2}, search: {value: ''}, location: {value: '<Top>'}, kind: {value: ''}, tag: {value: ''} };
  const nodes = {};
  const reveals = [], focusCalls = [];
  let focus, formHidden = true, reviewHidden = true;
  const reviewControls = ['#flight-review-title', '#edit', '#confirm'];
  const select = key => nodes[key] ??= {
    addEventListener(type, fn) { this[type] = fn; },
    get disabled() { return this.isDisabled ?? false; },
    set disabled(value) {
      this.isDisabled = value;
      if (value && focus === key) focus = undefined;
    },
    focus() {
      focusCalls.push(key);
      if (this.disabled || (reviewControls.includes(key) && review.hidden)) return;
      focus = key;
    },
    scrollIntoView(options) {
      reveals.push({target: key, focused: focus === key, visible: !review.hidden, formHidden, block: options.block});
    },
    querySelector: select,
  };
  const review = select('#review');
  Object.defineProperty(review, 'hidden', {
    get() { return reviewHidden; },
    set(value) {
      reviewHidden = value;
      if (value && reviewControls.includes(focus)) focus = undefined;
    },
  });
  nodes.h2 = select('#flight-review-title');
  const form = select('#flight');
  Object.defineProperty(form, 'hidden', {
    get() { return formHidden; },
    set(value) {
      formHidden = value;
      if (value && focus === 'submit') focus = undefined;
    },
  });
  form.dataset = {csrf: 'fixture', draft: host.split('/').at(-1)};
  form.isConnected = true;
  form.elements = {namedItem: key => Object.assign(select(key), fields[key])};
  select('a').href = host;
  select('#check').hidden = true;
  const location = {origin: 'http://127.0.0.1:1234', replace(url) { this.next = url; }};
  vm.runInNewContext(script, {
    document: {documentElement: {dataset: nativeRecovery === undefined ? {} : {nativeRecovery}}, querySelector: select, get activeElement() { return nodes[focus]; }, hasFocus: () => focused},
    window: {addEventListener(type, fn) { if (type === 'pagehide') pagehide = fn; }}, TextEncoder, location,
    async fetch(path, options) {
      calls.push({path, options, draftState: form.dataset.draftState});
      if (deferred) return new Promise((resolve, reject) => { resolveFetch = resolve; rejectFetch = reject; });
      if (!status) throw Error('connection lost');
      return {status};
    },
  });
  return {calls, fields, nodes, form, host, location, reveals, focusCalls, focus: () => focus,
    moveFocus: key => select(key).focus(), background: () => { focused = false; },
    leave: () => pagehide(), resolve: status => resolveFetch({status}), reject: () => rejectFetch(Error('connection lost')),
    review() {
      if (!form.hidden) select('submit').focus();
      form.submit({preventDefault() {}});
    },
    confirm() {
      const button = nodes['#confirm'];
      if (!button.disabled && !review.hidden) button.focus();
      return button.click();
    }};
}

test('session responses preserve browser wording or show native recovery and distinct denial', async () => {
  for (const native of [false, true]) for (const status of [401, 403]) {
    const app = setup(status, false, native ? desktopRecovery : undefined);
    app.review();
    await app.confirm();
    const message = app.nodes['#problem'].textContent;
    if (native) {
      assert.equal(message.includes(desktopRecovery), status === 401);
      assert.match(message, /check.*flight/i);
      if (status === 403) assert.match(message, /not authorized/i);
    } else assert.equal(message, 'Session no longer valid. Sign in again before checking this flight.');
    assert.equal(app.form.dataset.draftState, 'uncertain');
    assert.equal(app.nodes['#check'].hidden, native && status === 401);
    if (native && status === 401) assert.match(message, /after reopening.*saved flights/i);
    assert.equal(app.focus(), '#problem');
    assert.equal(app.location.next, undefined);
    await app.confirm();
    assert.equal(app.calls.length, 1);
  }
});

for (const event of ['input', 'change']) {
  test(`draw ${event} marks a pristine form dirty without sending a request`, () => {
    const {form, fields, calls} = setup(201);
    assert.equal(form.dataset.draftState, undefined);
    fields.search.value = 'peat';
    form[event]?.();
    assert.equal(form.dataset.draftState, 'dirty');
    assert.equal(calls.length, 0);
  });
}

test('leaving a pending draw takes priority over opening the saved flight before pagehide', async () => {
  const app = setup(201, true);
  app.review();
  const result = app.confirm();
  app.form.dataset.leaveRequested = 'true'; // The guard sets this before navigating.
  app.resolve(201);
  await result;
  assert.equal(app.location.next, undefined);
  assert.equal(app.form.dataset.draftState, undefined);
  assert.equal(app.nodes['#check'].hidden, false);
  assert.equal(app.nodes.a.href, app.host);
  await app.confirm();
  assert.equal(app.calls.length, 1);
});

test('a detached draw form ignores a late reply and cannot submit again', async () => {
  const app = setup(201, true);
  app.review();
  const result = app.confirm();
  app.form.isConnected = false;
  app.resolve(201);
  await result;
  assert.equal(app.location.next, undefined);
  assert.equal(app.form.dataset.draftState, 'saving');
  assert.equal(app.nodes['#check'].hidden, true);
  await app.confirm();
  assert.equal(app.calls.length, 1);
});

test('review reveals and brings its focused heading into view after hiding the form', () => {
  const app = setup(201);
  app.review();
  assert.equal(app.nodes['#flight'].hidden, true);
  assert.equal(app.form.dataset.draftState, 'dirty');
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
  const [{path, options, draftState}] = app.calls;
  assert.equal(draftState, 'saving');
  assert.equal(app.form.dataset.draftState, undefined);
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
  assert.equal(app.form.dataset.draftState, 'dirty');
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

test('delayed rejection and uncertain replies update the page without stealing navigation focus', async () => {
  for (const [status, message] of [[422, /filters/], [409, /not confirmed/], [401, /sign in/i], [403, /sign in/i], [0, /not confirmed/]]) {
    const app = setup(status, true);
    app.review();
    const result = app.confirm();
    assert.match(app.nodes['#progress'].textContent, /Saving/);
    app.form.input?.(); // A hidden draft must not overwrite the saving marker.
    assert.equal(app.form.dataset.draftState, 'saving');
    app.moveFocus('navigation');
    const before = [app.focusCalls.length, app.reveals.length];
    if (status) app.resolve(status); else app.reject();
    await result;
    assert.equal(app.focus(), 'navigation');
    assert.deepEqual([app.focusCalls.length, app.reveals.length], before);
    assert.equal(app.location.next, undefined);
    assert.equal(app.nodes['#progress'].textContent, '');
    assert.match(app.nodes['#problem'].textContent, message);
    assert.equal(app.nodes[status === 422 ? '#flight' : '#check'].hidden, false);
    assert.equal(app.form.dataset.draftState, status === 422 ? 'dirty' : 'uncertain');
    if (status !== 422) {
      app.review();
      const repeated = app.confirm();
      assert.equal(app.calls.length, 1);
      await repeated;
    }
    assert.equal(app.calls.length, 1);
  }
});

for (const recovery of [undefined, desktopRecovery]) {
  test(`${recovery ? 'native' : 'browser'} delayed 422 keeps the draft editable and needs a new explicit review and confirmation`, async () => {
    const app = setup(422, true, recovery);
    await checkCorrection(app);
  });
}

async function checkCorrection(app) {
  app.review();
  const result = app.confirm();
  app.moveFocus('navigation');
  app.form.dataset.leaveRequested = 'true'; // Simulate departure requested, but not completed.
  app.resolve(422);
  await result;
  assert.equal(app.form.dataset.draftState, 'dirty');
  assert.equal(app.fields.location.value, '<Top>');
  assert.equal(app.nodes['#flight'].hidden, false);
  assert.equal(app.nodes['#review'].hidden, true);
  assert.equal(app.nodes['#edit'].disabled, false);
  assert.equal(app.nodes['#confirm'].disabled, false);
  assert.equal(app.focus(), 'navigation');
  assert.equal(app.calls.length, 1);
  app.fields.location.value = 'Shelf';
  app.review();
  assert.equal(app.calls.length, 1);
  const second = app.confirm();
  assert.equal(app.calls.length, 2);
  assert.deepEqual(JSON.parse(app.calls[1].options.body), {count: 2, csrf: 'fixture', draft: app.host.split('/').at(-1),
    search: '', kind: null, location: 'Shelf', tag: null, confirm: true});
  app.resolve(201);
  await second;
  assert.equal(app.location.next, app.host);
}

test('waiting user receives corrective focus, but a background tab does not', async () => {
  for (const status of [422, 409, 0]) {
    for (const background of [false, true]) {
      const app = setup(status, true);
      app.review();
      const result = app.confirm();
      assert.equal(app.focus(), '#flight-review-title');
      const before = [app.focusCalls.length, app.reveals.length];
      if (background) app.background();
      if (status) app.resolve(status); else app.reject();
      await result;
      if (background) {
        assert.deepEqual([app.focusCalls.length, app.reveals.length], before);
      } else {
        assert.equal(app.focus(), status === 422 ? 'count' : '#problem');
      }
      assert.notEqual(app.nodes['#problem'].textContent, '');
    }
  }
});

test('pagehide discards late replies, including confirmed success', async () => {
  for (const recovery of [undefined, desktopRecovery]) for (const status of [201, 422, 401, 409, 0]) {
    const app = setup(status, true, recovery);
    app.review();
    const result = app.confirm();
    const summary = app.nodes.p.textContent;
    app.leave();
    if (status) app.resolve(status); else app.reject();
    await result;
    assert.equal(app.location.next, undefined);
    assert.equal(app.form.dataset.draftState, 'saving');
    assert.equal(app.nodes['#progress'].textContent, 'Saving flight…');
    assert.equal(app.nodes['#problem'].textContent, '');
    assert.equal(app.nodes['#review'].hidden, false);
    assert.equal(app.nodes.p.textContent, summary);
    assert.equal(app.nodes['#check'].hidden, true);
    assert.equal(app.focus(), '#flight-review-title');
    const repeated = app.confirm();
    assert.equal(app.calls.length, 1);
    await repeated;
  }
});

test('browser recovery hides the review and offers the original private flight without redrawing', async () => {
  for (const status of [0, 409, 500, 401, 403]) {
    const app = setup(status);
    app.review();
    assert.doesNotMatch(app.nodes.p.textContent, /Proposed Flight ID/);
    await app.confirm();
    app.review();
    await app.confirm();
    assert.equal(app.calls.length, 1);
    assert.equal(app.location.next, undefined);
    assert.equal(app.nodes['#review'].hidden, true);
    assert.equal(app.nodes['#check'].hidden, false);
    assert.equal(app.nodes.a.href, app.host);
    assert.equal(app.focus(), '#problem');
  }
});

for (const status of [0, 401, 403, 409, 500]) {
  test(`native ${status || 'lost reply'} keeps the exact proposed Flight ID and filters in a locked review`, async () => {
    const app = setup(status, true, desktopRecovery);
    Object.assign(app.fields, {
      count: {valueAsNumber: 3}, search: {value: 'A & B'}, kind: {value: 'Rye'}, tag: {value: 'Favorites'},
    });
    app.review();
    assert.equal(app.calls.length, 0);
    const result = app.confirm();
    const expectedFocus = status === 409 ? 'navigation' : status === 500 ? '#flight-review-title' : '#problem';
    if (status === 409) app.moveFocus('navigation');
    if (status === 500) app.background();
    const beforeReply = [app.focusCalls.length, app.reveals.length];
    app.fields.location.value = 'Not reviewed';
    if (status) app.resolve(status); else app.reject();
    await result;

    const { draft: id, location } = JSON.parse(app.calls[0].options.body);
    assert.equal(id, app.host.split('/').at(-1));
    assert.equal(location, '<Top>');
    assert.equal(app.nodes['#review'].hidden, false);
    const summary = app.nodes.p.textContent.split('\n');
    for (const line of ['Glasses: 3', 'Name or brand contains: "A & B"', 'Type: "Rye"',
      'Location: "<Top>"', 'Tag: "Favorites"', `Proposed Flight ID: ${id}`]) {
      assert.ok(summary.includes(line), `missing review line: ${line}`);
    }
    const problem = app.nodes['#problem'].textContent;
    assert.equal(problem.includes(id), false);
    assert.equal(app.nodes['#progress'].textContent, '');
    assert.match(problem, /do not resubmit/i);
    assert.match(problem, /check Saved flights for that exact ID in the same collection/i);
    assert.match(problem, /no match does not prove the save failed/i);
    if (status === 401) assert.match(problem, /note .*Flight ID before closing/i);
    assert.equal(app.nodes['#check'].hidden, status === 401);
    assert.equal(app.nodes.a.href, app.host);
    assert.equal(app.focus(), expectedFocus);
    if (expectedFocus !== '#problem') assert.deepEqual([app.focusCalls.length, app.reveals.length], beforeReply);
    assert.equal(app.form.dataset.draftState, 'uncertain');
    assert.equal(app.nodes['#edit'].disabled, true);
    assert.equal(app.nodes['#confirm'].disabled, true);
    app.nodes['#edit'].click();
    app.review();
    await app.confirm();
    assert.equal(app.form.hidden, true);
    assert.equal(app.calls.length, 1);
    assert.equal(app.location.next, undefined);
  });
}
