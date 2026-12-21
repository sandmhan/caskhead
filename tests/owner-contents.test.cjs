// Run with node --test tests/owner-contents.test.cjs. No server or dependencies.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {resolve} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const script = readFileSync(resolve(__dirname, '../src/web/owner/contents.js'), 'utf8');
const template = readFileSync(resolve(__dirname, '../src/web/owner/contents.html'), 'utf8');
const settle = () => new Promise(setImmediate);
const releaseReference = template.match(/<details\b([^>]*)>\s*<summary>([^<]+)<\/summary>\s*<p\b([^>]*)><\/p>\s*<\/details>/);
const statusMarkup = template.match(/<\/section>\s*(<p\b(?=[^>]*\sid="result")[^>]*>)\s*<\/p>\s*<a href="\/owner\/collection">Return to collection<\/a>/)?.[1] ?? '';

test('contents review has a focusable live status followed by Return to collection', () => {
  assert.match(statusMarkup, /\srole="status"/);
  assert.match(statusMarkup, /\stabindex="-1"/);
  assert.doesNotMatch(statusMarkup, /\shidden(?:[\s=>])/);
});

test('contents editor has a pre-existing live error alert', () => {
  const alert = template.match(/<p\b(?=[^>]*\sid="contents-error")[^>]*>/)?.[0] ?? '';
  assert.match(alert, /\srole="alert"/);
});

test('only the release reference has a native, initially closed disclosure outside the form and review', () => {
  assert.ok(releaseReference, 'the editor has a details element with a summary and a text slot');
  const [markup, attributes, summary] = releaseReference;
  assert.match(attributes, /\sclass="release-reference"/);
  assert.doesNotMatch(attributes, /\s(?:open|hidden)(?:[\s=]|$)/);
  assert.equal(summary, 'Release ID');
  assert.ok(template.indexOf('</header>') < releaseReference.index);
  assert.ok(releaseReference.index + markup.length <= template.indexOf('<form'));
  assert.ok(template.indexOf('id="current-bottle"') < releaseReference.index);
});

