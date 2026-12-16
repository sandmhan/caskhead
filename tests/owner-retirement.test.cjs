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
const labels = ['Long  release <label>\n' + 'x'.repeat(480), 'Long <brand> & company\nLocation:  still the brand'];
const cards = [release, `${release.slice(0, -1)}e`].map((id, index) => ({
  id, identity: [...labels, `Release ID: ${id}`],
  purchase: ['Opened · 350 of 700 mL remaining', `Bottle ID: ${String(index + 1).padStart(32, '0')}`,
    'Location: Shelf  <north>\nSecond & row'],
}));
const settle = () => new Promise(setImmediate);
const expired = 'Session expired. Restart Caskhead to sign in.';
const changed = 'Release or purchase count changed. Return to the collection and review again.';
const rejected = 'Save rejected. Return to the collection before trying again.';
const unavailable = 'Cannot check purchases. Return to the collection to try again.';
const uncertain = 'Save not confirmed. Return to the collection and check the release before trying again.';
const desktopRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';

test('the focusable retirement status immediately precedes Return to the collection', () => {
  assert.match(template, /<p\b[^>]*id="result"[^>]*role="status"[^>]*tabindex="-1">[^<]*<\/p>\s*<a href="\/owner\/collection">Return to the collection<\/a>/);
});

const disclosureMarkup = template.match(/<details\b([^>]*)>\s*<summary>Source purchase<\/summary>\s*<p id="retirement-source" class="purchase-values"><\/p>\s*<\/details>/);

test('only the source purchase summary is in a closed native disclosure', () => {
  assert.ok(disclosureMarkup, 'Source purchase contains exactly one paragraph');
  assert.equal(disclosureMarkup[1], ' class="release-reference"');
  const [before, after] = template.split(disclosureMarkup[0]);
  assert.match(before, /<p id="selected"><\/p>\s*$/);
  assert.match(before, /<p id="retirement-earlier-details" hidden>Earlier details may be out of date\.<\/p>\s*<p id="selected">/);
  assert.match(after, /^\s*<p id="effect"><\/p>\s*<p id="impact"><\/p>\s*<button\b[^>]*id="confirm-retirement"[^>]*aria-describedby="effect impact"[^>]*disabled/);
});

