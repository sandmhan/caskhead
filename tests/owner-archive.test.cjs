// Run with node --test tests/owner-archive.test.cjs. Simulated controls and transport.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const script = readFileSync(`${__dirname}/../src/web/owner/archive.js`, 'utf8');
const template = readFileSync(`${__dirname}/../src/web/owner/archive.html`, 'utf8');
const origin = 'http://127.0.0.1:9090';
const purchases = [
  {bottle: '0123456789abcdef'.repeat(2), revision: '9223372036854775807'},
  {bottle: 'fedcba9876543210'.repeat(2), revision: '9007199254740993'},
];
const name = 'Synthetic <Rye>\nSmall  Batch';
const brand = 'Release ID: <Brand & Co.>';
const release = 'Release ID: ' + 'a2'.repeat(16);
const shelf = 'Location: Upper  <shelf>\nRow 2';
const csrf = 'a1'.repeat(32);
const changed = 'Bottle changed or unavailable. Return to the collection to check the current bottle.';
const rejected = 'Save rejected. Return to the collection before trying again.';
const uncertain = 'Save not confirmed. Return to the collection, select Include archived bottles and apply filters to check before trying again.';
const nativeRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
const redirected = {type: 'opaqueredirect'};
const settle = () => new Promise(setImmediate);

function review(action, selected = 0, {native = false} = {}) {
  const {bottle, revision} = purchases[selected];
  const status = `${action === 'restore' ? 'Archived · ' : ''}Sealed · 700 of 700 mL remaining`;
  const requests = [], focusCalls = [], scrolls = [];
  class Element extends EventTarget {
    isConnected = true;
    textContent = '';
    set innerHTML(_) { assert.fail('render review data as literal text'); }
    focus() { focusCalls.push(this); document.activeElement = this; }
    scrollIntoView({block}) { scrolls.push({element: this, block}); }
    // Dispatch even when disabled to verify the once-only handler independently of the browser.
    click() { this.dispatchEvent(new Event('click')); }
  }
  const heading = new Element(), confirm = new Element(), result = new Element(), returnLink = new Element();
  const summary = new Element(), disclosure = Object.assign(new EventTarget(), {open: false});
  result.nextElementSibling = returnLink;
  returnLink.scrolls = [];
  returnLink.scrollIntoView = ({block}) => returnLink.scrolls.push(block);
  const controls = {h1: heading, '#confirm-archive': confirm, '#result': result,
    '#archive-purchase-warning': Object.assign(new Element(), {hidden: true}),
    '#purchase': new Element(), '#effect': new Element(), '#archive-release-id': new Element(),
    '.release-reference': disclosure, '.release-reference summary': summary};
  const content = {};
  const main = {
    dataset: {}, isConnected: true,
    replaceChildren(fragment) { assert.equal(fragment, content); },
    querySelector: selector => controls[selector],
  };
  const label = action === 'archive' ? 'Archive bottle' : 'Restore bottle';
  const triggers = purchases.map(({bottle, revision}) => {
    const releaseId = {textContent: release};
    const card = {
      querySelector(selector) {
        assert.equal(selector, '[id^="release-"] .bottle-id');
        return releaseId;
      },
      querySelectorAll(selector) {
        assert.equal(selector, 'h2, p');
        return [{textContent: name}, {textContent: brand}, releaseId,
          {textContent: status}, {textContent: 'Bottle ID: ' + bottle}, {textContent: shelf}];
      },
    };
    return Object.assign(new Element(), {
      dataset: {archive: bottle, revision, action}, textContent: label,
      closest(selector) { assert.equal(selector, 'li'); return card; },
    });
  });
  const trigger = triggers[selected];
  const page = {'[name=csrf]': {value: csrf}, main, '#archive-review': {content}};
  const document = {
    activeElement: trigger, foreground: true, hasFocus: () => document.foreground,
    documentElement: {
      dataset: native ? {nativeDesktop: '', nativeRecovery} : {},
      hasAttribute: attribute => attribute === 'data-native-desktop' && native,
    },
    querySelector: selector => page[selector],
    querySelectorAll(selector) { assert.equal(selector, 'button[data-archive]'); return triggers; },
  };
  const window = new EventTarget();
  const fetch = (url, options) => new Promise((resolve, reject) => {
    requests.push({url, options, resolve, reject, draftState: main.dataset.draftState});
  });
  const location = {
    origin,
    assign() { assert.fail('must not navigate automatically'); },
    replace() { assert.fail('must not navigate automatically'); },
    reload() { assert.fail('must not reload automatically'); },
    set href(_) { assert.fail('must not navigate automatically'); },
  };
  runInNewContext(script, {document, window, fetch, location});
  trigger.click();
  assert.equal(document.activeElement, heading);
  assert.equal(heading.textContent, `${label}?`);
  assert.equal(requests.length, 0, 'opening the review must not save');

  // Model native <summary> activation; rendered keyboard behavior belongs to browser checks.
  function pressSummaryKey(key) {
    assert.equal(document.activeElement, summary);
    const press = type => summary.dispatchEvent(Object.assign(new Event(type, {cancelable: true}), {key}));
    const down = press('keydown');
    const up = press('keyup');
    if (down && (key === 'Enter' || (key === ' ' && up)) &&
        summary.dispatchEvent(new Event('click', {cancelable: true}))) {
      disclosure.open = !disclosure.open;
      disclosure.dispatchEvent(new Event('toggle'));
    }
  }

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
  return {document, window, main, result, returnLink, submit, focusCalls, scrolls,
    controls, disclosure, summary, pressSummaryKey, requests, status,
    assertNoRetry() {
      assert.equal(confirm.disabled, true);
      confirm.click();
      assert.equal(requests.length, 1);
    }};
}