const bottleIds = ['aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa1', 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa2'];
const releaseText = 'Release ID: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb';
const name = 'Sample <Rye>\nBatch  A & B';
// A legal brand can look like an ID; only the structurally marked reference belongs in details.
const brand = 'Release ID: cccccccccccccccccccccccccccccccc';
const volume = 'Opened · 300 of 700 mL remaining (43%)';
const shelf = 'Location: Rack  B\n<Shelf> & Bin';
const identityFor = bottle => [name, brand, volume, `Bottle ID: ${bottle}`, shelf].join(' · ');
const nativeRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
const nativeDataset = {nativeDesktop: '', nativeRecovery};

function setup(respond = () => ({type: 'opaqueredirect'}), dataset = {}, selectedBottle = 0, snapshot = {}) {
  let active, pageFocused = true;
  const navigation = [];
  class Element extends EventTarget {
    constructor(tag, id) {
      super(); Object.assign(this, {tag, id, children: [], attributes: {}, value: '', focusCount: 0, scrolls: []});
    }
    append(...children) { for (const child of children) { child.parent = this; this.children.push(child); } }
    replaceChildren(...children) {
      for (const child of this.children) child.parent = null;
      this.children = [];
      this.append(...children);
    }
    get isConnected() { return this === main || Boolean(this.parent?.isConnected); }
    get firstElementChild() { return this.children[0] || null; }
    get nextElementSibling() {
      const siblings = this.parent?.children;
      return siblings?.[siblings.indexOf(this) + 1] || null;
    }
    after(child) {
      if (!this.parent || child === this) return;
      if (child.parent) child.parent.children.splice(child.parent.children.indexOf(child), 1);
      child.parent = this.parent;
      const siblings = this.parent.children;
      siblings.splice(siblings.indexOf(this) + 1, 0, child);
    }
    setAttribute(name, value) { this.attributes[name] = value; }
    removeAttribute(name) { delete this.attributes[name]; }
    hasAttribute(name) { return Object.hasOwn(this.attributes, name); }
    focus(options) {
      active = this; this.focusCount++;
      navigation.push(['focus', this.id, {...options}]);
    }
    scrollIntoView(options) {
      this.scrolls.push({...options});
      navigation.push(['scroll', this.id, {...options}]);
    }
    matches(selector) {
      if (selector.startsWith('#')) return this.id === selector.slice(1);
      if (selector.startsWith('.')) return this.className === selector.slice(1);
      if (selector === '[aria-invalid]') return this.hasAttribute('aria-invalid');
      const idPrefix = selector.match(/^\[id\^="([^"]+)"\]$/);
      return idPrefix ? this.id?.startsWith(idPrefix[1]) : this.tag === selector;
    }
    closest(selector) { return this.matches(selector) ? this : this.parent?.closest(selector) ?? null; }
    querySelectorAll(selector) {
      const selectors = selector.split(/,\s*/);
      const find = node => node.children.flatMap(child => [
        ...(selectors.some(part => child.matches(part)) ? [child] : []), ...find(child),
      ]);
      return find(this);
    }
    querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null; }
    fire(type) {
      const event = new Event(type, {cancelable: true});
      this.dispatchEvent(event);
      if (type === 'input' || type === 'change' || type === 'click') {
        Object.defineProperty(event, 'target', {value: this});
        for (let p = this.parent; p; p = p.parent) p.dispatchEvent(event);
      }
      return event;
    }
  }
  const el = (tag, id) => new Element(tag, id);
  const main = el('main'), content = el('fragment'), form = el('form'), fields = el('fieldset');
  form.action = '/owner/contents';
  form.dataset = {};
  const size = el('input', 'capacity'), left = el('input', 'remaining'), state = el('select', 'state');
  const fill = el('input', 'fill-level'), summary = el('p', 'remaining-summary');
  Object.defineProperty(state, 'selectedOptions', {get: () => [{textContent: `${state.value[0].toUpperCase()}${state.value.slice(1)}`}]});
  fields.append(size, state, fill, left, summary, el('p'), el('button'));
  const error = el('p', 'contents-error'); form.append(error, fields);
  const review = Object.assign(el('section', 'review'), {hidden: true});
  const edit = el('button', 'edit'), save = el('button', 'save'), result = el('p', 'result');
  result.dataset = {staleMessage: statusMarkup.match(/\sdata-stale-message="([^"]+)"/)?.[1]};
  const returnLink = Object.assign(el('a'), {href: '/owner/collection'});
  const [, reviewId, reviewLabel] = template.match(/<h2 id="([^"]+)"[^>]*>([^<]+)<\/h2>/) ?? [];
  const reviewHeading = Object.assign(el('h2', reviewId), {textContent: reviewLabel});
  review.append(reviewHeading, el('p', 'proposed'), edit, save);
  const nav = el('nav');
  const headerHtml = template.match(/<header\b[^>]*>([\s\S]*?)<\/header>/)?.[1] ?? '';
  for (const [, href, textContent] of headerHtml.matchAll(/<a\b[^>]*href="([^"]+)"[^>]*>([^<]+)<\/a>/g)) {
    nav.append(Object.assign(el('a'), {href, textContent}));
  }
  const heading = el('h1', template.match(/<h1 id="([^"]+)"/)?.[1]);
  const bottleLabel = el('span', 'contents-bottle-label');
  bottleLabel.textContent = template.match(/<span id="contents-bottle-label">([^<]+)<\/span>/)?.[1];
  content.append(nav, heading, bottleLabel, el('strong', 'current-bottle'));
  const textEl = (tag, textContent) => Object.assign(el(tag), {textContent});
  if (releaseReference) {
    const [, attributes, label, valueAttributes] = releaseReference;
    const details = Object.assign(el('details'), {
      className: attributes.match(/\sclass="([^"]+)"/)?.[1],
      open: /\sopen(?:[\s=]|$)/.test(attributes),
    });
    details.append(textEl('summary', label), el('p', valueAttributes.match(/\sid="([^"]+)"/)?.[1]));
    content.append(details);
  }
  content.append(form, review, result, returnLink);
  const cards = el('ul');
  main.append(cards);
  const buttons = bottleIds.map((bottle, index) => {
    const card = Object.assign(el('li'), {className: 'bottle-card'});
    const release = el('div', `release-${index}`), details = el('div', `details-${index}`);
    const reference = Object.assign(textEl('p', releaseText), {className: 'bottle-id'});
    const bottleId = Object.assign(textEl('p', `Bottle ID: ${bottle}`), {className: 'bottle-id'});
    const brandNode = textEl('p', brand);
    // Vary the source order to rule out a positional lookup for the reference.
    release.append(textEl('h2', name), ...(index === 0 ? [brandNode, reference] : [reference, brandNode]));
    details.append(textEl('p', volume), bottleId, textEl('p', shelf));
    const button = el('button');
    button.dataset = {contents: bottle, revision: '1', status: 'opened', capacity: '700', remaining: '300', ...snapshot};
    const moreActions = el('details');
    moreActions.append(button);
    card.append(release, details, moreActions);
    cards.append(card);
    return button;
  });
  const document = {
    documentElement: {dataset},
    get activeElement() { return active; },
    hasFocus: () => pageFocused,
    querySelector: selector => ({'[name=csrf]': {value: 'token'}, main, '#contents': {content}})[selector],
    querySelectorAll: () => buttons, createElement: tag => el(tag),
  };
  const window = new EventTarget();
  const location = new URL('http://localhost/owner/collection');
  for (const method of ['assign', 'replace', 'reload']) location[method] = (...args) => navigation.push([method, ...args]);
  window.location = location;
  window.open = (...args) => navigation.push(['open', ...args]);
  const requests = [], requestStates = [];
  const fetch = (...args) => { requests.push(args); requestStates.push(form.dataset.draftState); return respond(); };
  runInNewContext(script, {document, window, location, fetch});
  buttons[selectedBottle].fire('click');
  return {main, form, fields, size, left, state, fill, summary, error, review, edit, save, result, returnLink, requests, requestStates,
    navigation, location, active: () => active, navLink: href => main.querySelector('nav')?.children.find(link => link.href === href),
    blurPage: () => { pageFocused = false; }, leavePage: () => window.dispatchEvent(new Event('pagehide'))};
}

