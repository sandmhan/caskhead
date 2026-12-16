// Run with node --test tests/owner-photo.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const script = readFileSync(resolve(__dirname, '../src/web/owner/photo.js'), 'utf8');
const markup = readFileSync(resolve(__dirname, '../src/web/owner/photo.html'), 'utf8');
const purchases = [
  {bottle: '1'.repeat(32), revision: '9007199254740992', archived: 'false'},
  {bottle: '2'.repeat(32), revision: '9007199254740993', archived: 'false'},
];
const cardName = 'Same <Rye>\n  Reserve';
const cardBrand = 'Release ID: Oak & Co.';
const cardVolume = 'Sealed · 700 of 700 mL remaining';
const releaseID = `Release ID: ${'0a'.repeat(16)}`;
const shelf = i => `Location: Shelf  ${i + 1}`;
const purchaseSummary = i => `${cardName} · ${cardBrand} · ${cardVolume} · Bottle ID: ${purchases[i].bottle} · ${shelf(i)}`;
const settle = () => new Promise(setImmediate);
function deferred() {
  let resolve, reject;
  const promise = new Promise((done, fail) => { resolve = done; reject = fail; });
  return {promise, resolve, reject};
}
function photo(revision, blob) {
  const headers = new Headers({'X-Caskhead-Revision': revision});
  if (blob) headers.set('Content-Type', 'image/png');
  return {status: blob ? 200 : 204, headers, blob};
}

function setup(dataset = {}) {
  let active, focused = true;
  const dialogs = [], modals = [], requests = [], decodes = [], draws = [], reveals = [];
  class Control extends EventTarget {
    constructor(id) { super(); this.id = id; this.attributes = {}; this.children = []; this.focusCalls = 0; }
    set innerHTML(_) { assert.fail('render collection values as literal text'); }
    setAttribute(name, value) { this.attributes[name] = value; }
    removeAttribute(name) { delete this.attributes[name]; }
    replaceChildren(...children) {
      this.children = children;
      for (const child of children) child.parentDialog = this.parentDialog;
    }
    get interactive() {
      const top = modals.at(-1);
      return !this.disabled && !this.hidden && !this.group?.hidden &&
        (!this.parentDialog || this.parentDialog.open) && (!top || top.contains(this));
    }
    focus() {
      this.focusCalls++;
      if (this.interactive) active = this;
    }
    scrollIntoView({block}) { reveals.push({target: this, block}); }
    click() {
      if (!this.interactive) return;
      this.focus();
      const event = new Event('click', {cancelable: true});
      this.dispatchEvent(event);
      return event;
    }
  }
  function modal(controls, autofocus, id) {
    let opener;
    const dialog = Object.assign(new Control(id), {
      open: false,
      querySelector: selector => controls[selector],
      contains(control) {
        for (let node = control; node; node = node.parentDialog) {
          if (node === this) return true;
        }
        return false;
      },
      showModal() {
        if (this.open) return;
        opener = active;
        this.open = true;
        modals.push(this);
        controls[autofocus].focus();
      },
      close() {
        if (!this.open) return;
        // Programmatic close is unconditional and does not dispatch cancel.
        this.open = false;
        modals.splice(modals.indexOf(this), 1);
        opener?.focus();
        setImmediate(() => this.dispatchEvent(new Event('close')));
      },
      requestClose() {
        if (!this.open) return;
        const event = new Event('cancel', {cancelable: true});
        if (this.dispatchEvent(event)) this.close();
        return event;
      },
    });
    Object.defineProperty(dialog, 'isConnected', {
      get() { return dialog.parentDialog?.isConnected ?? dialogs.includes(dialog); },
    });
    for (const control of Object.values(controls)) control.parentDialog ??= dialog;
    return dialog;
  }
  function cloneDialog() {
    // Mirror the initial state in src/web/owner/photo.html. Only the script's
    // controls are simulated; this does not test browser layout or a real picker.
    const fields = Object.assign(new Control(), {hidden: true});
    const file = Object.assign(new Control('photo-file'), {group: fields, files: []});
    Object.defineProperty(file, 'value', {set(value) { if (value === '') this.files = []; }});
    const canvas = {
      hidden: true, width: 0,
      getContext: () => ({drawImage: image => draws.push(image.name)}),
    };
    const releaseReference = Object.assign(new Control(), {open: false});
    const releaseIDText = new Control();
    const departureControls = {
      '#photo-warning': new Control('photo-warning'),
      '#photo-message': new Control('photo-message'),
      '#photo-keep': Object.assign(new Control('photo-keep'), {textContent: 'Keep open'}),
      '#photo-discard': new Control('photo-discard'),
    };
    const departure = modal(departureControls, '#photo-keep', 'photo-departure');
    const controls = {
      canvas, fieldset: fields, input: file,
      '#photo-departure': departure,
      ...departureControls,
      '.release-reference': releaseReference,
      '.release-reference .bottle-id': releaseIDText,
      '#photo-close': new Control('photo-close'),
      '#photo-status': new Control('photo-status'),
      '#photo-reload': Object.assign(new Control('photo-reload'), {hidden: true, href: '/owner/collection', textContent: 'Reload collection'}),
      '#photo-details': new Control('photo-details'),
      '#photo-error': new Control('photo-error'),
      '#photo-save': Object.assign(new Control('photo-save'), {group: fields, disabled: true}),
    };
    const dialog = modal(controls, '#photo-close');
    return Object.assign(dialog, {
      remove() {
        if (dialogs.includes(this)) dialogs.splice(dialogs.indexOf(this), 1);
        for (const child of [departure, this]) {
          if (modals.includes(child)) modals.splice(modals.indexOf(child), 1);
        }
      },
      select(selected) {
        assert.ok(file.interactive, 'picker is usable');
        file.files = [selected];
        file.dispatchEvent(new Event('change'));
      },
    });
  }
  const cards = purchases.map((dataset, i) => {
    const release = {textContent: releaseID};
    const headingsAndParagraphs = [
      {textContent: cardName}, {textContent: cardBrand}, release, {textContent: cardVolume},
      {textContent: `Bottle ID: ${dataset.bottle}`}, {textContent: shelf(i)},
    ];
    return Object.assign(new Control(), {
      dataset,
      closest: tag => tag === 'li' ? {
        querySelector: selector => selector === '[id^="release-"] .bottle-id' ? release : null,
        querySelectorAll: selector => selector === 'h2, p' ? headingsAndParagraphs : [],
      } : null,
    });
  });
  const document = {
    documentElement: {
      dataset,
      hasAttribute: name => name === 'data-native-files-unavailable' && Object.hasOwn(dataset, 'nativeFilesUnavailable'),
    },
    get activeElement() { return active; },
    hasFocus: () => focused,
    querySelector: selector => ({
      '#photo-template': {content: {querySelector: () => ({cloneNode: cloneDialog})}},
      '[name=csrf]': {value: 'test-csrf'},
    })[selector],
    querySelectorAll: selector => selector === 'button[data-bottle]' ? cards : [],
    createElement: () => new Control(),
    body: {append: dialog => dialogs.push(dialog)},
  };
  const window = new EventTarget();
  runInNewContext(script, {
    document, window, AbortController, location: {origin: 'http://127.0.0.1'},
    fetch(url, options) {
      // Deliberately allow an already pending result to settle after abort.
      const {promise, resolve, reject} = deferred();
      requests.push({url, options, respond: resolve, fail: reject});
      return promise;
    },
    createImageBitmap(image) { decodes.push(image.name); return image.decoded; },
  });
  return {
    dialogs, requests, decodes, draws, reveals, active: () => active, cards,
    escape: () => modals.at(-1)?.requestClose(),
    escapeKey(repeat = false) {
      const event = Object.assign(new Event('keydown', {cancelable: true}), {key: 'Escape', repeat});
      Object.defineProperty(event, 'target', {value: active});
      // A real keydown bubbles from the focused control to window. Simulate
      // the default close only when the handler has not consumed the key.
      if (window.dispatchEvent(event)) modals.at(-1)?.requestClose();
      return event;
    },
    leavePage: () => window.dispatchEvent(new Event('pagehide')),
    setFocused: value => { focused = value; },
    open(i) {
      assert.ok(dialogs.every(dialog => !dialog.open), 'close the modal before opening another purchase');
      cards[i].click();
      return dialogs.at(-1);
    },
  };
}

