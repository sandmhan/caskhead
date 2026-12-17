// Simulate link activation and dialog lifecycle without a server or browser.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const origin = 'http://127.0.0.1:3210';
const collection = '/owner/collection';
const settings = '/owner';
const blend = '/owner/infinity';
const read = path => readFileSync(`${__dirname}/../src/web/${path}`, 'utf8');

test('entry, collection and import load the local guard with its dialog outside main', () => {
  const asset = '<script defer src="/owner/draft-links.js"></script>';
  const entry = read('owner/entry.html');
  const csvImport = read('owner/import.html');
  const collectionSource = read('owner/collection.rs');
  const collectionPage = collectionSource.slice(collectionSource.indexOf('fn render('));
  for (const page of [entry, collectionPage, csvImport]) {
    assert.equal(page.split(asset).length - 1, 1);
    assert.ok(page.indexOf(asset) < page.indexOf('</head>'));
  }
  for (const view of ['entry', 'import']) {
    assert.match(read(`owner/${view}.html`), /<\/main>\s*\{draft_links\}\s*<\/body>/);
    assert.match(read(`owner/${view}.rs`), /\.replace\("\{draft_links\}", super::DRAFT_LINKS_TEMPLATE\)/);
  }
  assert.match(collectionPage, /entry::render_form\(\s*include_str!\("another\.html"\),/);
  assert.match(collectionPage, /html\.push_str\("<\/main>"\);\s*html\.push_str\(super::DRAFT_LINKS_TEMPLATE\);\s*html\.push_str\("<\/body><\/html>"\)/);
  const router = read('owner.rs');
  assert.match(router, /\.route\("\/owner\/draft-links\.js", get\(draft_links_script\)\)/);
  assert.match(router, /include_str!\("owner\/draft-links\.js"\)/);
  assert.match(router, /include_str!\("owner\/draft-links\.html"\)/);

  const template = read('owner/draft-links.html');
  assert.match(template, /^<template id="draft-links-template">\s*<dialog\b[^>]*aria-labelledby="draft-links-title"[^>]*aria-describedby="draft-links-message"/);
  assert.match(template, /<h2 id="draft-links-title">/);
  assert.match(template, /<p id="draft-links-message">/);
  assert.match(template, /<button type="button" id="draft-links-keep" autofocus>Keep editing<\/button>\s*<button type="button" id="draft-links-leave">/);
  assert.doesNotMatch(template, /<(?:form|a)\b|<dialog\b[^>]*\sopen\b/);
});

test('guarded pages wire the native-only mode marker onto the document root', () => {
  const root = '<html lang="en"{draft_links_mode}>';
  const collection = read('owner/collection.rs').split('fn render(')[1];
  for (const view of ['entry', 'import']) {
    assert.ok(read(`owner/${view}.html`).includes(root));
    assert.match(read(`owner/${view}.rs`), /\.replace\("\{draft_links_mode\}", super::draft_links_mode\(desktop\)\)/);
  }
  assert.ok(collection.includes(root));
  assert.match(collection, /let draft_links_mode = super::draft_links_mode\(desktop\);/);
  const owner = read('owner.rs');
  assert.match(owner, /fn draft_links_mode\(desktop: bool\) -> &'static str \{\s*viewer_attributes\(desktop, cfg!\(target_os = "macos"\)\)/);
  assert.match(owner, /\(false, _\) => ""/);
  assert.match(owner, /\(true, false\) =>\s*\{?\s*r#" data-native-desktop data-native-recovery="Desktop disconnected\.[^"]+""#/);
  assert.match(owner, /\(true, true\) =>\s*\{?\s*r#" data-native-desktop data-native-recovery="Desktop disconnected\.[^"]+" data-native-files-unavailable"#/);
  assert.ok(read('../desktop/settings.html').includes(root));
  assert.ok(!read('account.html').includes('data-native-recovery'));
});

test('the scrollable leave dialog reserves space for the focused button outline', () => {
  const css = read('owner/collection.css');
  assert.match(css, /\.draft-links-actions button\s*\{[^}]*scroll-margin-block:\s*8px;/);
});

function setup(onAssign = () => {}, nativeDesktop = false, collector = false) {
  const script = read('owner/draft-links.js');
  const document = new EventTarget();
  const window = new EventTarget();
  const forms = [], dialogs = [], visits = [], observers = new Set();
  const barcodeEdit = {disabled: false};
  let templateAvailable = true;
  let base;

  function activate(target, options = {}) {
    const {prevented, type = 'click', ...mouse} = options;
    const event = Object.assign(new Event(type, {cancelable: true}), {button: 0}, mouse);
    Object.defineProperty(event, 'target', {value: target});
    if (prevented) event.preventDefault();
    document.dispatchEvent(event);
    return event.defaultPrevented;
  }
  function control() {
    return Object.assign(new EventTarget(), {
      focus() { document.activeElement = this; },
      click() { this.dispatchEvent(new Event('click')); },
    });
  }
  function cloneDialog() {
    // Mirror the server-rendered template's slots and autofocus on Keep editing.
    const keep = control(), leave = control(), title = {}, message = {};
    keep.textContent = 'Keep editing';
    return Object.assign(new EventTarget(), {
      keep, leave, title, message, open: false, isConnected: false,
      querySelector: selector => ({
        '#draft-links-keep': keep, '#draft-links-leave': leave,
        '#draft-links-title': title, '#draft-links-message': message,
      })[selector],
      showModal() { this.open = true; keep.focus(); },
      close() {
        this.open = false;
        setImmediate(() => this.dispatchEvent(new Event('close')));
      },
      escape() {
        if (this.dispatchEvent(new Event('cancel', {cancelable: true}))) this.close();
      },
      remove() {
        this.isConnected = false;
        dialogs.splice(dialogs.indexOf(this), 1);
      },
    });
  }
  Object.assign(document, {
    documentElement: {hasAttribute: name => name === 'data-native-desktop' && nativeDesktop},
    querySelector: selector => ({
      '#draft-links-template': templateAvailable
        ? {content: {querySelector: () => ({cloneNode: cloneDialog})}} : null,
      'base[target]': base,
      '#review #edit:disabled': document.lockedEdit,
      '#collector-content': collector ? {contains: link => link.insideCollector} : null,
      '#barcode-review #barcode-edit:disabled': barcodeEdit.disabled ? barcodeEdit : null,
      '#barcode-check[aria-disabled="true"]': document.checkingMapping,
    })[selector],
    querySelectorAll: selector => {
      const selectors = selector.split(', ');
      assert.ok(selectors.includes('form[data-draft-state]'));
      return forms.filter(form => 'draftState' in form.dataset &&
        selectors.includes(`${form.localName}[data-draft-state]`));
    },
    body: {append(dialog) { dialogs.push(dialog); dialog.isConnected = true; }},
  });
  runInNewContext(script, {
    document, window, location: {origin, assign(href) { onAssign(); visits.push(href); }},
    MutationObserver: class {
      constructor(callback) { this.callback = callback; }
      observe() { observers.add(this); }
      disconnect() { observers.delete(this); }
    },
    fetch() { assert.fail('the link guard must never send or retry a save'); },
    get localStorage() { assert.fail('the link guard must not use storage'); },
    get sessionStorage() { assert.fail('the link guard must not use storage'); },
  });
  return {
    document, dialogs, visits, forms, observers, barcodeEdit,
    form(state) {
      const form = {
        dataset: {draftState: state},
        get localName() { return this.tag ?? 'form'; },
        querySelector: () => null,
      };
      forms.push(form);
      return form;
    },
    flushChanges() { for (const observer of [...observers]) observer.callback(); },
    pagehide() { window.dispatchEvent(new Event('pagehide')); },
    noTemplate() { templateAvailable = false; },
    baseTarget(target) { base = {getAttribute: () => target}; },
    link(href, attrs = {}, resolved = new URL(href, `${origin}/owner/new`).href) {
      const attributes = {href, ...attrs};
      const link = Object.assign(control(), {
        isConnected: true, href: resolved, insideCollector: collector,
        matches: selector => selector === '#check a, #flight-reload' && !!attrs.recovery,
        closest: () => link,
        getAttribute: name => attributes[name] ?? null,
        hasAttribute: name => Object.hasOwn(attributes, name),
      });
      return {link, activate: options => activate({closest: () => link}, options)};
    },
    activate,
  };
}

test('browser CSV prompts and the native CSV selection prompt keep their existing guidance', () => {
  for (const [native, state] of [[false, 'dirty'], [false, 'saving'], [false, 'uncertain'], [true, 'dirty']]) {
    const ui = setup(() => {}, native);
    const main = Object.assign(ui.form(state), {tag: 'main', id: 'csv-import'});
    const opener = ui.link(settings);
    assert.equal(opener.activate(), true);
    const [dialog] = ui.dialogs;
    assert.equal(dialog.keep.textContent, 'Keep editing');
    assert.equal(dialog.leave.textContent, state === 'dirty' ? 'Discard draft' : 'Leave page');
    assert.match(dialog.message.textContent, state === 'dirty'
      ? /selection and preview.*CSV file stays unchanged/
      : /Leaving won’t cancel the save\. It may have succeeded\. Check the collection before trying again\./);
    delete main.dataset.draftState;
    ui.flushChanges();
    assert.equal(ui.dialogs.length, 0);
    assert.equal(ui.document.activeElement, opener.link);
    assert.equal(opener.activate(), false);
    assert.deepEqual(ui.visits, []);
  }
});

for (const state of ['saving', 'uncertain']) {
  test(`native CSV import in ${state} state offers staying or leaving without suggesting a retry`, () => {
    const departureFlag = state === 'saving' ? 'true' : undefined;
    const ui = setup(() => { assert.equal(main.dataset.leaveRequested, departureFlag); }, true);
    const main = Object.assign(ui.form(state), {tag: 'main', id: 'csv-import'});
    const opener = ui.link(collection);
    for (const dismiss of [dialog => dialog.keep.click(), dialog => dialog.escape()]) {
      assert.equal(opener.activate(), true);
      const [dialog] = ui.dialogs;
      assert.equal(dialog.keep.textContent, 'Stay here');
      assert.equal(dialog.leave.textContent, 'Leave page');
      assert.equal(ui.document.activeElement, dialog.keep);
      assert.match(dialog.message.textContent, /Leaving .*cancel the import/i);
      assert.match(dialog.message.textContent, /Check saved details.*before another import/i);
      assert.match(dialog.message.textContent, /(?:do not|don’t) resubmit blindly/i);
      assert.doesNotMatch(dialog.message.textContent, /keep editing|try(?:ing)? again|retry/i);
      dismiss(dialog);
      assert.equal(ui.dialogs.length, 0);
      assert.equal(ui.document.activeElement, opener.link);
      assert.equal(main.dataset.draftState, state);
      assert.equal(main.dataset.leaveRequested, undefined);
      assert.deepEqual(ui.visits, []);
    }
    assert.equal(opener.activate(), true);
    const [dialog] = ui.dialogs;
    dialog.leave.click();
    dialog.leave.click();
    assert.deepEqual(ui.visits, [origin + collection]);
    assert.equal(ui.dialogs.length, 0);
    assert.notEqual(ui.document.activeElement, opener.link);
  });
}

test('a native CSV reply invalidates pending consent and restores the departure link focus', () => {
  const ui = setup(() => {}, true);
  const main = Object.assign(ui.form('saving'), {tag: 'main', id: 'csv-import'});
  const opener = ui.link(settings);
  assert.equal(opener.activate(), true);
  const [pending] = ui.dialogs;
  main.dataset.draftState = 'uncertain';
  ui.flushChanges();
  pending.leave.click();
  assert.equal(ui.dialogs.length, 0);
  assert.equal(ui.document.activeElement, opener.link);
  assert.equal(main.dataset.leaveRequested, undefined);
  assert.deepEqual(ui.visits, []);
  assert.equal(opener.activate(), true);
  assert.equal(ui.dialogs[0].keep.textContent, 'Stay here');
});

test('a collection main re-prompts after a lost save reply and signals departure before navigation', () => {
  const ui = setup(() => { assert.equal(main.dataset.leaveRequested, 'true'); });
  const main = Object.assign(ui.form('saving'), {tag: 'main'});
  const opener = ui.link(collection);
  assert.equal(opener.activate(), true);
  const [pending] = ui.dialogs;
  main.dataset.draftState = 'uncertain';
  ui.flushChanges();
  pending.leave.click();
  assert.deepEqual(ui.visits, [], 'pending consent became stale');
  assert.equal(ui.document.activeElement, opener.link);
  assert.equal(opener.activate(), true);
  assert.equal(ui.dialogs[0].leave.textContent, 'Leave page');
  ui.dialogs[0].keep.click();
  assert.equal(main.dataset.leaveRequested, undefined);

  main.dataset.draftState = 'saving';
  assert.equal(opener.activate(), true);
  ui.dialogs[0].leave.click();
  assert.deepEqual(ui.visits, [origin + collection]);
});

for (const [review, idLabel] of [['archive', 'Bottle ID'], ['retirement', 'Release ID']]) {
  const recordId = 'ab'.repeat(16);
  const confirmSelector = `#confirm-${review}`;
  function statusReview(ui, state) {
    const confirm = {disabled: state === 'saving' || state === 'uncertain'};
    return Object.assign(ui.form(state), {
      tag: 'main',
      textContent: `${idLabel}: ${recordId}`,
      querySelector: selector => selector === confirmSelector ? confirm : null,
    });
  }

  test(`native ${review} status writes offer staying or leaving with ${idLabel} guidance`, () => {
    assert.ok(read(`owner/${review}.html`).includes(`id="${confirmSelector.slice(1)}"`));
    for (const state of ['saving', 'uncertain']) {
      const ui = setup(() => {
        assert.equal(main.dataset.leaveRequested, state === 'saving' ? 'true' : undefined);
      }, true);
      const main = statusReview(ui, state);
      const opener = ui.link(state === 'saving' ? settings : collection);
      for (const dismiss of [dialog => dialog.keep.click(), dialog => dialog.escape()]) {
        assert.equal(opener.activate(), true);
        const [dialog] = ui.dialogs;
        assert.equal(dialog.title.textContent, 'Save not confirmed');
        assert.equal(dialog.keep.textContent, 'Stay here');
        assert.equal(dialog.leave.textContent, 'Leave page');
        assert.equal(ui.document.activeElement, dialog.keep);
        assert.equal(dialog.message.textContent, 'Leaving won’t cancel the save. It may have succeeded. ' +
          `Do not resubmit. Note the ${idLabel}. Check the same collection.`);
        dismiss(dialog);
        assert.equal(ui.dialogs.length, 0);
        assert.equal(ui.document.activeElement, opener.link);
        assert.equal(main.dataset.draftState, state);
        assert.equal(main.dataset.leaveRequested, undefined);
        assert.equal(main.querySelector(confirmSelector).disabled, true);
        assert.deepEqual(ui.visits, []);
      }
      assert.equal(opener.activate({type: 'auxclick', button: 1}), true);
      const [dialog] = ui.dialogs;
      dialog.leave.click();
      dialog.leave.click();
      assert.deepEqual(ui.visits, [opener.link.href]);
    }
  });

  test(`${review} keeps browser warnings and only specializes a tracked native main`, () => {
    for (const state of ['saving', 'uncertain']) {
      const ui = setup();
      statusReview(ui, state);
      const opener = ui.link(collection);
      assert.equal(opener.activate({ctrlKey: true}), false);
      assert.equal(opener.activate({type: 'auxclick', button: 1}), false);
      assert.equal(opener.activate(), true);
      const [dialog] = ui.dialogs;
      assert.equal(dialog.keep.textContent, 'Keep editing');
      assert.equal(dialog.leave.textContent, 'Leave page');
      assert.equal(dialog.message.textContent,
        'Leaving won’t cancel the save. It may have succeeded. Check the collection before trying again.');
    }
    const ui = setup(() => {}, true);
    statusReview(ui, undefined); // Merely opening the review is not a write.
    const opener = ui.link(collection);
    assert.equal(opener.activate(), false);
    statusReview(ui, 'saving').tag = 'form'; // A different draft root is not a status review.
    assert.equal(opener.activate(), true);
    assert.equal(ui.dialogs[0].keep.textContent, 'Keep editing');
  });

  test(`native ${review} late replies invalidate pending leave consent`, () => {
    for (const nextState of ['uncertain', undefined]) {
      const ui = setup(() => {}, true);
      const main = statusReview(ui, 'saving');
      const opener = ui.link(collection);
      assert.equal(opener.activate(), true);
      const [pending] = ui.dialogs;
      if (nextState === 'uncertain') {
        main.dataset.draftState = nextState;
        ui.flushChanges();
      } else {
        delete main.dataset.draftState;
        // A definitive reply also invalidates consent before the observer runs.
      }
      pending.leave.click();
      assert.equal(ui.dialogs.length, 0);
      assert.equal(ui.document.activeElement, opener.link);
      assert.equal(main.dataset.leaveRequested, undefined);
      assert.deepEqual(ui.visits, []);
      assert.equal(opener.activate(), nextState === 'uncertain');
      if (nextState === 'uncertain') assert.equal(ui.dialogs[0].keep.textContent, 'Stay here');
    }
  });
}

test('a native save conflict replaces pending consent with an unsaved-draft warning', () => {
  const ui = setup(() => {}, true);
  const form = ui.form('saving');
  const opener = ui.link(collection);
  assert.equal(opener.activate(), true);
  const [pending] = ui.dialogs;
  assert.equal(pending.leave.textContent, 'Leave page');

  // A native purchase or metadata editor marks a rejected proposal dirty.
  form.dataset.draftState = 'dirty';
  ui.flushChanges();
  pending.leave.click();
  assert.deepEqual(ui.visits, []);
  assert.equal(ui.document.activeElement, opener.link);
  assert.equal(opener.activate(), true);
  const [rejected] = ui.dialogs;
  assert.equal(rejected.title.textContent, 'Unsaved draft');
  assert.match(rejected.message.textContent, /have not been saved/);
  assert.equal(rejected.leave.textContent, 'Discard draft');
  rejected.keep.click();
  assert.equal(form.dataset.draftState, 'dirty');
  assert.deepEqual(ui.visits, []);
  assert.equal(opener.activate(), true);
  ui.dialogs[0].leave.click();
  assert.deepEqual(ui.visits, [origin + collection]);
  assert.equal(form.dataset.leaveRequested, undefined);
});

test('private collector links guard same-window paging, records, setup and native score sheets', () => {
  const id = 'ab'.repeat(16);
  for (const href of ['/owner/saved-flights', '/owner/flights', `/owner/flights/${id}/sheet`,
    '/owner/sets', '/owner/sets/page/2', `/owner/sets/${id}`, `/owner/sets/${id}/page/3`,
    '/owner/infinity', `/owner/infinity/${id}`, `/owner/infinity/${id}/2/1/3`]) {
    const ui = setup(() => {}, true, true);
    ui.form('dirty');
    const opener = ui.link(href);
    assert.equal(opener.activate(), true, href);
    ui.dialogs[0].keep.click();
    assert.equal(ui.document.activeElement, opener.link);
    assert.equal(opener.activate({type: 'auxclick', button: 1}), true);
    ui.dialogs[0].leave.click();
    assert.deepEqual(ui.visits, [origin + href]);
  }
});

test('collector recovery remains direct; fragments, other origins and new tabs are not departures', () => {
  const ui = setup(() => {}, false, true);
  ui.form('uncertain');
  const record = '/owner/sets/' + 'ab'.repeat(16);
  assert.equal(ui.link(record, {recovery: true}).activate(), false);
  assert.equal(ui.link(record, {target: '_blank'}).activate(), false);
  assert.equal(ui.link(record, {}, 'https://example.test' + record).activate(), false);
  for (const href of ['#collector-content', '/owner/sets/../new', '/owner/sets?q=1', '/ownerish/sets']) {
    assert.equal(ui.link(href).activate(), false);
  }
  assert.equal(ui.link(record).activate(), true);
  assert.equal(ui.dialogs[0].leave.textContent, 'Leave page');
});

test('ordinary Collection click on a dirty draft opens a modal; Keep editing and Escape restore the opener', async () => {
  const ui = setup();
  const form = ui.form('dirty');
  const opener = ui.link(collection);
  for (const dismiss of [dialog => dialog.keep.click(), dialog => dialog.escape()]) {
    // WebKit need not focus an anchor clicked with a pointer.
    ui.document.activeElement = form;
    assert.equal(opener.activate(), true);
    // Let any close event from the previous opening arrive during this one.
    await new Promise(setImmediate);
    assert.equal(ui.dialogs.length, 1);
    const [dialog] = ui.dialogs;
    assert.equal(dialog.open, true);
    assert.equal(ui.document.activeElement, dialog.keep);
    assert.match(dialog.message.textContent, /not been saved/i);
    assert.equal(dialog.leave.textContent, 'Discard draft');
    dismiss(dialog);
    assert.equal(ui.dialogs.length, 0);
    assert.equal(ui.document.activeElement, opener.link);
    assert.equal(form.dataset.draftState, 'dirty');
    assert.deepEqual(ui.visits, []);
  }
});

test('only explicit departure notifies the pending save before navigation begins', () => {
  let atAssign;
  const ui = setup(() => { atAssign = form.dataset.leaveRequested; });
  const form = ui.form('saving');
  const opener = ui.link(settings);
  opener.activate();
  ui.dialogs[0].keep.click();
  assert.equal(form.dataset.leaveRequested, undefined);
  opener.activate();
  ui.dialogs[0].leave.click();
  assert.equal(atAssign, 'true');
  assert.deepEqual(ui.visits, [origin + settings]);
});

test('native rejected wish reviews can be kept open but cannot be edited or resubmitted', () => {
  for (const path of ['/owner/wishlist', '/owner/wishlist/convert']) {
    const ui = setup(() => {}, true);
    ui.form('dirty').action = origin + path;
    ui.link(collection).activate();
    const [dialog] = ui.dialogs;
    assert.equal(dialog.keep.textContent, 'Stay here');
    assert.equal(dialog.leave.textContent, 'Discard draft');
    assert.doesNotMatch(dialog.message.textContent, /may have succeeded/);
    dialog.escape();
    assert.deepEqual(ui.visits, []);
  }
});

const bottleEntryViews = ['entry', 'another'];
const bottleForms = [
  ...['acquisition', 'contents', 'metadata'].map(view => [view, `/owner/${view}`]),
  ...bottleEntryViews.map(view => [view, '/owner/new']),
];
for (const [view, path] of bottleForms) {
  test(`${view} uses its real form action for native exact-Bottle-ID departure guidance`, () => {
    assert.match(read(`owner/${view}.html`), new RegExp(`<form\\b[^>]*action="${path}"`));
    for (const state of ['saving', 'uncertain']) {
      const ui = setup(() => {
        assert.equal(form.dataset.leaveRequested, state === 'saving' ? 'true' : undefined);
      }, true);
      const form = ui.form(state);
      form.action = origin + path;
      const opener = ui.link(state === 'saving' ? settings : collection);
      for (const dismiss of [dialog => dialog.keep.click(), dialog => dialog.escape()]) {
        assert.equal(opener.activate(), true);
        const [dialog] = ui.dialogs;
        assert.equal(dialog.title.textContent, 'Save not confirmed');
        assert.equal(dialog.keep.textContent, 'Stay here');
        assert.equal(dialog.leave.textContent, 'Leave page');
        assert.equal(ui.document.activeElement, dialog.keep);
        assert.match(dialog.message.textContent, /Leaving won’t cancel the save\. It may have succeeded\./);
        assert.ok(dialog.message.textContent.endsWith('Do not resubmit. Note the Bottle ID. Check the same collection.'));
        assert.doesNotMatch(dialog.message.textContent, /try(?:ing)? again|retry|[0-9a-f]{32}/i);
        dismiss(dialog);
        assert.equal(ui.document.activeElement, opener.link);
        assert.equal(form.dataset.draftState, state);
        assert.equal(form.dataset.leaveRequested, undefined);
        assert.deepEqual(ui.visits, []);
      }
      assert.equal(opener.activate(), true);
      const [dialog] = ui.dialogs;
      dialog.leave.click();
      dialog.leave.click();
      assert.deepEqual(ui.visits, [opener.link.href]);
    }
  });

  test(`${view} preserves browser departure and native unsaved-draft prompts`, () => {
    for (const [native, state] of [[false, 'saving'], [false, 'uncertain'], [true, 'dirty']]) {
      const ui = setup(() => {}, native);
      ui.form(state).action = origin + path;
      assert.equal(ui.link(collection).activate(), true);
      const [dialog] = ui.dialogs;
      assert.equal(dialog.keep.textContent, 'Keep editing');
      assert.equal(dialog.leave.textContent, state === 'dirty' ? 'Discard draft' : 'Leave page');
      assert.equal(dialog.message.textContent, state === 'dirty'
        ? 'Your changes have not been saved. Leaving this page will discard the draft.'
        : 'Leaving won’t cancel the save. It may have succeeded. Check the collection before trying again.');
    }
  });
}

for (const view of bottleEntryViews) {
  for (const [reply, state, title, keep, leave] of [
    ['a 422 rejection', 'dirty', 'Unsaved draft', 'Keep editing', 'Discard draft'],
    ['an unconfirmed reply', 'uncertain', 'Save not confirmed', 'Stay here', 'Leave page'],
    ['a confirmed save', undefined],
  ]) {
    test(`${view} invalidates pending departure consent after ${reply}`, () => {
      for (const observerRan of [false, true]) {
        const ui = setup(() => {}, true);
        const form = ui.form('saving');
        form.action = origin + '/owner/new';
        const opener = ui.link(collection);
        assert.equal(opener.activate(), true);
        const [pending] = ui.dialogs;
        assert.equal(pending.keep.textContent, 'Stay here');
        assert.equal(pending.leave.textContent, 'Leave page');

        // Model the shared entry script's state change when the save settles.
        if (state === undefined) delete form.dataset.draftState;
        else form.dataset.draftState = state;
        if (observerRan) ui.flushChanges();
        assert.equal(ui.dialogs.length, observerRan ? 0 : 1);
        pending.leave.click();
        assert.equal(ui.dialogs.length, 0);
        assert.equal(ui.document.activeElement, opener.link);
        assert.equal(form.dataset.leaveRequested, undefined);
        assert.deepEqual(ui.visits, []);

        assert.equal(opener.activate(), state !== undefined);
        if (state === undefined) {
          assert.equal(ui.dialogs.length, 0, 'confirmed saves do not prompt again');
        } else {
          const [current] = ui.dialogs;
          assert.equal(current.title.textContent, title);
          assert.equal(current.keep.textContent, keep);
          assert.equal(current.leave.textContent, leave);
          current.leave.click();
          assert.deepEqual(ui.visits, [origin + collection]);
          assert.equal(form.dataset.leaveRequested, undefined);
        }
      }
    });
  }
}

test('a path prefix alone does not trigger native bottle guidance', () => {
  for (const state of ['saving', 'uncertain']) {
    const ui = setup(() => {}, true);
    ui.form(state).action = origin + '/owner/newer';
    assert.equal(ui.link(collection).activate(), true);
    const [dialog] = ui.dialogs;
    assert.equal(dialog.keep.textContent, 'Keep editing');
    assert.equal(dialog.leave.textContent, 'Leave page');
    assert.equal(dialog.message.textContent,
      'Leaving won’t cancel the save. It may have succeeded. Check the collection before trying again.');
  }
});

test('discard preempts a late native mapping check before navigation, not browser editing', () => {
  for (const native of [true, false]) {
    let marker;
    const ui = setup(() => { marker = form.dataset.leaveRequested; }, native);
    ui.document.checkingMapping = {};
    const form = Object.assign(ui.form('dirty'), {action: origin + '/owner/barcode'});
    const link = ui.link(collection);
    assert.equal(link.activate(), true);
    assert.equal(form.dataset.leaveRequested, undefined);
    ui.dialogs[0].leave.click();
    assert.deepEqual(ui.visits, [origin + collection]);
    assert.equal(marker, native ? 'true' : undefined);
  }
});

test('only an explicit discard navigates, once, to the captured destination', () => {
  for (const href of [collection, settings, origin + settings]) {
    const ui = setup();
    ui.form('dirty');
    const opener = ui.link(href, {target: '_SELF'});
    assert.equal(opener.activate(), true);
    const [dialog] = ui.dialogs;
    assert.deepEqual(ui.visits, []);
    opener.link.href = origin + '/owner/logout';
    assert.equal(ui.link(href === collection ? settings : collection).activate(), true);
    assert.equal(ui.dialogs.length, 1);
    dialog.leave.click();
    dialog.leave.click();
    assert.deepEqual(ui.visits, [new URL(href, origin).href]);
    assert.equal(ui.dialogs.length, 0);
  }
});

for (const [status, keepLabel] of [[409, 'Stay here'], [422, 'Keep editing']]) {
  test(`native barcode ${status} replaces pending departure consent with ${keepLabel} or Discard draft`, () => {
    for (const observerRan of [false, true]) {
      const ui = setup(() => {}, true);
      const form = Object.assign(ui.form('saving'), {action: origin + '/owner/barcode'});
      ui.barcodeEdit.disabled = true;
      const opener = ui.link(collection);
      assert.equal(opener.activate(), true);
      const [pending] = ui.dialogs;
      assert.equal(pending.keep.textContent, 'Stay here');
      assert.equal(pending.leave.textContent, 'Leave page');

      // The native conflict retains the locked edit button; a 422 re-enables it.
      ui.barcodeEdit.disabled = status === 409;
      form.dataset.draftState = 'dirty';
      if (observerRan) ui.flushChanges();
      assert.equal(ui.dialogs.length, observerRan ? 0 : 1);
      pending.leave.click();
      assert.equal(ui.dialogs.length, 0);
      assert.equal(ui.document.activeElement, opener.link);
      assert.deepEqual(ui.visits, []);

      for (const dismiss of [dialog => dialog.keep.click(), dialog => dialog.escape()]) {
        assert.equal(opener.activate(), true);
        const [draft] = ui.dialogs;
        assert.equal(draft.title.textContent, 'Unsaved draft');
        assert.equal(draft.keep.textContent, keepLabel);
        assert.equal(draft.leave.textContent, 'Discard draft');
        assert.match(draft.message.textContent, /have not been saved/);
        assert.equal(ui.document.activeElement, draft.keep);
        dismiss(draft);
        assert.equal(ui.dialogs.length, 0);
        assert.equal(ui.document.activeElement, opener.link);
        assert.equal(form.dataset.draftState, 'dirty');
        assert.equal(ui.barcodeEdit.disabled, status === 409);
        assert.equal(form.dataset.leaveRequested, undefined);
        assert.deepEqual(ui.visits, []);
      }
      assert.equal(opener.activate(), true);
      const [draft] = ui.dialogs;
      draft.leave.click();
      draft.leave.click();
      assert.deepEqual(ui.visits, [opener.link.href]);
      assert.equal(form.dataset.leaveRequested, undefined);
    }
  });
}

test('a disabled barcode edit control does not change browser or unrelated native dirty prompts', () => {
  for (const [native, path] of [[false, '/owner/barcode'], [true, '/owner/barcode-extra']]) {
    const ui = setup(() => {}, native);
    ui.form('dirty').action = origin + path;
    ui.barcodeEdit.disabled = true;
    assert.equal(ui.link(settings).activate(), true);
    assert.equal(ui.dialogs[0].keep.textContent, 'Keep editing');
    assert.equal(ui.dialogs[0].leave.textContent, 'Discard draft');
  }
});

for (const state of ['saving', 'uncertain']) {
  test(`${state} native tasting departure offers staying or leaving with both ID reminders`, () => {
    const ui = setup(() => {
      assert.equal(form.dataset.leaveRequested, state === 'saving' ? 'true' : undefined);
    }, true);
    const form = Object.assign(ui.form(state), {action: origin + '/owner/tastings'});
    const opener = ui.link(state === 'saving' ? collection : settings);
    for (const dismiss of [dialog => dialog.keep.click(), dialog => dialog.escape()]) {
      assert.equal(opener.activate(), true);
      const [dialog] = ui.dialogs;
      assert.equal(dialog.title.textContent, 'Save not confirmed');
      assert.equal(dialog.keep.textContent, 'Stay here', 'the locked review cannot be edited');
      assert.equal(dialog.leave.textContent, 'Leave page');
      assert.equal(ui.document.activeElement, dialog.keep);
      assert.equal(dialog.message.textContent, 'Leaving won’t cancel a save. Note the Bottle ID and ' +
        'proposed Tasting ID. Do not resubmit. Check Tasting history.');
      dismiss(dialog);
      assert.equal(ui.dialogs.length, 0);
      assert.equal(ui.document.activeElement, opener.link);
      assert.equal(form.dataset.draftState, state);
      assert.equal(form.dataset.leaveRequested, undefined);
      assert.deepEqual(ui.visits, []);
    }
    assert.equal(opener.activate(), true);
    const [fresh] = ui.dialogs;
    fresh.leave.click();
    fresh.leave.click();
    assert.equal(ui.dialogs.length, 0);
    assert.deepEqual(ui.visits, [opener.link.href]);
  });
}

test('a settled tasting can move the return link while the departure warning has focus', () => {
  for (const [visible, focused] of [[true, true], [false, true], [true, false]]) {
    const ui = setup(() => {}, true);
    const form = Object.assign(ui.form('saving'), {action: origin + '/owner/tastings'});
    ui.document.visibilityState = visible ? 'visible' : 'hidden';
    ui.document.hasFocus = () => focused;
    const opener = ui.link(collection);
    const scrolls = [];
    opener.link.scrollIntoView = ({block}) => scrolls.push(block);
    assert.equal(opener.activate(), true);
    form.dataset.draftState = 'uncertain';
    ui.flushChanges();
    assert.equal(ui.document.activeElement, opener.link);
    assert.deepEqual(scrolls, visible && focused ? ['nearest'] : []);
    assert.deepEqual(ui.visits, []);
  }
});

for (const nextState of ['uncertain', undefined]) {
  test(`native tasting invalidates pending leave consent after ${nextState ?? 'confirmed save'}`, () => {
    for (const observerRan of [false, true]) {
      const ui = setup(() => { assert.equal(form.dataset.leaveRequested, undefined); }, true);
      const form = Object.assign(ui.form('saving'), {action: origin + '/owner/tastings'});
      const opener = ui.link(collection);
      assert.equal(opener.activate(), true);
      const [pending] = ui.dialogs;
      assert.equal(pending.leave.textContent, 'Leave page');

      // Model the held save settling, with clicks before and after observer delivery.
      if (nextState === undefined) delete form.dataset.draftState;
      else form.dataset.draftState = nextState;
      if (observerRan) {
        ui.flushChanges();
        assert.equal(ui.document.activeElement, opener.link);
      }
      assert.equal(ui.dialogs.length, observerRan ? 0 : 1);
      pending.leave.click();
      assert.equal(ui.dialogs.length, 0);
      assert.equal(ui.document.activeElement, opener.link);
      assert.equal(form.dataset.leaveRequested, undefined);
      assert.deepEqual(ui.visits, []);

      assert.equal(opener.activate(), nextState === 'uncertain');
      if (nextState === 'uncertain') {
        const [fresh] = ui.dialogs;
        assert.notEqual(fresh, pending);
        assert.equal(fresh.keep.textContent, 'Stay here');
        assert.equal(fresh.leave.textContent, 'Leave page');
        pending.leave.click();
        assert.equal(ui.document.activeElement, fresh.keep);
        assert.deepEqual(ui.visits, []);
        fresh.leave.click();
        assert.deepEqual(ui.visits, [opener.link.href]);
      } else {
        assert.equal(ui.dialogs.length, 0, 'a confirmed save no longer requires consent');
      }
    }
  });
}

test('tasting keeps browser save warnings and native editable draft warnings', () => {
  for (const [native, state] of [[false, 'saving'], [false, 'uncertain'], [true, 'dirty']]) {
    const ui = setup(() => {}, native);
    ui.form(state).action = origin + '/owner/tastings';
    assert.equal(ui.link(collection).activate(), true);
    const [dialog] = ui.dialogs;
    assert.equal(dialog.keep.textContent, 'Keep editing');
    assert.equal(dialog.leave.textContent, state === 'dirty' ? 'Discard draft' : 'Leave page');
    assert.equal(dialog.message.textContent, state === 'dirty'
      ? 'Your changes have not been saved. Leaving this page will discard the draft.'
      : 'Leaving won’t cancel the save. It may have succeeded. Check the collection before trying again.');
  }
});

for (const state of ['saving', 'uncertain']) {
  test(`${state} native barcode departure keeps the identifiers available for private verification`, () => {
    const ui = setup(() => {}, true);
    const form = ui.form(state);
    form.action = origin + '/owner/barcode';
    ui.barcodeEdit.disabled = true;
    const opener = ui.link(collection);
    assert.equal(opener.activate(), true);
    const [dialog] = ui.dialogs;
    assert.equal(dialog.title.textContent, 'Save not confirmed');
    assert.match(dialog.message.textContent, /Leaving won’t cancel the save\. It may have succeeded\./);
    assert.match(dialog.message.textContent, /Do not resubmit\./);
    assert.match(dialog.message.textContent, /Note the Release ID, code and size\./);
    assert.doesNotMatch(dialog.message.textContent, /check the collection|trying again|phone/i);
    assert.equal(dialog.keep.textContent, 'Stay here', 'the locked review cannot be edited');
    assert.equal(dialog.leave.textContent, 'Leave page');
    assert.equal(ui.document.activeElement, dialog.keep);
    dialog.keep.click();
    assert.equal(ui.document.activeElement, opener.link);
    assert.equal(form.dataset.draftState, state);
    assert.equal(form.dataset.leaveRequested, undefined);
    assert.deepEqual(ui.visits, []);

    assert.equal(opener.activate(), true);
    ui.dialogs[0].leave.click();
    assert.deepEqual(ui.visits, [origin + collection], 'leaving does not require a paired phone');
    assert.equal(form.dataset.leaveRequested, state === 'saving' ? 'true' : undefined);
  });

  test(`${state} keeps the browser barcode departure prompt unchanged`, () => {
    const ui = setup();
    ui.form(state).action = origin + '/owner/barcode';
    ui.barcodeEdit.disabled = true;
    assert.equal(ui.link(collection).activate(), true);
    const [dialog] = ui.dialogs;
    assert.equal(dialog.keep.textContent, 'Keep editing');
    assert.equal(dialog.leave.textContent, 'Leave page');
    assert.equal(dialog.message.textContent,
      'Leaving won’t cancel the save. It may have succeeded. Check the code on a paired phone.');
  });

  test(`${state} points native wish editors to exact-ID readback without changing browser prompts`, () => {
    for (const [path, hint] of [['/owner/wishlist', /note the Wish ID/i],
      ['/owner/wishlist/convert', /note the Wish ID and proposed Bottle ID/i]]) {
      for (const native of [true, false]) {
        const ui = setup(() => {}, native);
        ui.form(state).action = origin + path;
        assert.equal(ui.link(collection).activate(), true);
        const [dialog] = ui.dialogs;
        assert.equal(dialog.leave.textContent, 'Leave page');
        assert.match(dialog.message.textContent, /leaving .*cancel/i);
        assert.doesNotMatch(dialog.message.textContent, /[0-9a-f]{32}/);
        if (native) {
          assert.equal(dialog.keep.textContent, 'Stay here');
          assert.match(dialog.message.textContent, /Do not resubmit/);
          assert.match(dialog.message.textContent, hint);
          assert.match(dialog.message.textContent, /View wishlist.*fresh Caskhead window on the same collection/i);
        } else {
          assert.match(dialog.message.textContent, /check the collection before trying again/i);
        }
      }
    }
  });

  test(`${state} native set departure preserves the locked review or leaves without a resubmit`, () => {
    let atAssign;
    const ui = setup(() => { atAssign = form.dataset.leaveRequested; }, true, true);
    const form = Object.assign(ui.form(state), {id: 'set'});
    const savedSet = '/owner/sets/' + 'ab'.repeat(16);
    const opener = ui.link('/owner/sets');
    assert.equal(ui.link(savedSet, {recovery: true}).activate(), false, 'readback stays direct');
    for (const dismiss of [dialog => dialog.keep.click(), dialog => dialog.escape()]) {
      assert.equal(opener.activate(), true);
      const [dialog] = ui.dialogs;
      assert.equal(dialog.title.textContent, 'Save not confirmed');
      assert.equal(dialog.keep.textContent, 'Stay here');
      assert.equal(dialog.leave.textContent, 'Leave page');
      assert.equal(ui.document.activeElement, dialog.keep);
      assert.match(dialog.message.textContent, /Leaving won’t cancel the save/);
      assert.match(dialog.message.textContent, /Do not resubmit\./);
      assert.match(dialog.message.textContent, /Note the Set ID.*check the saved set/i);
      assert.doesNotMatch(dialog.message.textContent, /keep editing|try(?:ing)? again|retry/i);
      dismiss(dialog);
      assert.equal(ui.dialogs.length, 0);
      assert.equal(ui.document.activeElement, opener.link);
      assert.equal(form.dataset.draftState, state);
      assert.equal(form.dataset.leaveRequested, undefined);
      assert.deepEqual(ui.visits, []);
    }
    assert.equal(opener.activate(), true);
    const [dialog] = ui.dialogs;
    dialog.leave.click();
    dialog.leave.click();
    assert.equal(atAssign, state === 'saving' ? 'true' : undefined);
    assert.deepEqual(ui.visits, [origin + '/owner/sets']);
  });

  test(`${state} keeps the browser set departure prompt unchanged`, () => {
    const ui = setup(() => {}, false, true);
    ui.form(state).id = 'set';
    assert.equal(ui.link(settings).activate(), true);
    const [dialog] = ui.dialogs;
    assert.equal(dialog.keep.textContent, 'Keep editing');
    assert.equal(dialog.leave.textContent, 'Leave page');
    assert.equal(dialog.message.textContent,
      'Leaving won’t cancel the save. It may have succeeded. Check the saved record before trying again.');
  });

  test(`${state} native blend departure offers staying or leaving without resubmitting`, () => {
    const ui = setup(() => {
      assert.equal(form.dataset.leaveRequested, state === 'saving' ? 'true' : undefined);
    }, true, true);
    const form = ui.form(state);
    form.action = origin + blend;
    form.dataset.infinity = 'ab'.repeat(16);
    const ledger = `${blend}/${form.dataset.infinity}`;
    assert.equal(ui.link(ledger, {recovery: true}).activate(), false, 'explicit readback remains direct');
    const opener = ui.link(ledger);
    assert.equal(opener.activate(), true, 'an ordinary record link still warns');
    const [dialog] = ui.dialogs;
    assert.equal(dialog.title.textContent, 'Save not confirmed');
    assert.equal(dialog.keep.textContent, 'Stay here');
    assert.equal(dialog.leave.textContent, 'Leave page');
    assert.match(dialog.message.textContent, /Leaving won’t cancel the save\. It may have succeeded\./);
    assert.match(dialog.message.textContent, /Do not resubmit\./);
    assert.match(dialog.message.textContent, /Note the Infinity ID before leaving\. Check the saved ledger\./);
    assert.doesNotMatch(dialog.message.textContent, /trying again|[0-9a-f]{32}/i);
    assert.equal(ui.document.activeElement, dialog.keep);
    dialog.keep.click();
    assert.equal(ui.document.activeElement, opener.link);
    assert.equal(form.dataset.draftState, state);
    assert.equal(form.dataset.leaveRequested, undefined);
    assert.deepEqual(ui.visits, []);

    assert.equal(opener.activate(), true);
    ui.dialogs[0].escape();
    assert.equal(ui.document.activeElement, opener.link);
    assert.equal(form.dataset.draftState, state);
    assert.equal(form.dataset.leaveRequested, undefined);
    assert.deepEqual(ui.visits, []);

    assert.equal(opener.activate(), true);
    ui.dialogs[0].leave.click();
    assert.deepEqual(ui.visits, [origin + ledger]);
  });

  test(`${state} retains the existing prompt for browser blends and other native collectors`, () => {
    for (const [native, action] of [[false, blend], [true, '/owner/flights'], [true, '/owner/sets']]) {
      const ui = setup(() => {}, native, true);
      const form = ui.form(state);
      form.action = origin + action;
      const activation = native ? {type: 'auxclick', button: 1} : {};
      assert.equal(ui.link(settings).activate(activation), true);
      const [dialog] = ui.dialogs;
      assert.equal(dialog.keep.textContent, 'Keep editing');
      assert.equal(dialog.leave.textContent, 'Leave page');
      assert.equal(dialog.message.textContent,
        'Leaving won’t cancel the save. It may have succeeded. Check the saved record before trying again.');
      dialog.leave.click();
      assert.deepEqual(ui.visits, [origin + settings]);
      assert.equal(form.dataset.leaveRequested, state === 'saving' ? 'true' : undefined);
    }
  });

  test(`${state} warns that a save may have succeeded without preventing deliberate departure`, () => {
    const ui = setup();
    ui.form('dirty');
    ui.form(state);
    const opener = ui.link(collection);
    assert.equal(opener.activate(), true);
    const [dialog] = ui.dialogs;
    assert.match(dialog.message.textContent, /may .*have succeeded/i);
    assert.match(dialog.message.textContent, /leaving .*cancel/i);
    assert.match(dialog.message.textContent, /check the collection before trying again/i);
    assert.equal(dialog.leave.textContent, 'Leave page');
    dialog.escape();
    assert.deepEqual(ui.visits, []);
    assert.equal(opener.activate(), true);
    ui.dialogs[0].leave.click();
    assert.deepEqual(ui.visits, [origin + collection]);
  });
}

for (const id of ['flight', 'scoring']) {
  for (const state of ['saving', 'uncertain']) {
    test(`${state} native #${id} offers staying or leaving with exact-flight recovery guidance`, () => {
      const flightId = 'ab'.repeat(16);
      const savedFlights = '/owner/saved-flights';
      const ui = setup(() => {
        assert.equal(form.dataset.leaveRequested, state === 'saving' ? 'true' : undefined,
          'a pending reply must not override the chosen link before pagehide');
      }, true, true);
      const form = Object.assign(ui.form(state), {id});
      form.dataset[id === 'flight' ? 'draft' : 'flight'] = flightId;
      if (state === 'uncertain') {
        assert.equal(ui.link(`/owner/flights/${flightId}`, {recovery: true}).activate(), false,
          'the explicit check or reload remains direct');
        assert.equal(ui.dialogs.length, 0);
      }
      const opener = ui.link(savedFlights);
      for (const dismiss of [dialog => dialog.keep.click(), dialog => dialog.escape()]) {
        assert.equal(opener.activate(), true);
        const [dialog] = ui.dialogs;
        assert.equal(dialog.title.textContent, 'Save not confirmed');
        assert.equal(dialog.keep.textContent, 'Stay here');
        assert.equal(dialog.leave.textContent, 'Leave page');
        assert.equal(ui.document.activeElement, dialog.keep);
        assert.match(dialog.message.textContent, /Leaving won’t cancel the save\. It may have succeeded\./);
        assert.match(dialog.message.textContent, /Do not resubmit\./);
        assert.match(dialog.message.textContent, /Note the Flight ID.*check Saved flights/i);
        assert.doesNotMatch(dialog.message.textContent, /keep editing|try(?:ing)? again|retry|[0-9a-f]{32}/i);
        dismiss(dialog);
        assert.equal(ui.dialogs.length, 0);
        assert.equal(ui.document.activeElement, opener.link);
        assert.equal(form.dataset.draftState, state);
        assert.equal(form.dataset.leaveRequested, undefined);
        assert.deepEqual(ui.visits, []);
      }
      assert.equal(opener.activate({type: 'auxclick', button: 1}), true);
      const [dialog] = ui.dialogs;
      dialog.leave.click();
      dialog.leave.click();
      assert.deepEqual(ui.visits, [origin + savedFlights]);
    });
  }

  test(`#${id} keeps existing browser save warnings and native editable draft warnings`, () => {
    for (const [native, state] of [[false, 'saving'], [false, 'uncertain'], [true, 'dirty']]) {
      const ui = setup(() => {}, native, true);
      ui.form(state).id = id;
      assert.equal(ui.link(settings).activate(), true);
      const [dialog] = ui.dialogs;
      const dirty = state === 'dirty';
      assert.equal(dialog.keep.textContent, 'Keep editing');
      assert.equal(dialog.leave.textContent, dirty ? 'Discard draft' : 'Leave page');
      assert.equal(dialog.message.textContent, dirty
        ? 'Your changes have not been saved. Leaving this page will discard the draft.'
        : 'Leaving won’t cancel the save. It may have succeeded. Check the saved record before trying again.');
    }
  });

  test(`native #${id} requires a fresh choice when a held reply changes the draft state`, () => {
    for (const nextState of ['dirty', 'uncertain', undefined]) {
      const ui = setup(() => {}, true, true);
      const form = Object.assign(ui.form('saving'), {id});
      const opener = ui.link(collection);
      assert.equal(opener.activate(), true);
      const [pending] = ui.dialogs;
      if (nextState === undefined) delete form.dataset.draftState;
      else form.dataset.draftState = nextState;
      // A lost reply dismisses via the observer. In the other cases the
      // button itself must recheck consent even before the observer runs.
      if (nextState === 'uncertain') ui.flushChanges();
      pending.leave.click();
      assert.equal(ui.dialogs.length, 0);
      assert.equal(ui.document.activeElement, opener.link);
      assert.equal(form.dataset.leaveRequested, undefined);
      assert.deepEqual(ui.visits, []);
      assert.equal(opener.activate(), nextState !== undefined);
      if (nextState !== undefined) {
        const [fresh] = ui.dialogs;
        const dirty = nextState === 'dirty';
        assert.equal(fresh.keep.textContent, dirty ? 'Keep editing' : 'Stay here');
        assert.equal(fresh.leave.textContent, dirty ? 'Discard draft' : 'Leave page');
      }
    }
  });
}

for (const state of ['saving', 'uncertain']) {
  test(`${state} native shared release offers staying or leaving with Release ID guidance`, () => {
    const ui = setup(() => {
      assert.equal(form.dataset.leaveRequested, state === 'saving' ? 'true' : undefined);
    }, true);
    const form = Object.assign(ui.form(state), {action: origin + '/owner/release'});
    const opener = ui.link(collection);
    for (const dismiss of [dialog => dialog.keep.click(), dialog => dialog.escape()]) {
      assert.equal(opener.activate(), true);
      const [dialog] = ui.dialogs;
      assert.equal(dialog.title.textContent, 'Save not confirmed');
      assert.equal(dialog.keep.textContent, 'Stay here');
      assert.equal(dialog.leave.textContent, 'Leave page');
      assert.equal(ui.document.activeElement, dialog.keep);
      assert.match(dialog.message.textContent, /Leaving won’t cancel the save\. It may have succeeded\./);
      assert.match(dialog.message.textContent, /Do not resubmit\. Note the Release ID\. Check the same collection\./);
      assert.doesNotMatch(dialog.message.textContent, /trying again|retry/i);
      dismiss(dialog);
      assert.equal(ui.dialogs.length, 0);
      assert.equal(ui.document.activeElement, opener.link);
      assert.equal(form.dataset.draftState, state);
      assert.equal(form.dataset.leaveRequested, undefined);
      assert.deepEqual(ui.visits, []);
    }
    assert.equal(opener.activate(), true);
    const [dialog] = ui.dialogs;
    dialog.leave.click();
    dialog.leave.click();
    assert.equal(ui.dialogs.length, 0);
    assert.deepEqual(ui.visits, [origin + collection]);
  });
}

test('shared release keeps browser save warnings and native editable draft warnings', () => {
  for (const [native, state] of [[false, 'saving'], [false, 'uncertain'], [true, 'dirty']]) {
    const ui = setup(() => {}, native);
    ui.form(state).action = origin + '/owner/release';
    assert.equal(ui.link(settings).activate(), true);
    const [dialog] = ui.dialogs;
    const dirty = state === 'dirty';
    assert.equal(dialog.keep.textContent, 'Keep editing');
    assert.equal(dialog.leave.textContent, dirty ? 'Discard draft' : 'Leave page');
    assert.equal(dialog.message.textContent, dirty
      ? 'Your changes have not been saved. Leaving this page will discard the draft.'
      : 'Leaving won’t cancel the save. It may have succeeded. Check the collection before trying again.');
  }
});

for (const editor of ['acquisition', 'contents', 'metadata', 'release']) {
  test(`native ${editor} locked conflict keeps the proposal without promising edits`, () => {
    const ui = setup(() => {}, true);
    const form = ui.form('dirty');
    form.action = `${origin}/owner/${editor}`;
    ui.document.lockedEdit = {disabled: true};
    const opener = ui.link(collection);
    assert.equal(opener.activate(), true);
    const [dialog] = ui.dialogs;
    assert.equal(dialog.keep.textContent, 'Stay here');
    assert.equal(dialog.leave.textContent, 'Discard draft');
    assert.equal(dialog.title.textContent, 'Unsaved draft');
    assert.match(dialog.message.textContent, /not been saved/);
    assert.doesNotMatch(dialog.message.textContent, /may have succeeded/);
    dialog.keep.click();
    assert.equal(ui.document.activeElement, opener.link);
    assert.equal(form.dataset.draftState, 'dirty');
    assert.deepEqual(ui.visits, []);
  });
}

test('native shared release 409 invalidates pending leave consent and still offers draft discard', () => {
  const ui = setup(() => {}, true);
  const form = Object.assign(ui.form('saving'), {action: origin + '/owner/release'});
  const opener = ui.link(settings);
  assert.equal(opener.activate(), true);
  const [pending] = ui.dialogs;
  ui.document.lockedEdit = {disabled: true};
  form.dataset.draftState = 'dirty'; // A native 409 leaves a locked, rejected proposal.
  ui.flushChanges();
  pending.leave.click();
  assert.equal(ui.dialogs.length, 0);
  assert.equal(ui.document.activeElement, opener.link);
  assert.equal(form.dataset.leaveRequested, undefined);
  assert.deepEqual(ui.visits, []);
  assert.equal(opener.activate(), true);
  const [rejected] = ui.dialogs;
  assert.equal(rejected.title.textContent, 'Unsaved draft');
  assert.equal(rejected.keep.textContent, 'Stay here');
  assert.equal(rejected.leave.textContent, 'Discard draft');
  assert.doesNotMatch(rejected.message.textContent, /may have succeeded|Do not resubmit/);
});

test('a native set rejection dismisses stale leave consent and allows editing again', () => {
  const ui = setup(() => {}, true, true);
  const form = Object.assign(ui.form('saving'), {id: 'set'});
  const opener = ui.link(collection);
  assert.equal(opener.activate(), true);
  const [pending] = ui.dialogs;
  form.dataset.draftState = 'dirty'; // A 422 reopens the editable set draft.
  ui.flushChanges();
  pending.leave.click();
  assert.equal(ui.dialogs.length, 0);
  assert.equal(ui.document.activeElement, opener.link);
  assert.deepEqual(ui.visits, []);
  assert.equal(form.dataset.leaveRequested, undefined);
  assert.equal(opener.activate(), true);
  const [dialog] = ui.dialogs;
  assert.equal(dialog.keep.textContent, 'Keep editing');
  assert.equal(dialog.leave.textContent, 'Discard draft');
});

test('a native blend reply invalidates pending departure consent', () => {
  const ui = setup(() => {}, true, true);
  const form = ui.form('saving');
  form.action = origin + blend;
  const opener = ui.link(collection);
  assert.equal(opener.activate(), true);
  const [pending] = ui.dialogs;
  // A validation rejection unlocks the draft before the observer runs.
  form.dataset.draftState = 'dirty';
  pending.leave.click();
  assert.equal(ui.dialogs.length, 0);
  assert.equal(ui.document.activeElement, opener.link);
  assert.equal(form.dataset.leaveRequested, undefined);
  assert.deepEqual(ui.visits, []);

  assert.equal(opener.activate(), true);
  const [dirty] = ui.dialogs;
  assert.equal(dirty.title.textContent, 'Unsaved draft');
  assert.match(dirty.message.textContent, /leaving this page will discard the draft/i);
  assert.equal(dirty.keep.textContent, 'Keep editing');
  assert.equal(dirty.leave.textContent, 'Discard draft');
  dirty.leave.click();
  assert.deepEqual(ui.visits, [origin + collection]);
  assert.equal(form.dataset.leaveRequested, undefined);
});

test('rechecking state dismisses stale warnings and saved or untracked forms do not block navigation', () => {
  const ui = setup();
  const opener = ui.link(settings);
  const form = ui.form('clean');
  assert.equal(opener.activate(), false);
  form.dataset.draftState = 'dirty';
  assert.equal(opener.activate(), true);
  const [dirty] = ui.dialogs;
  form.dataset.draftState = 'saving';
  ui.flushChanges();
  assert.equal(ui.dialogs.length, 0);
  assert.equal(ui.document.activeElement, opener.link);
  dirty.leave.click();
  assert.deepEqual(ui.visits, []);
  assert.equal(opener.activate(), true);
  const [saving] = ui.dialogs;
  assert.equal(saving.leave.textContent, 'Leave page');
  delete form.dataset.draftState;
  // Even if confirmation comes before the mutation observer, do not act on stale consent.
  saving.leave.click();
  assert.deepEqual(ui.visits, []);
  assert.equal(ui.dialogs.length, 0);
  assert.equal(opener.activate(), false);
});

test('replacing a draft form invalidates its pending discard', () => {
  const ui = setup();
  ui.form('dirty');
  assert.equal(ui.link(collection).activate(), true);
  const [dialog] = ui.dialogs;
  ui.forms.pop();
  ui.form('dirty');
  ui.flushChanges();
  dialog.leave.click();
  assert.equal(ui.dialogs.length, 0);
  assert.deepEqual(ui.visits, []);
});

test('other paths, fragments, queries, downloads and alternate windows keep native behavior', () => {
  const ui = setup();
  ui.form('dirty');
  for (const href of [
    '#editor', collection + '#', collection + '#results', collection + '?', collection + '?page=2',
    '/owner/collection/2', '/owner/collection/', '/owner/./collection', '/ownerish', '/owner/new',
    '/owner/saved-flights', '/owner/flights/demo/sheet', '/owner/sets/page/2', '/owner/infinity/page/2',
    'https://example.test/owner', '//example.test/owner/collection', 'http://127.0.0.1:9999/owner',
  ]) assert.equal(ui.link(href).activate(), false, href);
  assert.equal(ui.link(collection, {download: ''}).activate(), false);
  for (const target of ['_blank', '_parent', '_top', 'another-window']) {
    assert.equal(ui.link(collection, {target}).activate(), false, target);
  }
  ui.baseTarget('_blank');
  assert.equal(ui.link(collection).activate(), false);
  assert.equal(ui.link(collection, {target: '_self'}, 'https://example.test/owner/collection').activate(), false);
  assert.equal(ui.dialogs.length, 0);
});

test('modified, prevented and non-primary clicks are not taken over', () => {
  const ui = setup();
  ui.form('dirty');
  const opener = ui.link(collection);
  for (const key of ['altKey', 'ctrlKey', 'metaKey', 'shiftKey']) {
    assert.equal(opener.activate({[key]: true}), false, key);
  }
  for (const button of [1, 2]) assert.equal(opener.activate({button}), false);
  assert.equal(opener.activate({prevented: true}), true);
  assert.equal(ui.activate({closest: () => null}), false);
  assert.equal(ui.dialogs.length, 0);
});

test('native desktop guards modified primary and middle activations without changing browser behavior', () => {
  const activations = [
    ...['altKey', 'ctrlKey', 'metaKey', 'shiftKey'].map(key => ({[key]: true})),
    {button: 1}, {type: 'auxclick', button: 1},
  ];
  for (const activation of activations) {
    const browser = setup();
    browser.form('dirty');
    assert.equal(browser.link(collection).activate(activation), false);
    assert.equal(browser.dialogs.length, 0);

    const native = setup(() => {}, true);
    const opener = native.link(collection);
    assert.equal(opener.activate(activation), false, 'no prompt without a draft');
    const form = native.form('dirty');
    assert.equal(opener.activate(activation), true);
    assert.equal(native.dialogs.length, 1);
    assert.deepEqual(native.visits, []);
    native.dialogs[0].keep.click();
    assert.equal(native.document.activeElement, opener.link);
    assert.equal(form.dataset.draftState, 'dirty');
    assert.equal(opener.activate(activation), true);
    native.dialogs[0].leave.click();
    assert.deepEqual(native.visits, [origin + collection]);
  }
});

test('native middle-click departure marks a pending save before navigation', () => {
  let atAssign;
  const ui = setup(() => { atAssign = form.dataset.leaveRequested; }, true);
  const form = ui.form('saving');
  const opener = ui.link(settings);
  assert.equal(opener.activate({type: 'auxclick', button: 1}), true);
  assert.equal(opener.activate({button: 1}), true);
  assert.equal(ui.dialogs.length, 1);
  assert.match(ui.dialogs[0].message.textContent, /may .*have succeeded/i);
  ui.dialogs[0].leave.click();
  assert.equal(atAssign, 'true');
  assert.deepEqual(ui.visits, [origin + settings]);
});

test('native alternate activation preserves exclusions and pagehide cleanup', () => {
  const ui = setup(() => {}, true);
  const form = ui.form('saving');
  for (const activation of [{ctrlKey: true}, {button: 1}, {type: 'auxclick', button: 1}]) {
    assert.equal(ui.link('/owner/new').activate(activation), false);
    assert.equal(ui.link(collection, {target: '_blank'}).activate(activation), false);
    assert.equal(ui.link(collection, {download: ''}).activate(activation), false);
    assert.equal(ui.link(collection).activate({...activation, prevented: true}), true);
  }
  for (const type of ['click', 'auxclick']) {
    assert.equal(ui.link(collection).activate({type, button: 2}), false);
  }
  assert.equal(ui.dialogs.length, 0);
  const opener = ui.link(collection);
  assert.equal(opener.activate({type: 'auxclick', button: 1}), true);
  const [dialog] = ui.dialogs;
  form.dataset.draftState = 'uncertain';
  dialog.leave.click();
  assert.deepEqual(ui.visits, []);
  assert.equal(opener.activate({ctrlKey: true}), true);
  const [next] = ui.dialogs;
  ui.pagehide();
  next.leave.click();
  assert.deepEqual(ui.visits, []);
  assert.equal(opener.activate({type: 'auxclick', button: 1}), false);
});

test('without the dialog shell the guard does not trap navigation', () => {
  const ui = setup();
  ui.noTemplate();
  ui.form('dirty');
  assert.equal(ui.link(collection).activate(), false);
  assert.equal(ui.dialogs.length, 0);
});

test('pagehide cleans up the modal and makes its old actions inert without refocusing', () => {
  const ui = setup();
  ui.form('dirty');
  const opener = ui.link(collection);
  assert.equal(opener.activate(), true);
  const [dialog] = ui.dialogs;
  ui.pagehide();
  dialog.keep.click();
  dialog.leave.click();
  assert.equal(ui.dialogs.length, 0);
  assert.equal(ui.observers.size, 0);
  assert.notEqual(ui.document.activeElement, opener.link);
  assert.deepEqual(ui.visits, []);
  assert.equal(opener.activate(), false);
});