function linked(ui, field, message) {
  assert.equal(field.attributes['aria-invalid'], 'true');
  assert.equal(field.attributes['aria-describedby'], 'contents-error');
  assert.equal(ui.error.children.length, 1);
  assert.equal(ui.error.children[0].href, '#' + field.id);
  assert.match(ui.error.children[0].textContent, message);
}
function quiet(ui, focused) {
  assert.equal(ui.active(), focused);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.fields.disabled, undefined);
  assert.equal(ui.requests.length, 0);
}

test('fill level has a label, help, and native keyboard range semantics', () => {
  assert.match(template, /<label for="fill-level">Fill level \(estimate\)<\/label>/);
  const range = template.match(/<input\b[^>]*\sid="fill-level"[^>]*>/)?.[0] ?? '';
  for (const attr of ['type="range"', 'min="0"', 'max="100"', 'step="1"', 'aria-describedby="fill-level-help"']) {
    assert.ok(range.includes(attr), `missing ${attr}`);
  }
  assert.doesNotMatch(range, /\s(?:role|tabindex|name)=/);
  assert.match(template, /<p id="fill-level-help">[^<]+<\/p>/);
  assert.match(template, /<label for="remaining">Remaining in mL<\/label>/);
});

test('fill and exact mL sync immediately with current capacity, rounding only estimates', () => {
  const ui = setup();
  assert.equal(ui.fill.value, '43');
  assert.equal(ui.summary.textContent, '300 of 700 mL remaining (43%)');
  assert.equal(ui.form.dataset.draftState, undefined);
  ui.size.value = '750'; ui.size.fire('input');
  assert.equal(ui.fill.value, '40');
  assert.equal(ui.left.value, '300');
  ui.fill.focus(); ui.fill.value = '25'; ui.fill.fire('input');
  assert.equal(ui.left.value, '188');
  assert.equal(ui.summary.textContent, '188 of 750 mL remaining (25%)');
  assert.match(ui.fill.attributes['aria-valuetext'], /25%.*188 mL/);
  quiet(ui, ui.fill);
  ui.left.value = '187'; ui.left.fire('input');
  assert.equal(ui.fill.value, '25');
  assert.equal(ui.summary.textContent, '187 of 750 mL remaining (25%)');
  ui.size.value = '701'; ui.size.fire('input');
  assert.equal(ui.left.value, '187');
  assert.equal(ui.fill.value, '27');
  ui.state.fire('change');
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.review.querySelector('#proposed').textContent, 'Change to: Opened · 187 of 701 mL remaining (27%)');
  assert.equal(ui.requests.length, 0);
  ui.edit.fire('click');
  assert.equal(ui.left.value, '187');
  ui.form.fire('submit'); ui.save.fire('click');
  assert.equal(ui.requests.length, 1);
  const payload = JSON.parse(ui.requests[0][1].body);
  assert.deepEqual(payload, {csrf: 'token', bottle: bottleIds[0], revision: '1', capacity_ml: 701,
    remaining_ml: 187, status: 'opened', confirm: true});
  const reopened = setup(undefined, undefined, 0, {capacity: '701', remaining: '187', revision: '2'});
  assert.equal(reopened.left.value, '187');
  assert.equal(reopened.fill.value, '27');
});

test('invalid amounts show no percentage; only valid capacity permits estimation', () => {
  const ui = setup();
  for (const value of ['', '0', '0750', '1.5', '1e3', '4294967296']) {
    ui.size.value = value; ui.size.fire('input');
    assert.equal(ui.fill.disabled, true, value);
    assert.equal(ui.summary.textContent, 'Enter a valid capacity to use the slider.');
    ui.fill.value = '25'; ui.fill.fire('input');
    assert.equal(ui.left.value, '300');
  }
  ui.size.value = '750'; ui.size.fire('input');
  for (const value of ['', '00', '-1', '1.5', '1e2', '751']) {
    ui.left.value = value; ui.left.fire('input');
    assert.equal(ui.fill.disabled, false);
    assert.equal(ui.left.value, value);
    assert.doesNotMatch(ui.summary.textContent, /%/);
    ui.form.fire('submit'); linked(ui, ui.left, /0 to 750/);
    assert.equal(ui.review.hidden, true);
  }
  ui.fill.focus(); ui.fill.value = '25'; ui.fill.fire('change');
  assert.equal(ui.left.value, '188');
  assert.equal(ui.error.children.length, 0);
  quiet(ui, ui.fill);
});

