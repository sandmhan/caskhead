// Run with node --test tests/owner-filters.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');
const { test } = require('node:test');
const { createContext, runInContext } = require('node:vm');

const source = (name) => readFileSync(resolve(__dirname, '../src/web/owner', name), 'utf8');
const script = source('filters.js');
const history = readFileSync(resolve(__dirname, '../src/web/history.js'), 'utf8');
const origin = 'http://localhost:8080';
const csrf = 'a'.repeat(64);
const appliedTag = 'Oak\nRye';
const exactBottleId = '00112233445546778899aabbccddeeff';
const bottleIdHint = 'filter-bottle-id-hint';
const nativeRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
const settle = () => new Promise(setImmediate);
const multilineFilters = [
  ['search', 'Search name or brand', 'North\nDistillery'],
  ['kind', 'Type', '\nMalt\nWhisky'],
  ['location', 'Location', 'Cellar\nShelf A\n'],
];

function setup({ rendered = {}, restored = {}, nativeDesktop = false, nativeFilesUnavailable = false } = {}) {
  let pageFocused = true;
  const rootAttributes = new Set();
  if (nativeDesktop) rootAttributes.add('data-native-desktop');
  if (nativeFilesUnavailable) rootAttributes.add('data-native-files-unavailable');
  const document = Object.assign(new EventTarget(), {
    activeElement: null, hasFocus: () => pageFocused, visibilityState: 'visible',
    documentElement: {
      clientHeight: 682, hasAttribute: (name) => rootAttributes.has(name),
      dataset: nativeDesktop ? {nativeRecovery} : {},
    },
  });
  const frames = [];
  const scrolls = [];
  const focuses = [];
  let scrollTop = 0;
  function bounds() {
    const top = this.top - scrollTop;
    return {top, bottom: top + this.height, height: this.height};
  }
  function fire(target, type, props) {
    const event = new Event(type, {cancelable: true});
    for (const [name, value] of Object.entries(props ?? {})) {
      Object.defineProperty(event, name, {value});
    }
    target.dispatchEvent(event);
    return event;
  }
  class Element extends EventTarget {
    attributes = new Map();
    children = [];
    parentElement = null;
    #text = '';
    disabled = false;
    get textContent() { return this.#text + this.children.map(child => child.textContent).join(''); }
    set textContent(text) {
      this.replaceChildren();
      this.#text = text;
    }
    querySelector(selector) {
      if (selector !== 'a[href="/owner/collection"]') throw new Error(`Unexpected selector: ${selector}`);
      return this.children.find(child => child.localName === 'a' && child.href === '/owner/collection') ?? null;
    }
    get hidden() { return this.hasAttribute('hidden'); }
    set hidden(value) {
      if (value) this.setAttribute('hidden', '');
      else this.removeAttribute('hidden');
    }
    setAttribute(name, value) { this.attributes.set(name, value); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    hasAttribute(name) { return this.attributes.has(name); }
    removeAttribute(name) { this.attributes.delete(name); }
    get isConnected() { return this === document.body || this.parentElement?.isConnected === true; }
    get nextElementSibling() {
      const siblings = this.parentElement?.children;
      return siblings?.[siblings.indexOf(this) + 1] ?? null;
    }
    get previousElementSibling() {
      const siblings = this.parentElement?.children;
      return siblings?.[siblings.indexOf(this) - 1] ?? null;
    }
    remove() {
      const siblings = this.parentElement?.children;
      if (!siblings) return;
      siblings.splice(siblings.indexOf(this), 1);
      this.parentElement = null;
    }
    append(...children) {
      for (const child of children) {
        child.remove();
        this.children.push(child);
        child.parentElement = this;
      }
    }
    after(child) {
      const parent = this.parentElement;
      if (!parent || child === this) return;
      child.remove();
      parent.children.splice(parent.children.indexOf(this) + 1, 0, child);
      child.parentElement = parent;
    }
    replaceChildren(...children) {
      for (const child of this.children) child.parentElement = null;
      this.children = [];
      this.#text = '';
      this.append(...children);
    }
    focus() {
      if (this.closest?.('details')?.open === false) return;
      focuses.push(this);
      if (document.activeElement === this) return;
      document.activeElement = this;
      fire(document, 'focusin', {target: this});
    }
    fire(type, props) { return fire(this, type, props); }
  }
  const element = (props) => Object.assign(new Element(), props);
  const input = (name, value, props) => element({localName: 'input', name, value, defaultValue: value, ...props});
  const textarea = (name, label, maxBytes, fallback = '') => input(name, rendered[name] ?? fallback, {
    localName: 'textarea', id: `filter-${name}`, dataset: {maxBytes}, labels: [{textContent: label}],
    top: 100, height: 64, getBoundingClientRect: bounds, closest: () => null,
  });
  const tag = textarea('tag', 'Tag', '64', appliedTag);
  const bottleId = textarea('bottle_id', 'Bottle ID', '32');
  bottleId.id = 'filter-bottle-id';
  bottleId.setAttribute('aria-describedby', bottleIdHint);
  const textareas = [...multilineFilters.map(([name, label]) => textarea(name, label, '512')), tag, bottleId];
  const [search, ...advancedFields] = textareas;
  const advanced = element({localName: 'details', open: true});
  for (const field of advancedFields) {
    field.closest = selector => selector === 'details' ? advanced : null;
  }
  for (const field of textareas) {
    if (Object.hasOwn(restored, field.name)) field.value = restored[field.name];
  }
  const status = element({localName: 'select', name: 'status', options: [
    {value: '', defaultSelected: false}, {value: 'sealed', defaultSelected: true},
  ], selectedIndex: 1});
  Object.defineProperty(status, 'selectedOptions', {get: () => [status.options[status.selectedIndex]]});
  const newest = input('sort', 'newest', {type: 'radio', checked: true, defaultChecked: true});
  const byName = input('sort', 'name', {type: 'radio', checked: false, defaultChecked: false});
  const archived = input('archived', 'on', {type: 'checkbox', checked: true, defaultChecked: true});
  const csrfInput = input('csrf', csrf);
  const inputs = [csrfInput, ...textareas, status, newest, byName, archived];
  const fields = element({localName: 'fieldset'});
  const alert = element({id: 'filter-error', tabIndex: -1, getBoundingClientRect() {
    // Model an inline warning whose layout follows the previous textarea.
    const top = this.previousElementSibling.getBoundingClientRect().bottom + 8;
    return {top, bottom: top + 64, height: 64};
  }});
  alert.setAttribute('role', 'alert');
  const progress = element({id: 'filter-progress', tabIndex: -1});
  progress.setAttribute('role', 'status');
  const filters = element({
    action: `${origin}/owner/filters`,
    elements: {namedItem: (name) => inputs.find((input) => input.name === name)},
    querySelector: (selector) => ({
      '#filter-error': alert,
      '#filter-progress': progress,
      'details': advanced,
      fieldset: fields,
      '[aria-invalid="true"]': inputs.find((input) => input.getAttribute('aria-invalid') === 'true'),
    })[selector] ?? null,
    querySelectorAll: (selector) => inputs.filter((input) => selector.split(/,\s*/).some((part) => {
      const [, localName, maxBytes] = /^([a-z]+)(\[data-max-bytes\])?$/.exec(part);
      return localName === input.localName && (!maxBytes || input.dataset?.maxBytes !== undefined);
    })),
  });
  // The renderer puts each textarea in its own wrapper inside the fieldset.
  for (const field of textareas) {
    const wrapper = element({localName: 'div'});
    wrapper.append(field);
    (field === search ? fields : advanced).append(wrapper);
  }
  advanced.append(status, newest, byName, archived);
  fields.append(advanced);
  filters.append(csrfInput, fields, progress, alert);
  const raw = element({checked: false});
  const download = element({textContent: 'Download CSV'});
  const result = element({id: 'csv-result', tabIndex: -1, top: 640, height: 24, getBoundingClientRect: bounds});
  result.setAttribute('aria-live', 'polite');
  const csv = element({
    dataset: {filterVersion: '17'},
    querySelector: (selector) => ({'#csv-raw': raw, '#csv-download': download, '#csv-result': result})[selector],
  });
  const reload = element({id: 'filter-reload', hidden: true});
  const print = element({localName: 'a', href: '/owner/print/17', textContent: 'Print catalog'});
  const main = element();
  const shortcuts = Object.fromEntries(['results', 'pages'].map(id => {
    const link = element({localName: 'a', href: `#${id}`}), target = element({id, tabIndex: -1});
    target.scrollIntoView = ({block}) => { target.revealed = block; };
    main.append(link, target);
    return [id, {link, target}];
  }));
  main.append(filters);
  main.append(print);
  main.append(csv);
  main.append(reload);
  document.body = element();
  document.body.append(main);
  csv.append(raw, download, result);
  document.querySelector = (selector) => {
    if (selector === 'dialog' || selector === 'dialog[open]') {
      return document.body.children.find((node) => node.localName === 'dialog' && (selector === 'dialog' || node.open)) ?? null;
    }
    const node = ({form: filters, '#csv': csv, '#filter-reload': reload,
      '#results': shortcuts.results.target, '#pages': shortcuts.pages.target,
      '.cellar-skip[href="#results"]': shortcuts.results.link, '.cellar-skip[href="#pages"]': shortcuts.pages.link,
    })[selector];
    return node?.isConnected ? node : null;
  };
  const clicks = [];
  document.createElement = (name) => {
    const node = element({localName: name});
    if (name === 'a') node.click = () => clicks.push({filename: node.download, url: node.href});
    return node;
  };

  const requests = [];
  const navigations = [];
  const files = [];
  const revoked = [];
  const timeouts = [];
  const window = element({scrollBy(options) {
    scrolls.push({...options});
    scrollTop += options.top;
  }});
  const context = createContext({
    document, window, TextEncoder,
    getComputedStyle: () => ({outlineStyle: 'solid', outlineWidth: '3px', outlineOffset: '4px'}),
    requestAnimationFrame: (callback) => frames.push(callback),
    URL: {
      createObjectURL(file) {
        files.push(file);
        return `blob:${origin}/${files.length}`;
      },
      revokeObjectURL: (url) => revoked.push(url),
    },
    // Record timers without running them; these tests drive cleanup by replacing a file or leaving the page.
    setTimeout: (_callback, delay) => timeouts.push(delay),
    clearTimeout() {},
    location: {origin, assign: (url) => navigations.push(url)},
    FormData: function (form) {
      assert.equal(form, filters);
      return inputs.filter((input) => !['checkbox', 'radio'].includes(input.type) || input.checked)
        .map((input) => [input.name, input.selectedOptions?.[0]?.value ?? (
          // Exercise browsers that normalize textarea line endings in FormData.
          input.localName === 'textarea' ? input.value.replaceAll('\n', '\r\n') : input.value
        )]);
    },
    fetch: (url, options) => new Promise((reply, reject) => requests.push({url, options, reply, reject})),
  });
  runInContext(history, context, {filename: 'history.js'});
  runInContext(script, context, {filename: 'filters.js'});

  function edit(input, value) {
    input.value = value;
    filters.fire('input', {target: input});
  }
  return {
    document, window, filters, reload, tag, status, archived, fields, advanced, alert, progress, csv, raw, download, result, print,
    requests, navigations, files, clicks, revoked, timeouts, scrolls, focuses, shortcuts,
    field(name) { return filters.elements.namedItem(name); },
    tab(shiftKey = false) { fire(document, 'keydown', {key: 'Tab', shiftKey}); },
    tabTo(target, shiftKey = false) {
      this.tab(shiftKey);
      target.focus();
    },
    pointerDown() { fire(document, 'pointerdown'); },
    nativeScrollTo(top) { scrollTop = top; },
    blurPage() { pageFocused = false; window.fire('blur'); },
    paint() { for (const frame of frames.splice(0)) frame(); },
    openEditor() {
      const input = element({localName: 'input'});
      main.replaceChildren();
      main.append(input);
      input.focus();
      return input;
    },
    openDialog() {
      const dialog = element({localName: 'dialog', open: true});
      const close = element({localName: 'button'});
      dialog.append(close);
      document.body.append(dialog);
      close.focus();
      return close;
    },
    sortByName(on) { byName.checked = on; newest.checked = !on; },
    apply(name = '') {
      const event = filters.fire('submit', {submitter: {name}});
      assert.equal(event.defaultPrevented, true, 'do not fall back to native form submission');
    },
    editSearch(value) { edit(search, value); },
    editTag(value) { edit(tag, value); },
    editFilter(name, value) { edit(filters.elements.namedItem(name), value); },
  };
}

test('collection shortcuts focus and reveal their target without navigating or applying filters', () => {
  const ui = setup();
  for (const {link, target} of Object.values(ui.shortcuts)) {
    link.focus();
    assert.equal(link.fire('click', {ctrlKey: true}).defaultPrevented, false);
    assert.equal(ui.document.activeElement, link);
    assert.equal(link.fire('click').defaultPrevented, true);
    assert.equal(ui.document.activeElement, target);
    assert.equal(target.revealed, 'start');
  }
  assert.deepEqual(ui.requests, []);
  assert.deepEqual(ui.navigations, []);
});

function assertPost(request, payload) {
  assert.equal(request.url, `${origin}/owner/filters`);
  assert.equal(request.options.method, 'POST');
  assert.equal(request.options.mode, 'same-origin');
  assert.equal(request.options.redirect, 'manual');
  assert.equal(request.options.referrer, `${origin}/`);
  assert.equal(request.options.referrerPolicy, 'same-origin');
  assert.equal(request.options.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(request.options.body), payload.clear ? payload : {bottle_id: '', ...payload});
}

function assertCleared({tag, alert}, field = tag) {
  assert.equal(field.getAttribute('aria-invalid'), null);
  assert.equal(field.getAttribute('aria-describedby'), null);
  assert.equal(alert.children.length, 0);
  assert.equal(alert.textContent, '');
}

function assertReloadLink(ui, feedback) {
  assert.equal(feedback.children.length, 1, 'one action beside the feedback');
  const [link] = feedback.children;
  assert.equal(link.localName, 'a');
  assert.equal(link.href, '/owner/collection');
  assert.equal(link.textContent, 'Reload collection');
  assert.equal(link.isConnected, true);
  const count = ui.requests.length;
  ui.tabTo(link);
  assert.equal(ui.document.activeElement, link);
  assert.equal(link.fire('click').defaultPrevented, false, 'leave the GET to normal link navigation');
  assert.equal(ui.requests.length, count, 'the link must not replay the operation');
  assert.deepEqual(ui.navigations, [], 'no scripted navigation');
}

function assertCsvBlocked(ui, expectedRequests = 0) {
  ui.download.focus();
  ui.download.fire('click');
  assert.equal(ui.requests.length, expectedRequests);
  assert.match(ui.result.textContent, /apply filters.*reload/i);
  assert.equal(ui.document.activeElement, ui.result);
}

test('collection renders the filter script and accessible targets used by its handlers', () => {
  const form = source('filters.rs').match(/<form\b[^>]+action="\/owner\/filters"[\s\S]*?<\/form>/)?.[0];
  const collection = source('collection.rs');
  assert.match(collection, /<script src="\/owner\/history\.js"><\/script>[\s\S]*<script defer src="\/owner\/filters\.js"><\/script>/);
  assert.ok(form, 'collection has a private filter form');
  const tag = form.match(/<label for="filter-tag">Tag<\/label>\s*(<textarea\b[^>]*>)[^<]*<\/textarea>/);
  assert.ok(tag, 'Tag labels a textarea');
  assert.match(tag[1], /\sid="filter-tag"(?=[\s>])/);
  assert.match(tag[1], /\sname="tag"(?=[\s>])/);
  assert.match(tag[1], /\sdata-max-bytes="64"(?=[\s>])/);
  assert.doesNotMatch(tag[1], /\bmaxlength\b/i);
  assert.equal(form.match(/<textarea\b/g).length, 5);
  const advanced = form.match(/<summary>Advanced filters<\/summary>([\s\S]*?)<\/details>/)?.[1];
  const bottleId = advanced?.match(/<label for="filter-bottle-id">Bottle ID<\/label>\s*<div id="filter-bottle-id-hint">[^<]*32 lowercase hex digits[^<]*<\/div>\s*(<textarea id="filter-bottle-id" name="bottle_id"[^>]*>)/);
  assert.ok(bottleId, 'Advanced filters labels and explains the exact ID field');
  assert.match(bottleId[1], /\sdata-max-bytes="32"(?=[\s>])/);
  assert.match(bottleId[1], /\saria-describedby="filter-bottle-id-hint"(?=[\s>])/);
  assert.doesNotMatch(bottleId[1], /\bmaxlength\b/i);
  for (const [name, label] of multilineFilters) {
    const field = form.match(new RegExp(`<label for="filter-${name}">${label}</label>\\s*(<textarea id="filter-${name}" name="${name}"[^>]*>)[^<]*</textarea>`));
    assert.ok(field, `${label} labels a textarea`);
    assert.match(field[1], /\sdata-max-bytes="512"(?=[\s>])/);
    assert.doesNotMatch(field[1], /\bmaxlength\b/i);
  }
  const controls = form.slice(0, form.lastIndexOf('</fieldset>'));
  const feedback = form.slice(controls.length);
  assert.match(controls, /<button\b[^>]*name="clear"[^>]*formnovalidate/);
  for (const [id, role] of [['filter-progress', 'status'], ['filter-error', 'alert']]) {
    assert.match(feedback, new RegExp(`<p id="${id}" role="${role}" tabindex="-1"></p>`));
    assert.equal(form.match(new RegExp(`id="${id}"`, 'g'))?.length, 1);
  }
  assert.match(collection, /<label[^>]*><input[^>]*id="csv-raw"[^>]*>[^<]*Never open raw CSV in a spreadsheet[^<]*<\/label>/);
  assert.match(collection, /<button\b[^>]*id="csv-download"/);
  assert.match(collection, /<p\b[^>]*id="csv-result"[^>]*aria-live="polite"[^>]*tabindex="-1"/);
  assert.match(collection, /<p id="filter-reload" role="status" hidden>[^<]*<a href="\/owner\/collection">Reload the collection<\/a>/);
});

test('invalid advanced drafts reopen before focus on Apply and on error link activation', () => {
  for (const name of ['kind', 'location', 'tag']) {
    const ui = setup();
    const field = ui.field(name);
    ui.advanced.open = false;
    field.value = ' ';
    const focused = [];
    const focus = field.focus.bind(field);
    field.focus = () => { focused.push(ui.advanced.open); focus(); };
    ui.apply();
    assert.deepEqual(focused, [true]);
    ui.advanced.open = false;
    ui.alert.children[0].fire('click');
    assert.deepEqual(focused, [true, true]);
    assert.equal(ui.requests.length, 0);
  }
  const ui = setup();
  ui.advanced.open = false;
  ui.field('search').value = ' ';
  ui.apply();
  assert.equal(ui.advanced.open, false);
});

test('exact Bottle ID rejects malformed drafts and preserves its hint when correcting', async () => {
  const ui = setup({nativeDesktop: true});
  const field = ui.field('bottle_id');
  ui.advanced.open = false;
  for (const invalid of [exactBottleId.slice(1), exactBottleId.toUpperCase(),
    `${exactBottleId}0`, ` ${exactBottleId}`, `${exactBottleId}\n`, 'x'.repeat(32),
    ` ${exactBottleId.slice(1)}`, `${exactBottleId.slice(1)}\n`,
    `${exactBottleId.slice(0, -1)}g`, `${exactBottleId.slice(0, -1)}０`]) {
    ui.editFilter('bottle_id', invalid);
    ui.apply();
    assert.equal(ui.requests.length, 0, `must not POST ${JSON.stringify(invalid)}`);
    assert.equal(field.value, invalid, 'do not normalize or truncate the draft');
    assert.equal(ui.advanced.open, true);
    assert.equal(ui.document.activeElement, field);
    assert.equal(field.getAttribute('aria-invalid'), 'true');
    assert.equal(field.getAttribute('aria-describedby'), `${bottleIdHint} ${ui.alert.id}`);
    assert.ok(!ui.alert.textContent.includes(invalid));
  }
  const [link] = ui.alert.children;
  assert.equal(link.href, '#filter-bottle-id');
  assert.match(link.textContent, /^Bottle ID:.*32 lowercase hexadecimal characters \(0–9 and a–f\)/);
  ui.advanced.open = false;
  ui.advanced.fire('toggle');
  assert.equal(ui.alert.previousElementSibling, ui.progress);
  assert.equal(link.fire('click').defaultPrevented, true);
  assert.equal(ui.advanced.open, true);
  assert.equal(ui.document.activeElement, field);
  ui.editFilter('bottle_id', exactBottleId);
  assert.equal(field.getAttribute('aria-invalid'), null);
  assert.equal(field.getAttribute('aria-describedby'), bottleIdHint);
  assert.equal(ui.alert.textContent, '');
  assert.equal(ui.requests.length, 0);
  assertCsvBlocked(ui);
  ui.apply();
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {csrf, search: '', kind: '', location: '', tag: appliedTag,
    bottle_id: exactBottleId, status: 'sealed', sort: 'newest', archived: true});
  ui.requests[0].reply({type: 'opaqueredirect'});
  await settle();
  assert.deepEqual(ui.navigations, ['/owner/collection']);
});

test('CSV blocks an unapplied Bottle ID and Clear sends only the reset', () => {
  const ui = setup({rendered: {bottle_id: exactBottleId}, restored: {bottle_id: ''}});
  assertCsvBlocked(ui);
  ui.editFilter('bottle_id', exactBottleId);
  ui.download.fire('click');
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.requests[0].url, '/owner/export.csv');
  assert.equal(ui.requests[0].options.headers['X-Caskhead-Filters'], '17');
  const fresh = setup({restored: {bottle_id: 'invalid'}});
  fresh.apply();
  fresh.apply('clear');
  assert.equal(fresh.field('bottle_id').getAttribute('aria-describedby'), bottleIdHint);
  assert.equal(fresh.requests.length, 1);
  assertPost(fresh.requests[0], {csrf, clear: true});
});

