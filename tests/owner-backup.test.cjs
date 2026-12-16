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
  constructor(document) { super(); this.document = document; }
  fire(type) { this.dispatchEvent(new Event(type)); }
  focus() {
    if (this.disabled) return;
    this.document.activeElement = this;
    this.focusCalls++;
  }
  scrollIntoView({block}) { this.reveals.push({block, text: this.textContent}); }
  focusCalls = 0;
  reveals = [];
  textContent = '';
}

function setup({
  nativeRecovery, nativeFilesUnavailable = false,
  nativeDesktop = Boolean(nativeRecovery || nativeFilesUnavailable),
} = {}) {
  const template = nativeDesktop ? 'src/desktop/settings.html' : 'src/web/account.html';
  const html = readFileSync(resolve(root, template), 'utf8');
  const script = readFileSync(resolve(root, 'src/web/owner/backup.js'), 'utf8');
  const requests = [], objectUrls = [], links = [], revoked = [], timers = new Map();
  let nextTimer = 0;
  let pageFocused = true;
  const document = {
    documentElement: {
      hasAttribute: (name) => (nativeDesktop && name === 'data-native-desktop') ||
        (nativeFilesUnavailable && name === 'data-native-files-unavailable'),
      dataset: nativeRecovery ? {nativeRecovery} : {},
    },
    activeElement: null,
    hasFocus: () => pageFocused,
    querySelector: (selector) => selector === '[name=csrf]' ? {value: csrf} : get(selector),
    createElement: (tag) => {
      assert.equal(tag, 'a');
      const link = {click() { links.push({href: link.href, download: link.download}); }};
      return link;
    },
  };
  const elements = new Map(Array.from(html.matchAll(/<[^>]+\bid="([\w-]+)"[^>]*>/g), ([tag, id]) => [
    `#${id}`, Object.assign(new Element(document), {checked: false, disabled: /\sdisabled\b/.test(tag), hidden: /\shidden\b/.test(tag)}),
  ]));
  const get = (selector) => elements.get(selector);
  const window = new Element(document);
  runInNewContext(script, {
    document, window, location: {origin}, URLSearchParams, Uint8Array, DataView,
    URL: {
      createObjectURL(file) { objectUrls.push(file); return 'blob:backup'; },
      revokeObjectURL: (url) => revoked.push(url),
    },
    setTimeout: (fn) => { const id = ++nextTimer; timers.set(id, fn); return id; },
    clearTimeout: (id) => timers.delete(id),
    fetch: (url, options) => new Promise((reply, reject) => requests.push({url, options, reply, reject})),
  }, {filename: 'backup.js'});
  return {
    html, get, document, window, requests, objectUrls, links, revoked, timers,
    blurPage() { pageFocused = false; },
    confirm() { get('#backup-confirm').checked = true; get('#backup-confirm').fire('change'); },
    click() { get('#backup-download').fire('click'); },
    start() {
      this.confirm();
      get('#backup-download').focus();
      this.click();
      return requests.at(-1);
    },
  };
}
function response(bytes, {length = bytes.length, status = 200, type = 'application/zip', blob} = {}) {
  return {status, headers: {get: (name) => ({'Content-Type': type, 'Content-Length': String(length)})[name] ?? null},
    blob: () => blob ?? Promise.resolve(new Blob([bytes]))};
}
async function reply(request, value) { request.reply(value); await settle(); }

test('the disabled download hands focus to Preparing full backup while the request is pending', async () => {
  const ui = setup();
  const request = ui.start();
  const status = ui.get('#backup-result');
  assert.match(ui.html, /id="backup-result" role="status" tabindex="-1"/);
  assert.equal(ui.get('#backup').disabled, true);
  assert.equal(ui.get('#backup-download').disabled, true);
  assert.equal(status.textContent, 'Preparing full backup…');
  assert.equal(ui.document.activeElement, status, 'focus should reach the status before the response');
  await reply(request, response(zip));
});