test('only exactly empty/full read as 0%/100%, and status never follows the slider', () => {
  const ui = setup(undefined, undefined, 0, {capacity: '4294967295', remaining: '1'});
  for (const [volume, percent, thumb] of [
    ['1', 'under 1%', '1'], ['4294967294', 'over 99%', '99'],
    ['4294967295', '100%', '100'], ['0', '0%', '0'],
  ]) {
    ui.left.value = volume; ui.left.fire('input');
    assert.equal(ui.fill.value, thumb);
    assert.equal(ui.summary.textContent, `${volume} of 4294967295 mL remaining (${percent})`);
    assert.ok(ui.fill.attributes['aria-valuetext'].includes(percent));
  }
  ui.form.fire('submit'); linked(ui, ui.left, /at least 1/);
  ui.state.value = 'sealed'; ui.state.fire('change');
  ui.fill.value = '99'; ui.fill.fire('input');
  assert.equal(ui.left.value, '4252017622');
  assert.equal(ui.state.value, 'sealed');
  ui.form.fire('submit'); linked(ui, ui.left, /equal capacity/);
  ui.fill.value = '100'; ui.fill.fire('input');
  assert.equal(ui.left.value, '4294967295');
  assert.equal(ui.error.children.length, 0);
  ui.state.value = 'finished'; ui.state.fire('change');
  ui.form.fire('submit'); linked(ui, ui.left, /must be 0/);
  ui.fill.value = '0'; ui.fill.fire('input');
  assert.equal(ui.left.value, '0');
  assert.equal(ui.state.value, 'finished');
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, false);
  assert.match(ui.review.querySelector('#proposed').textContent, /Finished · 0 of 4294967295 mL remaining \(0%\)/);
  assert.equal(ui.requests.length, 0);
});

test('a tiny capacity does not snap the slider back during a sequence of estimates', () => {
  const ui = setup(undefined, undefined, 0, {capacity: '1', remaining: '1'});
  for (const estimate of ['49', '50', '51']) {
    ui.fill.value = estimate; ui.fill.fire('input');
    assert.equal(ui.fill.value, estimate);
    const rounded = estimate === '49' ? '0' : '1';
    assert.equal(ui.left.value, rounded);
    assert.match(ui.fill.attributes['aria-valuetext'], new RegExp(`${estimate}%.*${rounded} mL`));
  }
});

test('each same-name purchase keeps its full, distinct Bottle ID in edit and review', () => {
  for (const [index, bottle] of bottleIds.entries()) {
    const ui = setup(undefined, undefined, index);
    const current = ui.main.querySelector('#current-bottle');
    assert.equal(current.textContent, identityFor(bottle));
    const disclosure = ui.main.querySelector('.release-reference');
    assert.ok(disclosure, 'the full Release ID is in a separate disclosure');
    assert.equal(disclosure.open, false);
    assert.equal(disclosure.querySelector('p').textContent, releaseText);
    assert.equal(disclosure.querySelector('p').children.length, 0);
    assert.equal(current.closest('form'), null);
    assert.equal(current.closest('#review'), null);

    ui.form.fire('submit');
    assert.equal(ui.fields.hidden, true);
    assert.equal(ui.review.hidden, false);
    assert.equal(current.textContent, identityFor(bottle));
    assert.equal(disclosure.open, false);
    assert.equal(ui.requests.length, 0);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 1);
    const payload = JSON.parse(ui.requests[0][1].body);
    assert.equal(payload.bottle, bottle);
    assert.equal(payload.remaining_ml, 300, 'reviewing a 43% readout must not round the saved mL');
  }
});

test('toggling the release reference does not change a clean, edited or reviewed draft', () => {
  const ui = setup();
  const disclosure = ui.main.querySelector('.release-reference');
  assert.ok(disclosure, 'the reference is available to toggle');
  assert.equal(disclosure.closest('form'), null);
  assert.equal(disclosure.closest('#review'), null);
  const summary = disclosure.firstElementChild;
  assert.equal(summary.tag, 'summary');
  function toggleBoth(draftState, remaining, reviewing) {
    summary.focus();
    for (const open of [true, false]) {
      assert.equal(summary.fire('click').defaultPrevented, false);
      // Model the native disclosure's state change, not the browser's keyboard default action.
      disclosure.open = open;
      disclosure.fire('toggle');
      assert.equal(ui.active(), summary);
      assert.equal(ui.form.dataset.draftState, draftState);
      assert.deepEqual([ui.size.value, ui.state.value, ui.left.value], ['700', 'opened', remaining]);
      assert.equal(ui.review.hidden, !reviewing);
      assert.equal(ui.main.querySelector('#current-bottle').textContent, identityFor(bottleIds[0]));
      assert.equal(disclosure.querySelector('p').textContent, releaseText);
      assert.equal(ui.requests.length, 0);
    }
  }
  toggleBoth(undefined, '300', false);
  ui.left.value = '225'; ui.left.fire('input');
  toggleBoth('dirty', '225', false);
  ui.form.fire('submit');
  toggleBoth('dirty', '225', true);
  assert.equal(ui.review.querySelector('#proposed').textContent, 'Change to: Opened · 225 of 700 mL remaining (32%)');
  ui.edit.fire('click');
  assert.equal(ui.left.value, '225');
  assert.equal(ui.requests.length, 0);
});

test('the live contents form starts clean; input and change mark it dirty without writing', () => {
  for (const [event, field, value] of [['input', 'left', '00'], ['change', 'state', 'sealed']]) {
    const ui = setup();
    assert.equal(ui.main.querySelector('form'), ui.form);
    assert.equal(Object.hasOwn(ui.form.dataset, 'draftState'), false);
    ui[field].value = value;
    ui[field].fire(event);
    assert.equal(ui.form.dataset.draftState, 'dirty', event);
    assert.equal(ui.review.hidden, true);
    assert.equal(ui.requests.length, 0);
  }
});