test('native 401 after archive offers reopening without retrying', async () => {
  const ui = review('archive', 0, {native: true});
  ui.submit().resolve({status: 401});
  await settle();
  assert.equal(ui.result.textContent, nativeRecovery);
  assert.equal(ui.main.dataset.draftState, undefined);
  assert.equal(ui.controls['#archive-purchase-warning'].hidden, true);
  ui.assertNoRetry();
});

test('archive review provides a focusable live status and a Return link', () => {
  assert.match(template, /<p\b[^>]*id="result"[^>]*role="status"[^>]*tabindex="-1"/);
  assert.match(template, /<p id="result"[^>]*><\/p>\s*<a href="\/owner\/collection">Return to the collection<\/a>/);
});

test('archive review labels potentially stale values beside the purchase, only when needed', () => {
  assert.match(template, /<p id="archive-purchase-warning" hidden>Earlier purchase details may be out of date\.<\/p>\s*<p id="purchase"><\/p>/);
});

test('only the Release ID is in a closed native disclosure after the visible purchase', () => {
  assert.match(template, /<p id="purchase"><\/p>\s*<details class="release-reference">\s*<summary>Release ID<\/summary>\s*<p class="bottle-id" id="archive-release-id"><\/p>\s*<\/details>\s*<p id="effect"><\/p>\s*<p>Only this bottle changes\. Its history, release and other purchases are kept\.<\/p>\s*<button type="button" id="confirm-archive"><\/button>/);
});

for (const action of ['archive', 'restore']) {
  test(`${action} distinguishes matching purchases; toggling Release ID does not confirm either one`, async () => {
    for (const [selected, {bottle}] of purchases.entries()) {
      const ui = review(action, selected);
      const purchase = ui.controls['#purchase'];
      const expected = [name, brand, ui.status, `Bottle ID: ${bottle}`, shelf].join(' · ');
      assert.equal(purchase.textContent, expected);
      assert.equal(ui.controls['#archive-release-id'].textContent, release);
      assert.equal(ui.controls['#effect'].textContent, action === 'archive'
        ? 'Hide it from the default collection. Select Include archived bottles and apply filters to find and restore it.'
        : 'Show it in the default collection and allow edits again.');
      assert.equal(ui.controls['#confirm-archive'].textContent, `Confirm ${action}`);
      assert.equal(ui.disclosure.open, false);
      ui.summary.focus();
      for (const [key, open] of [['Enter', true], [' ', false]]) {
        ui.pressSummaryKey(key);
        assert.equal(ui.disclosure.open, open);
        assert.equal(ui.document.activeElement, ui.summary);
        assert.equal(purchase.textContent, expected);
        assert.equal(ui.requests.length, 0);
        assert.equal(Object.hasOwn(ui.main.dataset, 'draftState'), false);
      }
      ui.submit().resolve(redirected);
      await settle();
      assert.equal(ui.result.textContent, action === 'archive' ? 'Bottle archived.' : 'Bottle restored.');
      ui.assertNoRetry();
    }
  });

  test(`${action} review is unguarded until explicit confirmation, then warns while pending`, () => {
    const ui = review(action);
    assert.equal(Object.hasOwn(ui.main.dataset, 'draftState'), false, 'review has no departure marker');
    const request = ui.submit();
    assert.equal(request.draftState, 'saving', 'departure is guarded before sending the POST');
    assert.equal(ui.main.dataset.draftState, 'saving');
  });
}

