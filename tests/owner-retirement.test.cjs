// Run with node --test tests/owner-retirement.test.cjs. Simulated controls, not browser layout.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const script = readFileSync(`${__dirname}/../src/web/owner/retirement.js`, 'utf8');
const template = readFileSync(`${__dirname}/../src/web/owner/retirement.html`, 'utf8');
const origin = 'http://127.0.0.1:9090';
const release = '0123456789abcdef'.repeat(2);
const revision = '9223372036854775807';
const csrf = 'a1'.repeat(32);
const labels = ['Long release <label> '.repeat(24), 'Long brand / location '.repeat(23)];
const settle = () => new Promise(setImmediate);
const expired = 'Session expired. Restart Caskhead to sign in.';
const changed = 'Release or purchase count changed. Return to the collection and review again.';
const rejected = 'Save rejected. Return to the collection before trying again.';
const unavailable = 'Cannot check purchases. Return to the collection to try again.';
const uncertain = 'Save not confirmed. Return to the collection and check the release before trying again.';

test('the focusable retirement status immediately precedes Return to the collection', () => {
  assert.match(template, /<p\b[^>]*id="result"[^>]*role="status"[^>]*tabindex="-1">[^<]*<\/p>\s*<a href="\/owner\/collection">Return to the collection<\/a>/);
});

function setup(action, nativeRecovery) {
  const label = action === 'retire' ? 'Retire shared release' : 'Restore shared release';
  const scrolls = [];
  let viewportTop = 0;
  class Element extends EventTarget {
    isConnected = true;
    textContent = '';
    constructor(top = 0) { super(); this.top = top; }
    focus({preventScroll} = {}) {
      assert.ok(this.isConnected);
      this.focusCount = (this.focusCount ?? 0) + 1;
      if (document.activeElement !== this) document.activeElement?.dispatchEvent(new Event('blur'));
      document.activeElement = this;
      if (!preventScroll && this.offscreen) viewportTop = this.top;
    }
    get offscreen() { return this.top < viewportTop || this.top >= viewportTop + 320; }
    scrollIntoView(options) {
      assert.ok(this.isConnected);
      scrolls.push({element: this, ...options});
      viewportTop = this.top;
    }
    // Dispatch even when disabled so the test can detect a prematurely installed handler.
    click() { this.dispatchEvent(new Event('click')); }
  }
  const trigger = Object.assign(new Element(), {
    dataset: {retirement: release, revision, action}, textContent: label,
    closest: () => ({querySelectorAll: () => labels.map(textContent => ({textContent}))}),
  });
  const heading = new Element(), selected = new Element(), effect = new Element(), impact = new Element();
  const confirm = Object.assign(new Element(840), {disabled: /<button\b[^>]*id="confirm-retirement"[^>]*\bdisabled\b/.test(template)});
  const result = Object.assign(new Element(880), {textContent: 'Checking purchases…'});
  const returnLink = new Element(920);
  const nav = {skip: new Element(), collection: new Element(), session: new Element()};
  result.nextElementSibling = returnLink;
  const review = {h1: heading, '#selected': selected, '#effect': effect, '#impact': impact,
    '#confirm-retirement': confirm, '#result': result};
  const content = {};
  let children = {};
  const main = {
    dataset: {}, isConnected: true,
    replaceChildren(fragment) { assert.equal(fragment, content); children = review; },
    querySelector: selector => children[selector] ?? null,
  };
  const page = {'[name=csrf]': {value: csrf}, main, '#retirement-review': {content}};
  const document = {
    documentElement: {dataset: nativeRecovery ? {nativeRecovery} : {}},
    activeElement: trigger, hasFocus: () => document.foreground, foreground: true,
    querySelector: selector => page[selector] ?? null,
    querySelectorAll(selector) { assert.equal(selector, 'button[data-retirement]'); return [trigger]; },
  };
  const requests = [];
  const fetch = (url, options) => new Promise((resolve, reject) => requests.push({url, options, resolve, reject}));
  const window = new EventTarget();
  runInNewContext(script, {document, window, fetch, location: {origin}});
  trigger.click();
  assert.equal(document.activeElement, heading);
  assert.equal(selected.textContent, labels.join(' · '));
  assert.equal(confirm.disabled, true);
  assert.equal(result.offscreen, true);
  assert.equal(requests.length, 1);
  assert.equal(requests[0].url, '/owner/retirement');
  assert.equal(requests[0].options.method ?? 'GET', 'GET');
  assert.deepEqual({...requests[0].options.headers}, {
    'X-Caskhead-Csrf': csrf, 'X-Caskhead-Release': release, 'X-Caskhead-Revision': revision,
  });
  return {document, window, main, heading, impact, confirm, result, returnLink, nav, requests, scrolls, disconnect() {
    main.isConnected = false;
    for (const element of [...Object.values(review), returnLink]) element.isConnected = false;
    children = {};
    document.activeElement = new Element(); // Focus falls back to the body after page exit.
  }};
}

