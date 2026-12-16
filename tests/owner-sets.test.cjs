// Simulated controls and transport for the shipped editor, not browser evidence.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const source = readFileSync(`${__dirname}/../src/web/owner/sets.js`, 'utf8');
const set = 'ab'.repeat(16), bottle = 'cd'.repeat(16), csrf = 'ef'.repeat(32);
const revision = '9007199254740993';

function editor(action = 'link') {
  const controls = {}, focusCalls = [], scrollCalls = [];
  let activeElement, pageFocused = true;
  for (const id of ['set', 'create', 'link', 'unlink', 'edit', 'confirm', 'review', 'heading',
    'problem', 'progress', 'check', 'collection']) {
    controls[id] = Object.assign(new EventTarget(), {
      id, focus() { activeElement = this; focusCalls.push(id); },
      scrollIntoView() { scrollCalls.push(id); },
    });
  }
  const slot = {value: '2', dataset: {linked: String(action === 'unlink')},
    labels: [{textContent: `2. Reserve · ${action === 'unlink' ? 'Malt <B>' : 'Empty'}`}]};
  const target = {value: bottle, labels: [{textContent: 'Rye <A>'}],
    dataset: {bottleRevision: '9007199254740995', releaseRevision: '9223372036854775807'}};
  const fields = {name: {value: 'Tasting set'}, labels: {value: 'First pour\nSecond pour'}};
  const choices = {'input[name=position]:checked': slot, 'input[name=bottle]:checked': target};
  const buttons = action === 'unlink' ? [controls.unlink, controls.link] : [controls[action]];
  Object.assign(controls.set, {isConnected: true, dataset: action === 'create' ? {set, csrf} : {set, csrf, revision},
    elements: {namedItem: name => fields[name]}, querySelector: selector => choices[selector],
    querySelectorAll: () => buttons});
  const summary = {};
  controls.review.querySelector = tag => tag === 'p' ? summary : controls.heading;
  let reviewHidden = true;
  Object.defineProperty(controls.review, 'hidden', {
    get: () => reviewHidden,
    set(hidden) {
      reviewHidden = hidden;
      // Hiding the review removes focus from its heading.
      if (hidden && activeElement === controls.heading) activeElement = undefined;
    },
  });
  const href = `/owner/sets/${set}`;
  Object.assign(controls.check, {hidden: true, querySelector: () => ({href})});
  const requests = [], navigations = [];
  const location = {origin: 'http://127.0.0.1:8080', replace: url => navigations.push(url)};
  const document = {querySelector: () => controls.set, getElementById: id => controls[id],
    get activeElement() { return activeElement; }, hasFocus: () => pageFocused};
  const window = new EventTarget();
  const fetch = (url, options) => new Promise((resolve, reject) => {
    requests.push({url, options, resolve, reject});
  });
  runInNewContext(source, {document, window, TextEncoder, location, fetch});
  // Dispatch even on disabled controls so these checks exercise the script lock.
  const click = id => controls[id].dispatchEvent(new Event('click'));
  return {click, controls, summary, slot, target, requests, navigations, href, focusCalls, scrollCalls,
    focused: () => activeElement, background: () => { pageFocused = false; },
    leave: () => window.dispatchEvent(new Event('pagehide'))};
}

test('link confirms the reviewed slot and exact revision strings once, not later control values', async () => {
  const {click, controls, summary, slot, target, requests, navigations, href} = editor();
  click('link');
  click('edit');
  click('confirm');
  assert.equal(requests.length, 0);
  click('link');
  assert.match(summary.textContent, /2\. Reserve · Empty[\s\S]*Rye <A>/);
  slot.value = '4';
  target.value = '11'.repeat(16);
  click('confirm');
  click('edit');
  click('confirm');
  assert.equal(requests.length, 1);
  assert.equal(controls.confirm.disabled, true);
  const [request] = requests;
  assert.equal(request.url, '/owner/sets');
  assert.equal(request.options.method, 'POST');
  assert.deepEqual(JSON.parse(request.options.body), {action: 'link', set, csrf, confirm: true,
    revision, position: 2, bottle, bottle_revision: '9007199254740995', release_revision: '9223372036854775807'});
  request.resolve({status: 204});
  await new Promise(setImmediate);
  assert.deepEqual(navigations, [href]);
});

test('lost link response offers manual readback and does not allow another write', async () => {
  const {click, controls, requests, navigations} = editor();
  click('link');
  click('confirm');
  requests[0].reject(new Error('response lost'));
  await new Promise(setImmediate);
  assert.equal(controls.check.hidden, false);
  assert.match(controls.problem.textContent, /Do not resubmit/);
  click('edit');
  click('link');
  click('confirm');
  assert.equal(requests.length, 1);
  assert.deepEqual(navigations, []);
});