for (const [outcome, bytes, message, downloads] of [
  ['success', zip, /check your downloads for caskhead\.zip/i, 1],
  ['failure', zip.subarray(0, -1), /cannot download a full backup/i, 0],
]) {
  for (const [focus, expected] of [
    ['status', 'reveals the still-focused result'],
    ['elsewhere', 'leaves focus and scroll elsewhere'],
    ['outside page', 'does not scroll a page that no longer has focus'],
  ]) {
    test(`deferred ZIP ${outcome} ${expected}`, async () => {
      const ui = setup();
      const status = ui.get('#backup-result');
      const elsewhere = new Element(ui.document);
      let finish;
      const blob = new Promise((resolve) => { finish = resolve; });
      await reply(ui.start(), response(bytes, {blob}));
      assert.equal(status.textContent, 'Preparing full backup…');
      assert.equal(ui.links.length, 0);
      if (focus === 'elsewhere') elsewhere.focus();
      if (focus === 'outside page') ui.blurPage();
      const {focusCalls} = status;
      const reveals = status.reveals.length;

      finish(new Blob([bytes]));
      await settle();

      assert.match(status.textContent, message);
      assert.equal(ui.links.length, downloads);
      assert.equal(status.focusCalls, focusCalls, 'completion must not focus again');
      assert.equal(ui.document.activeElement, focus === 'elsewhere' ? elsewhere : status);
      assert.deepEqual(status.reveals.slice(reveals), focus === 'status' ? [{block: 'nearest', text: status.textContent}] : []);
      assert.deepEqual(elsewhere.reveals, []);
    });
  }
}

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