test('only valid review marks an untouched contents form dirty, and Edit preserves the draft', () => {
  const ui = setup();
  ui.size.value = '0'; ui.form.fire('submit');
  assert.equal(Object.hasOwn(ui.form.dataset, 'draftState'), false);
  assert.equal(ui.review.hidden, true);
  ui.size.value = '700'; ui.form.fire('submit');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.equal(ui.review.hidden, false);
  ui.edit.fire('click');
  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.equal(ui.active(), ui.size);
  assert.equal(ui.review.hidden, true);
  assert.equal(ui.requests.length, 0);
});

test('capacity warning survives invalid and unrelated edits until valid, without implicit review', () => {
  const ui = setup();
  ui.size.value = '00'; ui.form.fire('submit');
  linked(ui, ui.size, /Capacity/); assert.equal(ui.active(), ui.size);
  ui.size.value = '0'; ui.size.fire('input'); linked(ui, ui.size, /Capacity/); quiet(ui, ui.size);
  ui.left.focus(); ui.left.value = '250'; ui.left.fire('input'); linked(ui, ui.size, /Capacity/); quiet(ui, ui.left);
  const link = ui.error.children[0]; link.focus();
  assert.equal(link.fire('click').defaultPrevented, true); assert.equal(ui.active(), ui.size);
  ui.size.value = '700'; ui.size.fire('input');
  assert.equal(ui.error.children.length, 0); assert.equal(ui.size.hasAttribute('aria-invalid'), false);
  assert.equal(ui.size.hasAttribute('aria-describedby'), false); quiet(ui, ui.size);
  ui.save.fire('click'); assert.equal(ui.requests.length, 0);
  ui.form.fire('submit'); assert.equal(ui.review.hidden, false); assert.equal(ui.requests.length, 0);
  ui.save.fire('click');
  assert.equal(ui.requests.length, 1);
  const [[url, request]] = ui.requests;
  assert.equal(url, '/owner/contents');
  assert.equal(request.method, 'POST');
  assert.equal(request.mode, 'same-origin');
  assert.equal(request.redirect, 'manual');
  assert.equal(request.referrer, 'http://localhost/');
  assert.equal(request.referrerPolicy, 'same-origin');
  assert.equal(request.headers['Content-Type'], 'application/json');
  assert.deepEqual(JSON.parse(request.body), {
    csrf: 'token', bottle: bottleIds[0], revision: '1', capacity_ml: 700, remaining_ml: 250,
    status: 'opened', confirm: true,
  });
});

test('remaining feedback revalidates against capacity and status without moving focus', () => {
  const ui = setup();
  ui.left.value = '00'; ui.form.fire('submit'); linked(ui, ui.left, /0 to 700/);
  const link = ui.error.firstElementChild;
  ui.left.value = '800'; ui.left.fire('input'); linked(ui, ui.left, /0 to 700/); quiet(ui, ui.left);
  ui.size.focus(); ui.size.value = '600'; ui.size.fire('input'); linked(ui, ui.left, /0 to 600/); quiet(ui, ui.size);
  assert.equal(ui.error.firstElementChild, link);
  ui.left.value = '500'; ui.left.fire('input'); assert.equal(ui.error.children.length, 0); quiet(ui, ui.size);
  assert.equal(ui.left.hasAttribute('aria-invalid'), false);
  assert.equal(ui.left.hasAttribute('aria-describedby'), false);
  ui.state.value = 'sealed'; ui.form.fire('submit'); linked(ui, ui.left, /equal capacity/);
  ui.state.focus(); ui.state.value = 'finished'; ui.state.fire('change'); linked(ui, ui.left, /must be 0/); quiet(ui, ui.state);
  ui.state.value = 'opened'; ui.state.fire('input'); assert.equal(ui.error.children.length, 0); quiet(ui, ui.state);
  ui.left.value = '0'; ui.form.fire('submit'); linked(ui, ui.left, /at least 1/);
  ui.state.focus(); ui.state.value = 'finished'; ui.state.fire('change'); assert.equal(ui.error.children.length, 0); quiet(ui, ui.state);
});

test('invalid capacity does not dismiss an existing remaining warning', () => {
  const ui = setup();
  ui.left.value = '800'; ui.form.fire('submit'); linked(ui, ui.left, /0 to 700/);
  ui.size.focus(); ui.size.value = '0'; ui.size.fire('input');
  linked(ui, ui.left, /enter a valid capacity/); quiet(ui, ui.size);
  ui.size.value = '900'; ui.size.fire('input');
  assert.equal(ui.error.children.length, 0); assert.equal(ui.left.hasAttribute('aria-invalid'), false); quiet(ui, ui.size);
});

test('Review puts the linked alert immediately after Capacity or Remaining as needed', () => {
  const ui = setup();
  ui.size.value = '0'; ui.form.fire('submit');
  linked(ui, ui.size, /Capacity/);
  assert.equal(ui.size.nextElementSibling?.id, ui.error.id);
  quiet(ui, ui.size);

  ui.size.value = '200'; ui.size.fire('input');
  ui.form.fire('submit');
  assert.equal(ui.size.hasAttribute('aria-invalid'), false);
  assert.equal(ui.size.hasAttribute('aria-describedby'), false);
  linked(ui, ui.left, /0 to 200/);
  assert.equal(ui.left.nextElementSibling?.id, ui.error.id);
  quiet(ui, ui.left);
});

