// Run with node --test tests/owner-pair-ui.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { test } = require('node:test');
const { runInNewContext } = require('node:vm');
const { resolve } = require('node:path');

const root = resolve(__dirname, '..');
const origin = 'http://localhost:8080';
const csrf = 'a'.repeat(64);
const lifetime = 300_000;

class Element extends EventTarget {
  fire(type) { this.dispatchEvent(new Event(type)); }
  textContent = '';
}

function setup() {
  const html = readFileSync(resolve(root, 'src/web/owner/pair.html'), 'utf8');
  const account = readFileSync(resolve(root, 'src/web/account.html'), 'utf8');
  const script = readFileSync(resolve(root, 'src/web/owner/pair.js'), 'utf8');
  const elements = new Map(Array.from(html.matchAll(/<[^>]+\bid="([\w-]+)"[^>]*>/g), ([tag, id]) => [
    `#${id}`, Object.assign(new Element(), {
      checked: false,
      disabled: /\sdisabled\b/.test(tag),
      hidden: /\shidden\b/.test(tag),
    }),
  ]));
  const get = (selector) => elements.get(selector) ?? null;
  for (const el of elements.values()) el.querySelector = get;
  assert.match(account, /action="\/owner\/logout"/);
  const logout = Object.assign(new Element(), {
    querySelector: (selector) => selector === 'input[name="csrf"]' ? {value: csrf} : null,
  });
  const scrolls = [];
  let scrollY = 0;
  const window = Object.assign(new Element(), {
    scrollBy(options) { scrolls.push(options.top); scrollY += options.top; },
  });
  let windowFocused = true;
  const document = Object.assign(new Element(), {
    querySelector: (selector) => selector === 'form[action="/owner/logout"]' ? logout : get(selector),
    documentElement: {clientHeight: 360},
    visibilityState: 'visible',
    hasFocus: () => windowFocused,
  });
  const focusCalls = [];
  for (const el of [...elements.values(), logout]) {
    el.isConnected = true;
    el.focus = () => {
      focusCalls.push(el);
      const previous = document.activeElement;
      document.activeElement = el;
      if (previous !== el) previous?.fire('blur');
    };
    el.getBoundingClientRect = () => {
      const {top, height} = el.box ?? {top: 0, height: 0};
      return {top: top - scrollY, bottom: top + height - scrollY, height};
    };
  }
  const frames = new Map();
  let nextFrame = 0;
  const requests = [];
  let time = 0;
  let wall = 0;
  let nextTimer = 0;
  const timers = new Map();
  runInNewContext(script, {
    document, window, location: {origin}, URLSearchParams, Uint8Array,
    Date: {now: () => wall}, performance: {now: () => time},
    getComputedStyle: () => ({outlineStyle: 'solid', outlineWidth: '3px', outlineOffset: '4px'}),
    requestAnimationFrame: (fn) => {
      const id = ++nextFrame;
      frames.set(id, fn);
      return id;
    },
    cancelAnimationFrame: (id) => frames.delete(id),
    setTimeout: (fn, ms) => {
      const id = ++nextTimer;
      timers.set(id, {fn, deadline: time + ms});
      return id;
    },
    clearTimeout: (id) => timers.delete(id),
    fetch: (url, options) => new Promise((reply, reject) => {
      requests.push({url, options, reply, reject});
    }),
  }, {filename: 'pair.js'});

  const confirm = (action) => {
    const checkbox = get(`#owner-${action}-confirm`);
    checkbox.checked = true;
    checkbox.fire('change');
  };
  const click = (action) => get(`#owner-${action}-button`).fire('click');
  return {
    html, get, confirm, click, logout, window, document, requests, timers, scrolls, focusCalls,
    result: get('#owner-pair-status'),
    pinRow: get('#owner-pair-pin'),
    start(action) { confirm(action); click(action); return requests.at(-1); },
    setVisibility(state) {
      document.visibilityState = state;
      document.fire('visibilitychange');
    },
    setWindowFocus(focused) {
      windowFocused = focused;
      if (!focused) window.fire('blur');
    },
    paint() {
      for (const [id, fn] of frames) {
        frames.delete(id);
        fn();
      }
    },
    advance(ms) {
      time += ms;
      wall += ms;
      for (const [id, {fn, deadline}] of timers) {
        if (deadline <= time) { timers.delete(id); fn(); }
      }
    },
    sleep(ms) { wall += ms; },
    pin: () => get('#owner-pair-value').textContent,
    status: () => get('#owner-pair-status').textContent,
  };
}