function setup(action, nativeRecovery, cardIndex = 0) {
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
  const nodes = (texts, hasHeading) => texts.map((textContent, index) => ({
    textContent, tag: hasHeading && index === 0 ? 'h2' : 'p',
  }));
  const group = children => ({querySelectorAll: selector => children.filter(({tag}) => selector.split(/,\s*/).includes(tag))});
  const triggers = cards.map(({id, identity, purchase}) => {
    const releaseNodes = nodes(identity, true), purchaseNodes = nodes(purchase);
    const groups = {'[id^="release-"]': group(releaseNodes), '[id^="details-"]': group(purchaseNodes)};
    const card = {
      ...group([...releaseNodes, ...purchaseNodes, ...nodes(['An unrelated card paragraph'])]),
      querySelector: selector => groups[selector] ?? null,
    };
    return Object.assign(new Element(), {
      dataset: {retirement: id, revision, action}, textContent: label,
      closest(selector) { assert.equal(selector, 'li'); return card; },
    });
  });
  const trigger = triggers[cardIndex];
  const heading = new Element(), selected = new Element(), effect = new Element(), impact = new Element();
  const earlier = Object.assign(new Element(), {hidden: /id="retirement-earlier-details" hidden/.test(template)});
  const source = new Element();
  const disclosure = Object.assign(new Element(), {open: disclosureMarkup?.[1].includes(' open') ?? false});
  const summary = Object.assign(new Element(), {
    click() {
      if (!this.dispatchEvent(new Event('click', {cancelable: true}))) return;
      disclosure.open = !disclosure.open;
      disclosure.dispatchEvent(new Event('toggle'));
    },
  });
  const confirm = Object.assign(new Element(840), {disabled: /<button\b[^>]*id="confirm-retirement"[^>]*\bdisabled\b/.test(template)});
  const result = Object.assign(new Element(880), {textContent: 'Checking purchases…'});
  const returnLink = new Element(920);
  const nav = {skip: new Element(), collection: new Element(), session: new Element()};
  result.nextElementSibling = returnLink;
  disclosure.querySelector = selector => ({summary, p: source})[selector] ?? null;
  const review = {h1: heading, '#selected': selected, '.release-reference': disclosure, summary,
    '#retirement-earlier-details': earlier, '#retirement-source': source, '#effect': effect, '#impact': impact,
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
    documentElement: {
      dataset: nativeRecovery ? {nativeRecovery} : {},
      hasAttribute: name => name === 'data-native-desktop' && Boolean(nativeRecovery),
    },
    activeElement: trigger, hasFocus: () => document.foreground, foreground: true,
    querySelector: selector => page[selector] ?? null,
    querySelectorAll(selector) { assert.equal(selector, 'button[data-retirement]'); return triggers; },
  };
  const requests = [];
  const fetch = (url, options) => new Promise((resolve, reject) => requests.push({url, options, resolve, reject}));
  const window = new EventTarget();
  runInNewContext(script, {document, window, fetch, location: {origin}});
  trigger.click();
  assert.equal(document.activeElement, heading);
  assert.equal(confirm.disabled, true);
  assert.equal(result.offscreen, true);
  assert.equal(requests.length, 1);
  assert.equal(requests[0].url, '/owner/retirement');
  assert.equal(requests[0].options.method ?? 'GET', 'GET');
  assert.deepEqual({...requests[0].options.headers}, {
    'X-Caskhead-Csrf': csrf, 'X-Caskhead-Release': cards[cardIndex].id, 'X-Caskhead-Revision': revision,
  });
  return {document, window, main, heading, earlier, selected, source, disclosure, summary, effect, impact, confirm,
    result, returnLink, nav, requests, scrolls, disconnect() {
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

  test(`${action}: same-name releases keep their literal labels and distinct full IDs outside Source purchase`, async () => {
    for (const [index, card] of cards.entries()) {
      const ui = setup(action, undefined, index);
      assert.equal(ui.disclosure.open, false);
      assert.equal(ui.selected.textContent, card.identity.join(' · '));
      assert.equal(ui.source.textContent, card.purchase.join(' · '));
      assert.match(ui.effect.textContent, retired ? /^Allow new purchases/ : /^Stop new purchases/);
      ui.summary.focus();
      async function toggle(open, requests, disabled, draftState) {
        const focusCount = ui.summary.focusCount;
        const impact = ui.impact.textContent;
        const result = ui.result.textContent;
        ui.summary.click();
        await settle();
        assert.equal(ui.disclosure.open, open);
        assert.equal(ui.selected.textContent, card.identity.join(' · '));
        assert.equal(ui.source.textContent, card.purchase.join(' · '));
        assert.equal(ui.document.activeElement, ui.summary);
        assert.equal(ui.summary.focusCount, focusCount);
        assert.deepEqual(ui.scrolls, []);
        assert.equal(ui.requests.length, requests);
        assert.equal(ui.confirm.disabled, disabled);
        assert.equal(ui.main.dataset.draftState, draftState);
        assert.equal(ui.impact.textContent, impact);
        assert.equal(ui.result.textContent, result);
      }
      await toggle(true, 1, true);
      await toggle(false, 1, true);
      await toggle(true, 1, true);

      ui.requests[0].resolve(reply('3'));
      await settle();
      assert.match(ui.impact.textContent, /^Linked purchases: 3, including archived and filtered-out bottles\./);
      await toggle(false, 1, false);
      await toggle(true, 1, false);
      ui.confirm.click();
      assert.equal(ui.requests.length, 2);
      assert.equal(ui.requests[1].options.method, 'POST');
      assert.deepEqual(JSON.parse(ui.requests[1].options.body), {
        csrf, release: card.id, revision, purchases: '3', action, confirm: true,
      });
      ui.summary.focus();
      await toggle(false, 2, true, 'saving');
      ui.requests[1].resolve({type: 'opaqueredirect'});
      await settle();
      assert.equal(ui.result.textContent, retired ? 'Release restored.' : 'Release retired.');
      assert.equal(ui.main.dataset.draftState, undefined);
      assert.equal(ui.document.activeElement, ui.summary);
      assert.deepEqual(ui.scrolls, []);
    }
  });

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

  for (const destination of ['skip', 'collection', 'session', 'skip-activated', 'source purchase', 'background']) {
    test(`${action}: late impact failure respects ${destination} navigation`, async () => {
      const ui = setup(action);
      if (destination === 'background') ui.document.foreground = false;
      else if (destination === 'source purchase') {
        ui.summary.focus();
        ui.summary.click();
      } else {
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

  for (const [outcome, respond, lead, state, focusTarget] of [
    ['peer count conflict', request => request.resolve({status: 409}),
      retired ? 'Restoration rejected.' : 'Retirement rejected.', undefined, 'result'],
    ['lost reply', request => request.reject(new Error('response lost')), 'Save not confirmed.', 'uncertain', 'returnLink'],
    ['timeout', request => request.resolve({status: 408}), 'Save not confirmed.', 'uncertain', 'result'],
    ['timeout in an inactive window', request => request.resolve({status: 408}), 'Save not confirmed.', 'uncertain', 'background'],
  ]) {
    test(`${action}: native ${outcome} calls for readback of the same release without replay`, async () => {
      const ui = setup(action, desktopRecovery, 1);
      ui.requests[0].resolve(reply('1'));
      await settle();
      assert.match(ui.impact.textContent, /^Linked purchases: 1,/);
      ui.confirm.click();
      assert.equal(ui.main.dataset.draftState, 'saving');
      assert.deepEqual(JSON.parse(ui.requests[1].options.body), {
        csrf, release: cards[1].id, revision, purchases: '1', action, confirm: true,
      });
      const focused = focusTarget === 'returnLink' ? ui.returnLink : ui.result;
      if (focusTarget === 'returnLink') focused.focus();
      if (focusTarget === 'background') ui.document.foreground = false;
      const focusCount = focused.focusCount;
      respond(ui.requests[1]);
      await settle();

      const message = ui.result.textContent;
      assert.ok(message.startsWith(lead), message);
      assert.match(message, /same Release ID/);
      assert.match(message, /status and (?:purchase )?count/);
      assert.match(message, /fresh Caskhead window on the same collection/);
      assert.match(message, /include archived bottles/i);
      assert.equal(message.includes('may have succeeded'), state === 'uncertain');
      for (const value of [...labels, cards[1].id, csrf]) assert.equal(message.includes(value), false);
      assert.equal(ui.earlier.hidden, false);
      assert.match(ui.impact.textContent, /^Linked purchases when reviewed: 1 \(may be out of date\)\./);
      assert.equal(ui.selected.textContent, cards[1].identity.join(' · '));
      assert.equal(ui.main.dataset.draftState, state);
      assert.equal(ui.document.activeElement, focused);
      assert.equal(focused.focusCount, focusCount);
      assert.deepEqual(ui.scrolls, focusTarget === 'background' ? [] : [{element: focused, block: 'nearest'}]);
      assert.equal(ui.confirm.disabled, true);
      ui.confirm.click();
      assert.equal(ui.requests.length, 2);
    });
  }

  test(`${action}: native impact conflicts and non-conflict definite saves keep their existing status`, async () => {
    const impact = setup(action, desktopRecovery);
    impact.requests[0].resolve({status: 409});
    await settle();
    assert.equal(impact.result.textContent, changed);
    assert.equal(impact.earlier.hidden, true);
    assert.equal(impact.main.dataset.draftState, undefined);
    remainsReadOnly(impact);
    for (const [response, message] of [
      [{type: 'opaqueredirect'}, retired ? 'Release restored.' : 'Release retired.'],
      [{status: 404}, changed], [{status: 422}, rejected],
    ]) {
      const ui = setup(action, desktopRecovery);
      ui.requests[0].resolve(reply('1'));
      await settle();
      ui.confirm.click();
      ui.requests[1].resolve(response);
      await settle();
      assert.equal(ui.result.textContent, message);
      assert.equal(ui.main.dataset.draftState, undefined);
      assert.equal(ui.earlier.hidden, true);
      assert.match(ui.impact.textContent, /^Linked purchases: 1,/);
      assert.equal(ui.confirm.disabled, true);
      ui.confirm.click();
      assert.equal(ui.requests.length, 2);
    }
  });

  test(`${action}: a native 401 explains reopening after either request`, async () => {
    for (const save of [false, true]) {
      const ui = setup(action, desktopRecovery);
      if (save) {
        ui.requests[0].resolve(reply('3'));
        await settle();
        ui.confirm.click();
      }
      ui.requests.at(-1).resolve({status: 401});
      await settle();
      assert.equal(ui.result.textContent, desktopRecovery);
      assert.equal(ui.requests.length, save ? 2 : 1);
      assert.equal(ui.main.dataset.draftState, undefined);
    }
  });

  for (const [outcome, response, nativeRecovery] of [
    ['success', {type: 'opaqueredirect'}],
    ['native peer conflict', {status: 409}, desktopRecovery],
  ]) {
    test(`${action}: Leave page suppresses ${outcome} delivered before pagehide`, async () => {
      const ui = setup(action, nativeRecovery);
      ui.requests[0].resolve(reply('3'));
      await settle();
      ui.confirm.click();
      ui.returnLink.focus();
      ui.main.dataset.leaveRequested = 'true';
      ui.requests[1].resolve(response);
      await settle();
      assert.equal(ui.main.dataset.draftState, 'saving');
      assert.equal(ui.result.textContent, 'Saving…');
      assert.equal(ui.earlier.hidden, true);
      assert.match(ui.impact.textContent, /^Linked purchases: 3,/);
      assert.equal(ui.document.activeElement, ui.returnLink);
      assert.deepEqual(ui.scrolls, []);
      assert.equal(ui.requests.length, 2);
    });
  }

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