test('invalid Remaining on Review and its warning link reveal the field and alert in order', () => {
  const ui = setup();
  ui.state.focus(); ui.state.value = 'sealed'; ui.state.fire('change');
  assert.equal(ui.error.firstElementChild, null, 'changing Status alone does not start review');
  quiet(ui, ui.state);

  const expected = [
    ['focus', 'remaining', {preventScroll: true}],
    ['scroll', 'contents-error', {block: 'nearest'}],
    ['scroll', 'remaining', {block: 'nearest'}],
  ];
  ui.navigation.length = 0;
  ui.form.fire('submit');
  linked(ui, ui.left, /equal capacity/);
  assert.deepEqual(ui.navigation, expected);
  quiet(ui, ui.left);

  const link = ui.error.firstElementChild;
  link.focus();
  ui.navigation.length = 0;
  assert.equal(link.fire('click').defaultPrevented, true);
  assert.deepEqual(ui.navigation, expected);
  quiet(ui, ui.left);
});

test('correcting Remaining via Status or Capacity never refocuses, scrolls or saves', () => {
  const ui = setup();
  ui.state.value = 'sealed'; ui.state.fire('change'); ui.form.fire('submit');
  linked(ui, ui.left, /equal capacity/);

  ui.state.focus();
  ui.navigation.length = 0;
  ui.state.value = 'finished'; ui.state.fire('change');
  linked(ui, ui.left, /must be 0/);
  ui.state.value = 'opened'; ui.state.fire('change');
  assert.equal(ui.error.firstElementChild, null);
  assert.deepEqual(ui.navigation, []);
  quiet(ui, ui.state);

  ui.state.value = 'sealed'; ui.state.fire('change'); ui.form.fire('submit');
  linked(ui, ui.left, /equal capacity/);
  ui.size.focus();
  ui.navigation.length = 0;
  ui.size.value = '400'; ui.size.fire('input');
  linked(ui, ui.left, /equal capacity/);
  ui.size.value = '300'; ui.size.fire('input');
  assert.equal(ui.error.firstElementChild, null);
  assert.equal(ui.left.hasAttribute('aria-invalid'), false);
  assert.equal(ui.left.hasAttribute('aria-describedby'), false);
  assert.deepEqual(ui.navigation, []);
  quiet(ui, ui.size);

  ui.form.fire('submit');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.requests.length, 0);
});

const saved = 'Changes saved. Return to the collection and clear filters if needed.';
const changed = 'Bottle changed or unavailable. Return to the collection to check the current bottle.';
const uncertain = 'Save not confirmed. Return to the collection and clear filters to check before editing again.';
const nativeUncertain = 'Save not confirmed. Do not resubmit. Keep this review open and compare the same Bottle ID in a fresh Caskhead window on the same collection.';
const stale = 'This bottle changed or was archived. Your changes were not saved. Keep this review open. Check the same Bottle ID in a fresh Caskhead window on the same collection.';

function beginSave(dataset, prepare = () => {}) {
  const reply = Promise.withResolvers();
  const ui = setup(() => reply.promise, dataset);
  prepare(ui);
  ui.form.fire('submit');
  assert.equal(ui.requests.length, 0);
  ui.save.focus();
  ui.save.fire('click');
  assert.equal(ui.result.textContent, 'Saving…');
  assert.equal(ui.edit.disabled, true);
  assert.equal(ui.save.disabled, true);
  assert.deepEqual(ui.result.scrolls, []);
  ui.save.fire('click');
  assert.equal(ui.requests.length, 1);
  return {ui, reply};
}

test('contents marks the form saving before sending and does not treat review as editable', async () => {
  const {ui, reply} = beginSave();
  assert.deepEqual(ui.requestStates, ['saving']);
  ui.left.fire('change');
  assert.equal(ui.form.dataset.draftState, 'saving');
  reply.resolve({type: 'opaqueredirect'});
  await settle();
  ui.left.fire('input');
  assert.equal(Object.hasOwn(ui.form.dataset, 'draftState'), false);
});