for (const [action, selected, outcome, respond, expected, draftState] of [
  ['archive', 0, 'peer conflict', request => request.resolve({status: 409}), 'Archive rejected.', undefined],
  ['restore', 1, 'peer conflict', request => request.resolve({status: 409}), 'Restore rejected.', undefined],
  ['archive', 0, 'lost reply', request => request.reject(new Error('response lost')), 'Save not confirmed.', 'uncertain'],
  ['restore', 1, 'timeout', request => request.resolve({status: 408}), 'Save not confirmed.', 'uncertain'],
]) {
  for (const focus of ['status', 'Return', 'background']) {
    test(`native ${action} ${outcome} keeps the earlier purchase and guides a fresh check with focus on ${focus}`, async () => {
      const ui = review(action, selected, {native: true});
      const warning = ui.controls['#archive-purchase-warning'];
      const purchase = ui.controls['#purchase'];
      const snapshot = purchase.textContent;
      assert.match(snapshot, /700 of 700 mL remaining/);
      assert.ok(snapshot.includes(`Bottle ID: ${purchases[selected].bottle}`));
      assert.ok(!snapshot.includes(purchases[1 - selected].bottle));
      assert.equal(warning.hidden, true);
      const request = ui.submit();
      const focused = focus === 'Return' ? ui.returnLink : ui.result;
      if (focus === 'Return') focused.focus();
      if (focus === 'background') ui.document.foreground = false;
      const focusCount = ui.focusCalls.length;
      assert.equal(warning.hidden, true, 'pending is not yet a stale or uncertain result');
      respond(request);
      await settle();
      assert.equal(warning.hidden, false);
      assert.equal(purchase.textContent, snapshot, 'the earlier values and full Bottle ID stay available for comparison');
      assert.equal(ui.controls['#archive-release-id'].textContent, release);
      assert.ok(ui.result.textContent.startsWith(`${expected} `), ui.result.textContent);
      assert.match(ui.result.textContent, /fresh Caskhead window on the same collection/i);
      assert.match(ui.result.textContent, /include archived bottles and apply filters/i);
      assert.match(ui.result.textContent, /same Bottle ID/i);
      assert.ok(!ui.result.textContent.includes(purchases[selected].bottle), 'do not announce the private ID in the live status');
      if (draftState) {
        assert.match(ui.result.textContent, /don’t retry yet/i);
        assert.equal(ui.main.dataset.draftState, draftState);
      } else {
        assert.equal(Object.hasOwn(ui.main.dataset, 'draftState'), false, 'no guard after a definite rejection');
      }
      assert.strictEqual(ui.document.activeElement, focused);
      assert.equal(ui.focusCalls.length, focusCount, 'do not refocus on settlement');
      assert.deepEqual(ui.scrolls, focus === 'status' ? [{element: ui.result, block: 'nearest'}] : []);
      assert.deepEqual(ui.returnLink.scrolls, focus === 'Return' ? ['nearest'] : []);
      ui.assertNoRetry();
    });
  }
}

for (const [action, outcome, respond, message, state, native = false] of [
  ['archive', 'success', request => request.resolve(redirected), 'Bottle archived.'],
  ['archive', 'stale revision', request => request.resolve({status: 409}), changed],
  ['archive', 'missing bottle', request => request.resolve({status: 404}), changed],
  ['archive', 'expired session', request => request.resolve({status: 401}), 'Session expired. Restart Caskhead to sign in.'],
  ...[400, 403, 413, 415, 422].map(status => ['archive', `rejection (${status})`, request => request.resolve({status}), rejected]),
  ['archive', 'unexpected response', request => request.resolve({status: 503}), uncertain, 'uncertain'],
  ['archive', 'network failure', request => request.reject(new Error('response lost')), uncertain, 'uncertain'],
  ['restore', 'timeout', request => request.resolve({status: 408}), uncertain, 'uncertain'],
  ['restore', 'unexpected 200', request => request.resolve({status: 200}), uncertain, 'uncertain'],
  ['archive', 'native success', request => request.resolve(redirected), 'Bottle archived.', undefined, true],
  ['restore', 'native success', request => request.resolve(redirected), 'Bottle restored.', undefined, true],
  ['archive', 'native missing bottle', request => request.resolve({status: 404}), changed, undefined, true],
  ['restore', 'native definite rejection', request => request.resolve({status: 422}), rejected, undefined, true],
]) {
  test(`delayed ${action} ${outcome} updates the result without moving focus from Return`, async () => {
    const ui = review(action, 0, {native});
    const request = ui.submit();
    ui.returnLink.focus();
    const focusCount = ui.focusCalls.length;
    respond(request);
    await settle();
    assert.equal(ui.result.textContent, message);
    assert.equal(ui.controls['#archive-purchase-warning'].hidden, true);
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
  for (const [action, outcome, respond, native = false] of [
    ['archive', 'success', request => request.resolve(redirected)],
    ['restore', 'lost reply', request => request.reject(new Error('response lost'))],
    ['archive', 'native peer conflict', request => request.resolve({status: 409}), true],
  ]) {
    test(`${action} ignores ${outcome} after ${departure}`, async () => {
      const ui = review(action, 0, {native});
      const request = ui.submit();
      ui.returnLink.focus();
      const focusCount = ui.focusCalls.length;
      const state = ui.main.dataset.draftState;
      depart(ui);
      respond(request);
      await settle();
      assert.equal(ui.result.textContent, 'Saving…', 'the old result stays untouched');
      assert.equal(ui.controls['#archive-purchase-warning'].hidden, true);
      assert.equal(ui.main.dataset.draftState, state, 'the old marker stays untouched');
      assert.equal(ui.focusCalls.length, focusCount);
      assert.deepEqual(ui.scrolls, []);
      assert.deepEqual(ui.returnLink.scrolls, []);
      ui.assertNoRetry();
    });
  }
}