test('Apply filters posts exact Tag LF even if FormData normalizes newlines', async () => {
  const ui = setup({rendered: {tag: ''}});
  ui.editTag('Oak\nRye');
  assert.equal(ui.requests.length, 0);
  ui.apply();
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {
    csrf, search: '', kind: '', location: '', tag: 'Oak\nRye',
    status: 'sealed', sort: 'newest', archived: true,
  });
  ui.requests[0].reply({type: 'opaqueredirect'});
  await settle();
  assert.deepEqual(ui.navigations, ['/owner/collection']);
});

for (const [name, value] of [
  ['a 66-byte tag with only 33 characters', 'é'.repeat(33)],
  ['a whitespace-only multiline tag', ' \n\u00a0\u0085'],
  ['a 65-character ASCII tag', 'x'.repeat(65)],
]) {
  test(`${name} stops before POST and links the alert to the focused tag`, () => {
    const ui = setup();
    ui.editTag(value);
    ui.apply();
    assert.equal(ui.requests.length, 0);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.document.activeElement, ui.tag);
    assert.equal(ui.tag.getAttribute('aria-invalid'), 'true');
    assert.equal(ui.tag.getAttribute('aria-describedby'), ui.alert.id);
    assert.equal(ui.alert.children.length, 1);
    const [link] = ui.alert.children;
    assert.equal(link.localName, 'a');
    assert.equal(link.href, '#filter-tag');
    assert.match(link.textContent, /Tag:.*64 UTF-8 bytes.*leave blank.*spaces alone/i);
    link.focus();
    assert.equal(link.fire('click').defaultPrevented, true, 'keep the fragment out of the URL');
    assert.equal(ui.document.activeElement, ui.tag);
  });
}

