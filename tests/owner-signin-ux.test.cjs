// Synthetic file and browser tests; no server, native picker or credentials.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const read = name => readFileSync(join(__dirname, '../src/web', name), 'utf8');
const origin = 'http://127.0.0.1:8080';
const code = 'a1'.repeat(32);
const filename = 'owner-8080-kM7Z2f.txt';
const settle = () => new Promise(setImmediate);

function file(text, metadata = {}) {
  const {buffer} = new TextEncoder().encode(text);
  return {
    name: filename, type: 'text/plain', size: buffer.byteLength, reads: 0,
    async arrayBuffer() { this.reads++; return buffer; },
    ...metadata,
  };
}

function setup({logout = false, desktop = false, port = '8080'} = {}) {
  const requests = [], navigations = [], reveals = [];
  let reloaded = 0;
  let cleared = 0;
  const doc = {
    body: {replaceChildren() { cleared++; }}, visibilityState: 'visible', focused: true,
    hasFocus() { return this.focused; },
  };
  doc.activeElement = doc.body;
  class Element extends EventTarget {
    attrs = new Map();
    textContent = '';
    value = '';
    #disabled = false;
    get disabled() { return this.#disabled; }
    set disabled(value) {
      this.#disabled = value;
      // Disabling a native control can drop focus to the body in WebKit.
      if (value) this.blur();
    }
    focus(options) {
      if (doc.activeElement === this || this.disabled) return;
      doc.activeElement.blur?.();
      doc.activeElement = this;
      this.focusOptions = options;
    }
    blur() {
      if (doc.activeElement !== this) return;
      doc.activeElement = doc.body;
      this.fire('blur');
    }
    scrollIntoView(options) {
      assert.equal(options.block, 'nearest');
      assert.equal(options.behavior, 'instant');
      reveals.push(this);
    }
    setAttribute(key, value) { this.attrs.set(key, value); }
    getAttribute(key) { return this.attrs.get(key) ?? null; }
    removeAttribute(key) { this.attrs.delete(key); }
    fire(type) { return this.dispatchEvent(new Event(type, {cancelable: true})); }
  }
  const token = new Element(), picker = new Element(), button = new Element();
  const alert = new Element(), status = new Element(), fileOption = new Element(), pattern = new Element();
  const form = new Element(), window = new Element();
  form.action = origin + (logout || desktop ? '/owner/logout' : '/owner/login');
  if (desktop) form.setAttribute('data-desktop-disconnect', '');
  form.hasAttribute = key => form.attrs.has(key);
  form.querySelector = () => button;
  form.reset = () => { token.value = picker.value = ''; picker.files = []; };
  picker.files = [];
  doc.querySelector = selector => ({
    form, '#token': logout || desktop ? null : token, '[role=alert]': alert,
    '#signin-file': picker, '#signin-file-option': fileOption, '#signin-status': status, '#signin-pattern': pattern,
  })[selector] ?? null;
  const pageOrigin = port ? `http://127.0.0.1:${port}` : 'http://127.0.0.1';
  runInNewContext(read('form.js'), {
    document: doc, window, location: {
      origin: pageOrigin, port, reload() { reloaded++; },
      replace: url => navigations.push(new URL(url, pageOrigin).pathname),
    },
    URLSearchParams, Uint8Array, FormData: class { constructor() { return [['csrf', code]]; } },
    fetch: (url, options) => new Promise((respond, reject) => requests.push({url, options, respond, reject})),
  }, {filename: 'form.js'});
  return {
    token, picker, button, alert, status, fileOption, pattern, requests, navigations, reveals, window, doc,
    get reloaded() { return reloaded; },
    get cleared() { return cleared; },
    paste(value) { token.value = value; token.focus(); token.fire('input'); },
    select(...files) {
      picker.value = 'C:\\fakepath\\' + filename;
      picker.files = files;
      picker.focus();
      picker.fire('change');
    },
    submit() { assert.equal(form.fire('submit'), false, 'prevent native submission'); },
  };
}

function assertPost({url, options}, path, body) {
  assert.equal(url, origin + path);
  assert.equal(options.method, 'POST');
  assert.equal(options.mode, 'same-origin');
  assert.equal(options.redirect, 'manual', 'leave the landing GET to browser navigation');
  assert.equal(options.referrer, origin + '/');
  assert.equal(options.referrerPolicy, 'same-origin');
  assert.equal(options.headers['Content-Type'], 'application/x-www-form-urlencoded');
  assert.equal(options.body.toString(), body);
}

test('login offers a labelled local text picker, password fallback and live feedback without extra assets', () => {
  const login = read('login.html');
  assert.match(login, /class="[^"\n]*\bcellar-signin\b/);
  assert.match(login, /class="[^"\n]*\bsignin-panel\b/);
  assert.deepEqual([...login.matchAll(/<script\b[^>]*\bsrc="([^"]+)"/g)].map(match => match[1]), ['/owner/form.js']);
  assert.match(login, /<div id="signin-file-option" hidden>/);
  assert.match(login, /<label for="signin-file">[^<]+<\/label>/);
  const picker = login.match(/<input\b(?=[^>]*\bid="signin-file")[^>]*>/)?.[0] ?? '';
  assert.match(picker, /\btype="file"/);
  assert.match(picker, /\baccept="\.txt,text\/plain"/);
  assert.match(picker, /\baria-describedby="[^"]*signin-error"/);
  assert.doesNotMatch(picker, /\b(?:name=|multiple\b)/);
  assert.match(login, /<input\b(?=[^>]*\btype="password")(?=[^>]*\bname="token")(?=[^>]*aria-describedby="[^"]*signin-error")[^>]*>/);
  assert.match(login, /<p id="signin-error" role="alert"><\/p>/);
  assert.match(login, /<p id="signin-status" role="status"><\/p>/);
  const denied = read('signed-out.html');
  assert.match(denied, /\bcellar-signin\b/);
  assert.match(denied, /\bsignin-panel\b/);
  assert.match(denied, /expired[\s\S]*restart[\s\S]*fresh code/i);
  assert.match(denied, /href="\/owner\/login"/);
  for (const page of [login, denied]) {
    assert.match(page, /<link rel="stylesheet" href="\/owner\/collection.css">/);
  }
  assert.match(read('owner/collection.css'), /\.cellar-signin \.signin-panel\s*\{/);
});

test('choosing a launch file fills the masked field locally and sends only the code on explicit sign-in', async () => {
  const ui = setup();
  assert.equal(ui.fileOption.hidden, false);
  ui.select(file(code + '\n'));
  assert.equal(ui.picker.value, '', 'drop the selected filename immediately');
  await settle();
  assert.equal(ui.token.value, code);
  assert.match(ui.status.textContent, /ready.*sign in/i);
  assert.equal(ui.requests.length, 0);
  ui.submit();
  ui.submit();
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.token.value, '', 'clear password before the reply');
  assertPost(ui.requests[0], '/owner/login', `token=${code}`);
  ui.requests[0].respond({type: 'opaqueredirect', status: 0, url: origin + '/owner/login'});
  await settle();
  assert.deepEqual(ui.navigations, ['/owner/collection']);
  assert.equal(ui.token.value, '');
});

test('show the exact local port pattern before selection without echoing any filename', async () => {
  assert.match(read('login.html'), /<code id="signin-pattern">owner-PORT-\*\.txt<\/code>/);
  for (const port of ['49152', '']) {
    const ui = setup({port});
    const expected = `owner-${port || '80'}-*.txt`;
    assert.equal(ui.pattern.textContent, expected);
    ui.select(file(code, {name: 'other-private.txt'}));
    await settle();
    assert.ok(ui.alert.textContent.includes(expected));
    assert.doesNotMatch(ui.alert.textContent, /other-private/);
    assert.equal(ui.requests.length, 0);
  }
});

test('bounds and validates the name, type and size before reading', async () => {
  for (const picked of [
    file(code, {name: 'notes.txt'}),
    file(code, {name: 'owner-8081-kM7Z2f.txt'}),
    file(code, {name: 'owner-8080-kM7Z2f.txt.png'}),
    file(code, {name: 'owner-8080-.txt'}),
    file(code, {type: 'image/png'}),
    file(''), file(code.slice(1)), file(code + '\n\n\n'),
  ]) {
    const ui = setup();
    ui.paste(code);
    ui.select(picked);
    await settle();
    assert.equal(picked.reads, 0);
    assert.equal(ui.token.value, '');
    assert.equal(ui.picker.attrs.get('aria-invalid'), 'true');
    assert.match(ui.alert.textContent, /choose|paste/i);
    assert.ok(!ui.alert.textContent.includes(picked.name));
    assert.equal(ui.requests.length, 0);
  }
});

test('accepts only one lowercase-hex code with no ending, LF or CRLF', async () => {
  for (const ending of ['', '\n', '\r\n']) {
    const ui = setup({port: ''});
    ui.select(file(code + ending, {name: 'owner-80-kM7Z2f.txt', type: ''}));
    await settle();
    assert.equal(ui.token.value, code);
    assert.equal(ui.alert.textContent, '');
  }
  for (const text of [code.toUpperCase(), code + ' ', code + '\r', code + '\n\n', code + '\0', code + '\u00a0', '\ufeff' + code.slice(3)]) {
    const ui = setup();
    ui.select(file(text));
    await settle();
    assert.equal(ui.token.value, '');
    assert.match(ui.alert.textContent, /sign-in file|code/i);
    assert.equal(ui.requests.length, 0);
  }
});

test('cannot submit a pending selection; a late read never replaces newer input or survives pagehide', async () => {
  for (const supersede of ['paste', 'new file', 'pagehide']) {
    const ui = setup();
    let reply;
    ui.select(file(code, {arrayBuffer: () => new Promise(resolve => { reply = resolve; })}));
    ui.submit();
    assert.equal(ui.requests.length, 0);
    const other = 'b2'.repeat(32);
    if (supersede === 'paste') ui.paste(other);
    if (supersede === 'new file') ui.select(file(other));
    if (supersede === 'pagehide') ui.window.fire('pagehide');
    reply(new TextEncoder().encode(code).buffer);
    await settle();
    assert.equal(ui.token.value, supersede === 'pagehide' ? '' : other);
    assert.equal(ui.requests.length, 0);
  }
});

test('history clears a pasted code and rechecks an actual restored page, not initial loads', () => {
  const ui = setup();
  ui.window.fire('pageshow');
  assert.equal(ui.reloaded, 0);
  ui.paste(code);
  ui.window.fire('pagehide');
  assert.equal(ui.token.value, '');
  assert.equal(ui.cleared, 1);
  ui.window.dispatchEvent(Object.assign(new Event('pageshow'), {persisted: true}));
  assert.equal(ui.reloaded, 1);
  assert.equal(ui.requests.length, 0);
});

test('read failure is actionable and the same file can be chosen again', async () => {
  const ui = setup();
  ui.select(file(code, {async arrayBuffer() { throw new Error('private path'); }}));
  await settle();
  assert.match(ui.alert.textContent, /try.*again|paste/i);
  assert.doesNotMatch(ui.alert.textContent, /private path/);
  assert.equal(ui.picker.value, '');
  ui.select(file(code));
  await settle();
  assert.equal(ui.alert.textContent, '');
  assert.equal(ui.picker.attrs.has('aria-invalid'), false);
  assert.equal(ui.token.value, code);
  assert.equal(ui.requests.length, 0);
});

test('keep the warning and code outline visible, without taking focus back from another control', async () => {
  assert.match(read('owner/collection.css'), /\.signin-panel #token\s*\{[^}]*scroll-margin-block:\s*8px/);
  for (const moved of [false, true]) {
    const ui = setup();
    ui.submit();
    assert.deepEqual(ui.reveals, [ui.alert, ui.token]);
    ui.reveals.length = 0;
    ui.paste(code);
    ui.submit();
    if (moved) ui.fileOption.focus();
    ui.requests[0].respond({status: 401});
    await settle();
    assert.deepEqual(ui.reveals, moved ? [] : [ui.alert, ui.token]);
    assert.equal(ui.doc.activeElement, moved ? ui.fileOption : ui.token);
  }
});

test('paste validation and expiry recovery are linked to the empty code field without retrying', async () => {
  const ui = setup();
  ui.paste(code + ' ');
  ui.button.focus();
  ui.submit();
  assert.equal(ui.requests.length, 0);
  assert.equal(ui.token.attrs.get('aria-invalid'), 'true');
  assert.equal(ui.doc.activeElement, ui.token);
  assert.match(ui.alert.textContent, /64.*code|64.*characters/i);
  ui.paste(code);
  ui.submit();
  assertPost(ui.requests[0], '/owner/login', `token=${code}`);
  ui.requests[0].respond({status: 401});
  await settle();
  assert.equal(ui.token.value, '');
  assert.equal(ui.token.attrs.get('aria-invalid'), 'true');
  assert.match(ui.alert.textContent, /expired.*restart.*fresh code/i);
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.navigations.length, 0);
  assert.equal(ui.button.disabled, false);
});

test('uncertain sign-in offers a manual reload without navigating or sending again', async () => {
  const ui = setup();
  ui.paste(code);
  ui.submit();
  ui.requests[0].reject(new Error('network failure'));
  await settle();
  assert.match(ui.alert.textContent, /reload/i);
  assert.equal(ui.token.value, '');
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.navigations.length, 0);
});