test('only native settings render the mode marker used by the shared backup script', () => {
  const owner = readFileSync(resolve(root, 'src/web/owner.rs'), 'utf8');
  const account = owner.split('async fn account(')[1].split('async fn logout(')[0];
  assert.match(account, /if desktop \{\s*include_str!\("\.\.\/desktop\/settings\.html"\)\s*\} else \{\s*include_str!\("account\.html"\)/);
  assert.ok(account.includes('.replace("{draft_links_mode}", draft_links_mode(desktop))'));
  assert.match(setup({nativeDesktop: true}).html, /<html lang="en"\{draft_links_mode\}>/);
  assert.doesNotMatch(setup().html, /data-native-(?:desktop|files-unavailable)|\{draft_links_mode\}/);
});

test('the macOS preview explains ZIP downloads are unavailable before any attempt', () => {
  const ui = setup({nativeFilesUnavailable: true});
  const status = ui.get('#backup-result');
  assert.match(status.textContent, /ZIP downloads are unavailable in this macOS preview/i);
  assert.match(status.textContent, /close the Caskhead app, then start the separate browser service/i);
  assert.match(status.textContent, /caskhead serve --owner/);
  assert.match(status.textContent, /sign in and open Owner session/i);
  assert.equal(ui.get('#backup-confirm').checked, false);
  assert.equal(ui.get('#backup-confirm').disabled, true);
  assert.equal(ui.get('#backup-download').disabled, true);
  assert.equal(ui.requests.length, 0);
  assert.equal(ui.objectUrls.length, 0);
  assert.equal(status.focusCalls, 0, 'the initial guidance does not steal focus');
});

test('synthetic backup events cannot start a ZIP download in the macOS preview', async () => {
  const ui = setup({nativeFilesUnavailable: true});
  const status = ui.get('#backup-result');
  const guidance = status.textContent;
  const confirmation = ui.get('#backup-confirm');

  ui.confirm();
  assert.equal(confirmation.checked, false, 'a change event must not grant consent');
  assert.equal(ui.get('#backup-download').disabled, true);
  // Dispatch a click with stale consent directly, bypassing the disabled button's UI behavior.
  confirmation.checked = true;
  ui.click();
  await settle();

  assert.equal(ui.requests.length, 0);
  assert.equal(ui.objectUrls.length, 0);
  assert.equal(ui.links.length, 0);
  assert.equal(confirmation.disabled, true);
  assert.equal(ui.get('#backup-download').disabled, true);
  assert.equal(status.textContent, guidance);
});

test('native ZIP preparation gives private save instructions without confirming a save', async () => {
  const ui = setup({nativeDesktop: true});
  const status = ui.get('#backup-result');
  assert.match(ui.html, /<script defer src="\/owner\/backup\.js"><\/script>/);
  assert.match(ui.html, /not encrypted/i);
  ui.click();
  assert.equal(ui.requests.length, 0);
  const request = ui.start();
  assert.equal(status.textContent, 'Preparing full backup…');
  const {focusCalls} = status;

  // The download click never reports a save outcome to the page, whether the
  // native chooser was canceled or the viewer never offered one.
  await reply(request, response(zip));

  const message = status.textContent;
  assert.match(message, /backup prepared/i);
  assert.match(message, /if a save dialog opens, choose a new filename in a private folder outside the data directory/i);
  assert.match(message, /no new copy is saved if you cancel or no dialog opens/i);
  assert.match(message, /keep earlier backups/i);
  assert.match(message, /verify the.*ZIP before relying on it/i);
  assert.doesNotMatch(message, /check your downloads/i);
  assert.deepEqual(ui.links, [{href: 'blob:backup', download: 'caskhead.zip'}]);
  assert.equal(ui.document.activeElement, status);
  assert.equal(status.focusCalls, focusCalls, 'completion must not focus again');
  assert.equal(ui.get('#backup').disabled, false);
  assert.equal(ui.get('#backup-confirm').checked, false);
  assert.equal(ui.get('#backup-download').disabled, true);
  ui.click();
  assert.equal(ui.requests.length, 1, 'another attempt needs fresh confirmation');
});

async function receiveBackupError(ui, status) {
  // Even a ZIP-shaped error response must not be read or offered for download.
  const req = ui.start();
  const error = response(zip, {status});
  const blob = error.blob;
  let reads = 0;
  error.blob = () => { reads++; return blob(); };
  await reply(req, error);
  assert.equal(reads, 0);
  assert.equal(ui.document.activeElement, ui.get('#backup-result'));
  assertBackupFailedWithoutReplay(ui);
  return ui.get('#backup-result').textContent;
}

function assertBackupFailedWithoutReplay(ui) {
  assert.equal(ui.links.length, 0);
  assert.equal(ui.objectUrls.length, 0);
  assert.equal(ui.timers.size, 0);
  assert.equal(ui.requests.length, 1, 'failure must not retry automatically');
  assert.equal(ui.get('#backup').disabled, false);
  assert.equal(ui.get('#backup-confirm').checked, false);
  assert.equal(ui.get('#backup-download').disabled, true);
  ui.click();
  assert.equal(ui.requests.length, 1, 'another attempt needs fresh confirmation');
}

for (const [status, reason] of [[413, 'size limit'], [408, 'timeout']]) {
  test(`browser ${status} explains the ${reason} and how to create and verify a local backup`, async () => {
    const ui = setup();
    const message = await receiveBackupError(ui, status);
    if (status === 413) {
      assert.match(message, /64 MiB[^.]*browser|browser[^.]*64 MiB/i);
      assert.match(message, /\b(?:another|other) (?:request or )?archive limits?/i);
      assert.doesNotMatch(message, /timed out/i);
    } else {
      assert.match(message, /timed out/i);
      assert.match(message, /preparation may still be running.*wait before trying again in the browser/i);
      assert.doesNotMatch(message, /64 MiB/i);
    }
    assert.match(message, /no (?:partial )?backup was downloaded/i);
    assert.match(message, /keep earlier backups/i);
    assert.match(message, /try caskhead backup --data-dir PATH --output NEW_ZIP/i);
    assert.match(message, /private folder outside/i);
    assert.match(message, /archive limits still apply/i);
    assert.match(message, /if a ZIP is created, verify it with caskhead restore NEW_ZIP --preview/i);
    ui.start();
    assert.equal(ui.requests.length, 2, 'fresh confirmation permits a manual attempt');
  });
}

function assertNativeBackupRecovery(ui, status) {
  assert.doesNotMatch(status, /browser|server|--data-dir/i);
  assert.match(status, /keep earlier backups/i);
  assert.match(status, /command-line backup/i);
  assert.equal(ui.get('#backup-help').hidden, false);
  const message = ui.html.match(/<details id="backup-help" hidden>([\s\S]+?)<\/details>/)[1];
  assert.match(message, /<summary>Command-line backup<\/summary>/);
  assert.match(message, /close the app first if needed/i);
  assert.match(message, /caskhead backup --data-dir PATH --output NEW_ZIP/);
  assert.match(message, /same data directory as the app/i);
  assert.match(message, /new filename in a private folder outside/i);
  assert.match(message, /archive limits still apply/i);
  assert.match(message, /verify.+caskhead restore NEW_ZIP --preview/i);
}

function assertNativeUncertainFailure(ui, message) {
  assert.match(message, /no new backup was confirmed/i);
  assert.match(message, /preparation may still be running.*wait/i);
  assert.match(message, /check free space and original photos/i);
  assert.doesNotMatch(message, /timed out|size limit|64 MiB/i);
  assertNativeBackupRecovery(ui, message);
}

test('native 408 explains the deadline, possible ongoing work, and waiting before a fresh attempt', async () => {
  const ui = setup({nativeDesktop: true});
  const message = await receiveBackupError(ui, 408);
  assert.match(message, /timed out.*five-second/i);
  assert.match(message, /preparation may still be running.*wait.*Desktop settings.*fresh confirmation/i);
  assert.match(message, /no .*ZIP was offered to save/i);
  assert.doesNotMatch(message, /64 MiB/i);
  assertNativeBackupRecovery(ui, message);
  ui.get('#backup-help').open = true;
  ui.start();
  assert.equal(ui.get('#backup-help').hidden, true);
  assert.equal(ui.get('#backup-help').open, false);
  assert.equal(ui.requests.length, 2, 'fresh consent allows a deliberate retry');
});

test('native 413 distinguishes the download cap from other limits and does not suggest filtering', async () => {
  const ui = setup({nativeDesktop: true});
  const message = await receiveBackupError(ui, 413);
  assert.match(message, /64 MiB download limit in Desktop settings/i);
  assert.match(message, /another request or archive limit/i);
  assert.match(message, /filters cannot shrink a full backup/i);
  assert.match(message, /no .*ZIP was offered to save/i);
  assert.doesNotMatch(message, /timed out/i);
  assertNativeBackupRecovery(ui, message);
});

test('native 500 gives local recovery without claiming a backup or diagnosing the cause', async () => {
  const ui = setup({nativeDesktop: true});
  assertNativeUncertainFailure(ui, await receiveBackupError(ui, 500));
});

for (const failure of ['lost reply', 'invalid ZIP']) {
  test(`native ${failure} reports uncertainty without replaying or taking focus back`, async () => {
    const ui = setup({nativeDesktop: true});
    const req = ui.start();
    const status = ui.get('#backup-result');
    const elsewhere = new Element(ui.document);
    elsewhere.focus();
    const {focusCalls} = status;
    if (failure === 'lost reply') req.reject(new Error('no response'));
    else req.reply(response(zip.subarray(0, -1)));
    await settle();

    assertNativeUncertainFailure(ui, status.textContent);
    assert.equal(ui.document.activeElement, elsewhere);
    assert.equal(status.focusCalls, focusCalls);
    assert.deepEqual(status.reveals, []);
    assertBackupFailedWithoutReplay(ui);
  });
}

for (const nativeDesktop of [false, true]) {
  test(`${nativeDesktop ? 'native' : 'browser'} 429 tells the owner to wait, not to switch to the CLI or sign in`, async () => {
    const ui = setup({nativeDesktop});
    const message = await receiveBackupError(ui, 429);
    if (nativeDesktop) assert.equal(ui.get('#backup-help').hidden, true);
    assert.match(message, /CSV import, CSV download or backup is still in progress.*wait/i);
    assert.doesNotMatch(message, /timed out|64 MiB|caskhead backup|session expired/i);
  });
}

test('a native backup 401 offers reopening the window without retrying or suggesting sign-in', async () => {
  const guidance = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
  const message = await receiveBackupError(setup({nativeRecovery: guidance}), 401);
  assert.equal(message, guidance);
});

test('401 tells the owner to sign in again, not to wait or switch to the CLI', async () => {
  const message = await receiveBackupError(setup(), 401);
  assert.match(message, /session expired.*sign in/i);
  assert.doesNotMatch(message, /timed out|64 MiB|caskhead backup|wait/i);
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
    assert.equal(ui.document.activeElement, ui.get('#backup-result'), label);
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
  await reply(req, response(zip, {blob: pendingBlob}));
  const status = ui.get('#backup-result');
  const {focusCalls, textContent} = status;
  const reveals = status.reveals.length;
  ui.window.fire('pagehide');
  finish(new Blob([zip]));
  await settle();
  assert.equal(ui.links.length, 0);
  assert.equal(ui.timers.size, 0);
  assert.equal(status.focusCalls, focusCalls);
  assert.equal(status.reveals.length, reveals);
  assert.equal(status.textContent, textContent);
  assert.equal(ui.get('#backup').disabled, true, 'do not restore controls on a departed page');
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
  const status = ui.get('#backup-result');
  const {focusCalls, textContent} = status;
  const reveals = status.reveals.length;
  ui.window.fire('pagehide');
  await finish();
  await settle();
  assert.equal(ui.links.length, 0);
  assert.equal(ui.timers.size, 0);
  assert.equal(status.focusCalls, focusCalls);
  assert.equal(status.reveals.length, reveals);
  assert.equal(status.textContent, textContent);
});

test('failure restores controls without moving focus; download URL is released on timeout or pagehide', async () => {
  const ui = setup();
  const failed = ui.start();
  failed.reject(new Error('offline'));
  await settle();
  assert.match(ui.get('#backup-result').textContent, /keep previous copies.*check the server, free space and original photos/i);
  assert.equal(ui.document.activeElement, ui.get('#backup-result'));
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