for (const [name, label] of [...multilineFilters, ['tag', 'Tag']]) {
  test(`${label} blocks an embedded NUL before POST and links its correction to the focused field`, () => {
    const ui = setup({restored: {[name]: ' Oak\u0000\nRye '}});
    const field = ui.field(name);
    selectRaw(ui);
    ui.apply();
    assert.equal(ui.requests.length, 0, 'do not POST a filter containing NUL');
    assertRawReset(ui);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.document.activeElement, field);
    assert.equal(field.value, ' Oak\u0000\nRye ', 'do not silently remove the null character');
    assert.equal(field.getAttribute('aria-invalid'), 'true');
    assert.equal(field.getAttribute('aria-describedby'), ui.alert.id);
    assert.equal(ui.alert.children.length, 1);
    const [link] = ui.alert.children;
    assert.equal(link.localName, 'a');
    assert.equal(link.href, `#filter-${name}`);
    assert.ok(link.textContent.startsWith(`${label}:`));
    assert.match(link.textContent, /remove the null character or retype/i);
    link.focus();
    assert.equal(link.fire('click').defaultPrevented, true, 'keep the fragment out of the URL');
    assert.equal(ui.document.activeElement, field);

    const corrected = ' Oak\nRye ';
    ui.editFilter(name, corrected);
    assertCleared(ui, field);
    assert.equal(ui.document.activeElement, field);
    assert.equal(ui.requests.length, 0, 'editing does not apply filters');
    ui.apply();
    assert.equal(ui.requests.length, 1);
    assertPost(ui.requests[0], {
      csrf, search: '', kind: '', location: '', tag: appliedTag,
      status: 'sealed', sort: 'newest', archived: true, [name]: corrected,
    });
  });
}

for (const [name, label, malformed] of [
  ['search', 'Search name or brand', 'Oak\uD800'],
  ['kind', 'Type', '\uDC00Malt'],
  ['location', 'Location', 'Shelf\uD800\uD83E\uDD43'],
  ['tag', 'Tag', '\uD83E\uDD43\uDFFF'],
]) {
  test(`${label} blocks a lone surrogate before POST and links retyping to the focused field`, () => {
    const ui = setup({restored: {[name]: malformed}});
    const field = ui.field(name);
    selectRaw(ui);
    ui.apply();
    assert.equal(ui.requests.length, 0, 'do not POST a filter containing a lone surrogate');
    assertRawReset(ui);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.document.activeElement, field);
    assert.equal(field.value, malformed, 'do not silently replace the malformed character');
    assert.equal(field.getAttribute('aria-invalid'), 'true');
    assert.equal(field.getAttribute('aria-describedby'), ui.alert.id);
    assert.equal(ui.alert.children.length, 1);
    const [link] = ui.alert.children;
    assert.equal(link.localName, 'a');
    assert.equal(link.href, `#filter-${name}`);
    assert.ok(link.textContent.startsWith(`${label}:`));
    assert.match(link.textContent, /retype the filter/i);
    link.focus();
    assert.equal(link.fire('click').defaultPrevented, true, 'keep the fragment out of the URL');
    assert.equal(ui.document.activeElement, field);

    ui.editFilter(name, 'Rye\uD800\uD800');
    assert.deepEqual(ui.alert.children, [link], 'keep the correction linked during an invalid edit');
    assert.equal(field.getAttribute('aria-invalid'), 'true');
    assert.equal(field.getAttribute('aria-describedby'), ui.alert.id);
    const corrected = ' Oak\n\uD83E\uDD43\uFFFD Rye ';
    ui.editFilter(name, corrected);
    assertCleared(ui, field);
    assert.equal(ui.document.activeElement, field);
    assert.equal(ui.requests.length, 0, 'editing does not apply filters');
    ui.apply();
    assert.equal(ui.requests.length, 1);
    assertPost(ui.requests[0], {
      csrf, search: '', kind: '', location: '', tag: appliedTag,
      status: 'sealed', sort: 'newest', archived: true, [name]: corrected,
    });
  });
}

test('a linked filter error updates when the draft changes between space/byte and NUL errors', () => {
  const ui = setup();
  ui.editTag(' ');
  ui.apply();
  const [link] = ui.alert.children;
  assert.match(link.textContent, /spaces alone are not valid/i);

  const overLimit = 'é'.repeat(33);
  ui.editTag(overLimit + '\u0000');
  assert.match(link.textContent, /remove the null character or retype/i);
  ui.editSearch('Rye');
  assert.match(link.textContent, /remove the null character or retype/i, 'unrelated edits keep the error');
  ui.editTag(overLimit);
  assert.match(link.textContent, /64 UTF-8 bytes.*spaces alone are not valid/i);
  assert.deepEqual(ui.alert.children, [link], 'update the same error link');
  assert.equal(ui.tag.getAttribute('aria-invalid'), 'true');
  assert.equal(ui.tag.getAttribute('aria-describedby'), ui.alert.id);
  assert.equal(ui.document.activeElement, ui.tag);
  assert.equal(ui.requests.length, 0);
  ui.editTag('');
  assertCleared(ui);
});

for (const [name, character] of [['NUL', '\u0000'], ['lone surrogate', '\uDBFF']]) {
  test(`Clear filters bypasses a ${name} error, resets raw consent and posts only the reset`, () => {
    const ui = setup({restored: {search: `Sample${character}Rye`}});
    ui.apply();
    const search = ui.field('search');
    assert.equal(ui.requests.length, 0, `do not POST a filter containing a ${name}`);
    assert.equal(search.getAttribute('aria-invalid'), 'true');

    selectRaw(ui);
    ui.apply('clear');
    assertRawReset(ui);
    assertCleared(ui, search);
    assert.equal(ui.requests.length, 1);
    assertPost(ui.requests[0], {csrf, clear: true});
  });
}

test('Tab and Shift+Tab reveal the clipped filter and its outline after native focus scroll', () => {
  const ui = setup();
  const location = ui.field('location');
  location.top = 749;
  ui.field('kind').focus();
  ui.tabTo(location);
  // Model WebKit settling with the field's bottom at 713 in a 682px viewport.
  ui.nativeScrollTo(100);
  assert.deepEqual(ui.scrolls, [], 'leave the native focus scroll to finish first');
  ui.paint();
  assert.deepEqual(ui.scrolls, [{top: 38, behavior: 'instant'}]);
  assert.equal(location.getBoundingClientRect().bottom + 7, 682);
  assert.equal(ui.document.activeElement, location);

  ui.tag.top = 825;
  ui.status.focus();
  ui.tabTo(ui.tag, true);
  ui.nativeScrollTo(822); // The field is visible, but its top outline is clipped.
  assert.equal(ui.tag.getBoundingClientRect().top, 3);
  ui.paint();
  assert.deepEqual(ui.scrolls, [{top: 38, behavior: 'instant'}, {top: -4, behavior: 'instant'}]);
  assert.equal(ui.tag.getBoundingClientRect().top - 7, 0);
  assert.equal(ui.document.activeElement, ui.tag);
});

test('WebKitGTK reports Shift+Tab as Unidentified with physical code Tab', () => {
  const ui = setup();
  const search = ui.field('search');
  search.top = 93;
  ui.field('kind').focus();
  ui.document.dispatchEvent(Object.assign(new Event('keydown'), {
    key: 'Unidentified', code: 'Tab', shiftKey: true,
  }));
  search.focus();
  ui.nativeScrollTo(100);
  ui.paint();
  assert.deepEqual(ui.scrolls, [{top: -14, behavior: 'instant'}]);
  assert.equal(search.getBoundingClientRect().top, 7);
  assert.equal(ui.document.activeElement, search);
});

test('modified or canceled Tab does not correct programmatic filter focus', () => {
  const ui = setup();
  ui.tag.top = 649;
  for (const modifier of ['ctrlKey', 'altKey', 'metaKey', null]) {
    ui.status.focus();
    const keydown = Object.assign(new Event('keydown', {cancelable: true}), {key: 'Tab'});
    if (modifier) keydown[modifier] = true;
    // A later key handler can move focus itself and prevent the native Tab.
    ui.document.addEventListener('keydown', event => {
      if (!modifier) event.preventDefault();
      ui.tag.focus();
    }, {once: true});
    ui.document.dispatchEvent(keydown);
    ui.paint();
    assert.equal(ui.document.activeElement, ui.tag);
    assert.deepEqual(ui.scrolls, [], modifier ?? 'canceled Tab');
  }
});

test('invalid submission and following the error link reveal Tag without moving focus again', () => {
  const ui = setup();
  ui.tag.top = 649;
  ui.editTag('x'.repeat(65));
  ui.apply();
  assert.equal(ui.document.activeElement, ui.tag);
  ui.paint();
  assert.deepEqual(ui.scrolls, [{top: 104, behavior: 'instant'}]);
  assert.equal(ui.alert.getBoundingClientRect().bottom + 1, ui.document.documentElement.clientHeight,
    'leave a pixel for fractional scrolling at 200% zoom');

  const [link] = ui.alert.children;
  link.focus();
  ui.pointerDown();
  assert.equal(link.fire('click').defaultPrevented, true);
  assert.equal(ui.document.activeElement, ui.tag);
  ui.nativeScrollTo(677); // Following the link can also leave the top clipped.
  ui.paint();
  assert.deepEqual(ui.scrolls, [{top: 104, behavior: 'instant'}, {top: -36, behavior: 'instant'}]);
  assert.equal(ui.document.activeElement, ui.tag);
  assert.equal(ui.requests.length, 0);

  ui.apply(); // Revalidation with the field already in view should not scroll.
  ui.paint();
  assert.equal(ui.scrolls.length, 2);
});

