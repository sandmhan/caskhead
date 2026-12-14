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
  focus() {}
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
  const window = new Element();
  const document = Object.assign(new Element(), {
    querySelector: (selector) => selector === 'form[action="/owner/logout"]' ? logout : get(selector),
  });
  const requests = [];
  let time = 0;
  let wall = 0;
  let nextTimer = 0;
  const timers = new Map();
  runInNewContext(script, {
    document, window, location: {origin}, URLSearchParams, Uint8Array,
    Date: {now: () => wall}, performance: {now: () => time},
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
    html, get, confirm, click, logout, window, document, requests, timers,
    start(action) { confirm(action); click(action); return requests.at(-1); },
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
  assert.match(ui.html, /\brole="status"/);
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

for (const event of ['logout', 'pagehide']) {
  test(`${event} clears displayed PIN and discards in-flight PIN replies`, async () => {
    const leave = (ui) => event === 'logout' ? ui.logout.fire('submit') : ui.window.fire('pagehide');
    const shown = setup();
    await respond(shown.start('pair'), 200, '12345678');
    leave(shown);
    assert.equal(shown.pin(), '');
    assert.equal(shown.timers.size, 0);
    shown.start('pair');
    assert.equal(shown.requests.length, 1);

    const pending = setup();
    let finishBody;
    pending.start('pair').reply({status: 200, arrayBuffer: () => new Promise((resolve) => { finishBody = resolve; })});
    await settle();
    leave(pending);
    finishBody(new TextEncoder().encode('12345678').buffer);
    await settle();
    assert.equal(pending.pin(), '');
    assert.equal(pending.timers.size, 0);
  });
}