function remainsReadOnly(ui) {
  assert.equal(ui.confirm.disabled, true);
  assert.equal(ui.impact.textContent, '');
  ui.confirm.click();
  assert.equal(ui.requests.length, 1);
}

for (const action of ['retire', 'restore']) {
  const retired = action === 'restore';
  const reply = (purchases, state = retired) => ({status: 200, json: async () => ({retired: state, purchases})});
  for (const [failure, respond, message] of [
    ['401', request => request.resolve({status: 401}), expired],
    ['404', request => request.resolve({status: 404}), changed],
    ['409', request => request.resolve({status: 409}), changed],
    ['invalid purchase count', request => request.resolve(reply('0')), unavailable],
    ['wrong retirement state', request => request.resolve(reply('3', !retired)), unavailable],
    ['network failure', request => request.reject(new Error('offline')), unavailable],
  ]) {
    test(`${action}: ${failure} brings the offscreen result into focus without permitting a write`, async () => {
      const ui = setup(action);
      respond(ui.requests[0]);
      await settle();
      assert.equal(ui.result.textContent, message);
      remainsReadOnly(ui);
      assert.equal(ui.document.activeElement, ui.result);
      assert.deepEqual(ui.scrolls, [{element: ui.result, block: 'nearest'}]);
      assert.equal(ui.result.offscreen, false);
    });
  }

  test(`${action}: a late failure leaves focus and scroll on the return link`, async () => {
    const ui = setup(action);
    ui.returnLink.focus();
    ui.requests[0].resolve({status: 409});
    await settle();
    assert.equal(ui.result.textContent, changed);
    remainsReadOnly(ui);
    assert.equal(ui.document.activeElement, ui.returnLink);
    assert.deepEqual(ui.scrolls, []);
  });

  for (const destination of ['skip', 'collection', 'session', 'skip-activated', 'background']) {
    test(`${action}: late impact failure respects ${destination} navigation`, async () => {
      const ui = setup(action);
      if (destination === 'background') ui.document.foreground = false;
      else {
        ui.nav[destination === 'skip-activated' ? 'skip' : destination].focus();
        if (destination === 'skip-activated') ui.heading.focus();
      }
      const focused = ui.document.activeElement;
      const focusCount = focused.focusCount;
      ui.requests[0].resolve({status: 409});
      await settle();
      assert.equal(ui.result.textContent, changed);
      remainsReadOnly(ui);
      assert.equal(ui.document.activeElement, focused);
      assert.equal(focused.focusCount, focusCount);
      assert.deepEqual(ui.scrolls, []);
    });
  }

  test(`${action}: a failure after page exit leaves the detached review alone`, async () => {
    const ui = setup(action);
    ui.disconnect();
    const focus = ui.document.activeElement;
    ui.requests[0].reject(new Error('offline'));
    await settle();
    assert.equal(ui.result.textContent, 'Checking purchases…');
    remainsReadOnly(ui);
    assert.equal(ui.document.activeElement, focus);
    assert.deepEqual(ui.scrolls, []);
  });

  test(`${action}: a valid impact arriving after page exit does not enable the old review`, async () => {
    const ui = setup(action);
    ui.disconnect();
    ui.requests[0].resolve(reply('3'));
    await settle();
    remainsReadOnly(ui);
    assert.deepEqual(ui.scrolls, []);
  });

  test(`${action}: a valid review requires one explicit confirmation with the reviewed count`, async () => {
    const ui = setup(action);
    remainsReadOnly(ui);
    ui.requests[0].resolve(reply('3'));
    await settle();
    assert.match(ui.impact.textContent, /^Linked purchases: 3, including archived and filtered-out bottles\./);
    assert.equal(ui.result.textContent, '');
    assert.equal(ui.confirm.disabled, false);
    assert.equal(ui.document.activeElement, ui.heading);
    assert.deepEqual(ui.scrolls, []);
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.main.dataset.draftState, undefined);

    ui.confirm.click();
    assert.equal(ui.main.dataset.draftState, 'saving');
    ui.confirm.click();
    assert.equal(ui.requests.length, 2);
    assert.equal(ui.confirm.disabled, true);
    const {url, options} = ui.requests[1];
    assert.equal(url, '/owner/retirement');
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), {csrf, release, revision, purchases: '3', action, confirm: true});
    ui.requests[1].resolve({type: 'opaqueredirect'});
    await settle();
    assert.equal(ui.result.textContent, retired ? 'Release restored.' : 'Release retired.');
    assert.equal(ui.main.dataset.draftState, undefined);
    assert.equal(ui.document.activeElement, ui.result);
    assert.equal(ui.requests.length, 2);
  });

  for (const [outcome, respond, message] of [
    ['success', request => request.resolve({type: 'opaqueredirect'}), retired ? 'Release restored.' : 'Release retired.'],
    ['stale', request => request.resolve({status: 409}), changed],
    ['network failure', request => request.reject(new Error('response lost')), uncertain],
  ]) {
    for (const focusTarget of ['result', 'returnLink', 'elsewhere', 'disconnected', 'background']) {
      test(`${action}: delayed ${outcome} preserves ${focusTarget} focus and does not resend`, async () => {
        const ui = setup(action);
        ui.requests[0].resolve(reply('3'));
        await settle();
        ui.confirm.click();
        assert.equal(ui.result.textContent, 'Saving…');
        assert.equal(ui.document.activeElement, ui.result);
        assert.equal(ui.result.focusCount, 1);
        assert.equal(ui.requests.length, 2);
        if (focusTarget === 'returnLink') ui.returnLink.focus();
        if (focusTarget === 'elsewhere') ui.heading.focus();
        if (focusTarget === 'disconnected') ui.disconnect();
        if (focusTarget === 'background') ui.document.foreground = false;
        const focused = ui.document.activeElement;
        const focusCount = focused.focusCount;
        respond(ui.requests[1]);
        await settle();
        assert.equal(ui.result.textContent, focusTarget === 'disconnected' ? 'Saving…' : message);
        assert.equal(ui.document.activeElement, focused);
        assert.equal(focused.focusCount, focusCount);
        const expected = ['result', 'returnLink'].includes(focusTarget)
          ? [{element: focused, block: 'nearest'}] : [];
        assert.deepEqual(ui.scrolls, expected);
        ui.confirm.click();
        assert.equal(ui.requests.length, 2);
      });
    }
  }

  for (const [outcome, respond, state, message] of [
    ['success', request => request.resolve({type: 'opaqueredirect'}), undefined],
    ['not found', request => request.resolve({status: 404}), undefined],
    ['conflict', request => request.resolve({status: 409}), undefined],
    ['expired', request => request.resolve({status: 401}), undefined],
    ...[400, 403, 413, 415, 422].map(status => [
      `rejected (${status})`, request => request.resolve({status}), undefined, rejected,
    ]),
    ['timeout', request => request.resolve({status: 408}), 'uncertain', uncertain],
    ['unknown status', request => request.resolve({status: 500}), 'uncertain'],
    ['lost response', request => request.reject(new Error('lost')), 'uncertain'],
  ]) {
    test(`${action}: ${outcome} sets departure state for the save outcome`, async () => {
      const ui = setup(action);
      assert.equal(ui.main.dataset.draftState, undefined);
      ui.requests[0].resolve(reply('3'));
      await settle();
      assert.equal(ui.main.dataset.draftState, undefined);
      ui.confirm.click();
      assert.equal(ui.main.dataset.draftState, 'saving');
      respond(ui.requests[1]);
      await settle();
      assert.equal(ui.main.dataset.draftState, state);
      if (message) assert.equal(ui.result.textContent, message);
      ui.confirm.click();
      assert.equal(ui.requests.length, 2);
    });
  }

  test(`${action}: a native 401 explains reopening after either request`, async () => {
    const recovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
    for (const save of [false, true]) {
      const ui = setup(action, recovery);
      if (save) {
        ui.requests[0].resolve(reply('3'));
        await settle();
        ui.confirm.click();
      }
      ui.requests.at(-1).resolve({status: 401});
      await settle();
      assert.equal(ui.result.textContent, recovery);
      assert.equal(ui.requests.length, save ? 2 : 1);
      assert.equal(ui.main.dataset.draftState, undefined);
    }
  });

  test(`${action}: Leave page suppresses a result delivered before pagehide`, async () => {
    const ui = setup(action);
    ui.requests[0].resolve(reply('3'));
    await settle();
    ui.confirm.click();
    ui.returnLink.focus();
    ui.main.dataset.leaveRequested = 'true';
    ui.requests[1].resolve({type: 'opaqueredirect'});
    await settle();
    assert.equal(ui.main.dataset.draftState, 'saving');
    assert.equal(ui.result.textContent, 'Saving…');
    assert.equal(ui.document.activeElement, ui.returnLink);
    assert.deepEqual(ui.scrolls, []);
    assert.equal(ui.requests.length, 2);
  });

  for (const exit of ['pagehide', 'detachment']) {
    for (const [outcome, respond] of [
      ['success', request => request.resolve({type: 'opaqueredirect'})],
      ['rejection', request => request.resolve({status: 409})],
      ['lost response', request => request.reject(new Error('lost'))],
    ]) {
      test(`${action}: ${outcome} after ${exit} does not update the old view`, async () => {
        const ui = setup(action);
        ui.requests[0].resolve(reply('3'));
        await settle();
        ui.confirm.click();
        if (exit === 'pagehide') ui.window.dispatchEvent(new Event('pagehide'));
        else ui.disconnect();
        const focused = ui.document.activeElement;
        respond(ui.requests[1]);
        await settle();
        assert.equal(ui.main.dataset.draftState, 'saving');
        assert.equal(ui.result.textContent, 'Saving…');
        assert.equal(ui.document.activeElement, focused);
        assert.deepEqual(ui.scrolls, []);
        assert.equal(ui.requests.length, 2);
      });
    }
    test(`${action}: impact after ${exit} does not update the old view`, async () => {
      const ui = setup(action);
      if (exit === 'pagehide') ui.window.dispatchEvent(new Event('pagehide'));
      else ui.disconnect();
      ui.requests[0].resolve(reply('3'));
      await settle();
      assert.equal(ui.main.dataset.draftState, undefined);
      assert.equal(ui.impact.textContent, '');
      assert.equal(ui.result.textContent, 'Checking purchases…');
      assert.equal(ui.confirm.disabled, true);
    });
  }

  test(`${action}: losing the save response reports uncertainty without sending another POST`, async () => {
    const ui = setup(action);
    ui.requests[0].resolve(reply('3'));
    await settle();
    assert.equal(ui.confirm.disabled, false);
    ui.confirm.click();
    assert.equal(ui.requests.length, 2);
    assert.equal(ui.requests[1].options.method, 'POST');
    ui.requests[1].reject(new Error('response lost'));
    await settle();
    assert.equal(ui.result.textContent, uncertain);
    assert.equal(ui.main.dataset.draftState, 'uncertain');
    assert.equal(ui.document.activeElement, ui.result);
    assert.equal(ui.confirm.disabled, true);
    ui.confirm.click();
    assert.equal(ui.requests.length, 2);
  });
}