for (const [name, label] of [...multilineFilters, ['tag', 'Tag']]) {
  test(`${label} reveals its inline filter warning on Apply and on error-link activation`, () => {
    const ui = setup({restored: {[name]: ' \n\t'}});
    const field = ui.field(name);
    field.top = 600; // The textarea fits, but its warning starts out clipped.
    function assertVisibleWarning() {
      const {top, bottom} = field.getBoundingClientRect();
      assert.ok(top >= 7 && bottom <= 675, 'the field and its outline are visible');
      assert.ok(ui.alert.getBoundingClientRect().bottom <= 682, 'the whole inline warning is visible');
    }
    assert.ok(ui.progress.nextElementSibling === ui.alert, 'the alert starts after progress');
    ui.apply();
    ui.paint();
    assert.ok(field.nextElementSibling === ui.alert, 'move the existing alert directly after the invalid field');
    assert.equal(field.getAttribute('aria-describedby'), ui.alert.id);
    assert.equal(ui.document.activeElement, field);
    assertVisibleWarning();
    assert.equal(ui.requests.length, 0, 'invalid submission must not POST');

    const [link] = ui.alert.children;
    assert.equal(link.href, `#filter-${name}`);
    ui.tabTo(link);
    ui.paint();
    assert.equal(link.fire('click').defaultPrevented, true, 'keep the fragment out of the URL');
    ui.nativeScrollTo(0); // Native focus restores the field, but not the warning.
    ui.paint();
    assert.equal(ui.document.activeElement, field);
    assertVisibleWarning();
    assert.equal(ui.requests.length, 0, 'following the link must not POST');

    const focusCount = ui.focuses.length;
    const scrollCount = ui.scrolls.length;
    field.top = 749; // A new outline correction would scroll if improperly queued by this edit.
    ui.editFilter(name, 'Oak\nRye');
    ui.paint();
    assertCleared(ui, field);
    assert.ok(ui.progress.nextElementSibling === ui.alert, 'return the cleared alert to its form-level position');
    assert.equal(ui.document.activeElement, field);
    assert.equal(ui.focuses.length, focusCount, 'do not refocus on correction');
    assert.equal(ui.scrolls.length, scrollCount, 'do not scroll on correction');
    assert.equal(ui.requests.length, 0, 'correction must not POST');
  });
}

test('a warning that just fits leaves room for the field outline, not a rounding margin', () => {
  const ui = setup({restored: {tag: ' '}});
  ui.tag.top = 50;
  ui.tag.height = 682 - 7 - 8 - 64;
  ui.apply();
  ui.paint();
  assert.equal(ui.tag.getBoundingClientRect().top, 7);
  assert.equal(ui.alert.getBoundingClientRect().bottom, 682);
});

test('an inline filter warning prioritizes the focused field when the pair cannot fit', () => {
  const ui = setup({restored: {tag: ' '}});
  ui.tag.top = 45;
  ui.tag.height = 640;
  ui.apply();
  ui.paint();
  assert.deepEqual(ui.scrolls, [{top: 10, behavior: 'instant'}], 'reveal the field and outline, not the warning');
  assert.equal(ui.document.activeElement, ui.tag);

  ui.tag.height = 676; // The field plus its outline now exceeds the viewport.
  const [link] = ui.alert.children;
  ui.tabTo(link);
  assert.equal(link.fire('click').defaultPrevented, true);
  ui.paint();
  assert.equal(ui.document.activeElement, ui.tag);
  assert.equal(ui.scrolls.length, 1, 'leave native focus scrolling alone for an oversized field');
  assert.equal(ui.requests.length, 0);
});

test('a pointer press before paint also cancels the pending warning reveal', () => {
  const ui = setup({restored: {tag: ' '}});
  ui.tag.top = 600; // Only the warning would require scrolling.
  ui.apply();
  ui.pointerDown();
  ui.paint();
  assert.equal(ui.document.activeElement, ui.tag);
  assert.ok(ui.tag.nextElementSibling === ui.alert);
  assert.deepEqual(ui.scrolls, []);
});

test('correcting an invalid filter before paint cancels its queued reveal', () => {
  const ui = setup({restored: {tag: ' '}});
  ui.tag.top = 649;
  ui.apply();
  ui.editTag('Oak');
  ui.paint();
  assertCleared(ui);
  assert.equal(ui.document.activeElement, ui.tag);
  assert.deepEqual(ui.scrolls, []);
  assert.equal(ui.requests.length, 0);
});

test('Clear filters restores the inline filter warning before a server rejection', async () => {
  const ui = setup({restored: {tag: 'x'.repeat(65)}});
  ui.apply();
  ui.paint();
  assert.ok(ui.tag.nextElementSibling === ui.alert, 'start with a warning inside the fieldset');
  assert.equal(ui.requests.length, 0);

  ui.apply('clear');
  assertCleared(ui);
  assert.ok(ui.progress.nextElementSibling === ui.alert, 'restore the alert outside the disabled fieldset while pending');
  assert.equal(ui.fields.disabled, true);
  assert.equal(ui.document.activeElement, ui.progress);
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {csrf, clear: true});

  ui.requests[0].reply(new Response(null, {status: 422}));
  await settle();
  assert.ok(ui.progress.nextElementSibling === ui.alert, 'report the server error after progress, not beside Tag');
  assert.match(ui.alert.textContent, /cannot apply filters/i);
  assert.equal(ui.document.activeElement, ui.alert);
  assert.equal(ui.requests.length, 1, 'do not retry the reset');
});

test('an invalid advanced draft reopens closed filters on Apply and from its correction link', () => {
  const ui = setup();
  ui.editTag('x'.repeat(65));
  ui.advanced.open = false;
  ui.apply();
  assert.equal(ui.advanced.open, true);
  assert.equal(ui.document.activeElement, ui.tag);
  assert.equal(ui.requests.length, 0);

  ui.advanced.open = false;
  ui.advanced.fire('toggle');
  assert.ok(ui.progress.nextElementSibling === ui.alert, 'the link remains available outside closed filters');
  const [link] = ui.alert.children;
  link.focus();
  assert.equal(link.fire('click').defaultPrevented, true);
  assert.equal(ui.advanced.open, true);
  assert.ok(ui.tag.nextElementSibling === ui.alert, 'return the same warning to the field');
  assert.equal(ui.document.activeElement, ui.tag);
  assert.equal(ui.requests.length, 0);
});

test('does not scroll for visible or oversized textareas or pointer focus', () => {
  const ui = setup();
  ui.tabTo(ui.field('search'));
  ui.paint();
  const location = ui.field('location');
  location.height = 676; // Even though its box fits, the box plus outline does not.
  location.top = 6;
  ui.tabTo(location);
  ui.paint();
  ui.tag.top = 649;
  ui.tab(); // No native focus move occurred; a later focus must not count as Tab.
  ui.paint();
  ui.tag.focus();
  ui.paint();
  assert.deepEqual(ui.scrolls, []);

  ui.status.focus();
  ui.tab();
  ui.pointerDown(); // Pointer focus can intervene before the Tab lands.
  ui.tag.focus();
  ui.paint();
  assert.deepEqual(ui.scrolls, []);
  assert.equal(ui.document.activeElement, ui.tag);
});

test('skips stale corrections when focus changes, the pointer intervenes, or the form is detached', () => {
  const ui = setup();
  ui.tag.top = 649;
  ui.tabTo(ui.tag);
  ui.status.focus();
  ui.tag.focus(); // Returning without a Tab must not revive the stale correction.
  ui.paint();
  assert.deepEqual(ui.scrolls, []);

  ui.status.focus();
  ui.tabTo(ui.tag);
  ui.pointerDown(); // Includes a pointer press on the already-focused textarea.
  ui.paint();
  assert.deepEqual(ui.scrolls, []);

  for (const [target, type] of [[ui.document, 'wheel'], [ui.window, 'blur']]) {
    ui.status.focus();
    ui.tabTo(ui.tag);
    target.dispatchEvent(new Event(type));
    ui.paint();
    assert.deepEqual(ui.scrolls, [], `don't scroll after ${type}`);
  }

  ui.editTag(' ');
  ui.apply();
  const editor = ui.openEditor();
  ui.paint();
  assert.equal(ui.document.activeElement, editor);
  assert.deepEqual(ui.scrolls, []);

  const leaving = setup();
  leaving.tag.top = 649;
  leaving.tabTo(leaving.tag);
  leaving.window.fire('pagehide', {persisted: true});
  leaving.paint();
  assert.deepEqual(leaving.scrolls, []);
});

test('tag error stays while invalid and clears at 64 UTF-8 bytes including LF', () => {
  const ui = setup();
  ui.editTag('é'.repeat(32) + '\nR');
  ui.apply();
  assert.equal(ui.requests.length, 0);
  assert.equal(ui.alert.children.length, 1);
  const [link] = ui.alert.children;
  ui.editTag('é'.repeat(31) + '\nRy');
  assert.equal(ui.tag.getAttribute('aria-invalid'), 'true');
  assert.equal(ui.tag.getAttribute('aria-describedby'), ui.alert.id);
  assert.equal(ui.alert.children[0], link, 'retain the alert link without announcing it again');
  const corrected = 'é'.repeat(31) + '\nR';
  ui.editTag(corrected);
  assertCleared(ui);
  assert.equal(ui.requests.length, 0, 'editing does not apply filters');
  ui.apply();
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {
    csrf, search: '', kind: '', location: '', tag: corrected,
    status: 'sealed', sort: 'newest', archived: true,
  });
});

test('a linked whitespace error survives edits elsewhere and clears for an empty tag', () => {
  const ui = setup();
  ui.editTag(' ');
  ui.apply();
  const [link] = ui.alert.children;
  ui.editSearch('Rye');
  ui.editTag('\u0085');
  assert.equal(ui.tag.getAttribute('aria-invalid'), 'true');
  assert.equal(ui.tag.getAttribute('aria-describedby'), ui.alert.id);
  assert.equal(ui.alert.children[0], link);
  ui.editTag('');
  assertCleared(ui);
  assert.equal(ui.requests.length, 0);
  ui.apply();
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {
    csrf, search: 'Rye', kind: '', location: '', tag: '',
    status: 'sealed', sort: 'newest', archived: true,
  });
});

test('Clear filters bypasses an invalid multiline draft and sends only the reset payload', async () => {
  const ui = setup();
  const invalidTag = 'x'.repeat(32) + '\n' + 'x'.repeat(32);
  ui.editTag(invalidTag);
  ui.apply();
  assert.equal(ui.requests.length, 0);
  assert.equal(ui.tag.getAttribute('aria-invalid'), 'true');
  assert.equal(ui.tag.value, invalidTag);
  assert.equal(ui.document.activeElement, ui.tag);
  assert.equal(ui.progress.textContent, '', 'local validation does not start progress');
  ui.apply('clear');
  assertCleared(ui);
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {csrf, clear: true});
  ui.requests[0].reply({type: 'opaqueredirect'});
  await settle();
  assert.deepEqual(ui.navigations, ['/owner/collection']);
  assert.equal(ui.reload.hidden, true);
});

test('Apply filters sends saved multiline values with LF rather than FormData CRLF', () => {
  const rendered = Object.fromEntries(multilineFilters.map(([name, , value]) => [name, value]));
  const ui = setup({rendered});
  ui.apply();
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {csrf, ...rendered, tag: appliedTag, status: 'sealed', sort: 'newest', archived: true});
});