test('a delayed sign-in reply cannot navigate after leaving the page', async () => {
  const ui = setup();
  ui.paste(code);
  ui.submit();
  ui.window.fire('pagehide');
  ui.requests[0].respond({type: 'opaqueredirect', status: 0});
  await settle();
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.navigations.length, 0);
  assert.equal(ui.token.value, '');
});

test('shared script preserves explicit sign-out with only the CSRF field', async () => {
  assert.doesNotMatch(read('account.html'), /data-desktop-disconnect/);
  const ui = setup({logout: true});
  ui.submit();
  assertPost(ui.requests[0], '/owner/logout', `csrf=${code}`);
  ui.requests[0].respond({type: 'opaqueredirect', status: 0, url: origin + '/owner/logout'});
  await settle();
  assert.deepEqual(ui.navigations, ['/owner/login']);
});

test('desktop settings submits only CSRF once and lands on the disconnected page, never login', async () => {
  const settings = read('../desktop/settings.html');
  assert.match(settings, /<form action="\/owner\/logout" method="post" data-desktop-disconnect>/);
  assert.match(settings, /<\/form>\s*<p role="alert" tabindex="-1"><\/p>\s*<\/section>\s*<nav\b/);
  assert.match(settings, /<script src="\/owner\/history.js"><\/script>/);
  assert.match(settings, /<script defer src="\/owner\/form.js"><\/script>/);
  assert.doesNotMatch(settings, /name="token"|\/owner\/login/);
  const ui = setup({desktop: true});
  ui.button.focus();
  ui.submit();
  ui.submit();
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], '/owner/logout', `csrf=${code}`);
  ui.requests[0].respond({type: 'opaqueredirect', status: 0});
  await settle();
  assert.deepEqual(ui.navigations, ['/owner/disconnected']);
  assert.deepEqual(ui.reveals, []);
});

