// Run with node --test tests/owner-backup.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const root = resolve(__dirname, '..');
const settle = () => new Promise(setImmediate);
const origin = 'http://localhost:8080';
const csrf = 'a'.repeat(64);
// A small, structurally complete stored ZIP containing x.txt. Browser-side checks
// are not a substitute for the application's full scratch verification.
const zip = Buffer.from('UEsDBBQAAAAAAG53jl3uQOUFBwAAAAcAAAAFAAAAeC50eHRmaXh0dXJlUEsBAhQDFAAAAAAAbneOXe5A5QUHAAAABwAAAAUAAAAAAAAAAAAAAIABAAAAAHgudHh0UEsFBgAAAAABAAEAMwAAACoAAAAAAA==', 'base64');

class Element extends EventTarget {
  fire(type) { this.dispatchEvent(new Event(type)); }
  focus() { this.focused = true; }
  textContent = '';
}

function setup() {
  const html = readFileSync(resolve(root, 'src/web/account.html'), 'utf8');
  const script = readFileSync(resolve(root, 'src/web/owner/backup.js'), 'utf8');
  const elements = new Map(Array.from(html.matchAll(/<[^>]+\bid="([\w-]+)"[^>]*>/g), ([tag, id]) => [
    `#${id}`, Object.assign(new Element(), {checked: false, disabled: /\sdisabled\b/.test(tag)}),
  ]));
  const get = (selector) => elements.get(selector);
  const window = new Element();
  const requests = [], links = [], revoked = [], timers = new Map();
  let nextTimer = 0;
  const document = {
    querySelector: (selector) => selector === '[name=csrf]' ? {value: csrf} : get(selector),
    createElement: (tag) => {
      assert.equal(tag, 'a');
      const link = {click() { links.push({href: link.href, download: link.download}); }};
      return link;
    },
  };
  runInNewContext(script, {
    document, window, location: {origin}, URLSearchParams, Uint8Array, DataView,
    URL: {createObjectURL: () => 'blob:backup', revokeObjectURL: (url) => revoked.push(url)},
    setTimeout: (fn) => { const id = ++nextTimer; timers.set(id, fn); return id; },
    clearTimeout: (id) => timers.delete(id),
    fetch: (url, options) => new Promise((reply, reject) => requests.push({url, options, reply, reject})),
  }, {filename: 'backup.js'});
  return {
    html, get, window, requests, links, revoked, timers,
    confirm() { get('#backup-confirm').checked = true; get('#backup-confirm').fire('change'); },
    click() { get('#backup-download').fire('click'); },
    start() { this.confirm(); this.click(); return requests.at(-1); },
  };
}
function response(bytes, {length = bytes.length, status = 200, type = 'application/zip', blob} = {}) {
  return {status, headers: {get: (name) => ({'Content-Type': type, 'Content-Length': String(length)})[name] ?? null},
    blob: () => blob ?? Promise.resolve(new Blob([bytes]))};
}
async function reply(request, value) { request.reply(value); await settle(); }

test('explicit confirmation is consumed once and pending requests cannot be duplicated', async () => {
  const ui = setup();
  assert.match(ui.html, /<script defer src="\/owner\/backup\.js"><\/script>/);
  assert.match(ui.html, /not encrypted/i);
  assert.equal(ui.get('#backup-confirm').checked, false);
  assert.equal(ui.get('#backup-download').disabled, true);
  ui.click();
  assert.equal(ui.requests.length, 0);
  const req = ui.start();
  assert.equal(req.url, '/owner/backup.zip');
  assert.equal(req.options.method, 'POST');
  assert.equal(req.options.mode, 'same-origin');
  assert.equal(req.options.redirect, 'error');
  assert.equal(req.options.referrer, `${origin}/`);
  assert.equal(req.options.referrerPolicy, 'same-origin');
  assert.equal(req.options.headers['Content-Type'], 'application/x-www-form-urlencoded');
  assert.equal(req.options.body.toString(), `csrf=${csrf}&confirm=full`);
  assert.equal(ui.get('#backup-confirm').checked, false);
  ui.confirm(); ui.click();
  assert.equal(ui.requests.length, 1);
  await reply(req, response(zip));
  assert.equal(ui.links.length, 1);
  assert.equal(ui.links[0].download, 'caskhead.zip');
  ui.click();
  assert.equal(ui.requests.length, 1, 'confirmation during pending work must not carry over');
  assert.equal(ui.get('#backup-download').disabled, true);
  ui.start();
  assert.equal(ui.requests.length, 2);
});