for (const [name, label, value] of multilineFilters) {
  test(`${label} links its byte error and accepts exactly 512 UTF-8 bytes with LF`, () => {
    const ui = setup();
    const field = ui.filters.elements.namedItem(name);
    const boundary = 'é'.repeat(255) + '\nX';
    ui.editFilter(name, boundary + 'Y');
    ui.apply();
    assert.equal(ui.requests.length, 0);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.document.activeElement, field);
    assert.equal(field.getAttribute('aria-invalid'), 'true');
    assert.equal(field.getAttribute('aria-describedby'), ui.alert.id);
    assert.equal(ui.alert.children.length, 1);
    const [link] = ui.alert.children;
    assert.equal(link.href, `#filter-${name}`);
    assert.match(link.textContent, new RegExp(`^${label}:.*512 UTF-8 bytes`));
    link.focus();
    assert.equal(link.fire('click').defaultPrevented, true);
    assert.equal(ui.document.activeElement, field);

    ui.editFilter(name, ' \n\t');
    assert.equal(field.getAttribute('aria-invalid'), 'true');
    assert.equal(field.getAttribute('aria-describedby'), ui.alert.id);
    assert.equal(ui.alert.children[0], link);
    ui.editFilter(name, boundary);
    assertCleared(ui, field);
    assert.equal(ui.requests.length, 0, 'correction does not apply filters');
    ui.apply();
    assert.equal(ui.requests.length, 1);
    assertPost(ui.requests[0], {
      csrf, search: '', kind: '', location: '', tag: appliedTag, status: 'sealed', sort: 'newest', archived: true,
      [name]: boundary,
    });
  });

  test(`CSV blocks restored and edited ${label} drafts, but allows the rendered multiline value`, () => {
    const ui = setup({rendered: {[name]: value}, restored: {[name]: value.replaceAll('\n', '')}});
    assertCsvBlocked(ui);
    ui.editFilter(name, value + '\nDraft');
    assertCsvBlocked(ui);
    ui.editFilter(name, value);
    ui.download.fire('click');
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.requests[0].url, '/owner/export.csv');
    assert.equal(ui.requests[0].options.headers['X-Caskhead-Filters'], '17');
  });
}

test('Clear filters bypasses invalid multiline drafts and sends only the reset payload', async () => {
  const ui = setup({restored: {search: ' \n\t', kind: '\n' + 'x'.repeat(512), location: '\n' + 'é'.repeat(256)}});
  const search = ui.filters.elements.namedItem('search');
  ui.apply();
  assert.equal(ui.requests.length, 0);
  assert.equal(search.getAttribute('aria-invalid'), 'true');
  ui.apply('clear');
  assertCleared(ui, search);
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {csrf, clear: true});
  ui.requests[0].reply({type: 'opaqueredirect'});
  await settle();
  assert.deepEqual(ui.navigations, ['/owner/collection']);
});

const filterActions = [
  ['Apply', '', 'Applying filters…'],
  ['Clear', 'clear', 'Clearing filters…'],
];

for (const [action, submitter, pending] of filterActions) {
  test(`${action} filters focuses progress while pending and navigates once on success`, async () => {
    const ui = setup();
    ui.editSearch('Rye');
    ui.field('search').focus();
    const progressAtFocus = [];
    ui.document.addEventListener('focusin', ({target}) => {
      if (target === ui.progress) progressAtFocus.push([ui.progress.textContent, ui.fields.disabled]);
    });
    ui.apply(submitter);
    assert.equal(ui.requests.length, 1);
    assert.deepEqual(ui.navigations, [], 'wait for the POST response');
    assert.equal(ui.fields.disabled, true);
    assert.deepEqual(progressAtFocus, [[pending, false]], 'show and focus progress before disabling the controls');
    assert.equal(ui.document.activeElement, ui.progress);
    ui.apply(submitter ? '' : 'clear');
    assert.equal(ui.requests.length, 1, 'a pending request blocks another submission');
    assert.equal(ui.progress.textContent, pending);
    ui.requests[0].reply({type: 'opaqueredirect'});
    await settle();
    assert.deepEqual(ui.navigations, ['/owner/collection']);
    assert.equal(ui.reload.hidden, true);
  });
}

test('Apply filters navigates if the dialog was closed before the reply', async () => {
  const ui = setup();
  ui.apply();
  assert.equal(ui.requests.length, 1);
  ui.openDialog();
  // Native close clears open before the close handler removes the element.
  ui.document.querySelector('dialog[open]').open = false;
  ui.requests[0].reply({type: 'opaqueredirect'});
  await settle();
  assert.deepEqual(ui.navigations, ['/owner/collection']);
  assert.equal(ui.reload.hidden, true);
});

for (const [action, submitter, pending] of filterActions) {
  for (const transition of ['opening an editor', 'pagehide', 'opening a modal']) {
    test(`late ${action} success after ${transition} does not navigate or steal focus`, async () => {
      const ui = setup();
      assert.equal(ui.document.querySelector('#filter-reload').hidden, true);
      assert.equal(ui.document.querySelector('dialog[open]'), null);
      ui.apply(submitter);
      assert.equal(ui.requests.length, 1);
      assert.deepEqual(ui.navigations, [], 'the POST is still pending');
      assert.equal(ui.filters.isConnected, true);

      let focused;
      if (transition === 'opening an editor') {
        focused = ui.openEditor();
        assert.equal(ui.filters.isConnected, false);
      } else if (transition === 'pagehide') {
        ui.window.fire('pagehide', {persisted: true});
        assert.deepEqual(ui.document.body.children, []);
        assert.equal(ui.filters.isConnected, false);
        // Simulate focus falling back to body when the page's controls are removed.
        focused = ui.document.body;
        focused.focus();
      } else {
        focused = ui.openDialog();
        assert.ok(ui.document.querySelector('dialog[open]'));
        assert.equal(ui.filters.isConnected, true);
        assert.equal(ui.reload.hidden, true, 'opening a dialog alone does not show the notice');
        assert.equal(ui.progress.textContent, pending);
      }

      ui.requests[0].reply({type: 'opaqueredirect'});
      await settle();
      assert.deepEqual(ui.navigations, []);
      assert.equal(ui.requests.length, 1, 'do not retry an already successful POST');
      assert.equal(ui.document.activeElement, focused);
      assert.equal(ui.reload.hidden, transition !== 'opening a modal');
      if (transition === 'opening a modal') {
        assert.equal(ui.progress.textContent, '', 'clear progress while deferring reload');
        assert.equal(ui.fields.disabled, false, 'restore controls while deferring reload');
      }
    });
  }
}

for (const [action, submitter] of filterActions) {
  for (const [error, status, feedback] of [
    ['validation rejection', 422, /cannot apply filters/i],
    ['expired session', 401, /session expired/i],
    ['network error', null, /cannot confirm filters/i],
  ]) {
    for (const focus of ['on progress', 'moved to Print catalog', 'in a background tab']) {
      test(`${action} ${error} reports failure and handles focus ${focus}`, async () => {
        const draft = submitter ? 'x'.repeat(65) : ' Oak\nRye ';
        const ui = setup({restored: {tag: draft}});
        ui.apply(submitter);
        assert.equal(ui.requests.length, 1);
        assert.equal(ui.fields.disabled, true);
        if (focus === 'moved to Print catalog') {
          ui.tabTo(ui.print);
        } else if (focus === 'in a background tab') {
          assert.equal(ui.document.activeElement, ui.progress);
          ui.blurPage();
          assert.equal(ui.document.activeElement, ui.progress, 'the inactive tab remembers progress focus');
        }

        if (status === null) ui.requests[0].reject(new Error('Network error'));
        else ui.requests[0].reply(new Response(null, {status}));
        await settle();
        assert.deepEqual(ui.navigations, []);
        assert.equal(ui.reload.hidden, true);
        assert.equal(ui.requests.length, 1, 'do not retry on failure');
        assert.match(ui.alert.textContent, feedback);
        assert.equal(ui.alert.children.length, 0, 'browser-service feedback is still text only');
        assert.equal(ui.fields.disabled, false);
        assert.equal(ui.progress.textContent, '', 'clear progress after failure');
        assert.equal(ui.tag.value, draft, 'retain the draft after a failed request');
        assert.equal(ui.document.activeElement,
          focus === 'on progress' ? ui.alert : focus === 'moved to Print catalog' ? ui.print : ui.progress);

        if (action === 'Apply' && status === 422 && focus === 'on progress') {
          ui.apply('clear');
          assert.equal(ui.requests.length, 2);
          assertPost(ui.requests[1], {csrf, clear: true});
          assertCleared(ui);
          ui.requests[1].reply({type: 'opaqueredirect'});
          await settle();
          assert.deepEqual(ui.navigations, ['/owner/collection']);
        }
      });
    }
  }
}

for (const [action, submitter] of filterActions) {
  for (const [failure, status, text] of [
    ['rejects the request', 422, /cannot apply filters/i],
    ['loses the reply', null, /cannot confirm filters/i],
  ]) {
    test(`native ${action} offers Reload collection when Caskhead ${failure}`, async () => {
      const draft = ' Oak\nRye ';
      const ui = setup({nativeDesktop: true, restored: {tag: draft}});
      selectRaw(ui);
      ui.apply(submitter);
      assertRawReset(ui);
      assert.equal(ui.alert.children.length, 0);
      // A reply must not move focus out of an open photo dialog.
      const expectedFocus = status === null ? ui.openDialog() : ui.alert;
      if (status === null) ui.requests[0].reject(new Error('Network error'));
      else ui.requests[0].reply(new Response(null, {status}));
      await settle();

      assert.equal(ui.alert.getAttribute('role'), 'alert');
      assert.equal(ui.alert.previousElementSibling, ui.progress);
      assert.match(ui.alert.textContent, text);
      assert.equal(ui.document.activeElement, expectedFocus);
      assert.equal(ui.progress.textContent, '');
      assert.equal(ui.fields.disabled, false);
      assert.equal(ui.tag.value, draft);
      assert.equal(ui.reload.hidden, true, 'reserve the separate notice for deferred success');
      assert.equal(ui.requests.length, 1);
      assert.deepEqual(ui.navigations, []);
      if (status === null) ui.document.querySelector('dialog[open]').open = false;
      assertReloadLink(ui, ui.alert);

      // A new submission replaces the request error with local validation.
      ui.editTag(' ');
      ui.apply();
      assert.equal(ui.alert.children.length, 1);
      assert.equal(ui.alert.children[0].href, '#filter-tag');
      assert.equal(ui.document.activeElement, ui.tag);
      assert.equal(ui.requests.length, 1);
    });
  }
}

for (const nativeDesktop of [false, true]) {
  test(`a lost ${nativeDesktop ? 'native' : 'browser-service'} filter reply after leaving the collection leaves the editor untouched`, async () => {
    const ui = setup({nativeDesktop});
    ui.apply();
    const editor = ui.openEditor();
    ui.requests[0].reject(new Error('Network error'));
    await settle();
    assert.equal(ui.document.activeElement, editor);
    assert.equal(ui.alert.textContent, '', 'do not publish a failure on the detached form');
    assert.equal(ui.alert.children.length, 0);
    assert.deepEqual(ui.navigations, []);
    assert.equal(ui.requests.length, 1);
  });
}