const settle = () => new Promise(setImmediate);
async function respond(request, status, body) {
  request.reply(new Response(body, {status}));
  await settle();
}

function assertRequest({url, options}, path, confirm) {
  assert.equal(url, `/owner/pair/${path}`);
  assert.equal(options.method, 'POST');
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.redirect, 'error');
  assert.equal(options.cache, 'no-store');
  assert.equal(options.referrer, `${origin}/`);
  assert.equal(options.referrerPolicy, 'same-origin');
  assert.equal(options.headers['Content-Type'], 'application/x-www-form-urlencoded');
  assert.equal(options.body.toString(), `csrf=${csrf}&confirm=${confirm}`);
}

test('native controls describe the plaintext risk and require fresh confirmation for each exact POST', async () => {
  const ui = setup();
  assert.match(ui.html, /trusted private Wi-Fi/i);
  assert.match(ui.html, /plaintext/i);
  assert.match(ui.html, /paired phone can.*look up.*release names, brands and package sizes.*barcode/i);
  assert.match(ui.html, /signing out does not revoke phone access/i);
  assert.match(ui.html, /pairing a new phone disconnects the previous one/i);
  assert.match(ui.html, /<script defer src="\/owner\/pair\.js"><\/script>/);
  assert.match(ui.html, /<p id="owner-pair-status" role="status" tabindex="-1"><\/p>\s*<p id="owner-pair-pin" hidden>/);
  for (const action of ['pair', 'revoke']) {
    assert.match(ui.html, new RegExp(`<label[^>]*>\\s*<input id="owner-${action}-confirm" type="checkbox"`));
    assert.match(ui.html, new RegExp(`<button id="owner-${action}-button" type="button" disabled>`));
    assert.equal(ui.get(`#owner-${action}-button`).disabled, true);
    ui.click(action);
  }
  assert.equal(ui.requests.length, 0);
  ui.confirm('pair');
  assert.equal(ui.get('#owner-pair-button').disabled, false);
  assert.equal(ui.get('#owner-revoke-button').disabled, true);
  ui.click('pair');
  assertRequest(ui.requests[0], 'challenge', 'pair');
  ui.confirm('revoke');
  ui.click('revoke');
  assert.equal(ui.requests.length, 1, 'do not race an in-flight challenge with revocation');
  await respond(ui.requests[0], 200, '01234567');
  assert.equal(ui.pin(), '01234567');
  ui.click('pair');
  ui.click('revoke');
  assert.equal(ui.requests.length, 1);
  const revoke = ui.start('revoke');
  assertRequest(revoke, 'revoke', 'revoke');
  assert.equal(ui.pin(), '');
  await respond(revoke, 204);
  assert.match(ui.status(), /revoked.*pending PIN.*phone session/i);
});

test('PIN preserves leading zeroes and expires five minutes from request, not from response', async () => {
  const ui = setup();
  const request = ui.start('pair');
  ui.advance(lifetime - 1);
  await respond(request, 200, '00000001');
  assert.equal(ui.pin(), '00000001');
  assert.equal(ui.get('#owner-pair-pin').hidden, false);
  ui.advance(1);
  assert.equal(ui.pin(), '');
  assert.equal(ui.get('#owner-pair-pin').hidden, true);
  assert.match(ui.status(), /expired/i);
});

test('never displays a PIN when the body arrives at the deadline', async () => {
  const ui = setup();
  let finishBody;
  ui.start('pair').reply({status: 200, arrayBuffer: () => new Promise((resolve) => { finishBody = resolve; })});
  await settle();
  ui.advance(lifetime);
  finishBody(new TextEncoder().encode('00000000').buffer);
  await settle();
  assert.equal(ui.pin(), '');
  assert.match(ui.status(), /expired/i);
});

test('visibility checks elapsed wall time after suspension', async () => {
  const ui = setup();
  await respond(ui.start('pair'), 200, '12345678');
  ui.sleep(lifetime);
  ui.document.fire('visibilitychange');
  assert.equal(ui.pin(), '');
  assert.equal(ui.timers.size, 0);
});

test('replacement removes the old PIN and timer before waiting for the new PIN', async () => {
  const ui = setup();
  await respond(ui.start('pair'), 200, '12345678');
  ui.advance(1_000);
  const request = ui.start('pair');
  assert.equal(ui.pin(), '');
  assert.equal(ui.timers.size, 0);
  await respond(request, 200, '23456789');
  ui.advance(lifetime - 1_000);
  assert.equal(ui.pin(), '23456789');
});