test('photo template keeps the described purchase and autofocus Close outside the native Release ID disclosure', () => {
  assert.match(markup, /<dialog\b[^>]*\baria-describedby="photo-details"/);
  assert.match(markup, /<p id="photo-details"><\/p>\s*<button id="photo-close" type="button" autofocus>Close<\/button>/);
  assert.match(markup, /<details class="release-reference">\s*<summary>Release ID<\/summary>\s*<p class="bottle-id"><\/p>\s*<\/details>/);
});

test('photo keeps literal purchase identity visible and resets the shared Release ID disclosure on another purchase', async () => {
  const ui = setup();
  for (const [i, purchase] of purchases.entries()) {
    const dialog = ui.open(i);
    const disclosure = dialog.querySelector('.release-reference');
    const close = dialog.querySelector('#photo-close');
    assert.equal(ui.active(), close);
    assert.equal(dialog.querySelector('#photo-details').textContent, purchaseSummary(i));
    assert.equal(disclosure.open, false, 'the shared reference starts collapsed on each opening');
    assert.equal(dialog.querySelector('.release-reference .bottle-id').textContent, releaseID);
    const {url, options} = ui.requests[i];
    assert.equal(url, '/owner/photo');
    assert.equal(options.method ?? 'GET', 'GET');
    assert.equal(options.headers['X-Caskhead-Bottle'], purchase.bottle);
    ui.requests[i].respond(photo(purchase.revision));
    disclosure.open = true; // Model expanding the native summary without a custom handler.
    await settle();
    assert.equal(disclosure.open, true);
    assert.equal(ui.requests.length, i + 1, 'one photo GET per opening and no disclosure request');
    close.click();
    await settle();
    assert.equal(ui.active(), ui.cards[i]);
    assert.equal(ui.requests.length, i + 1, 'closing causes no request');
  }
});

test('photo template provides an initially hidden local reload link', () => {
  assert.match(markup, /<a\b(?=[^>]*\bid="photo-reload")(?=[^>]*\bhref="\/owner\/collection")(?=[^>]*\bhidden\b)[^>]*>\s*Reload collection\s*<\/a>/);
});

for (const [mode, dataset] of [['native', {nativeDesktop: ''}], ['browser', {}]]) {
  for (const outcome of ['stale read', 'stale post', 'saved', 'saved stale', 'saved busy', 'saved read failure', 'disconnected', 'disconnected readback', 'uncertain']) {
    test(`${mode} reload link for ${outcome} is explicit and limited to resolved states`, async () => {
      const ui = setup(dataset);
      const dialog = ui.open(0);
      const link = dialog.querySelector('#photo-reload');
      const status = dialog.querySelector('#photo-status');
      assert.equal(link.hidden, true, 'initial read is pending');
      if (outcome === 'stale read') {
        ui.requests[0].respond(photo(purchases[1].revision));
      } else {
        ui.requests[0].respond(photo(purchases[0].revision));
        await settle();
        assert.equal(link.hidden, true, 'editable state has no reload');
        dialog.select({name: 'draft.png', size: 100});
        dialog.querySelector('#photo-save').click();
        assert.equal(link.hidden, true, 'pending write has no reload');
        if (outcome === 'stale post') ui.requests[1].respond({status: 409});
        else if (outcome === 'disconnected') ui.requests[1].respond({status: 401});
        else if (outcome === 'uncertain') ui.requests[1].fail(new Error('lost'));
        else {
          ui.requests[1].respond({type: 'opaqueredirect'});
          await settle();
          assert.equal(link.hidden, true, 'pending confirmation read has no reload');
          if (outcome === 'saved busy') ui.requests[2].respond({status: 429});
          else if (outcome === 'saved read failure') ui.requests[2].fail(new Error('lost'));
          else if (outcome === 'disconnected readback') ui.requests[2].respond({status: 401});
          else if (outcome === 'saved stale') ui.requests[2].respond(photo('9007199254740994'));
          else ui.requests[2].respond(photo(purchases[1].revision, async () => bitmap('saved')));
        }
      }
      await settle();
      const expected = mode === 'native' && !['disconnected', 'disconnected readback', 'saved read failure', 'uncertain'].includes(outcome);
      assert.equal(link.hidden, !expected);
      assert.equal(link.href, '/owner/collection');
      assert.equal(link.textContent, 'Reload collection');
      assert.equal(ui.active(), outcome === 'stale read' ? dialog.querySelector('#photo-close') : status);
      const count = ui.requests.length;
      await settle();
      assert.equal(ui.requests.length, count, 'no automatic navigation or replay');
      dialog.close();
      await settle();
      assert.equal(ui.active(), ui.cards[0], 'close restores opener focus');
    });
  }
}

function bitmap(name) {
  const decoded = {name, width: 2, height: 1, closed: false, close() { this.closed = true; }};
  return {name, decoded};
}

test('a GET completing after native close does not start reading or decoding the image', async () => {
  const ui = setup();
  const dialog = ui.open(0);
  const [read] = ui.requests;
  const image = bitmap('closed purchase');
  let reads = 0;
  dialog.close(); // Forced teardown: bypass cancel; the close event is still queued.
  read.respond(photo(purchases[0].revision, async () => { reads++; return image; }));
  await settle();
  assert.equal(read.options.signal.aborted, true);
  assert.equal(ui.dialogs.length, 0);
  assert.equal(ui.active(), ui.cards[0]);
  assert.equal(reads, 0);
  assert.deepEqual(ui.decodes, []);
  assert.deepEqual(ui.draws, []);
});