test('CSV blocks a restored Tag even when it differs from the applied Tag only by LF', () => {
  for (const tag of ['', 'OakRye']) assertCsvBlocked(setup({restored: {tag}}));
});

test('CSV blocks edited Tag, status, sort and archive values until they match the rendered defaults', () => {
  const ui = setup();
  ui.editTag('OakRye');
  assertCsvBlocked(ui);
  ui.editTag(ui.tag.defaultValue);
  ui.status.selectedIndex = 0;
  assertCsvBlocked(ui);
  ui.status.selectedIndex = 1;
  ui.sortByName(true);
  assertCsvBlocked(ui);
  ui.sortByName(false);
  ui.archived.checked = false;
  assertCsvBlocked(ui);
  ui.archived.checked = true;
  ui.download.fire('click');
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.requests[0].url, '/owner/export.csv');
  assert.equal(ui.requests[0].options.headers['X-Caskhead-Csrf'], csrf);
  assert.equal(ui.requests[0].options.headers['X-Caskhead-Filters'], '17');
});

test('CSV waits for the collection to reload even if a filter request sends unchanged values', () => {
  const ui = setup();
  ui.apply();
  assert.equal(ui.requests.length, 1);
  assertCsvBlocked(ui, 1);
});

// Match the response headers from src/web/owner/export.rs for each mode.
const csvType = 'text/csv; charset=utf-8';
const csvDisposition = (raw) => `attachment; filename="${raw ? 'caskhead-raw.csv' : 'caskhead.csv'}"`;
const csvFile = new Blob(['name\r\nSynthetic Rye\r\n'], {type: csvType});
const csvResponse = ({raw = false, size = csvFile.size, records} = {}) => ({
  status: 200,
  headers: new Headers({
    'Content-Type': csvType,
    'Content-Disposition': csvDisposition(raw),
    'Content-Length': String(size),
    ...(records === undefined ? {} : {'X-Caskhead-Csv-Records': records}),
  }),
  blob: async () => csvFile,
});

function deferCsvBody(request) {
  let read = false;
  let resolveBody;
  const pending = new Promise((resolve) => { resolveBody = resolve; });
  request.reply({...csvResponse(), blob() { read = true; return pending; }});
  return {get read() { return read; }, resolve: resolveBody};
}

for (const success of [true, false]) {
  test(`CSV focuses preparation and reveals the focused ${success ? 'success' : 'error'} after it grows`, async () => {
    const ui = setup();
    ui.download.focus();
    ui.download.fire('click');
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.fields.disabled, true);
    assert.equal(ui.csv.disabled, true);
    assert.equal(ui.result.textContent, 'Preparing CSV…');
    assert.equal(ui.document.activeElement, ui.result, 'focus the status while the download button is disabled');
    ui.paint();
    assert.deepEqual(ui.scrolls, [], 'the progress text and outline already fit');

    if (success) {
      const body = deferCsvBody(ui.requests[0]);
      await settle();
      assert.equal(body.read, true);
      assert.equal(ui.csv.disabled, true);
      assert.equal(ui.fields.disabled, true);
      assert.equal(ui.result.textContent, 'Preparing CSV…');
      assert.equal(ui.document.activeElement, ui.result);
      assert.deepEqual(ui.clicks, [], 'wait for the complete body');
      body.resolve(csvFile);
    } else {
      ui.requests[0].reply(new Response(null, {status: 413}));
    }
    await settle();
    ui.result.height = 72; // Model final text wrapping into more lines at narrow zoom.
    assert.ok(ui.result.getBoundingClientRect().bottom > ui.document.documentElement.clientHeight);
    ui.paint();

    assert.match(ui.result.textContent, success ? /check your downloads/i : /CSV file is too large/i);
    assert.deepEqual(ui.clicks.map(({filename}) => filename), success ? ['caskhead.csv'] : []);
    assert.equal(ui.csv.disabled, false);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.document.activeElement, ui.result);
    assert.deepEqual(ui.focuses, [ui.download, ui.result], 'do not refocus an already focused status');
    assert.equal(ui.result.getBoundingClientRect().bottom + 8, ui.document.documentElement.clientHeight,
      'leave one pixel beyond the outline for fractional scroll rounding at zoom');
  });
}

test('CSV still reveals the entire outline when there is no room for a rounding margin', async () => {
  const ui = setup();
  ui.download.fire('click');
  ui.paint();
  ui.requests[0].reply(new Response(null, {status: 429}));
  await settle();
  ui.result.height = ui.document.documentElement.clientHeight - 14;
  ui.paint();
  assert.equal(ui.result.getBoundingClientRect().top, 7);
  assert.equal(ui.result.getBoundingClientRect().bottom + 7, ui.document.documentElement.clientHeight);
});

for (const transition of ['Print catalog during body read', 'photo dialog before error', 'Print catalog before completion paint']) {
  test(`CSV completion does not pull focus or scroll away from ${transition}`, async () => {
    const ui = setup();
    ui.download.focus();
    ui.download.fire('click');
    ui.paint();
    const [request] = ui.requests;
    const success = transition !== 'photo dialog before error';
    let target;
    if (success) {
      const body = deferCsvBody(request);
      await settle();
      assert.equal(body.read, true);
      target = ui.print;
      if (transition === 'Print catalog during body read') ui.tabTo(target, true);
      body.resolve(csvFile);
    } else {
      target = ui.openDialog();
      request.reject(new Error('Network error'));
    }
    await settle();
    if (transition === 'Print catalog before completion paint') ui.tabTo(target, true);
    ui.result.height = 72;
    ui.paint();

    assert.match(ui.result.textContent, success ? /check your downloads/i : /could not download CSV/i);
    assert.deepEqual(ui.clicks.map(({filename}) => filename), success ? ['caskhead.csv'] : []);
    assert.equal(ui.document.activeElement, target);
    assert.equal(ui.focuses.filter((node) => node === ui.result).length, 1, 'only focus the progress message');
    assert.deepEqual(ui.scrolls, [], 'do not reveal an unfocused result');
    assert.equal(ui.csv.disabled, false);
    assert.equal(ui.fields.disabled, false);
  });
}

for (const when of ['before completion', 'after completion, before paint']) {
  test(`CSV completion does not scroll when the browser loses page focus ${when}`, async () => {
    const ui = setup();
    ui.download.focus();
    ui.download.fire('click');
    ui.paint();
    if (when === 'before completion') ui.blurPage();

    ui.requests[0].reply(new Response(null, {status: 413}));
    await settle();
    if (when !== 'before completion') ui.blurPage();
    ui.result.height = 72;
    ui.paint();

    assert.match(ui.result.textContent, /CSV file is too large/i);
    assert.equal(ui.document.activeElement, ui.result, 'page blur can leave the active element unchanged');
    assert.deepEqual(ui.focuses, [ui.download, ui.result]);
    assert.deepEqual(ui.scrolls, []);
    assert.equal(ui.csv.disabled, false);
  });
}

function selectRaw(ui) {
  ui.raw.checked = true;
  ui.raw.fire('change');
  assert.equal(ui.download.textContent, 'Download raw CSV');
}

function assertRawReset({raw, download}) {
  assert.equal(raw.checked, false);
  assert.equal(download.textContent, 'Download CSV');
}

async function downloadWithRecordCount(raw, records) {
  const ui = setup();
  if (raw) selectRaw(ui);
  ui.download.fire('click');
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.requests[0].options.headers['X-Caskhead-Csv'], raw ? 'raw-confirmed' : undefined);
  assertRawReset(ui);
  ui.requests[0].reply(csvResponse({raw, records}));
  await settle();
  const filename = raw ? 'caskhead-raw.csv' : 'caskhead.csv';
  assert.deepEqual(ui.clicks.map(({filename}) => filename), [filename]);
  assert.equal(ui.files.length, 1);
  assert.equal(ui.files[0], csvFile, 'save the original blob even if the count exceeds the import limit');
  assert.equal(ui.document.activeElement, ui.result);
  return {status: ui.result.textContent, filename};
}

for (const raw of [false, true]) {
  const mode = raw ? 'raw' : 'safe';
  for (const [records, exceedsLimit] of [
    ['0', false], ['1', false], ['10000', false], ['10001', true], ['9007199254740993', true],
  ]) {
    test(`${mode} CSV reports the exact data record count ${records} without changing the saved file`, async () => {
      const {status, filename} = await downloadWithRecordCount(raw, records);
      assert.ok(status.includes(filename));
      assert.match(status, /keep it private/i);
      assert.match(status, new RegExp(`\\b${records} data ${records === '1' ? 'record' : 'records'}\\b`));
      if (exceedsLimit) {
        assert.match(status, /exceeds Caskhead.*import limit of 10,000/i);
        assert.match(status, /apply narrower filters/i);
      } else {
        assert.doesNotMatch(status, /import limit|narrower filters/i);
      }
    });
  }

  test(`${mode} CSV still saves without echoing missing or malformed record counts`, async () => {
    for (const records of [
      undefined, '', '00', '010001', '-1', '+10001', '1.0', '1e5', '10 001', '1, 2', '¹', '<b>10001</b>',
    ]) {
      const {status, filename} = await downloadWithRecordCount(raw, records);
      assert.equal(status, `Check your downloads for ${filename}. Keep it private.`, JSON.stringify(records));
    }
  });
}

for (const raw of [false, true]) {
  test(`native ${raw ? 'raw' : 'safe'} CSV gives conditional save guidance without assuming a file exists`, async () => {
    const ui = setup({nativeDesktop: true});
    if (raw) selectRaw(ui);
    ui.download.focus();
    ui.download.fire('click');
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.requests[0].options.headers['X-Caskhead-Csv'], raw ? 'raw-confirmed' : undefined);
    assert.equal(ui.document.activeElement, ui.result);
    assert.equal(ui.result.textContent, 'Preparing CSV…');

    // The click records the save request, but reports no outcome to the page,
    // just as when the chooser is cancelled or not supported.
    ui.requests[0].reply(csvResponse({raw, records: raw ? '10001' : '1'}));
    await settle();
    assert.deepEqual(ui.clicks.map(({filename}) => filename), [raw ? 'caskhead-raw.csv' : 'caskhead.csv']);
    assert.deepEqual(ui.files, [csvFile]);
    assert.equal(ui.requests.length, 1, 'do not retry automatically');
    assertRawReset(ui);
    assert.equal(ui.csv.disabled, false);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.document.activeElement, ui.result);
    assert.deepEqual(ui.focuses, [ui.download, ui.result]);

    const message = ui.result.textContent;
    assert.match(message, /CSV prepared/i);
    assert.match(message, /if .*save dialog.*choose a new filename in a private folder/i);
    assert.match(message, /verify.*file.*before relying on it/i);
    assert.doesNotMatch(message, /check your downloads|\bsaved\b/i);
    if (raw) {
      assert.match(message, /10001 data records/);
      assert.match(message, /import limit of 10,000.*Apply narrower filters.*never open it in a spreadsheet/);
    } else {
      assert.match(message, /1 data record\./);
      assert.doesNotMatch(message, /import limit/);
    }
  });
}

function macPreview() {
  return setup({nativeDesktop: true, nativeFilesUnavailable: true});
}