test('non-200 challenges and malformed response bytes never appear in the UI', async () => {
  const ui = setup();
  for (const [status, body] of [
    [201, '12345678'], [200, '1234567'], [200, '123456789'], [200, '12345678\n'],
    [200, '1234567x'], [200, '１２３４５６７８'], [200, '\ufeff12345678'],
  ]) {
    await respond(ui.start('pair'), status, body);
    assert.equal(ui.pin(), '');
    assert.match(ui.status(), /could not confirm/i);
    assert.equal(ui.timers.size, 0);
  }
});

test('network failures and non-204 revocation report uncertainty without retrying', async () => {
  const ui = setup();
  for (const action of ['pair', 'revoke']) {
    const request = ui.start(action);
    const count = ui.requests.length;
    request.reject(new Error('network lost'));
    await settle();
    assert.equal(ui.requests.length, count);
    assert.equal(ui.pin(), '');
    assert.match(ui.status(), /could not confirm/i);
    assert.equal(ui.get(`#owner-${action}-button`).disabled, true);
  }
  await respond(ui.start('revoke'), 200, '');
  assert.match(ui.status(), /could not confirm/i);
  assert.doesNotMatch(ui.status(), /access revoked/i);
});

test('a delayed PIN reply reveals the focused status outline and the separate PIN together when they fit', async () => {
  const ui = setup();
  ui.result.box = {top: 280, height: 55};
  ui.pinRow.box = {top: 350, height: 35};
  const request = ui.start('pair');
  assert.equal(ui.document.activeElement, ui.result);
  await respond(request, 200, '01234567');
  ui.paint();

  assert.equal(ui.pin(), '01234567');
  assert.equal(ui.pinRow.hidden, false);
  assert.doesNotMatch(ui.status(), /01234567/);
  assert.deepEqual(ui.focusCalls, [ui.result]);
  assert.equal(ui.document.activeElement, ui.result);
  assert.equal(ui.scrolls.length, 1);
  assert.ok(ui.result.getBoundingClientRect().top >= 7);
  assert.ok(ui.pinRow.getBoundingClientRect().bottom <= 360);
});

test('when the PIN cannot fit with the focused status, only reveal the status and its outline', async () => {
  const ui = setup();
  ui.document.documentElement.clientHeight = 100;
  ui.result.box = {top: 58, height: 40};
  ui.pinRow.box = {top: 116, height: 40};
  await respond(ui.start('pair'), 200, '01234567');
  ui.paint();

  assert.equal(ui.pinRow.hidden, false);
  assert.deepEqual(ui.focusCalls, [ui.result]);
  assert.equal(ui.scrolls.length, 1);
  assert.ok(ui.result.getBoundingClientRect().top >= 7);
  assert.ok(ui.result.getBoundingClientRect().bottom <= 93);
  assert.ok(ui.pinRow.getBoundingClientRect().bottom > 100);
});

for (const [scenario, statusBox, pinBox] of [
  ['already visible', {top: 20, height: 55}, {top: 90, height: 35}],
  ['too tall to fit the focused result', {top: 20, height: 350}, {top: 385, height: 35}],
]) {
  test(`does not scroll when ${scenario}`, async () => {
    const ui = setup();
    ui.result.box = statusBox;
    ui.pinRow.box = pinBox;
    await respond(ui.start('pair'), 200, '01234567');
    ui.paint();
    assert.equal(ui.pinRow.hidden, false);
    assert.deepEqual(ui.focusCalls, [ui.result]);
    assert.deepEqual(ui.scrolls, []);
  });
}

test('expiry clears the PIN and reveals the still-focused result above the viewport without refocusing', async () => {
  const ui = setup();
  ui.result.box = {top: 20, height: 55};
  ui.pinRow.box = {top: 90, height: 35};
  await respond(ui.start('pair'), 200, '01234567');
  ui.paint();
  ui.result.box = {top: 3, height: 45};
  ui.advance(lifetime);
  ui.paint();

  assert.match(ui.status(), /expired/i);
  assert.equal(ui.pin(), '');
  assert.equal(ui.pinRow.hidden, true);
  assert.deepEqual(ui.focusCalls, [ui.result]);
  assert.equal(ui.scrolls.length, 1);
  assert.ok(ui.result.getBoundingClientRect().top >= 7);
});