test('native 409 keeps a stale, unsaved contents review protected without replaying or navigating', async () => {
  const {ui, reply} = beginSave({nativeDesktop: ''}, ui => {
    ui.size.value = '923';
    ui.left.value = '251';
  });
  const proposed = ui.review.querySelector('#proposed');
  assert.equal(proposed.textContent, 'Change to: Opened · 251 of 923 mL remaining (27%)');
  const focusCount = ui.result.focusCount;
  ui.navigation.length = 0;
  reply.resolve({status: 409, text() { assert.fail('a conflict body must not be read'); }});
  await settle();

  assert.equal(ui.form.dataset.draftState, 'dirty');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.fields.hidden, true);
  assert.equal(ui.fields.disabled, true);
  assert.equal(ui.review.querySelector('h2').textContent, 'Proposed contents (not saved)');
  assert.equal(ui.main.querySelector('#contents-bottle-label').textContent, 'When opened (may be out of date):');
  assert.equal(proposed.textContent, 'Change to: Opened · 251 of 923 mL remaining (27%)');
  assert.equal(ui.main.querySelector('#current-bottle').textContent, identityFor(bottleIds[0]));
  assert.equal(ui.result.textContent, stale);
  for (const value of [name, brand, volume, shelf, releaseText, bottleIds[0], '251', '923', 'Opened']) {
    assert.ok(!ui.result.textContent.includes(value), 'recovery must not repeat private values');
  }
  assert.equal(ui.active(), ui.result);
  assert.equal(ui.result.focusCount, focusCount);
  assert.equal(ui.edit.disabled, true);
  assert.equal(ui.save.disabled, true);
  ui.edit.fire('click');
  ui.save.fire('click');
  ui.form.fire('submit');
  assert.equal(ui.review.hidden, false);
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.location.href, 'http://localhost/owner/collection');
  assert.deepEqual(ui.navigation, [['scroll', 'result', {block: 'nearest'}]]);
});

for (const [outcome, respond] of [
  ['lost reply', reply => reply.reject(new Error('lost reply'))],
  ['timeout', reply => reply.resolve({status: 408})],
  ['unexpected success', reply => reply.resolve({status: 200})],
  ['server error', reply => reply.resolve({status: 500})],
]) {
  test(`native ${outcome} keeps the exact bottle and proposal readable and locked`, async () => {
    const {ui, reply} = beginSave(nativeDataset, ui => { ui.left.value = '251'; });
    const current = ui.main.querySelector('#current-bottle');
    const proposed = ui.review.querySelector('#proposed');
    respond(reply);
    await settle();
    assert.equal(ui.result.textContent, nativeUncertain);
    assert.equal(ui.main.querySelector('#contents-bottle-label').textContent, 'When opened (may be out of date):');
    assert.equal(ui.form.dataset.draftState, 'uncertain');
    assert.equal(current.textContent, identityFor(bottleIds[0]));
    assert.equal(current.closest('#result'), null);
    assert.equal(proposed.textContent, 'Change to: Opened · 251 of 700 mL remaining (36%)');
    assert.equal(proposed.closest('#result'), null);
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.fields.hidden, true);
    assert.equal(ui.fields.disabled, true);
    assert.equal(ui.edit.disabled, true);
    assert.equal(ui.save.disabled, true);
    ui.edit.fire('click'); ui.save.fire('click'); ui.form.fire('submit');
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.review.hidden, false);
    assert.equal(ui.location.href, 'http://localhost/owner/collection');
  });
}

for (const [outcome, respond] of [
  ['conflict', reply => reply.resolve({status: 409})],
  ['lost reply', reply => reply.reject(new Error('lost reply'))],
]) {
  test(`native contents ${outcome} cannot update the review after the draft guard confirms leaving`, async () => {
    const {ui, reply} = beginSave(nativeDataset);
    ui.returnLink.focus();
    // The shared link guard sets this before navigating, while the form is still connected.
    ui.form.dataset.leaveRequested = 'true';
    assert.equal(ui.form.isConnected, true);
    ui.navigation.length = 0;

    respond(reply);
    await settle();
    assert.equal(ui.result.textContent, 'Saving…');
    assert.equal(ui.review.querySelector('h2').textContent, 'Confirm correction');
    assert.equal(ui.main.querySelector('#contents-bottle-label').textContent, 'Current bottle:');
    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.equal(ui.active(), ui.returnLink);
    assert.deepEqual(ui.navigation, []);
    assert.equal(ui.requests.length, 1);
  });
}

for (const [outcome, respond, message, draftState = 'uncertain', dataset] of [
  ['success', reply => reply.resolve({type: 'opaqueredirect'}), saved, null],
  ['browser 409', reply => reply.resolve({status: 409}), changed],
  ['native 409', reply => reply.resolve({status: 409}), stale, 'dirty', nativeDataset],
  ['browser 404', reply => reply.resolve({status: 404}), changed],
  ['native 404', reply => reply.resolve({status: 404}), changed, 'uncertain', nativeDataset],
  ['native timeout', reply => reply.resolve({status: 408}), nativeUncertain, 'uncertain', nativeDataset],
  ['native network failure', reply => reply.reject(new Error('lost reply')), nativeUncertain, 'uncertain', nativeDataset],
  ['network failure', reply => reply.reject(new Error('lost reply')), uncertain],
  ['browser 401', reply => reply.resolve({status: 401}), 'Session expired. Restart Caskhead to sign in.'],
  ['native 401', reply => reply.resolve({status: 401}), nativeRecovery, 'uncertain', nativeDataset],
  ['unexpected 200', reply => reply.resolve({status: 200}), uncertain],
]) {
  test(`delayed ${outcome} updates status without pulling focus or scrolling away from Return`, async () => {
    const {ui, reply} = beginSave(dataset);
    ui.returnLink.focus();
    const focusCount = ui.result.focusCount;
    respond(reply);
    await settle();
    assert.equal(ui.result.textContent, message);
    assert.equal(ui.review.querySelector('h2').textContent, message === stale ? 'Proposed contents (not saved)' : 'Confirm correction');
    assert.equal(ui.main.querySelector('#contents-bottle-label').textContent, [stale, nativeUncertain].includes(message) ? 'When opened (may be out of date):' : 'Current bottle:');
    if (draftState) assert.equal(ui.form.dataset.draftState, draftState);
    else assert.equal(Object.hasOwn(ui.form.dataset, 'draftState'), false);
    assert.equal(ui.active(), ui.returnLink, 'settlement must preserve focus on Return');
    assert.equal(ui.result.focusCount, focusCount);
    assert.deepEqual(ui.result.scrolls, []);
    assert.deepEqual(ui.returnLink.scrolls, [{block: 'nearest'}]);
    ui.save.fire('click');
    assert.equal(ui.requests.length, 1, 'no automatic retry or repeated confirmation');
  });
}