test('switching purchases during a photo body read preserves the new preview and exact save revision', async () => {
  const ui = setup();
  const first = ui.open(0);
  const [firstRead] = ui.requests;
  assert.equal(first.querySelector('#photo-details').textContent, purchaseSummary(0));
  assert.equal(firstRead.options.headers['X-Caskhead-Bottle'], purchases[0].bottle);
  const body = deferred();
  let reading = false;
  firstRead.respond(photo(purchases[0].revision, () => { reading = true; return body.promise; }));
  await settle();
  assert.equal(reading, true);
  first.querySelector('#photo-close').click();
  await settle();
  assert.equal(ui.requests[0].options.signal.aborted, true);

  const second = ui.open(1);
  const read = ui.requests[1];
  assert.equal(read.options.headers['X-Caskhead-Bottle'], purchases[1].bottle);
  assert.equal(read.options.signal.aborted, false);
  assert.notEqual(read.options.signal, ui.requests[0].options.signal);
  assert.equal(second.querySelector('fieldset').hidden, true, 'wait for the selected purchase to load');
  read.respond(photo(purchases[1].revision, async () => bitmap('second purchase')));
  await settle();
  const replacement = {name: 'replacement.png', size: 100};
  second.select(replacement);
  body.resolve(bitmap('first purchase'));
  await settle();
  assert.deepEqual(ui.decodes, ['second purchase']);
  assert.deepEqual(ui.draws, ['second purchase']);
  assert.equal(second.querySelector('canvas').hidden, false);
  assert.equal(second.querySelector('#photo-details').textContent, purchaseSummary(1));
  assert.equal(ui.requests.length, 2, 'opening and picking a draft only read photos');

  second.querySelector('#photo-save').click();
  const save = ui.requests[2];
  assert.equal(save.url, '/owner/photo');
  assert.equal(save.options.method, 'POST');
  assert.equal(save.options.headers['X-Caskhead-Bottle'], purchases[1].bottle);
  assert.equal(save.options.headers['X-Caskhead-Revision'], purchases[1].revision);
  assert.equal(save.options.body, replacement);
  save.respond({type: 'opaqueredirect'});
  await settle();
  const check = ui.requests[3];
  assert.equal(check.options.method, undefined, 'confirmation only reads back the saved photo');
  assert.equal(check.options.headers['X-Caskhead-Bottle'], purchases[1].bottle);
  check.respond(photo('9007199254740994', async () => bitmap('saved replacement')));
  await settle();
  assert.deepEqual(ui.draws, ['second purchase', 'saved replacement']);
  assert.match(second.querySelector('#photo-status').textContent, /^Photo saved\./);
  assert.equal(second.querySelector('fieldset').hidden, true);
  assert.equal(ui.requests.length, 4);
});

for (const exit of ['close', 'pagehide']) {
  test(`a bitmap already decoding at ${exit} is released without drawing`, async () => {
    const ui = setup();
    const dialog = ui.open(0);
    const decoded = deferred();
    const [read] = ui.requests;
    read.respond(photo(purchases[0].revision, async () => ({name: 'pending', decoded: decoded.promise})));
    await settle();
    assert.deepEqual(ui.decodes, ['pending']);
    if (exit === 'close') dialog.querySelector('#photo-close').click();
    else ui.leavePage(); // Removal does not clear the dialog's open attribute.
    const image = bitmap('pending').decoded;
    decoded.resolve(image);
    await settle();
    assert.equal(read.options.signal.aborted, true);
    assert.equal(image.closed, true);
    assert.deepEqual(ui.draws, []);
  });
}

async function startSave(ui) {
  const dialog = ui.open(0);
  ui.requests[0].respond(photo(purchases[0].revision));
  await settle();
  dialog.select({name: 'replacement.png', size: 100});
  dialog.querySelector('#photo-save').click();
  assert.equal(ui.requests[1].options.method, 'POST');
  return dialog;
}

test('photo departure warning is nested, named and described, with Keep open as the default', () => {
  const tags = [...markup.matchAll(/<(\/?dialog)\b[^>]*>/g)];
  assert.deepEqual(tags.map(tag => tag[1]), ['dialog', 'dialog', '/dialog', '/dialog'],
    'the warning dialog is inside Bottle photo');
  const [, opening, closing] = tags;
  assert.match(opening[0], /\bid="photo-departure"/);
  assert.match(opening[0], /\baria-labelledby="photo-warning"/);
  assert.match(opening[0], /\baria-describedby="photo-message"/);
  const content = markup.slice(opening.index + opening[0].length, closing.index);
  assert.match(content, /<h2\b[^>]*\bid="photo-warning"/);
  assert.match(content, /<p\b[^>]*\bid="photo-message"/);
  assert.match(content, /<button\b(?=[^>]*\bid="photo-keep")(?=[^>]*\btype="button")(?=[^>]*\bautofocus\b)[^>]*>\s*Keep open\s*<\/button>/);
  assert.match(content, /<button\b(?=[^>]*\bid="photo-discard")(?=[^>]*\btype="button")[^>]*>/);
});

const photoModes = [['desktop', {nativeDesktop: ''}], ['service', {}]];
const depart = (ui, dialog, trigger) => trigger === 'Close'
  ? dialog.querySelector('#photo-close').click() : ui.escape();

function warnBeforeClosing(ui, dialog, trigger, action) {
  const event = depart(ui, dialog, trigger);
  assert.equal(dialog.open, true, `${trigger} must not close Bottle photo without consent`);
  if (trigger === 'Escape') assert.equal(event.defaultPrevented, true);
  const warning = dialog.querySelector('#photo-departure');
  assert.equal(warning.open, true);
  assert.equal(ui.active(), warning.querySelector('#photo-keep'));
  assert.equal(warning.querySelector('#photo-discard').textContent, action);
  return warning;
}

for (const [mode, dataset] of photoModes) {
  for (const trigger of ['Close', 'Escape']) {
    test(`${mode} ${trigger} protects a selected photo until explicit discard`, async () => {
      const ui = setup(dataset);
      const dialog = ui.open(0);
      const file = dialog.querySelector('input'), save = dialog.querySelector('#photo-save');
      const canvas = dialog.querySelector('canvas');
      const selected = {name: 'draft.png', size: 100};
      const [read] = ui.requests;
      read.respond(photo(purchases[0].revision, async () => bitmap('existing photo')));
      await settle();
      dialog.select(selected);

      for (const dismiss of [warning => warning.querySelector('#photo-keep').click(), () => ui.escape()]) {
        const warning = warnBeforeClosing(ui, dialog, trigger, 'Discard selection');
        assert.match(warning.querySelector('#photo-message').textContent, /selection|selected|chosen|discard/i);
        dismiss(warning);
        await settle();
        assert.equal(warning.open, false);
        assert.equal(dialog.open, true, 'Keep open and Escape leave the photo dialog open');
        assert.equal(ui.active(), dialog.querySelector('#photo-close'));
        assert.equal(file.files[0], selected);
        assert.equal(save.disabled, false);
        assert.equal(canvas.hidden, false);
        assert.equal(read.options.signal.aborted, false);
        assert.equal(ui.requests.length, 1, 'no upload on selection, warning or dismissal');
      }

      const warning = warnBeforeClosing(ui, dialog, trigger, 'Discard selection');
      warning.querySelector('#photo-discard').click();
      await settle();
      assert.equal(dialog.open, false);
      assert.equal(ui.dialogs.length, 0);
      assert.equal(ui.active(), ui.cards[0]);
      assert.equal(file.files.length, 0);
      assert.equal(read.options.signal.aborted, true);
      assert.equal(ui.requests.length, 1, 'discard neither saves nor reloads');
    });
  }
}