for (const [outcome, status, expected] of [
  ['confirmed', 204, /access revoked/i],
  ['denied', 401, /session expired/i],
  ['lost', null, /could not confirm revocation/i],
]) {
  test(`${outcome} revoke reply reveals the focused result and leaves the PIN cleared`, async () => {
    const ui = setup();
    await respond(ui.start('pair'), 200, '01234567');
    ui.paint();
    const revoke = ui.start('revoke');
    ui.result.box = {top: 310, height: 70};
    if (status) {
      await respond(revoke, status);
    } else {
      revoke.reject(new Error('network lost'));
      await settle();
    }
    ui.paint();
    assert.match(ui.status(), expected);
    assert.equal(ui.pin(), '');
    assert.equal(ui.pinRow.hidden, true);
    assert.deepEqual(ui.focusCalls, [ui.result, ui.result]);
    assert.equal(ui.scrolls.length, 1);
    assert.ok(ui.result.getBoundingClientRect().bottom <= 353);
    assert.equal(ui.requests.length, 2);
  });
}

for (const [scenario, leave] of [
  ['focus moved away', (ui) => ui.logout.focus()],
  ['the tab is hidden', (ui) => ui.setVisibility('hidden')],
  ['the window is inactive', (ui) => ui.setWindowFocus(false)],
]) {
  test(`reply and expiry still update without focus or scroll when ${scenario}`, async () => {
    const ui = setup();
    ui.result.box = {top: 350, height: 55};
    ui.pinRow.box = {top: 420, height: 35};
    const request = ui.start('pair');
    leave(ui);
    const focus = ui.document.activeElement;
    const focusCount = ui.focusCalls.length;
    await respond(request, 200, '01234567');
    ui.paint();
    assert.equal(ui.pin(), '01234567');
    assert.doesNotMatch(ui.status(), /01234567/);
    ui.advance(lifetime);
    ui.paint();
    assert.match(ui.status(), /expired/i);
    assert.equal(ui.pin(), '');
    assert.equal(ui.document.activeElement, focus);
    assert.equal(ui.focusCalls.length, focusCount);
    assert.deepEqual(ui.scrolls, []);
  });
}

test('moving focus after a reply cancels the queued reveal even if focus returns before paint', async () => {
  const ui = setup();
  ui.result.box = {top: 350, height: 55};
  ui.pinRow.box = {top: 420, height: 35};
  await respond(ui.start('pair'), 200, '01234567');
  ui.logout.focus();
  ui.result.focus();
  ui.paint();
  assert.equal(ui.pin(), '01234567');
  assert.deepEqual(ui.focusCalls, [ui.result, ui.logout, ui.result]);
  assert.deepEqual(ui.scrolls, []);
});

test('a reveal queued before a tab is hidden does not run on return or scroll on the visibility expiry check', async () => {
  const ui = setup();
  ui.result.box = {top: 350, height: 55};
  ui.pinRow.box = {top: 420, height: 35};
  await respond(ui.start('pair'), 200, '01234567');
  ui.setVisibility('hidden');
  ui.setVisibility('visible');
  ui.paint();
  assert.equal(ui.pin(), '01234567');
  assert.deepEqual(ui.scrolls, []);

  ui.setVisibility('hidden');
  ui.sleep(lifetime);
  ui.setVisibility('visible');
  ui.paint();
  assert.match(ui.status(), /expired/i);
  assert.equal(ui.pin(), '');
  assert.deepEqual(ui.focusCalls, [ui.result]);
  assert.deepEqual(ui.scrolls, []);
});

for (const event of ['logout', 'pagehide']) {
  test(`${event} clears displayed PIN and discards in-flight PIN replies`, async () => {
    const leave = (ui) => event === 'logout' ? ui.logout.fire('submit') : ui.window.fire('pagehide');
    const shown = setup();
    shown.result.box = {top: 350, height: 55};
    await respond(shown.start('pair'), 200, '12345678');
    assert.equal(shown.pin(), '12345678');
    leave(shown);
    shown.paint();
    assert.equal(shown.pin(), '');
    assert.equal(shown.timers.size, 0);
    assert.deepEqual(shown.focusCalls, [shown.result]);
    assert.deepEqual(shown.scrolls, []);
    shown.start('pair');
    assert.equal(shown.requests.length, 1);

    const pending = setup();
    pending.result.box = {top: 350, height: 55};
    let finishBody;
    pending.start('pair').reply({status: 200, arrayBuffer: () => new Promise((resolve) => { finishBody = resolve; })});
    await settle();
    leave(pending);
    const stopped = pending.status();
    finishBody(new TextEncoder().encode('12345678').buffer);
    await settle();
    pending.paint();
    assert.equal(pending.pin(), '');
    assert.equal(pending.status(), stopped);
    assert.equal(pending.timers.size, 0);
    assert.deepEqual(pending.focusCalls, [pending.result]);
    assert.deepEqual(pending.scrolls, []);
  });
}