test('Saving takes focus and settlement scrolls the still-focused status without refocusing it', async () => {
  const {ui, reply} = beginSave();
  assert.equal(ui.active(), ui.result);
  const focusCount = ui.result.focusCount;
  reply.resolve({type: 'opaqueredirect'});
  await settle();
  assert.equal(ui.result.textContent, saved);
  assert.equal(ui.active(), ui.result);
  assert.equal(ui.result.focusCount, focusCount);
  assert.deepEqual(ui.result.scrolls, [{block: 'nearest'}]);
  assert.equal(ui.requests.length, 1);
});

test('contents review retains identity and navigation; an uncertain reply leaves header focus alone', async () => {
  const reply = Promise.withResolvers();
  const ui = setup(() => reply.promise);
  const collection = ui.navLink('/owner/collection');
  assert.ok(collection, 'Collection is available before review');
  assert.equal(ui.active(), ui.main.querySelector('h1'));
  ui.form.fire('submit');
  assert.equal(ui.active(), ui.review.querySelector('h2'));
  assert.deepEqual(ui.active().scrolls, [{block: 'nearest'}]);
  assert.equal(ui.main.querySelector('#current-bottle').textContent, identityFor(bottleIds[0]));
  assert.equal(ui.navLink('/owner/collection'), collection);
  assert.equal(ui.requests.length, 0, 'review does not write');
  ui.save.fire('click');
  assert.equal(ui.active(), ui.result);
  collection.focus();
  ui.navigation.length = 0;
  reply.reject(new Error('lost reply'));
  await settle();
  assert.equal(ui.result.textContent, uncertain);
  assert.equal(ui.active(), collection);
  assert.deepEqual(ui.navigation, []);
  ui.save.fire('click');
  assert.equal(ui.requests.length, 1, 'lost reply does not enable another POST');
});

test('delayed contents save does not scroll an unfocused document', async () => {
  const {ui, reply} = beginSave();
  assert.equal(ui.active(), ui.result);
  ui.blurPage();
  ui.navigation.length = 0;
  reply.resolve({type: 'opaqueredirect'});
  await settle();
  assert.equal(ui.result.textContent, saved);
  assert.equal(ui.active(), ui.result);
  assert.deepEqual(ui.navigation, []);
});

test('settlement leaves unrelated focus and scroll position alone', async () => {
  const {ui, reply} = beginSave();
  const heading = ui.main.querySelector('h1');
  heading.focus();
  reply.resolve({type: 'opaqueredirect'});
  await settle();
  assert.equal(ui.active(), heading);
  for (const element of [heading, ui.result, ui.returnLink]) assert.deepEqual(element.scrolls, []);
});

test('a detached editor ignores a delayed reply without changing status or scrolling', async () => {
  const {ui, reply} = beginSave();
  // Keep the simulated active element stale to exercise the connectivity guard independently.
  ui.result.focus();
  const focusCount = ui.result.focusCount;
  ui.main.replaceChildren();
  assert.equal(ui.result.isConnected, false);
  assert.equal(ui.form.isConnected, false);
  ui.navigation.length = 0;
  reply.resolve({type: 'opaqueredirect'});
  await settle();
  assert.equal(ui.result.textContent, 'Saving…');
  assert.equal(ui.form.dataset.draftState, 'saving');
  assert.equal(ui.result.focusCount, focusCount);
  assert.deepEqual(ui.result.scrolls, []);
  assert.deepEqual(ui.navigation, []);
  assert.equal(ui.requests.length, 1);
});

for (const [outcome, respond, dataset] of [
  ['success', reply => reply.resolve({type: 'opaqueredirect'})],
  ['failure', reply => reply.reject(new Error('lost reply'))],
  ['native 409', reply => reply.resolve({status: 409}), nativeDataset],
]) {
  test(`pagehide suppresses delayed ${outcome} even if the editor is still connected`, async () => {
    const {ui, reply} = beginSave(dataset);
    ui.returnLink.focus();
    ui.leavePage();
    assert.equal(ui.form.isConnected, true);
    ui.navigation.length = 0;
    respond(reply);
    await settle();
    assert.equal(ui.result.textContent, 'Saving…');
    assert.equal(ui.form.dataset.draftState, 'saving');
    assert.equal(ui.active(), ui.returnLink);
    assert.deepEqual(ui.navigation, []);
    assert.equal(ui.requests.length, 1);
  });
}