function assertCsvUnavailable(ui) {
  assert.match(ui.result.textContent, /CSV export is unavailable in this macOS preview/i);
  assert.match(ui.result.textContent, /Close Caskhead, then start the separate browser service.*caskhead serve --owner.*sign in/i);
  assert.equal(ui.result.children.length, 0, 'do not offer CSV reload in the macOS preview');
  assert.equal(ui.result.hidden, false);
  assert.equal(ui.csv.hidden, false, 'keep the guidance in the Print and export disclosure');
  assert.equal(ui.result.parentElement, ui.csv);
  assert.equal(ui.download.disabled, true);
  assert.equal(ui.raw.disabled, true);
  assertRawReset(ui);
}

test('macOS preview explains unavailable CSV export before any attempt without moving focus', () => {
  const ui = macPreview();
  assertCsvUnavailable(ui);
  assert.deepEqual(ui.requests, []);
  assert.deepEqual(ui.focuses, []);
  assert.equal(ui.fields.disabled, false);
  assert.equal(ui.print.href, '/owner/print/17');
  assert.equal(ui.print.hidden, false);
});

test('macOS preview ignores synthetic safe and raw CSV activations before any request', async () => {
  const ui = macPreview();
  ui.raw.checked = true;
  ui.raw.fire('change');
  assertRawReset(ui);
  for (const raw of [false, true]) {
    // Dispatch directly: a disabled button cannot normally be activated by the owner.
    ui.raw.checked = raw;
    ui.download.fire('click');
    // If a fetch slipped through, give it the valid response that would create an object URL.
    ui.requests.at(-1)?.reply(csvResponse({raw}));
    await settle();
  }
  assert.deepEqual(ui.requests, []);
  assert.deepEqual(ui.files, []);
  assert.deepEqual(ui.clicks, []);
  assert.deepEqual(ui.navigations, []);
  assert.deepEqual(ui.focuses, []);
  assertCsvUnavailable(ui);
});

test('macOS preview keeps CSV guidance and controls unchanged through edits, Apply and Clear', async () => {
  const ui = macPreview();
  ui.editTag('Shelf A');
  assertCsvUnavailable(ui);
  ui.status.selectedIndex = 0;
  ui.filters.fire('change', {target: ui.status});
  assertCsvUnavailable(ui);
  assert.deepEqual(ui.requests, []);

  ui.apply();
  assertCsvUnavailable(ui);
  assert.equal(ui.requests.length, 1);
  assertPost(ui.requests[0], {
    csrf, search: '', kind: '', location: '', tag: 'Shelf A',
    status: '', sort: 'newest', archived: true,
  });
  ui.requests[0].reply(new Response(null, {status: 422}));
  await settle();
  assert.match(ui.alert.textContent, /cannot apply filters/i);
  assert.equal(ui.fields.disabled, false);
  assertCsvUnavailable(ui);
  assertReloadLink(ui, ui.alert);

  ui.apply('clear');
  assert.equal(ui.alert.children.length, 0);
  assertCsvUnavailable(ui);
  assert.equal(ui.requests.length, 2);
  assertPost(ui.requests[1], {csrf, clear: true});
  ui.requests[1].reply({type: 'opaqueredirect'});
  await settle();
  assert.deepEqual(ui.navigations, ['/owner/collection']);
});

async function assertNextSafeCsv(ui) {
  const count = ui.requests.length;
  ui.download.fire('click');
  assert.equal(ui.requests.length, count + 1);
  const request = ui.requests[count];
  assert.equal(request.url, '/owner/export.csv');
  assert.equal(Object.hasOwn(request.options.headers, 'X-Caskhead-Csv'), false,
    'do not reuse a previous raw selection');
  request.reply(csvResponse());
  await settle();
  assert.equal(ui.requests.length, count + 1, 'do not retry automatically');
  assert.deepEqual(ui.clicks.map(({filename}) => filename), ['caskhead.csv']);
  assert.equal(ui.document.activeElement, ui.result);
}

for (const raw of [false, true]) {
  test(`busy ${raw ? 'raw' : 'safe'} CSV (429) explains what to wait for and allows a manual safe retry`, async () => {
    const ui = setup();
    if (raw) selectRaw(ui);
    ui.download.focus();
    ui.download.fire('click');
    assert.equal(ui.requests.length, 1);
    const appliedHeaders = {'X-Caskhead-Csrf': csrf, 'X-Caskhead-Filters': '17'};
    assert.deepEqual({...ui.requests[0].options.headers}, {
      ...appliedHeaders, ...(raw ? {'X-Caskhead-Csv': 'raw-confirmed'} : {}),
    });
    assertRawReset(ui);

    let blobReads = 0;
    ui.requests[0].reply({
      ...csvResponse({raw}), status: 429,
      blob: async () => { blobReads += 1; return csvFile; },
    });
    await settle();
    assertRawReset(ui);
    assert.equal(blobReads, 0, 'do not read a busy response as CSV');
    assert.deepEqual(ui.files, []);
    assert.deepEqual(ui.clicks, []);
    assert.deepEqual(ui.navigations, []);
    assert.equal(ui.requests.length, 1, 'do not retry automatically');
    assert.deepEqual(ui.timeouts, [], 'do not schedule a retry');
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.csv.disabled, false);
    assert.equal(ui.document.activeElement, ui.result);
    for (const operation of [/csv preview/i, /csv import/i, /csv download/i, /backup/i]) {
      assert.match(ui.result.textContent, operation);
    }
    assert.match(ui.result.textContent, /wait.*finish.*then choose download csv again/i);
    if (raw) assert.match(ui.result.textContent, /raw text for machine import only again/i);

    await assertNextSafeCsv(ui);
    assert.deepEqual({...ui.requests[1].options.headers}, appliedHeaders, 'retry keeps the same applied scope');
  });
}

test('CSV defaults to safe after selecting raw, editing Tag, a blocked click and reverting Tag', async () => {
  const ui = setup();
  selectRaw(ui);
  ui.editTag('OakRye');
  assertCsvBlocked(ui);
  ui.editTag(appliedTag);
  await assertNextSafeCsv(ui);
});

test('filter input and change events each immediately reset raw selection and the button label', async () => {
  const ui = setup();
  selectRaw(ui);
  ui.editTag('OakRye');
  assertRawReset(ui);
  ui.editTag(appliedTag);

  selectRaw(ui);
  ui.status.selectedIndex = 0;
  ui.filters.fire('change', {target: ui.status});
  assertRawReset(ui);
  ui.status.selectedIndex = 1;
  ui.filters.fire('change', {target: ui.status});
  assert.equal(ui.requests.length, 0, 'editing and opting in do not send requests');
  await assertNextSafeCsv(ui);
});

test('a download blocked by a restored Tag draft consumes raw consent without a fetch', async () => {
  const ui = setup({restored: {tag: 'OakRye'}});
  selectRaw(ui);
  assertCsvBlocked(ui);
  assertRawReset(ui);
  ui.editTag(appliedTag);
  await assertNextSafeCsv(ui);
});

test('a download blocked by pending Apply consumes raw consent without a CSV fetch', async () => {
  const ui = setup();
  ui.apply();
  assert.equal(ui.requests.length, 1);
  selectRaw(ui);
  assertCsvBlocked(ui, 1);
  assertRawReset(ui);
  ui.requests[0].reply(new Response(null, {status: 422}));
  await settle();
  assert.equal(ui.requests.length, 1, 'do not replay the blocked download');
  await assertNextSafeCsv(ui);
});

for (const [action, submitter] of [['Apply', ''], ['Clear', 'clear']]) {
  test(`${action} resets raw consent before the filter request finishes`, async () => {
    const ui = setup();
    selectRaw(ui);
    ui.apply(submitter);
    assert.equal(ui.requests.length, 1);
    assertRawReset(ui);
    ui.requests[0].reply(new Response(null, {status: 422}));
    await settle();
    assert.match(ui.alert.textContent, /cannot apply filters/i);
    assert.equal(ui.requests.length, 1);
    await assertNextSafeCsv(ui);
  });
}

test('invalid Apply consumes raw consent and preserves validation feedback and focus', async () => {
  const ui = setup({restored: {tag: ' '}});
  selectRaw(ui);
  ui.apply();
  assert.equal(ui.requests.length, 0);
  assert.equal(ui.document.activeElement, ui.tag);
  assert.match(ui.alert.children[0].textContent, /spaces alone are not valid/i);
  assertRawReset(ui);
  ui.editTag(appliedTag);
  await assertNextSafeCsv(ui);
});

for (const [label, raw, header, value] of [
  ['raw attachment for a safe request', false, 'Content-Disposition', csvDisposition(true)],
  ['safe attachment for a raw request', true, 'Content-Disposition', csvDisposition(false)],
  ['missing Content-Type', false, 'Content-Type', null],
  ['non-CSV Content-Type', false, 'Content-Type', 'text/html; charset=utf-8'],
  ['non-UTF-8 CSV Content-Type', false, 'Content-Type', 'text/csv; charset=iso-8859-1'],
  ['missing Content-Disposition', false, 'Content-Disposition', null],
  ['inline disposition with the expected filename', false, 'Content-Disposition', 'inline; filename="caskhead.csv"'],
]) {
  test(`CSV rejects ${label} before reading the blob and allows a safe retry`, async () => {
    const ui = setup();
    ui.raw.checked = raw;
    ui.raw.fire('change');
    ui.download.fire('click');
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.requests[0].options.headers['X-Caskhead-Csv'], raw ? 'raw-confirmed' : undefined);

    let blobReads = 0;
    const response = csvResponse({raw});
    if (value === null) response.headers.delete(header);
    else response.headers.set(header, value);
    response.blob = async () => { blobReads += 1; return csvFile; };
    ui.requests[0].reply(response);
    await settle();
    assert.deepEqual(ui.clicks, [], 'do not click a download link for invalid headers');
    assert.deepEqual(ui.files, [], 'do not allocate an object URL');
    assert.equal(blobReads, 0, 'reject headers before reading the body');
    assert.match(ui.result.textContent, /could not download CSV/i);
    assert.equal(ui.document.activeElement, ui.result);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.csv.disabled, false, 're-enable the download controls for retry');
    assert.equal(ui.raw.checked, false);
    assert.equal(ui.download.textContent, 'Download CSV');

    ui.download.fire('click');
    assert.equal(ui.requests.length, 2);
    assert.equal(Object.hasOwn(ui.requests[1].options.headers, 'X-Caskhead-Csv'), false);
    ui.requests[1].reply(csvResponse());
    await settle();
    assert.deepEqual(ui.clicks.map(({filename}) => filename), ['caskhead.csv']);
  });
}