test('photo Escape keydown keeps the selection and restores the picker without acting on repeats', async () => {
  const ui = setup(photoModes[0][1]);
  const dialog = ui.open(0);
  ui.requests[0].respond(photo(purchases[0].revision));
  await settle();
  const file = dialog.querySelector('input'), warning = dialog.querySelector('#photo-departure');
  const selected = {name: 'draft.png', size: 100};
  dialog.select(selected);
  file.focus();

  assert.equal(ui.escapeKey().defaultPrevented, true, 'handle Escape before the native cancel');
  assert.equal(ui.active(), warning.querySelector('#photo-keep'));
  assert.equal(ui.escapeKey(true).defaultPrevented, true);
  assert.equal(warning.open, true, 'holding Escape does not dismiss the warning');
  assert.equal(ui.escapeKey().defaultPrevented, true);
  assert.equal(warning.open, false);
  assert.equal(ui.active(), file);
  assert.equal(ui.escapeKey(true).defaultPrevented, true);
  assert.equal(warning.open, false, 'holding Escape does not reopen the warning');
  assert.equal(dialog.open, true);
  assert.equal(file.files[0], selected);
  assert.equal(ui.requests.length, 1);
});

for (const [settlement, finish, nextAction] of [
  ['busy', post => post.respond({status: 429}), 'Discard selection'],
  ['invalid PNG', post => post.respond({status: 422}), 'Discard selection'],
  ['lost reply', post => post.fail(new Error('lost')), 'Close anyway'],
  ['timeout response', post => post.respond({status: 408}), 'Close anyway'],
  ['confirmed save', post => post.respond({type: 'opaqueredirect'}), null],
]) {
  test(`photo POST settlement (${settlement}) invalidates an open departure warning`, async () => {
    const ui = setup();
    const dialog = await startSave(ui);
    const post = ui.requests[1];
    const warning = warnBeforeClosing(ui, dialog, 'Close', 'Close anyway');
    assert.match(warning.querySelector('#photo-message').textContent,
      /\b(?:may|might)\b.*\b(?:save[ds]?|finish(?:ed)?|succeed(?:ed)?|complete[ds]?)\b|\b(?:does not|will not|(?:doesn|won)[’']t) (?:cancel|undo|stop)\b/is);
    assert.equal(post.options.signal.aborted, false, 'the warning must not abort the pending upload');
    assert.equal(ui.requests.length, 2);
    finish(post);
    await settle();

    assert.equal(warning.open, false, 'settlement dismisses the stale warning');
    const staleDiscard = warning.querySelector('#photo-discard');
    staleDiscard.dispatchEvent(new Event('click'));
    await settle();
    assert.equal(dialog.open, true, 'settlement and stale consent must not close Bottle photo');
    if (nextAction === 'Discard selection') {
      assert.equal(dialog.querySelector('input').files[0], post.options.body);
      assert.equal(dialog.querySelector('input').disabled, false);
      assert.equal(dialog.querySelector('#photo-save').disabled, settlement !== 'busy');
    } else if (nextAction === 'Close anyway') {
      assert.match(dialog.querySelector('#photo-status').textContent, /^Save not confirmed/);
      assert.equal(dialog.querySelector('fieldset').hidden, true);
    }
    if (nextAction) {
      const updated = warnBeforeClosing(ui, dialog, 'Escape', nextAction);
      updated.querySelector('#photo-discard').click();
    } else {
      const check = ui.requests[2];
      assert.equal(check.options.method ?? 'GET', 'GET');
      depart(ui, dialog, 'Escape');
      assert.equal(dialog.open, false, 'a confirmed save needs no consent even during readback');
      assert.equal(warning.open, false);
      check.respond(photo(purchases[1].revision, async () => bitmap('saved')));
    }
    await settle();
    assert.equal(ui.dialogs.length, 0);
    assert.equal(ui.active(), ui.cards[0]);
    assert.equal(ui.requests.length, settlement === 'confirmed save' ? 3 : 2);
    assert.deepEqual(ui.requests.filter(request => request.options.method === 'POST'), [post]);
  });
}

test('keeping a pending photo save open never replays it; Close anyway tears down without readback', async () => {
  const ui = setup(photoModes[0][1]);
  const dialog = await startSave(ui);
  const post = ui.requests[1];
  const file = dialog.querySelector('input'), save = dialog.querySelector('#photo-save');
  const warning = warnBeforeClosing(ui, dialog, 'Escape', 'Close anyway');
  warning.querySelector('#photo-keep').click();
  await settle();
  assert.equal(warning.open, false);
  assert.equal(dialog.open, true);
  assert.equal(post.options.signal.aborted, false);
  assert.equal(file.files[0], post.options.body);
  save.click();
  assert.equal(ui.requests.length, 2, 'there is only one pending POST');

  warnBeforeClosing(ui, dialog, 'Close', 'Close anyway').querySelector('#photo-discard').click();
  post.respond({type: 'opaqueredirect'});
  await settle();
  assert.equal(post.options.signal.aborted, true);
  assert.equal(dialog.open, false);
  assert.equal(ui.dialogs.length, 0);
  assert.equal(ui.active(), ui.cards[0]);
  assert.equal(ui.requests.length, 2, 'no automatic readback or replay after closing');
  ui.open(0);
  assert.equal(ui.requests[2].options.method ?? 'GET', 'GET', 'reopening only checks the current photo');
});

test('Save focuses Saving synchronously and reveals the updated status without refocusing', async () => {
  const ui = setup();
  const dialog = ui.open(0);
  ui.requests[0].respond(photo(purchases[0].revision));
  await settle();
  dialog.select({name: 'draft.png', size: 100});
  const status = dialog.querySelector('#photo-status'), save = dialog.querySelector('#photo-save');
  save.click();
  assert.equal(status.textContent, 'Saving…');
  assert.equal(ui.active(), status, 'focus arrives in the click, before yielding');
  assert.equal(status.focusCalls, 1);
  assert.equal(ui.requests[1].options.method, 'POST');
  save.click();
  assert.equal(ui.requests.length, 2, 'a pending save cannot be submitted again');

  ui.requests[1].respond({status: 409});
  await settle();
  assert.match(status.textContent, /Bottle changed/);
  assert.equal(ui.active(), status);
  assert.equal(status.focusCalls, 1);
  assert.deepEqual(ui.reveals, [{target: status, block: 'nearest'}]);
});

test('a deferred confirmation preview reveals Close if focus moves there during decoding', async () => {
  const ui = setup();
  const dialog = await startSave(ui);
  const close = dialog.querySelector('#photo-close'), status = dialog.querySelector('#photo-status');
  const decoded = deferred();
  ui.requests[1].respond({type: 'opaqueredirect'});
  await settle();
  assert.equal(status.textContent, 'Saved. Checking the photo…');
  ui.requests[2].respond(photo(purchases[1].revision, async () => ({name: 'saved photo', decoded: decoded.promise})));
  await settle();
  assert.deepEqual(ui.decodes, ['saved photo']);
  assert.equal(dialog.querySelector('canvas').hidden, true);
  close.focus();
  const closeFocusCalls = close.focusCalls;
  const image = bitmap('saved photo').decoded;
  decoded.resolve(image);
  await settle();

  assert.match(status.textContent, /^Photo saved\./);
  assert.equal(dialog.querySelector('canvas').hidden, false);
  assert.deepEqual(ui.draws, ['saved photo']);
  assert.equal(image.closed, true);
  assert.equal(ui.active(), close);
  assert.equal(close.focusCalls, closeFocusCalls);
  assert.equal(status.focusCalls, 1);
  assert.deepEqual(ui.reveals, [{target: status, block: 'nearest'}, {target: close, block: 'nearest'}]);
  assert.equal(ui.requests.length, 3);
});

for (const focusTarget of ['status', 'close']) {
  test(`a confirmation preview completed in the background does not reveal ${focusTarget}`, async () => {
    const ui = setup();
    const dialog = await startSave(ui);
    const decoded = deferred();
    ui.requests[1].respond({type: 'opaqueredirect'});
    await settle();
    ui.requests[2].respond(photo(purchases[1].revision, async () => ({name: 'saved', decoded: decoded.promise})));
    await settle();
    const target = dialog.querySelector(`#photo-${focusTarget}`);
    target.focus();
    const calls = target.focusCalls, reveals = ui.reveals.length;
    ui.setFocused(false);
    const image = bitmap('saved').decoded;
    decoded.resolve(image);
    await settle();
    assert.match(dialog.querySelector('#photo-status').textContent, /^Photo saved\./);
    assert.equal(dialog.querySelector('canvas').hidden, false);
    assert.equal(image.closed, true);
    assert.equal(ui.active(), target);
    assert.equal(target.focusCalls, calls);
    assert.equal(ui.reveals.length, reveals);
    assert.equal(ui.requests.length, 3);
  });
}

test('a background upload starts confirmation without scrolling and a foreground preview reveals Close', async () => {
  const ui = setup();
  const dialog = await startSave(ui);
  const close = dialog.querySelector('#photo-close'), status = dialog.querySelector('#photo-status');
  close.focus();
  const calls = close.focusCalls;
  ui.setFocused(false);
  ui.requests[1].respond({type: 'opaqueredirect'});
  await settle();
  assert.equal(status.textContent, 'Saved. Checking the photo…');
  assert.equal(ui.requests[2].options.method, undefined, 'confirmation only reads');
  assert.equal(ui.active(), close);
  assert.deepEqual(ui.reveals, []);

  ui.setFocused(true);
  ui.requests[2].respond(photo(purchases[1].revision, async () => bitmap('saved')));
  await settle();
  assert.match(status.textContent, /^Photo saved\./);
  assert.equal(dialog.querySelector('canvas').hidden, false);
  assert.equal(ui.active(), close);
  assert.equal(close.focusCalls, calls);
  assert.deepEqual(ui.reveals, [{target: close, block: 'nearest'}]);
  assert.equal(ui.requests.length, 3);
});

for (const code of [413, 422]) {
  test(`HTTP ${code} rejection in the background links correction without focusing or scrolling`, async () => {
    const ui = setup();
    const dialog = await startSave(ui);
    const file = dialog.querySelector('input'), status = dialog.querySelector('#photo-status');
    const calls = file.focusCalls;
    ui.setFocused(false);
    ui.requests[1].respond({status: code});
    await settle();
    assert.match(status.textContent, /^Not saved\./);
    assert.equal(ui.active(), status);
    assert.equal(file.focusCalls, calls);
    assert.deepEqual(ui.reveals, []);
    assert.equal(file.disabled, false);
    assert.equal(file.attributes['aria-describedby'], 'photo-error');
    assert.equal(dialog.querySelector('#photo-error').children.length, 1);
    assert.equal(dialog.querySelector('#photo-save').disabled, true);
    ui.setFocused(true);
    dialog.querySelector('#photo-error').children[0].click();
    assert.equal(ui.active(), file);
    dialog.select({name: 'corrected.png', size: 80});
    assert.equal(ui.requests.length, 2, 'correction does not upload');
    dialog.querySelector('#photo-save').click();
    assert.equal(ui.requests.length, 3, 'only an explicit save uploads');
  });
}

for (const busyStage of ['POST', 'confirmation GET']) {
  test(`a delayed busy ${busyStage} reveals Close without taking focus back`, async () => {
    const ui = setup();
    const dialog = ui.open(0);
    ui.requests[0].respond(photo(purchases[0].revision, async () => bitmap('previous photo')));
    await settle();
    const selected = {name: 'draft.png', size: 100};
    const close = dialog.querySelector('#photo-close'), status = dialog.querySelector('#photo-status');
    const file = dialog.querySelector('input'), save = dialog.querySelector('#photo-save');
    const canvas = dialog.querySelector('canvas');
    dialog.select(selected);
    save.click();
    close.focus();
    const closeFocusCalls = close.focusCalls;
    const post = ui.requests[1];
    const afterSave = busyStage === 'confirmation GET';
    if (afterSave) {
      post.respond({type: 'opaqueredirect'});
      await settle();
      assert.equal(ui.active(), close, 'keep Close focused while checking');
      assert.equal(status.textContent, 'Saved. Checking the photo…');
      ui.requests[2].respond({status: 429});
    } else {
      post.respond({status: 429});
    }
    await settle();

    assert.match(status.textContent, afterSave ? /^Photo saved\..*busy/ : /^Not saved:.*busy/);
    assert.equal(ui.active(), close);
    assert.equal(close.focusCalls, closeFocusCalls);
    assert.equal(status.focusCalls, 1);
    assert.deepEqual(ui.reveals, Array.from({length: afterSave ? 2 : 1}, () => ({target: close, block: 'nearest'})));
    assert.equal(dialog.querySelector('fieldset').hidden, afterSave);
    assert.equal(canvas.hidden, afterSave);
    assert.equal(ui.requests.length, afterSave ? 3 : 2, 'busy never retries automatically');
    if (!afterSave) {
      assert.equal(file.files[0], selected);
      assert.equal(file.disabled, false);
      assert.equal(save.disabled, false);
    }
  });
}

for (const present of [false, true]) {
  const action = present ? 'Replace photo' : 'Save photo';
  test(`a busy POST restores the draft and requires an explicit ${action} again`, async () => {
    const ui = setup();
    const dialog = ui.open(1);
    const {bottle, revision} = purchases[1];
    ui.requests[0].respond(photo(revision, present ? async () => bitmap('previous photo') : undefined));
    await settle();
    const file = dialog.querySelector('input');
    const save = dialog.querySelector('#photo-save');
    const status = dialog.querySelector('#photo-status');
    const canvas = dialog.querySelector('canvas');
    const selected = {name: 'draft.png', size: 100};
    dialog.select(selected);
    assert.equal(save.textContent, action);
    save.click();
    const post = ui.requests[1];
    assert.equal(post.options.method, 'POST');
    assert.equal(post.options.body, selected);
    assert.equal(post.options.headers['X-Caskhead-Bottle'], bottle);
    assert.equal(post.options.headers['X-Caskhead-Revision'], revision);
    assert.equal(canvas.hidden, true, 'do not show the old image while saving');
    post.respond({status: 429});
    await settle();

    assert.match(status.textContent, /busy/i);
    assert.match(status.textContent, /not saved/i);
    assert.equal(dialog.querySelector('#photo-reload').hidden, true);
    assert.match(status.textContent, /wait/i);
    assert.ok(status.textContent.includes(action));
    assert.equal(ui.active(), status);
    assert.equal(dialog.querySelector('fieldset').hidden, false);
    assert.equal(file.disabled, false);
    assert.equal(file.files[0], selected);
    assert.equal(file.attributes['aria-invalid'], undefined);
    assert.equal(save.disabled, false);
    assert.equal(save.textContent, action);
    assert.equal(canvas.hidden, !present);
    assert.deepEqual(ui.draws, present ? ['previous photo'] : []);
    assert.equal(ui.requests.length, 2, 'busy does not reread the photo or retry the save');

    save.click();
    assert.equal(ui.requests.length, 3);
    const retry = ui.requests[2];
    assert.equal(retry.url, post.url);
    assert.equal(retry.options.method, 'POST');
    assert.equal(retry.options.body, selected);
    assert.deepEqual(retry.options.headers, post.options.headers);
  });
}

for (const afterSave of [false, true]) {
  test(`a busy GET asks the owner to wait and reopen${afterSave ? ' without retrying a successful save' : ''}`, async () => {
    const ui = setup();
    const dialog = afterSave ? await startSave(ui) : ui.open(0);
    if (afterSave) {
      ui.requests[1].respond({type: 'opaqueredirect'});
      await settle();
    }
    const read = ui.requests.at(-1);
    assert.equal(read.options.method, undefined);
    read.respond({status: 429});
    await settle();

    const status = dialog.querySelector('#photo-status');
    assert.match(status.textContent, /busy/i);
    assert.match(status.textContent, /wait.*close.*reopen/i);
    if (afterSave) assert.match(status.textContent, /^Photo saved\./);
    else assert.doesNotMatch(status.textContent, /saved/i);
    assert.equal(ui.active(), afterSave ? status : dialog.querySelector('#photo-close'));
    assert.equal(dialog.querySelector('fieldset').hidden, true);
    assert.equal(dialog.querySelector('canvas').hidden, true);
    dialog.querySelector('#photo-save').click();
    assert.equal(ui.requests.length, afterSave ? 3 : 1, 'no retry follows a busy read');
  });
}

const nativeRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
const macPreview = {nativeDesktop: '', nativeRecovery, nativeFilesUnavailable: ''};
const photoUnavailable = /photo selection and saving.*unavailable.*macOS preview/i;

for (const [scenario, dataset] of [['unselected', {}], ['archived', {}], ['macOS read-only', macPreview]]) {
  test(`photo departure does not prompt when ${scenario}`, async () => {
    const ui = setup(dataset);
    if (scenario === 'archived') ui.cards[0].dataset = {...purchases[0], archived: 'true'};
    for (const [i, trigger] of ['Close', 'Escape'].entries()) {
      const dialog = ui.open(0);
      ui.requests[i].respond(photo(purchases[0].revision));
      await settle();
      assert.equal(dialog.querySelector('fieldset').hidden, scenario !== 'unselected');
      depart(ui, dialog, trigger);
      assert.equal(dialog.open, false);
      assert.equal(dialog.querySelector('#photo-departure').open, false);
      await settle();
      assert.equal(ui.active(), ui.cards[0]);
      assert.equal(ui.requests.length, i + 1);
    }
  });
}

for (const present of [true, false]) {
  test(`macOS preview opens ${present ? 'a saved photo' : 'an empty photo dialog'} on demand without offering edits`, async () => {
    const ui = setup(macPreview);
    assert.equal(ui.requests.length, 0);
    const dialog = ui.open(1);
    const close = dialog.querySelector('#photo-close');
    assert.equal(ui.active(), close);
    const [read] = ui.requests;
    assert.equal(read.url, '/owner/photo');
    assert.equal(read.options.method ?? 'GET', 'GET');
    assert.equal(read.options.headers['X-Caskhead-Bottle'], purchases[1].bottle);
    const image = bitmap('saved PNG');
    read.respond(photo(purchases[1].revision, present ? async () => image : undefined));
    await settle();

    const status = dialog.querySelector('#photo-status').textContent;
    assert.match(status, present ? /^Current photo\./ : /^No photo saved\./);
    assert.equal(dialog.querySelector('canvas').hidden, !present);
    assert.deepEqual(ui.draws, present ? ['saved PNG'] : []);
    assert.equal(image.decoded.closed, present);
    assert.equal(dialog.querySelector('fieldset').hidden, true, 'do not offer the picker or save action');
    const file = dialog.querySelector('input'), save = dialog.querySelector('#photo-save');
    assert.equal(file.disabled, true);
    assert.match(status, photoUnavailable);
    file.files = [{name: 'draft.png', size: 100}];
    file.dispatchEvent(new Event('change'));
    assert.equal(save.disabled, true, 'an injected change does not enable saving');
    save.dispatchEvent(new Event('click'));
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.active(), close);
    close.click();
    await settle();
    assert.equal(ui.active(), ui.cards[1]);
    assert.equal(dialog.querySelector('canvas').width, 0);
  });
}

for (const stale of [false, true]) {
  test(`macOS preview preserves ${stale ? 'stale revision' : 'archived bottle'} feedback`, async () => {
    const ui = setup(macPreview);
    if (!stale) ui.cards[0].dataset = {...purchases[0], archived: 'true'};
    const dialog = ui.open(0);
    const {revision} = stale ? purchases[1] : purchases[0];
    ui.requests[0].respond(photo(revision, async () => bitmap('saved PNG')));
    await settle();
    const status = dialog.querySelector('#photo-status').textContent;
    assert.match(status, stale ? /Bottle changed/ : /Archived bottles are read-only/);
    assert.equal(dialog.querySelector('#photo-reload').hidden, !stale);
    assert.match(status, photoUnavailable);
    assert.equal(dialog.querySelector('fieldset').hidden, true);
    assert.deepEqual(ui.draws, ['saved PNG']);
    assert.equal(ui.requests.length, 1);
  });
}

for (const [code, feedback] of [
  [401, /Desktop disconnected.*reopen Caskhead/],
  [429, /photo check is busy.*close and reopen/],
  [500, /Cannot check the photo.*Close and reopen/],
]) {
  test(`macOS preview keeps HTTP ${code} photo read feedback and focus`, async () => {
    const ui = setup(macPreview);
    const dialog = ui.open(0);
    ui.requests[0].respond({status: code, headers: new Headers()});
    await settle();
    const status = dialog.querySelector('#photo-status').textContent;
    assert.match(status, feedback);
    assert.doesNotMatch(status, /No photo saved/);
    assert.equal(dialog.querySelector('fieldset').hidden, true);
    assert.equal(dialog.querySelector('canvas').hidden, true);
    assert.equal(ui.active(), dialog.querySelector('#photo-close'));
    assert.equal(ui.requests.length, 1);
  });
}

const recoveryModes = [
  ['browser', {}, 'Session expired. Restart Caskhead to sign in.'],
  ['native', {nativeDesktop: '', nativeRecovery}, nativeRecovery],
];

for (const [mode, dataset, message, moveFocus] of recoveryModes.flatMap(mode => [
  [...mode, false], [...mode, true],
])) {
  for (const stage of ['initial GET', 'POST', 'confirmation GET']) {
    test(`photo ${mode} 401 on ${stage} clears the dialog without retry${moveFocus ? ' and keeps Close focused' : ''}`, async () => {
      const ui = setup(dataset);
      const dialog = ui.open(0);
      const file = dialog.querySelector('input'), save = dialog.querySelector('#photo-save');
      const fields = dialog.querySelector('fieldset'), canvas = dialog.querySelector('canvas');
      const status = dialog.querySelector('#photo-status'), close = dialog.querySelector('#photo-close');
      if (stage !== 'initial GET') {
        ui.requests[0].respond(photo(purchases[0].revision, async () => bitmap('previous photo')));
        await settle();
        dialog.select({name: 'draft.png', size: 100});
        save.click();
        if (stage === 'confirmation GET') {
          ui.requests[1].respond({type: 'opaqueredirect'});
          await settle();
        }
      }
      if (moveFocus) close.focus();
      const focused = ui.active();
      assert.equal(focused, moveFocus || stage === 'initial GET' ? close : status);
      const focusCalls = focused.focusCalls;
      ui.requests.at(-1).respond({status: 401});
      await settle();

      assert.equal(status.textContent, (stage === 'confirmation GET' ? 'Photo saved. ' : '') + message);
      assert.equal(dialog.querySelector('#photo-reload').hidden, true);
      assert.equal(dialog.querySelector('#photo-details').textContent, purchaseSummary(0));
      assert.equal(fields.hidden, true);
      assert.equal(file.disabled, true);
      assert.equal(save.disabled, true);
      assert.equal(canvas.hidden, true);
      assert.equal(canvas.width, 0, 'discard previously rendered pixels');
      assert.equal(file.files.length, 0, 'discard selected file');
      assert.equal(ui.active(), focused);
      assert.equal(focused.focusCalls, focusCalls, 'do not steal focus');
      save.click();
      assert.equal(ui.requests.length, stage === 'initial GET' ? 1 : stage === 'POST' ? 2 : 3);
    });
  }
}

for (const stage of ['initial GET', 'POST', 'confirmation GET']) {
  test(`a late 401 from ${stage} cannot affect a new dialog`, async () => {
    const ui = setup();
    const first = ui.open(0);
    if (stage !== 'initial GET') {
      ui.requests[0].respond(photo(purchases[0].revision));
      await settle();
      first.select({name: 'draft.png', size: 100});
      first.querySelector('#photo-save').click();
      if (stage === 'confirmation GET') {
        ui.requests[1].respond({type: 'opaqueredirect'});
        await settle();
      }
    }
    const pending = ui.requests.at(-1);
    const oldStatus = first.querySelector('#photo-status').textContent;
    first.close();
    const next = ui.open(1);
    pending.respond({status: 401});
    await settle();
    assert.equal(first.querySelector('#photo-status').textContent, oldStatus);
    assert.equal(next.querySelector('#photo-status').textContent, 'Checking the photo…');
    assert.equal(ui.active(), next.querySelector('#photo-close'));
    assert.equal(ui.requests.length, stage === 'initial GET' ? 2 : stage === 'POST' ? 3 : 4);
  });
}

for (const [mode, dataset, failure] of recoveryModes.flatMap(([mode, dataset]) => [
  [mode, dataset, 'HTTP 408'], [mode, dataset, 'a network error'],
])) {
  test(`${mode} ${failure} after a photo POST leaves the save uncertain and prevents a repeat`, async () => {
    const ui = setup(dataset);
    const dialog = await startSave(ui);
    const post = ui.requests[1];
    if (failure === 'HTTP 408') post.respond({status: 408});
    else post.fail(new Error('connection lost'));
    await settle();

    const status = dialog.querySelector('#photo-status');
    assert.match(status.textContent, /^Save not confirmed\..*reopen to check/i);
    assert.equal(ui.active(), status);
    assert.equal(dialog.querySelector('fieldset').hidden, true);
    dialog.querySelector('#photo-save').click();
    assert.equal(ui.requests.length, 2);
  });
}

test('a late busy POST cannot restore a closed draft or steal focus from another purchase', async () => {
  const ui = setup();
  const first = await startSave(ui);
  first.close();
  const next = ui.open(1);
  ui.requests[1].respond({status: 429});
  await settle();
  assert.equal(ui.requests[1].options.signal.aborted, true);
  assert.equal(first.querySelector('#photo-status').textContent, 'Saving…');
  assert.equal(first.querySelector('#photo-save').disabled, true);
  assert.equal(next.querySelector('#photo-status').textContent, 'Checking the photo…');
  assert.equal(ui.active(), next.querySelector('#photo-close'));
  assert.equal(ui.requests.length, 3);
});

test('late save success after close cannot change the dialog or start a confirmation read', async () => {
  const ui = setup();
  const dialog = await startSave(ui);
  dialog.close();
  ui.requests[1].respond({type: 'opaqueredirect'});
  await settle();
  assert.equal(ui.requests.length, 2);
  assert.equal(dialog.querySelector('fieldset').hidden, false);
  assert.equal(ui.active(), ui.cards[0]);
});

test('a save rejected after pagehide does not report an outcome or attempt to focus it', async () => {
  const ui = setup();
  const dialog = await startSave(ui);
  const status = dialog.querySelector('#photo-status');
  let focusAttempts = 0;
  status.focus = () => { focusAttempts++; };
  ui.leavePage();
  ui.requests[1].fail(new Error('request interrupted'));
  await settle();
  assert.equal(ui.requests[1].options.signal.aborted, true);
  assert.equal(ui.requests.length, 2);
  assert.equal(status.textContent, 'Saving…');
  assert.equal(focusAttempts, 0);
  assert.deepEqual(ui.reveals, []);
});

test('closing during the confirmation read does not draw or try to focus the old outcome', async () => {
  const ui = setup();
  const first = await startSave(ui);
  let focusAttempts = 0;
  first.querySelector('#photo-status').focus = () => { focusAttempts++; };
  ui.requests[1].respond({type: 'opaqueredirect'});
  await settle();
  const check = ui.requests[2];
  assert.equal(check.options.method, undefined);
  first.close();
  await settle();
  const next = ui.open(1);
  const revealsAtClose = [...ui.reveals];
  check.respond(photo(purchases[1].revision, async () => bitmap('closed purchase')));
  await settle();
  assert.equal(check.options.signal.aborted, true);
  assert.deepEqual(ui.decodes, []);
  assert.equal(focusAttempts, 0);
  assert.deepEqual(ui.reveals, revealsAtClose);
  assert.equal(ui.active(), next.querySelector('#photo-close'));
});

test('a current image at a different revision is visible but cannot be edited from the stale card', async () => {
  const ui = setup();
  const dialog = ui.open(0);
  ui.requests[0].respond(photo(purchases[1].revision, async () => bitmap('updated purchase')));
  await settle();
  assert.deepEqual(ui.draws, ['updated purchase']);
  assert.match(dialog.querySelector('#photo-status').textContent, /Bottle changed/);
  assert.equal(dialog.querySelector('fieldset').hidden, true);
  assert.equal(ui.requests.length, 1);
});

function linkedPickerError(ui, dialog) {
  const file = dialog.querySelector('input'), error = dialog.querySelector('#photo-error');
  const [link] = error.children;
  assert.ok(link, 'the rejection has a link to the picker');
  assert.equal(link.href, '#' + file.id);
  assert.equal(file.attributes['aria-invalid'], 'true');
  assert.equal(file.attributes['aria-describedby'], error.id);
  assert.equal(dialog.querySelector('#photo-save').disabled, true);
  assert.equal(ui.active(), file);
  dialog.querySelector('#photo-close').focus();
  assert.equal(link.click().defaultPrevented, true);
  assert.equal(ui.active(), file);
  return link.textContent;
}

test('an empty or oversized selection links and focuses the picker without uploading', async () => {
  const ui = setup();
  const dialog = ui.open(0);
  ui.requests[0].respond(photo(purchases[0].revision));
  await settle();

  for (const size of [0, 10 * 1024 * 1024 + 1]) {
    dialog.select({name: 'invalid.png', size});
    assert.match(linkedPickerError(ui, dialog), /nonempty PNG.*10 MiB/);
    dialog.querySelector('#photo-save').click();
    assert.equal(ui.requests.length, 1, 'invalid draft makes no POST');
  }
});

test('a delayed file rejection leaves Close focused and still links to the picker for correction', async () => {
  const ui = setup();
  const dialog = await startSave(ui);
  const close = dialog.querySelector('#photo-close'), file = dialog.querySelector('input');
  close.focus();
  ui.requests[1].respond({status: 422});
  await settle();

  assert.equal(ui.active(), close);
  assert.deepEqual(ui.reveals, [{target: close, block: 'nearest'}]);
  const error = dialog.querySelector('#photo-error');
  assert.equal(file.disabled, false);
  assert.equal(file.attributes['aria-describedby'], error.id);
  assert.equal(error.children[0].click().defaultPrevented, true);
  assert.equal(ui.active(), file);
  dialog.select({name: 'corrected.png', size: 80});
  assert.equal(error.children.length, 0);
  assert.equal(ui.requests.length, 2, 'correction still requires an explicit save');
});

for (const [code, present] of [[413, false], [413, true], [422, false], [422, true]]) {
  const action = present ? 'Replace photo' : 'Save photo';
  test(`HTTP ${code} on ${action} preserves the preview state and gives specific correction guidance`, async () => {
    const ui = setup();
    const dialog = ui.open(0);
    const previous = present ? ['previous photo'] : [];
    ui.requests[0].respond(photo(purchases[0].revision, present ? async () => bitmap('previous photo') : undefined));
    await settle();
    const file = dialog.querySelector('input'), error = dialog.querySelector('#photo-error');
    const save = dialog.querySelector('#photo-save'), status = dialog.querySelector('#photo-status');
    const canvas = dialog.querySelector('canvas');
    // Even a file below the upload-byte cap can be rejected for its raster
    // size or the size of the processed output, not just invalid PNG data.
    const rejected = {name: 'draft.png', size: 100};
    dialog.select(rejected);
    assert.equal(ui.requests.length, 1, 'selecting a file does not upload it');
    assert.equal(save.textContent, action);
    save.click();
    const post = ui.requests[1];
    assert.equal(post.options.method, 'POST');
    assert.equal(post.options.body, rejected);
    post.respond({status: code});
    await settle();

    assert.match(status.textContent, /^Not saved\./);
    assert.equal(dialog.querySelector('fieldset').hidden, false);
    assert.equal(file.disabled, false);
    assert.equal(file.files[0], rejected);
    assert.equal(canvas.hidden, !present);
    assert.deepEqual(ui.draws, previous);
    const guidance = linkedPickerError(ui, dialog);
    if (code === 413) {
      assert.match(guidance, /size limit/i);
      assert.match(guidance, /resize/i);
      assert.match(guidance, /20 million pixels/);
      assert.match(guidance, /131,072 pixels wide/);
      assert.match(guidance, /processed PNG.*10 MiB/i);
    } else {
      assert.match(guidance, /invalid or unsupported/i);
      assert.match(guidance, /re-export.*valid non-interlaced still PNG/i);
      assert.doesNotMatch(guidance, /smaller|resize/i);
    }
    save.click();
    assert.equal(ui.requests.length, 2, 'a rejected file cannot be resent without reselection');

    const corrected = {name: 'corrected.png', size: code === 413 ? 80 : 170};
    dialog.select(corrected);
    assert.equal(error.children.length, 0);
    assert.equal(file.attributes['aria-invalid'], undefined);
    assert.equal(file.attributes['aria-describedby'], undefined);
    assert.equal(save.disabled, false);
    assert.equal(canvas.hidden, !present);
    assert.deepEqual(ui.draws, previous);
    assert.equal(ui.requests.length, 2, 'correcting the draft does not retry the POST');
    save.click();
    assert.equal(ui.requests.length, 3);
    const retry = ui.requests[2];
    assert.equal(retry.options.method, 'POST');
    assert.equal(retry.options.body, corrected);
    assert.deepEqual(retry.options.headers, post.options.headers);
    retry.respond({type: 'opaqueredirect'});
    await settle();
    ui.requests[3].respond(photo(purchases[1].revision, async () => bitmap('corrected photo')));
    await settle();
    assert.deepEqual(ui.draws, [...previous, 'corrected photo']);
    assert.equal(canvas.hidden, false);
    assert.match(status.textContent, /^Photo saved\./);
    assert.equal(ui.active(), status);
  });
}