const failureReplies = [
  {reply: '422 rejection', status: 422, message: /Change rejected/},
  {reply: '409 conflict', status: 409, message: /set or bottle changed/},
  {reply: 'lost reply', message: /may have been saved\. Do not resubmit/},
];

function startSave(app, action) {
  app.click(action);
  assert.equal(app.requests.length, 0, 'review does not save');
  app.controls.confirm.focus();
  app.click('confirm');
  assert.equal(app.focused(), app.controls.heading);
  assert.equal(app.controls.progress.textContent, 'Saving…');
  assert.equal(app.controls.confirm.disabled, true);
  assert.equal(app.controls.edit.disabled, true);
  assert.equal(app.requests.length, 1);
}

async function deliver(request, status) {
  if (status === undefined) request.reject(new Error('response lost'));
  else request.resolve({status});
  await new Promise(setImmediate);
}

for (const [action, success] of [['create', 201], ['link', 204], ['unlink', 204]]) {
  for (const {reply, status, message} of failureReplies) {
    for (const owner of ['waiting', 'on Collection', 'in an inactive window']) {
      test(`${action}: ${reply} updates recovery with the owner ${owner}`, async () => {
        const app = editor(action);
        const {click, controls, summary, requests, navigations, focusCalls, scrollCalls} = app;
        startSave(app, action);
        const reviewed = summary.textContent;
        if (owner === 'on Collection') controls.collection.focus();
        if (owner === 'in an inactive window') app.background();
        const previousFocus = app.focused();
        const focusCount = focusCalls.length, scrollCount = scrollCalls.length;
        await deliver(requests[0], status);
        assert.equal(controls.progress.textContent, '');
        assert.match(controls.problem.textContent, message);
        const waiting = owner === 'waiting';
        const rejected = status === 422;
        const remainingFocus = rejected && previousFocus === controls.heading ? undefined : previousFocus;
        assert.deepEqual(focusCalls.slice(focusCount), waiting ? ['problem'] : []);
        assert.deepEqual(scrollCalls.slice(scrollCount), waiting ? ['problem'] : []);
        assert.equal(app.focused(), waiting ? controls.problem : remainingFocus);
        assert.equal(controls.review.hidden, rejected);
        assert.equal(controls.set.hidden, !rejected);
        assert.equal(controls.check.hidden, rejected);
        assert.equal(controls.confirm.disabled, !rejected);
        assert.equal(controls.edit.disabled, !rejected);
        click('confirm');
        click(action);
        if (rejected) {
          assert.equal(controls.review.hidden, false);
          assert.equal(summary.textContent, reviewed, 'the rejected draft is still available to review');
        } else {
          click('edit');
          click('confirm');
          assert.equal(controls.review.hidden, false, 'manual readback is required before re-editing');
        }
        assert.deepEqual(navigations, []);
        assert.equal(requests.length, 1, 'no retry without a fresh review and confirmation');
      });
    }
  }

  test(`${action}: live success opens the saved set even while Collection has focus`, async () => {
    const app = editor(action);
    startSave(app, action);
    app.controls.collection.focus();
    await deliver(app.requests[0], success);
    assert.deepEqual(app.navigations, [app.href]);
    assert.equal(app.focused(), app.controls.collection);
    assert.equal(app.requests.length, 1);
  });

  test(`${action}: pagehide discards all late replies, including success`, async () => {
    for (const status of [success, ...failureReplies.map(reply => reply.status)]) {
      const app = editor(action);
      const {controls, requests, navigations, focusCalls, scrollCalls} = app;
      startSave(app, action);
      controls.collection.focus();
      const focusCount = focusCalls.length, scrollCount = scrollCalls.length;
      app.leave();
      await deliver(requests[0], status);
      assert.equal(controls.progress.textContent, 'Saving…');
      assert.equal(controls.problem.textContent, '');
      assert.equal(controls.check.hidden, true);
      assert.equal(controls.review.hidden, false);
      assert.equal(controls.set.hidden, true);
      assert.equal(controls.confirm.disabled, true);
      assert.equal(controls.edit.disabled, true);
      assert.equal(app.focused(), controls.collection);
      assert.equal(focusCalls.length, focusCount);
      assert.equal(scrollCalls.length, scrollCount);
      assert.deepEqual(navigations, []);
      assert.equal(requests.length, 1);
    }
  });
}