for (const success of [true, false]) {
  test(`raw consent is used once and the next CSV is safe after ${success ? 'success' : 'failure'}`, async () => {
    const ui = setup();
    ui.raw.checked = true;
    ui.raw.fire('change');
    assert.equal(ui.download.textContent, 'Download raw CSV');

    ui.download.fire('click');
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.requests[0].options.headers['X-Caskhead-Csv'], 'raw-confirmed');
    assert.equal(ui.raw.checked, false, 'consume consent before the response');
    assert.equal(ui.download.textContent, 'Download CSV');
    if (success) ui.requests[0].reply(csvResponse({raw: true}));
    else ui.requests[0].reject(new Error('Network error'));
    await settle();
    assert.equal(ui.raw.checked, false);
    assert.equal(ui.download.textContent, 'Download CSV');
    assert.equal(ui.document.activeElement, ui.result);
    assert.match(ui.result.textContent, success ? /caskhead-raw\.csv/ : /could not download CSV/i);
    assert.deepEqual(ui.clicks.map(({filename}) => filename), success ? ['caskhead-raw.csv'] : []);
    assert.equal(ui.requests.length, 1, 'do not retry the explicit raw request automatically');

    ui.download.fire('click');
    assert.equal(ui.requests.length, 2);
    assert.equal(Object.hasOwn(ui.requests[1].options.headers, 'X-Caskhead-Csv'), false);
    ui.requests[1].reply(csvResponse());
    await settle();
    assert.deepEqual(ui.clicks.map(({filename}) => filename), success ? ['caskhead-raw.csv', 'caskhead.csv'] : ['caskhead.csv']);
  });
}

for (const [failure, reply, feedback] of [
  ['stale filters', request => request.reply(new Response(null, {status: 409})), /filters changed/i],
  ['server error', request => request.reply(new Response(null, {status: 500})), /could not download CSV/i],
  ['network error', request => request.reject(new Error('Network error')), /could not download CSV/i],
  ['incomplete file', request => request.reply(csvResponse({raw: true, size: csvFile.size + 1})), /could not download CSV/i],
]) {
  test(`native CSV offers Reload collection for ${failure} and clears it on the next attempt`, async () => {
    const ui = setup({nativeDesktop: true});
    selectRaw(ui);
    ui.download.fire('click');
    assert.equal(ui.requests[0].options.headers['X-Caskhead-Csv'], 'raw-confirmed');
    assertRawReset(ui);
    reply(ui.requests[0]);
    await settle();

    assert.equal(ui.result.getAttribute('aria-live'), 'polite');
    assert.match(ui.result.textContent, feedback);
    assert.equal(ui.document.activeElement, ui.result);
    assert.equal(ui.fields.disabled, false);
    assert.equal(ui.csv.disabled, false);
    assert.equal(ui.requests.length, 1, 'no automatic retry');
    assert.deepEqual(ui.navigations, []);
    assert.deepEqual(ui.clicks, []);
    assert.deepEqual(ui.files, []);
    assertReloadLink(ui, ui.result);

    ui.download.fire('click');
    assert.equal(ui.result.children.length, 0, 'clear the stale link while preparing again');
    assert.equal(ui.result.textContent, 'Preparing CSV…');
    assert.equal(ui.requests.length, 2);
    assert.equal(ui.requests[1].options.headers['X-Caskhead-Csv'], undefined);
    ui.requests[1].reply(new Response(null, {status: 429}));
    await settle();
    assert.equal(ui.result.children.length, 0, 'busy guidance does not offer a reload');
    assert.match(ui.result.textContent, /wait for it to finish/i);
  });
}

for (const download of [false, true]) {
  test(`native ${download ? 'CSV' : 'filters'} removes stale reload actions and explains how to reopen on 401`, async () => {
    const ui = setup({nativeDesktop: true});
    ui.apply();
    ui.openDialog();
    ui.requests[0].reply({type: 'opaqueredirect'});
    await settle();
    assert.equal(ui.reload.hidden, false, 'an open photo dialog defers confirmed filter reload');
    ui.document.querySelector('dialog[open]').open = false;

    // Leave a reload link in the other feedback area before learning of the disconnect.
    if (download) ui.apply();
    else ui.download.fire('click');
    ui.requests[1].reject(new Error('Network error'));
    await settle();
    const staleFeedback = download ? ui.alert : ui.result;
    assertReloadLink(ui, staleFeedback);
    assert.match(staleFeedback.textContent, /reload/i);

    if (download) ui.download.fire('click');
    else ui.apply();
    ui.print.focus();
    ui.requests[2].reply(new Response(null, {status: 401}));
    await settle();
    const feedback = download ? ui.result : ui.alert;
    assert.equal(feedback.textContent, nativeRecovery);
    assert.equal(feedback.children.length, 0);
    assert.equal(staleFeedback.children.length, 0);
    assert.equal(staleFeedback.textContent, '', 'remove the obsolete advice along with its reload link');
    assert.equal(ui.reload.hidden, true);
    assert.equal(ui.document.activeElement, ui.print);
    assert.equal(ui.requests.length, 3);
    assert.deepEqual(ui.navigations, []);
    assert.deepEqual(ui.files, []);

    // A later lost reply cannot undo a confirmed native disconnection.
    if (download) ui.download.fire('click');
    else ui.apply();
    ui.requests[3].reject(new Error('Network error'));
    await settle();
    assert.equal(feedback.textContent, nativeRecovery);
    assert.equal(feedback.children.length, 0);
    assert.equal(ui.requests.length, 4);
    assert.deepEqual(ui.navigations, []);
  });
}

for (const raw of [false, true]) {
  test(`${raw ? 'raw' : 'safe'} CSV sign-out (401) requires sign-in, not a filter change or retry`, async () => {
    const ui = setup();
    if (raw) selectRaw(ui);
    ui.download.focus();
    ui.download.fire('click');
    assertRawReset(ui);
    ui.requests[0].reply(new Response('<h1>Sign-in required</h1>', {
      status: 401, headers: {'Content-Type': 'text/html; charset=utf-8'},
    }));
    await settle();
    assertRawReset(ui);
    assert.match(ui.result.textContent, /session expired.*sign in/i);
    assert.doesNotMatch(ui.result.textContent, /filters|too large|download again/i);
    assert.equal(ui.document.activeElement, ui.result);
    assert.equal(ui.requests.length, 1);
    assert.deepEqual(ui.navigations, []);
    assert.deepEqual(ui.files, []);
    assert.deepEqual(ui.clicks, []);
  });

  test(`stale ${raw ? 'raw' : 'safe'} CSV filters (409) require reload without saving or retrying`, async () => {
    const ui = setup();
    if (raw) selectRaw(ui);
    ui.download.focus();
    ui.download.fire('click');
    assert.equal(ui.requests.length, 1);
    const {headers} = ui.requests[0].options;
    assert.equal(headers['X-Caskhead-Filters'], '17');
    assert.equal(headers['X-Caskhead-Csv'], raw ? 'raw-confirmed' : undefined);
    assertRawReset(ui);
    ui.requests[0].reply(new Response(null, {status: 409}));
    await settle();
    assertRawReset(ui);
    assert.match(ui.result.textContent, /filters changed.*reload the collection/i);
    assert.equal(ui.result.children.length, 0, 'browser-service feedback is still text only');
    assert.equal(ui.document.activeElement, ui.result);
    assert.equal(ui.requests.length, 1, 'do not retry against the changed scope');
    assert.deepEqual(ui.navigations, []);
    assert.deepEqual(ui.files, []);
    assert.deepEqual(ui.clicks, []);
  });
}

for (const [status, reason, notReason] of [
  [408, /CSV preparation timed out/i, /too large|64 MiB/i],
  [413, /CSV file is too large.*64 MiB limit/i, /timed out|timeout/i],
]) {
  for (const raw of [false, true]) {
    test(`${raw ? 'raw' : 'safe'} CSV ${status} gives distinct recovery guidance without saving or retrying`, async () => {
      const ui = setup();
      if (raw) selectRaw(ui);
      ui.download.focus();
      ui.download.fire('click');
      assert.equal(ui.requests.length, 1);
      const [request] = ui.requests;
      assert.equal(request.url, '/owner/export.csv');
      assert.equal(request.options.headers['X-Caskhead-Csv'], raw ? 'raw-confirmed' : undefined);
      assertRawReset(ui);

      let blobReads = 0;
      request.reply({
        ...csvResponse({raw}), status,
        blob: async () => { blobReads += 1; return csvFile; },
      });
      await settle();

      assert.equal(blobReads, 0, 'do not read an error response as CSV');
      assert.deepEqual(ui.files, [], 'do not allocate an object URL');
      assert.deepEqual(ui.clicks, [], 'do not offer a save');
      assert.equal(ui.requests.length, 1, 'do not retry the failed export');
      assert.deepEqual(ui.navigations, [], 'leave filter changes to the owner');
      assertRawReset(ui);
      assert.equal(ui.fields.disabled, false);
      assert.equal(ui.csv.disabled, false);
      assert.equal(ui.document.activeElement, ui.result);
      assert.match(ui.result.textContent, reason);
      assert.doesNotMatch(ui.result.textContent, notReason);
      assert.match(ui.result.textContent, /Narrow the filters.*Apply filters.*check Applied filters.*download again/);
      assert.doesNotMatch(ui.result.textContent, /command[- ]line|\bCLI\b|caskhead export/i);

      await assertNextSafeCsv(ui);
    });
  }
}

test('CSV refuses a body shorter than Content-Length', async () => {
  const ui = setup();
  ui.download.focus();
  ui.download.fire('click');
  ui.requests[0].reply(csvResponse({size: csvFile.size + 1, records: '10001'}));
  await settle();
  assert.match(ui.result.textContent, /could not download CSV/i);
  assert.equal(ui.document.activeElement, ui.result);
  assert.deepEqual(ui.files, []);
  assert.deepEqual(ui.clicks, []);
});

test('pagehide clears the body, releases the previous URL and prevents a late CSV save', async () => {
  const ui = setup();
  ui.download.fire('click');
  ui.requests[0].reply(csvResponse());
  await settle();
  assert.equal(ui.clicks.length, 1);
  assert.deepEqual(ui.revoked, []);

  ui.download.fire('click');
  const body = deferCsvBody(ui.requests[1]);
  await settle();
  assert.equal(body.read, true, 'start reading the body before leaving');
  ui.result.top = 680; // A queued progress correction must not scroll the departing page.
  ui.window.fire('pagehide', {persisted: true});
  assert.deepEqual(ui.document.body.children, []);
  assert.deepEqual(ui.revoked, [ui.clicks[0].url]);
  const focusCount = ui.focuses.length;

  body.resolve(csvFile);
  await settle();
  ui.paint();
  assert.equal(ui.files.length, 1, 'do not allocate a URL for the late body');
  assert.equal(ui.clicks.length, 1, 'do not click another download link');
  assert.equal(ui.focuses.length, focusCount, 'do not focus the detached status');
  assert.deepEqual(ui.scrolls, []);
});

for (const [nativeDesktop, failure] of [[false, false], [false, true], [true, true]]) {
  test(`pagehide ignores ${failure ? `a late ${nativeDesktop ? 'native' : 'browser-service'} CSV failure` : 'late CSV headers'}`, async () => {
    const ui = setup({nativeDesktop});
    ui.download.fire('click');
    ui.window.fire('pagehide', {persisted: true});
    const focusCount = ui.focuses.length;
    const message = ui.result.textContent;
    const request = ui.requests[0];
    const body = failure ? null : deferCsvBody(request);
    if (failure) request.reject(new Error('Network error'));
    await settle();
    ui.paint();

    if (body) assert.equal(body.read, false, 'do not begin a body read after pagehide');
    assert.equal(ui.result.textContent, message, 'do not update a departed page');
    assert.equal(ui.result.children.length, 0);
    assert.equal(ui.focuses.length, focusCount);
    assert.deepEqual(ui.scrolls, []);
    assert.deepEqual(ui.files, []);
    assert.deepEqual(ui.clicks, []);
  });
}