test('desktop disconnect can show the landing page after revocation but not on CSRF denial', async () => {
  for (const status of [401, 403]) {
    const ui = setup({desktop: true});
    ui.submit();
    // Visibility gates failure focus, not confirmed/expired session navigation.
    if (status === 401) ui.doc.visibilityState = 'hidden';
    ui.requests[0].respond({status});
    await settle();
    assert.equal(ui.requests.length, 1);
    assert.deepEqual(ui.reveals, []);
    assert.deepEqual(ui.navigations, status === 401 ? ['/owner/disconnected'] : []);
    if (status === 403) assert.match(ui.alert.textContent, /close this window/i);
  }
});

for (const [outcome, finish, message] of [
  ['denied', request => request.respond({status: 403}), /could not disconnect.*close this window/i],
  ['uncertain', request => request.reject(new Error('network failure')), /could not confirm.*close this window.*open caskhead again/i],
]) {
  test(`${outcome} desktop disconnect reveals the focused alert for the waiting keyboard user`, async () => {
    const ui = setup({desktop: true});
    ui.button.focus();
    ui.submit();
    ui.submit();
    assert.equal(ui.requests.length, 1);
    assertPost(ui.requests[0], '/owner/logout', `csrf=${code}`);
    assert.equal(ui.doc.activeElement, ui.button);
    assert.equal(ui.button.getAttribute('aria-disabled'), 'true');
    assert.deepEqual(ui.reveals, []);
    finish(ui.requests[0]);
    await settle();
    assert.match(ui.alert.textContent, message);
    assert.equal(ui.doc.activeElement, ui.alert);
    assert.equal(ui.alert.focusOptions.preventScroll, true);
    assert.deepEqual(ui.reveals, [ui.alert]);
    assert.equal(ui.button.disabled, false);
    assert.notEqual(ui.button.getAttribute('aria-disabled'), 'true');
    assert.equal(ui.requests.length, 1);
    assert.deepEqual(ui.navigations, []);
  });

  test(`${outcome} desktop disconnect leaves moved focus and background pages alone`, async () => {
    for (const [scenario, change, startsOnButton = true] of [
      ['focus reached the button only after submitting', ui => ui.button.focus(), false],
      ['another control', ui => ui.fileOption.focus()],
      ['no focused control', ui => ui.button.blur()],
      ['moved and came back', ui => { ui.fileOption.focus(); ui.button.focus(); }],
      ['hidden tab', ui => { ui.doc.visibilityState = 'hidden'; }],
      ['inactive window', ui => { ui.doc.focused = false; }],
      ['left page', ui => ui.window.fire('pagehide')],
    ]) {
      const ui = setup({desktop: true});
      if (startsOnButton) ui.button.focus();
      ui.submit();
      change(ui);
      const active = ui.doc.activeElement;
      finish(ui.requests[0]);
      await settle();
      if (scenario === 'left page') assert.equal(ui.alert.textContent, '');
      else assert.match(ui.alert.textContent, message);
      assert.equal(ui.doc.activeElement, active, scenario);
      assert.deepEqual(ui.reveals, [], scenario);
      assert.equal(ui.requests.length, 1, scenario);
      assert.deepEqual(ui.navigations, [], scenario);
    }
  });
}

test('desktop disconnect never navigates from a page that was left or retries a lost reply', async () => {
  const late = setup({desktop: true});
  late.submit();
  late.window.fire('pagehide');
  late.requests[0].respond({type: 'opaqueredirect', status: 0});
  await settle();
  assert.deepEqual(late.navigations, []);

  const lost = setup({desktop: true});
  lost.submit();
  lost.requests[0].reject(new Error('network failure'));
  await settle();
  assert.match(lost.alert.textContent, /close this window.*open caskhead again/i);
  assert.equal(lost.requests.length, 1);
  assert.deepEqual(lost.navigations, []);
});