test('rejects empty, truncated and non-ZIP bodies without offering a download', async () => {
  for (const [label, bytes, length] of [
    ['empty', Buffer.alloc(0), 0],
    ['short transfer', zip.subarray(0, -1), zip.length],
    ['truncated ZIP with matching length', zip.subarray(0, -1), zip.length - 1],
    ['not ZIP', Buffer.from('not a zip'), 9],
  ]) {
    const ui = setup();
    await reply(ui.start(), response(bytes, {length}));
    assert.equal(ui.links.length, 0, label);
    assert.equal(ui.timers.size, 0, label);
    assert.match(ui.get('#backup-result').textContent, /keep previous/i, label);
    assert.equal(ui.get('#backup-result').focused, true, label);
    assert.equal(ui.get('#backup').disabled, false, label);
    assert.equal(ui.get('#backup-download').disabled, true, label);
  }
});

test('a ZIP footer and matching length are not enough without a central directory', async () => {
  const footer = Buffer.from(zip.subarray(-22));
  const directoryOffset = footer.readUInt32LE(16);
  footer.writeUInt32LE(0, 12);
  const missingDirectory = Buffer.concat([zip.subarray(0, directoryOffset), footer]);
  const damagedDirectory = Buffer.from(zip);
  damagedDirectory.fill(0, directoryOffset, directoryOffset + 4);
  for (const bytes of [missingDirectory, damagedDirectory]) {
    const ui = setup();
    await reply(ui.start(), response(bytes));
    assert.equal(ui.links.length, 0);
    assert.equal(ui.timers.size, 0);
    assert.match(ui.get('#backup-result').textContent, /keep previous/i);
  }
});

test('pagehide during blob read cannot trigger a late download or focus', async () => {
  const ui = setup();
  let finish;
  const pendingBlob = new Promise((resolve) => { finish = resolve; });
  const req = ui.start();
  req.reply(response(zip, {blob: pendingBlob}));
  await settle();
  ui.window.fire('pagehide');
  finish(new Blob([zip]));
  await settle();
  assert.equal(ui.links.length, 0);
  assert.equal(ui.timers.size, 0);
  assert.notEqual(ui.get('#backup-result').focused, true);
});

test('pagehide during ZIP framing read discards the completed body', async () => {
  const ui = setup();
  let finish;
  const file = new Blob([zip]);
  const blocked = {size: file.size, slice: (...args) => {
    const part = file.slice(...args);
    if (finish) return part;
    return {arrayBuffer: () => new Promise((resolve) => {
      finish = () => part.arrayBuffer().then(resolve);
    })};
  }};
  await reply(ui.start(), response(zip, {blob: Promise.resolve(blocked)}));
  assert.equal(typeof finish, 'function');
  ui.window.fire('pagehide');
  await finish();
  await settle();
  assert.equal(ui.links.length, 0);
  assert.equal(ui.timers.size, 0);
  assert.notEqual(ui.get('#backup-result').focused, true);
});

test('failure restores controls and focus; download URL is released on timeout or pagehide', async () => {
  const ui = setup();
  const failed = ui.start();
  failed.reject(new Error('offline'));
  await settle();
  assert.match(ui.get('#backup-result').textContent, /keep previous/i);
  assert.equal(ui.get('#backup-result').focused, true);
  assert.equal(ui.get('#backup').disabled, false);
  assert.equal(ui.get('#backup-download').disabled, true);
  await reply(ui.start(), response(zip));
  assert.equal(ui.links.length, 1);
  assert.equal(ui.timers.size, 1);
  await reply(ui.start(), response(Buffer.from('not a zip')));
  assert.equal(ui.links.length, 1);
  assert.deepEqual(ui.revoked, [], 'failure must not invalidate the earlier download');
  assert.match(ui.get('#backup-result').textContent, /keep previous/i);
  ui.window.fire('pagehide');
  assert.deepEqual(ui.revoked, ['blob:backup']);
  assert.equal(ui.timers.size, 0);
  const second = setup();
  await reply(second.start(), response(zip));
  const timer = [...second.timers.values()][0];
  timer();
  assert.deepEqual(second.revoked, ['blob:backup']);
  assert.equal(second.timers.size, 0);
});
