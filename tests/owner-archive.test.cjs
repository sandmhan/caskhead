// Run with node --test tests/owner-archive.test.cjs. Simulated controls and transport.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const script = readFileSync(`${__dirname}/../src/web/owner/archive.js`, 'utf8');
const template = readFileSync(`${__dirname}/../src/web/owner/archive.html`, 'utf8');
const origin = 'http://127.0.0.1:9090';
const bottle = '0123456789abcdef'.repeat(2);
const revision = '9223372036854775807';
const csrf = 'a1'.repeat(32);
const changed = 'Bottle changed or unavailable. Return to the collection to check the current bottle.';
const rejected = 'Save rejected. Return to the collection before trying again.';
const uncertain = 'Save not confirmed. Return to the collection, select Include archived bottles and apply filters to check before trying again.';
const redirected = {type: 'opaqueredirect'};
const settle = () => new Promise(setImmediate);

function review(action) {
  const requests = [], focusCalls = [], scrolls = [];
  class Element extends EventTarget {
    isConnected = true;
    textContent = '';
    focus() { focusCalls.push(this); document.activeElement = this; }
    scrollIntoView({block}) { scrolls.push({element: this, block}); }
    // Dispatch even when disabled to verify the once-only handler independently of the browser.
    click() { this.dispatchEvent(new Event('click')); }
  }
  const heading = new Element(), confirm = new Element(), result = new Element(), returnLink = new Element();
  result.nextElementSibling = returnLink;
  returnLink.scrolls = [];
  returnLink.scrollIntoView = ({block}) => returnLink.scrolls.push(block);
  const controls = {h1: heading, '#confirm-archive': confirm, '#result': result,
    '#purchase': new Element(), '#effect': new Element()};
  const content = {};
  const main = {
    dataset: {}, isConnected: true,
    replaceChildren(fragment) { assert.equal(fragment, content); },
    querySelector: selector => controls[selector],
  };
  const trigger = Object.assign(new Element(), {
    dataset: {archive: bottle, revision, action},
    textContent: action === 'archive' ? 'Archive bottle' : 'Restore bottle',
    closest: () => ({querySelectorAll: () => [
      {textContent: 'Synthetic Rye'}, {textContent: 'Bottle ID: ' + bottle},
      {textContent: 'Release ID: full-release-id'}, {textContent: 'Location: top shelf'},
    ]}),
  });
  const page = {'[name=csrf]': {value: csrf}, main, '#archive-review': {content}};
  const document = {
    activeElement: trigger, foreground: true, hasFocus: () => document.foreground,
    querySelector: selector => page[selector],
    querySelectorAll(selector) { assert.equal(selector, 'button[data-archive]'); return [trigger]; },
  };
  const window = new EventTarget();
  const fetch = (url, options) => new Promise((resolve, reject) => {
    requests.push({url, options, resolve, reject, draftState: main.dataset.draftState});
  });
  runInNewContext(script, {document, window, fetch, location: {origin}});
  trigger.click();
  assert.equal(document.activeElement, heading);
  assert.equal(controls['#purchase'].textContent, `Synthetic Rye · Bottle ID: ${bottle} · Release ID: full-release-id · Location: top shelf`);
  assert.equal(requests.length, 0, 'opening the review must not save');

  function submit() {
    confirm.focus();
    confirm.click();
    confirm.click();
    assert.equal(result.textContent, 'Saving…');
    assert.equal(confirm.disabled, true);
    assert.equal(requests.length, 1);
    const [request] = requests;
    assert.equal(request.url, '/owner/archive');
    assert.deepEqual({...request.options, headers: {...request.options.headers}, body: JSON.parse(request.options.body)}, {
      method: 'POST', mode: 'same-origin', redirect: 'manual',
      referrer: origin + '/', referrerPolicy: 'same-origin', headers: {'Content-Type': 'application/json'},
      body: {csrf, bottle, revision, action, confirm: true},
    });
    return request;
  }
  return {document, window, main, result, returnLink, submit, focusCalls, scrolls, assertNoRetry() {
    assert.equal(confirm.disabled, true);
    confirm.click();
    assert.equal(requests.length, 1);
  }};
}

test('native 401 after archive offers reopening without retrying', async () => {
  const ui = review('archive');
  const nativeRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
  ui.document.documentElement = {dataset: {nativeRecovery}};
  ui.submit().resolve({status: 401});
  await settle();
  assert.equal(ui.result.textContent, nativeRecovery);
  assert.equal(ui.main.dataset.draftState, undefined);
  ui.assertNoRetry();
});

test('archive review provides a focusable live status and a Return link', () => {
  assert.match(template, /<p\b[^>]*id="result"[^>]*role="status"[^>]*tabindex="-1"/);
  assert.match(template, /<a href="\/owner\/collection">Return to the collection<\/a>/);
});

for (const action of ['archive', 'restore']) {
  test(`${action} review is unguarded until explicit confirmation, then warns while pending`, () => {
    const ui = review(action);
    assert.equal(Object.hasOwn(ui.main.dataset, 'draftState'), false, 'review has no departure marker');
    const request = ui.submit();
    assert.equal(request.draftState, 'saving', 'departure is guarded before sending the POST');
    assert.equal(ui.main.dataset.draftState, 'saving');
  });
}

for (const [action, outcome, respond, message, state] of [
  ['archive', 'success', request => request.resolve(redirected), 'Bottle archived.'],
  ['archive', 'stale revision', request => request.resolve({status: 409}), changed],
  ['archive', 'missing bottle', request => request.resolve({status: 404}), changed],
  ['archive', 'expired session', request => request.resolve({status: 401}), 'Session expired. Restart Caskhead to sign in.'],
  ...[400, 403, 413, 415, 422].map(status => ['archive', `rejection (${status})`, request => request.resolve({status}), rejected]),
  ['archive', 'unexpected response', request => request.resolve({status: 503}), uncertain, 'uncertain'],
  ['archive', 'network failure', request => request.reject(new Error('response lost')), uncertain, 'uncertain'],
  ['restore', 'timeout', request => request.resolve({status: 408}), uncertain, 'uncertain'],
  ['restore', 'unexpected 200', request => request.resolve({status: 200}), uncertain, 'uncertain'],
]) {
  test(`delayed ${action} ${outcome} updates the result without moving focus from Return`, async () => {
    const ui = review(action);
    const request = ui.submit();
    ui.returnLink.focus();
    const focusCount = ui.focusCalls.length;
    respond(request);
    await settle();
    assert.equal(ui.result.textContent, message);
    if (state) assert.equal(ui.main.dataset.draftState, state, 'departure still needs a warning');
    else assert.equal(Object.hasOwn(ui.main.dataset, 'draftState'), false, 'departure no longer needs a warning');
    assert.strictEqual(ui.document.activeElement, ui.returnLink, 'Return retains focus');
    assert.equal(ui.focusCalls.length, focusCount, 'no focus calls at settlement');
    assert.deepEqual(ui.scrolls, [], 'do not scroll the status');
    assert.deepEqual(ui.returnLink.scrolls, ['nearest'], 'keep the focused link visible');
    ui.assertNoRetry();
  });
}

test('restore focuses Saving immediately and scrolls the settled status without refocusing', async () => {
  const ui = review('restore');
  const request = ui.submit();
  assert.strictEqual(ui.document.activeElement, ui.result, 'Saving receives focus while POST is pending');
  const focusCount = ui.focusCalls.length;
  request.resolve(redirected);
  await settle();
  assert.equal(ui.result.textContent, 'Bottle restored.');
  assert.equal(Object.hasOwn(ui.main.dataset, 'draftState'), false);
  assert.strictEqual(ui.document.activeElement, ui.result);
  assert.equal(ui.focusCalls.length, focusCount, 'the result is not focused again');
  assert.deepEqual(ui.scrolls, [{element: ui.result, block: 'nearest'}]);
  ui.assertNoRetry();
});

for (const target of ['header', 'background']) {
  test(`late archive result does not move focus or scroll in ${target}`, async () => {
    const ui = review('archive');
    const request = ui.submit();
    if (target === 'header') ui.document.activeElement = {scrollIntoView() { assert.fail('header scrolled'); }};
    else ui.document.foreground = false;
    const focused = ui.document.activeElement;
    const count = ui.focusCalls.length;
    request.resolve(redirected);
    await settle();
    assert.equal(ui.result.textContent, 'Bottle archived.');
    assert.equal(ui.document.activeElement, focused);
    assert.equal(ui.focusCalls.length, count);
    assert.deepEqual(ui.scrolls, []);
    assert.deepEqual(ui.returnLink.scrolls, []);
    ui.assertNoRetry();
  });
}

for (const [departure, depart] of [
  ['Leave page before pagehide', ui => { ui.main.dataset.leaveRequested = 'true'; }],
  ['pagehide', ui => ui.window.dispatchEvent(new Event('pagehide'))],
  ['main detachment', ui => { ui.main.isConnected = false; }],
  ['result detachment', ui => { ui.result.isConnected = false; }],
]) {
  for (const [action, outcome, respond] of [
    ['archive', 'success', request => request.resolve(redirected)],
    ['restore', 'lost reply', request => request.reject(new Error('response lost'))],
  ]) {
    test(`${action} ignores ${outcome} after ${departure}`, async () => {
      const ui = review(action);
      const request = ui.submit();
      ui.returnLink.focus();
      const focusCount = ui.focusCalls.length;
      const state = ui.main.dataset.draftState;
      depart(ui);
      respond(request);
      await settle();
      assert.equal(ui.result.textContent, 'Saving…', 'the old result stays untouched');
      assert.equal(ui.main.dataset.draftState, state, 'the old marker stays untouched');
      assert.equal(ui.focusCalls.length, focusCount);
      assert.deepEqual(ui.scrolls, []);
      assert.deepEqual(ui.returnLink.scrolls, []);
      ui.assertNoRetry();
    });
  }
}
