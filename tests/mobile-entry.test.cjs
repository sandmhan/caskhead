const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const test = require('node:test');
const {runInNewContext} = require('node:vm');

const asset = name => readFileSync(join(__dirname, '../src/web', name), 'utf8');
const prefix = 'phone-entry-';
const fieldIds = ['name', 'brand', 'capacity', 'location'];
const strengthIds = ['age', 'abv'];
const priceIds = ['amount', 'currency'];
const strengthControls = strengthIds.flatMap(id => [id, `${id}-field`, `${id}-hint`, `${id}-review`, `${id}-value`]);
const purchaseDateControls = ['purchased', 'purchased-hint', 'purchased-value'];
const barcodeIds = ['barcode', 'barcode-hint', 'barcode-format', 'barcode-digits', 'barcode-check',
  'barcode-error', 'barcode-error-link', 'barcode-result'];
const controls = [
  'title', 'jump', 'form', 'fields', 'error', 'error-link', 'result', 'review', 'review-title',
  ...fieldIds, ...fieldIds.map(field => `${field}-value`), 'edit', 'save', ...barcodeIds,
  'matches', 'choice', 'legend', 'reviewed-code', 'camera-file', 'camera-button', 'camera-result',
  'name-field', 'brand-field', 'matched-identity', 'matched-name', 'matched-brand',
];
const scanIds = ['scan-file', 'scan-button', 'scan-status'];
const labelIds = ['label-panel', 'label-file', 'label-read', 'label-status', 'label-results', 'label-text', 'label-options',
  'label-clear', 'label-photo', 'label-canvas', 'label-attach', 'label-photo-review'];

function setup({random = bytes => bytes.set(Array.from(bytes, (_, i) => i + 0xc0)), fetch, convert, jpegBrowser, labelMarkup = false, labelEnabled = false, explicitChoice = false} = {}) {
  const state = {mounted: null, focused: null, documentFocused: true, visibility: 'visible', actions: [], randomCalls: 0};
  class Element extends EventTarget {
    attributes = new Map();
    disabled = false;
    hidden = false;
    readOnly = false;
    value = '';
    children = [];
    #text = '';

    get textContent() { return this.#text + this.children.map(child => child.textContent).join(''); }
    set textContent(value) { this.#text = value; this.children = []; }
    append(...nodes) { this.children.push(...nodes); }
    replaceChildren(...nodes) { this.textContent = ''; this.append(...nodes); }
    contains(node) { return this === node || this.children.some(child => child.contains(node)); }

    constructor(id, tagName) {
      super();
      this.id = id;
      this.tagName = tagName;
    }
    setAttribute(name, value) { this.attributes.set(name, value); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    hasAttribute(name) { return this.attributes.has(name); }
    removeAttribute(name) { this.attributes.delete(name); }
    focus({preventScroll} = {}) {
      state.focused = this;
      state.actions.push(['focus', this.id, preventScroll]);
    }
    scrollIntoView({block}) {
      assert.equal(block, 'nearest');
      state.actions.push(['scroll', this.id, block]);
    }
    set innerHTML(_) { assert.fail('Use textContent for catalog and review labels'); }
    fire(type, target = this) {
      const event = new Event(type, {cancelable: true});
      if (target !== this) Object.defineProperty(event, 'target', {value: target});
      this.dispatchEvent(event);
      return event.defaultPrevented;
    }
  }

  class Select extends Element {
    selectedIndex = -1;
    options = [];

    constructor(id) {
      super(id);
      delete this.value;
    }
    get value() { return this.options[this.selectedIndex]?.value ?? ''; }
    set value(value) { this.selectedIndex = this.options.findIndex(option => option.value === value); }
    replaceChildren(...options) {
      this.options = options;
      this.selectedIndex = options.length ? 0 : -1;
    }
  }

  const template = {
    hasAttribute: name => labelEnabled && name === 'data-label-reader',
    content: {
      cloneNode(deep) {
        assert.equal(deep, true);
        const nodes = Object.fromEntries([...controls, ...scanIds, ...strengthControls, ...purchaseDateControls, 'amount', 'amount-hint', 'price-value']
          .map(id => [id, new Element(prefix + id)]));
        // A text input's value sanitization removes CR and LF, as in WebKit.
        for (const id of ['name', 'brand']) {
          let value = '';
          Object.defineProperty(nodes[id], 'value', {
            get: () => value,
            set: text => { value = String(text).replace(/[\r\n]/g, ''); },
          });
        }
        nodes['matched-identity'].hidden = true;
        nodes['matched-identity'].append(nodes['matched-name'], nodes['matched-brand']);
        nodes.currency = new Select(prefix + 'currency');
        nodes.currency.replaceChildren(...['', 'JPY', 'USD'].map(value => ({value})));
        nodes.amount.setAttribute('aria-describedby', nodes['amount-hint'].id);
        nodes['scan-file'].files = [];
        nodes['camera-file'].files = [];
        if (labelMarkup) {
          for (const id of labelIds) nodes[id] = new Element(prefix + id);
          nodes['label-file'].files = [];
          nodes['label-attach'].checked = false;
          nodes['label-canvas'].getContext = () => ({drawImage() { state.previewDrawn = true; }});
          nodes['label-panel'].hidden = nodes['label-results'].hidden = nodes['label-photo'].hidden = true;
          nodes['label-results'].append(nodes['label-text'], nodes['label-options']);
          nodes['label-panel'].append(nodes['label-file'], nodes['label-read'], nodes['label-status'], nodes['label-results']);
        }
        nodes.choice = new Select(prefix + 'choice');
        if (explicitChoice) nodes.choice.setAttribute('data-explicit-choice', '');
        nodes.review.hidden = nodes.matches.hidden = nodes['reviewed-code'].hidden = true;
        nodes.legend.textContent = 'New release and sealed bottle';
        nodes['review-title'].textContent = 'Confirm new release and sealed bottle';
        for (const id of ['barcode-format', 'barcode-digits']) {
          nodes[id].setAttribute('aria-describedby', nodes['barcode-hint'].id);
        }
        for (const id of [...strengthIds, 'purchased']) nodes[id].setAttribute('aria-describedby', nodes[`${id}-hint`].id);
        nodes.form.reset = () => [...fieldIds, ...strengthIds, 'purchased', ...priceIds].forEach(id => { nodes[id].value = ''; });
        return {
          firstElementChild: {
            nodes,
            querySelector(selector) {
              const node = Object.values(nodes).find(el => `#${el.id}` === selector);
              assert.ok(node, `Missing fixture control: ${selector}`);
              return node;
            },
            remove() { if (state.mounted === this) state.mounted = null; },
          },
        };
      },
    },
    after(entry) { state.mounted = entry; },
  };
  const pin = new Element('pairing-pin');
  const pair = new Element('pairing-form');
  const pairButton = new Element('pair');
  const pairStatus = new Element('pairing-status');
  const pairTitle = new Element('pairing-title');
  const pairHint = new Element('pairing-hint');
  pairTitle.textContent = 'Pair this phone with Caskhead';
  const pairing = {content: {querySelector: () => pair}, replaceWith() {}};
  pair.querySelector = selector => ({'#pairing-pin': pin, button: pairButton})[selector];
  pin.setAttribute('aria-describedby', pairHint.id);
  const elements = {'mobile-entry': template, 'pairing-template': pairing, 'pairing-status': pairStatus,
    [pairTitle.id]: pairTitle, [pairHint.id]: pairHint};
  const scripts = ['price.js', ...(jpegBrowser ? ['mobile-jpeg.js', 'mobile-convert.js'] : [])];
  scripts.push('label-review.js', 'mobile-entry.js');
  if (fetch) scripts.push('mobile-pair.js');
  const view = Object.assign(new EventTarget(), {location: new URL('http://192.168.1.10:8080/'), fetch});
  const mount = runInNewContext([...scripts.map(asset), 'mountPhoneEntry'].join('\n'), {
    document: {
      location: view.location,
      get activeElement() { return state.focused; },
      get visibilityState() { return state.visibility; },
      hasFocus() { return state.documentFocused; },
      createElement(tag) {
        if (tag === 'canvas' && jpegBrowser) return jpegBrowser.canvas;
        assert.ok(['option', 'li', 'button'].includes(tag), `Unexpected element: ${tag}`);
        return new Element('', tag);
      },
      getElementById(id) {
        if (id === 'phone-entry-choice') return state.mounted?.nodes.choice ?? null;
        return id === 'phone-entry' ? state.mounted : elements[id] ?? null;
      },
    },
    window: view,
    TextEncoder,
    AbortController,
    ArrayBuffer,
    Blob,
    createImageBitmap: jpegBrowser?.decode,
    ...(jpegBrowser ? {} : {phoneJpegPng: convert}),
    crypto: {
      getRandomValues(bytes) {
        assert.ok([16, 32].includes(bytes.length));
        state.randomCalls++;
        random(bytes);
        return bytes;
      },
    },
  });
  return {mount, state, view, pairing: {form: pair, title: pairTitle, hint: pairHint},
    pairStatus,
    pairPhone() { pin.value = '00012345'; assert.equal(pair.fire('submit'), true); }};
}

test('phone scan applies brand and only includes the preview in an explicitly opted-in confirmed draft', async () => {
  const thumbnail = '89504e470d0a1a0a0000000d49484452000000010000000108000000003a7e9b550000000a49444154789c6360020000040003726e2c180000000049454e44ae426082';
  for (const attach of [false, true, 'discard']) {
    const posted = [];
    const jpegBrowser = {decode: async () => ({width: 1, height: 1, close() {}})};
    const {mount, state} = setup({labelMarkup: true, jpegBrowser});
    mount(payload => { posted.push(payload); return 201; }, undefined, undefined, undefined, async () => ({
      status: 200, text: 'Brand: North Oak\n75 cl', names: [],
      brands: [{value: 'North Oak', source: 'Brand: North Oak'}],
      age_years: [], abv: [], volume_ml: [{value: 750, source: '75 cl'}], thumbnail_png: thumbnail,
    }));
    const nodes = state.mounted.nodes;
    fill(nodes);
    nodes['label-file'].files = [png];
    nodes['label-read'].fire('click');
    await turn();
    assert.equal(nodes['label-photo'].hidden, false);
    assert.equal(state.previewDrawn, true);
    assert.equal(nodes['label-attach'].checked, false);
    const brand = nodes['label-options'].children.flatMap(row => row.children).find(button => button.textContent.startsWith('Use Brand:'));
    assert.ok(brand);
    brand.fire('click');
    assert.equal(nodes.brand.value, 'North Oak');
    nodes.brand.value = 'Corrected brand';
    nodes['label-attach'].checked = Boolean(attach);
    if (attach === 'discard') nodes['label-clear'].fire('click');
    review(nodes);
    assert.equal(posted.length, 0);
    nodes.edit.fire('click');
    review(nodes);
    nodes.save.fire('click');
    await turn();
    assert.equal(posted.length, 1);
    assert.equal(posted[0].brand, 'Corrected brand');
    assert.equal(posted[0].thumbnail_png, attach === true ? thumbnail : undefined);
  }
});

function fill(nodes, {name = 'Cask sample', brand = '', capacity = '750', location = '', age = '', abv = '', purchased = ''} = {}) {
  for (const [id, value] of Object.entries({name, brand, capacity, location, age, abv, purchased})) nodes[id].value = value;
}

function review(nodes) {
  assert.equal(nodes.form.fire('submit'), true, 'native form submission is cancelled');
  assert.equal(nodes.review.hidden, false);
}

function turn() {
  return new Promise(resolve => setImmediate(resolve));
}

test('HTML contains only an inert template with named controls and live feedback', () => {
  const html = asset('mobile-entry.html').trim();
  assert.match(html, /^<template id="mobile-entry">[\s\S]*<\/template>$/);
  assert.doesNotMatch(html, /<script\b|\s(?:src|action|on\w+)\s*=/i);
  for (const id of controls) assert.ok(html.includes(`id="${prefix}${id}"`), id);
  for (const id of fieldIds) assert.ok(html.includes(`for="${prefix}${id}"`), id);
  assert.match(html, /<input\b[^>]*id="phone-entry-name"[^>]*\brequired\b/);
  assert.match(html, /<input\b[^>]*id="phone-entry-capacity"[^>]*inputmode="numeric"[^>]*\brequired\b/);
  const review = html.match(/<section\b[^>]*id="phone-entry-review"[^>]*>[\s\S]*?<\/section>/)?.[0];
  assert.ok(review);
  assert.match(review, /^<section\b[^>]*\bhidden\b/);
  assert.match(review, /^<section\b[^>]*aria-labelledby="phone-entry-review-title"/);
  assert.match(review, /<h3\b[^>]*id="phone-entry-review-title"[^>]*tabindex="-1"/);
  assert.match(html, /id="phone-entry-error"[^>]*role="alert"/);
  assert.match(html, /id="phone-entry-result"[^>]*role="status"[^>]*tabindex="-1"/);
});

test('Jump to bottle details is a non-submit button immediately after the phone entry title', () => {
  const html = asset('mobile-entry.html');
  assert.match(html, /<h2\b[^>]*id="phone-entry-title"[^>]*>[^<]*<\/h2>\s*<button\b(?=[^>]*\bid="phone-entry-jump")(?=[^>]*\btype="button")[^>]*>Jump to bottle details<\/button>/);
});

function barcode(nodes) {
  const get = id => nodes[`barcode-${id}`];
  const format = get('format');
  const digits = get('digits');
  return {
    format, digits, button: get('check'), hint: get('hint'), error: get('error'),
    link: get('error-link'), result: get('result'),
    choose(value) { format.value = value; format.fire('change'); },
    type(value) { digits.value = value; digits.fire('input'); },
    check() { get('check').fire('click'); },
  };
}

function camera(nodes) {
  const file = nodes['camera-file'];
  return {
    file, result: nodes['camera-result'],
    choose(selected) { file.files = [selected]; file.value = 'selected'; file.fire('change'); },
    scan() { nodes['camera-button'].fire('click'); },
  };
}

const jpegFile = {type: 'image/jpeg', size: 120};

function assertLinkedError(code, input) {
  assert.equal(input.getAttribute('aria-invalid'), 'true');
  assert.equal(input.getAttribute('aria-describedby'), `${code.hint.id} ${code.error.id}`);
  assert.equal(code.link.getAttribute('href'), `#${input.id}`);
  assert.notEqual(code.link.textContent, '');
}

function assertNoBarcodeError(code) {
  assert.equal(code.link.getAttribute('href'), null);
  assert.equal(code.link.textContent, '');
  for (const input of [code.format, code.digits]) {
    assert.equal(input.getAttribute('aria-invalid'), null);
    assert.equal(input.getAttribute('aria-describedby'), code.hint.id);
  }
}

test('barcode controls are labelled and separate from bottle submission', () => {
  const html = asset('mobile-entry.html');
  const [panel] = html.match(/<fieldset id="phone-entry-barcode"[\s\S]*?<\/fieldset>/) ?? [];
  assert.ok(panel);
  assert.ok(!html.match(/<form\b[\s\S]*?<\/form>/)[0].includes(panel));
  assert.match(panel, /<legend>[^<]*barcode/i);
  assert.deepEqual([...panel.matchAll(/<option value="([^"]*)"/g)].map(match => match[1]),
    ['', 'UPC_A', 'UPC_E', 'EAN_8', 'EAN_13']);
  assert.match(panel, /<label for="phone-entry-barcode-format"/);
  assert.match(panel, /<label for="phone-entry-barcode-digits"/);
  assert.match(panel, /id="phone-entry-barcode-digits"[^>]*type="text"[^>]*inputmode="numeric"/);
  assert.match(panel, /id="phone-entry-barcode-check"[^>]*type="button"/);
  assert.match(panel, /id="phone-entry-barcode-error"[^>]*role="alert"/);
  assert.match(panel, /id="phone-entry-barcode-result"[^>]*role="status"/);
  assert.match(panel, /(?:local|catalog|collection)/i);
  assert.doesNotMatch(panel, /not saved or looked up/i);
  const [chooser] = panel.match(/<(\w+)\b(?=[^>]*\bid="phone-entry-matches")(?=[^>]*\bhidden\b)[^>]*>[\s\S]*?<\/\1>/) ?? [];
  assert.ok(chooser, 'match controls are initially hidden inside the barcode fieldset');
  assert.match(chooser, /<label\b[^>]*for="phone-entry-choice"/);
  assert.match(chooser, /<select\b[^>]*id="phone-entry-choice"[^>]*>\s*<\/select>/);
  assert.match(html, /<legend id="phone-entry-legend"/);
  assert.match(html, /<p\b[^>]*id="phone-entry-reviewed-code"[^>]*\bhidden\b/);
});

test('only Check with an explicit format sends unchanged digit strings, including ambiguous eight digits', async () => {
  const {mount, state} = setup();
  const cases = [
    ['EAN_8', '00000116', '00000000000116'],
    ['UPC_E', '00000116', '00000100000016'],
    ['UPC_A', '012000003455', '00012000003455'],
    ['EAN_13', '0012000003455', '00012000003455'],
  ];
  const requests = [];
  const cleanup = mount(() => assert.fail('barcode check must not save'), async payload => {
    requests.push(structuredClone(payload));
    return {status: 200, text: cases.find(([format]) => format === payload.format)?.[2], choices: []};
  });
  const {nodes} = state.mounted;
  const code = barcode(nodes);
  code.type('00000116');
  code.check();
  assertLinkedError(code, code.format);
  assert.equal(state.focused, code.format);
  assert.equal(requests.length, 0);
  code.choose('EAN_8');
  assertNoBarcodeError(code);
  code.type('0000011');
  code.check();
  assertLinkedError(code, code.digits);
  const message = code.link.textContent;
  for (const invalid of ['０0000116', '0000011\n', '0000011\u2028', ' 0000116', '000011']) {
    code.type(invalid);
    assertLinkedError(code, code.digits);
    assert.equal(code.link.textContent, message);
  }
  nodes.name.focus();
  assert.equal(code.link.fire('click'), true);
  assert.equal(state.focused, code.digits);
  assert.equal(requests.length, 0);

  code.format.focus();
  code.choose('EAN_13');
  assertLinkedError(code, code.digits);
  assert.match(code.link.textContent, /13 digits/);
  assert.equal(state.focused, code.format);
  code.type('00000116');
  assertLinkedError(code, code.digits);
  code.choose('UPC_E');
  assertNoBarcodeError(code);
  assert.equal(requests.length, 0);

  for (const [format, digits, gtin14] of cases) {
    const before = requests.length;
    code.choose(format);
    code.type(digits);
    assertNoBarcodeError(code);
    assert.equal(requests.length, before, 'editing sends nothing');
    code.check();
    code.check();
    await turn();
    assert.ok(code.result.textContent.includes(`GTIN-14: ${gtin14}`));
    assert.match(code.result.textContent, /no .*match.*manual/i);
    assert.equal(nodes.matches.hidden, true);
    assert.equal(requests.length, before + 1);
    assert.deepEqual(requests.at(-1), {format, digits});
  }
  assert.equal(state.randomCalls, 0);
  assert.equal(nodes.review.hidden, true);
  cleanup();
});

test('422 links the invalid barcode without taking focus or blocking a manual bottle save', async () => {
  const {mount, state} = setup();
  const saves = [];
  const cleanup = mount(async draft => { saves.push(structuredClone(draft)); return 201; },
    async () => ({status: 422, text: '<unsafe response>'}));
  const {nodes} = state.mounted;
  const code = barcode(nodes);
  code.choose('UPC_E');
  code.type('00000117');
  code.check();
  nodes.name.focus();
  await turn();
  assertLinkedError(code, code.digits);
  assert.match(code.link.textContent, /invalid/i);
  assert.doesNotMatch(code.link.textContent, /unsafe/);
  assert.equal(state.focused, nodes.name);
  fill(nodes);
  nodes.form.fire('input', nodes.name);
  assertLinkedError(code, code.digits);
  assert.equal(saves.length, 0);
  code.type('00000116');
  assertNoBarcodeError(code);
  code.type('00000117');
  code.check();
  await turn();
  assertLinkedError(code, code.digits);
  review(nodes);
  assert.equal(nodes.review.hidden, false);
  nodes.save.fire('click');
  await turn();
  assert.equal(code.digits.value, '', 'do not carry a previous barcode into the next purchase');
  assert.equal(code.format.value, '');
  assertNoBarcodeError(code);
  assert.deepEqual(saves, [{
    draft: 'c0c1c2c3c4c546c788c9cacbcccdcecfd0d1d2d3d4d546d798d9dadbdcdddedf',
    confirm: true, name: 'Cask sample', brand: '', capacity_ml: 750, location: '',
  }]);
  cleanup();
});

const GTIN = '00000100000016';
const originalCode = {format: 'UPC_E', digits: '00000116'};
const single = {
  release: '00000000000000000000000000000001', revision: '9007199254740993',
  name: 'Sample <Rye>', brand: 'A & B <b>', package_ml: 750,
};
const matches = (...choices) => ({status: 200, text: GTIN, choices});

test('only Scan JPEG converts and uploads; the decoded barcode uses the same catalog lookup as PNG', async () => {
  const png = new Blob(['converted'], {type: 'image/png'});
  const conversions = [], uploads = [], checks = [];
  const {mount, state} = setup({convert: async file => { conversions.push(file); return png; }});
  const noSave = () => assert.fail('not saving');
  const cleanup = mount(noSave, async payload => {
    checks.push(structuredClone(payload));
    return matches(single);
  }, noSave, async (blob, signal) => {
    assert.equal(blob, png);
    assert.equal(signal.aborted, false);
    uploads.push(blob);
    return decoded;
  });
  const {nodes} = state.mounted;
  const code = barcode(nodes);
  const photo = camera(nodes);
  fill(nodes, {name: 'Manual draft'});
  photo.choose(jpegFile);
  assert.deepEqual(conversions, []);
  assert.deepEqual(uploads, []);
  photo.scan();
  photo.scan();
  await turn();
  assert.deepEqual(conversions, [jpegFile]);
  assert.deepEqual(uploads, [png]);
  assert.equal(code.format.value, 'UPC_E');
  assert.equal(code.digits.value, '00000116');
  assert.match(photo.result.textContent, /read from JPEG/i);
  assert.equal(nodes.review.hidden, true);
  assert.deepEqual(checks, [originalCode]);
  assert.equal(nodes.name.value, single.name);
  cleanup();
});

test('a pending catalog lookup cannot restore an old match after scanning a new code', async () => {
  let finishLookup;
  const {mount, state} = setup({convert: async () => 'PNG'});
  const unused = () => assert.fail('not saving');
  const cleanup = mount(unused, ({format}) => format === 'EAN_8'
    ? new Promise(resolve => { finishLookup = resolve; }) : matches(), unused, async () => decoded);
  const {nodes} = state.mounted;
  fill(nodes, {name: 'Manual draft'});
  const code = barcode(nodes);
  code.choose('EAN_8');
  code.type('00000116');
  code.check();
  assert.equal(typeof finishLookup, 'function');
  const photo = camera(nodes);
  photo.choose(jpegFile);
  photo.scan();
  await turn();
  finishLookup({status: 200, text: '00000000000116', choices: [single]});
  await turn();
  assert.equal(code.format.value, 'UPC_E');
  assert.equal(code.digits.value, '00000116');
  assert.equal(nodes.name.value, 'Manual draft');
  assert.equal(nodes.matches.hidden, true);
  cleanup();
});

for (const reason of ['file change', 'PNG selection', 'draft edit', 'typed edit', 'check', 'review', 'page exit']) {
  test(`JPEG scan cannot upload or apply a stale result after ${reason}`, async () => {
    for (const phase of ['conversion', 'upload']) {
      let finishConvert, finishScan, uploadSignal;
      const {mount, state} = setup({convert: () => new Promise(resolve => { finishConvert = resolve; })});
      const noSave = () => assert.fail('not saving');
      const cleanup = mount(noSave, async () => matches(), noSave, (_png, signal) => {
        uploadSignal = signal;
        return new Promise(resolve => { finishScan = resolve; });
      });
      const {nodes} = state.mounted;
      const code = barcode(nodes);
      const photo = camera(nodes);
      fill(nodes);
      code.choose('EAN_8');
      code.type('00000117');
      photo.choose(jpegFile);
      photo.scan();
      assert.equal(typeof finishConvert, 'function');
      if (phase === 'upload') {
        finishConvert('PNG');
        await turn();
        assert.equal(uploadSignal.aborted, false);
      }
      switch (reason) {
        case 'file change': photo.choose({...jpegFile}); break;
        case 'PNG selection': scanner(nodes).choose(png); break;
        case 'draft edit': nodes.form.fire('input', nodes.location); break;
        case 'typed edit': code.type('00000118'); break;
        case 'check': code.check(); break;
        case 'review': review(nodes); nodes.edit.fire('click'); break;
        case 'page exit': cleanup(); break;
      }
      if (phase === 'upload') {
        assert.equal(uploadSignal.aborted, true);
        finishScan(decoded);
      } else {
        finishConvert('PNG');
      }
      await turn();
      if (phase === 'conversion') assert.equal(uploadSignal, undefined);
      assert.equal(code.format.value, 'EAN_8');
      assert.equal(code.digits.value, reason === 'typed edit' ? '00000118' : '00000117');
      if (reason !== 'page exit') assert.equal(photo.result.textContent, '');
      cleanup();
    }
  });
}

for (const [respond, expected] of [
  [{status: 204}, /no readable.*barcode/i],
  [{status: 403}, /fresh pin/i],
  [{status: 429}, /busy/i],
  [{status: 200, format: 'UPC_E', gtin14: GTIN, digits: '0000116\n'}, /scan could not/i],
  [new Error('private conversion error'), /could not.*jpeg/i],
]) {
  test(`JPEG outcome ${respond.status ?? 'conversion failure'} preserves manual entry`, async () => {
    let uploads = 0;
    const {mount, state} = setup({convert: async () => {
      if (respond instanceof Error) throw respond;
      return 'PNG';
    }});
    const unused = () => assert.fail('not saving or checking');
    const cleanup = mount(unused, unused, unused, async () => { uploads++; return respond; });
    const {nodes} = state.mounted;
    const photo = camera(nodes);
    const code = barcode(nodes);
    code.choose('EAN_8');
    code.type('00000117');
    photo.choose(jpegFile);
    photo.scan();
    await turn();
    assert.match(photo.result.textContent, expected);
    assert.doesNotMatch(photo.result.textContent, /private conversion error/);
    assert.equal(uploads, respond instanceof Error ? 0 : 1);
    assert.equal(code.format.value, 'EAN_8');
    assert.equal(code.digits.value, '00000117');
    fill(nodes);
    review(nodes);
    cleanup();
  });
}

for (const [outcome, respond, expected] of [
  ['403', async () => ({status: 403}), /pair again/i],
  ['overlong 200', async () => ({status: 200, text: '00000000000116\n'}), /check could not be confirmed/i],
  ['nondigit 200', async () => ({status: 200, text: 'not-a-gtin-123', choices: []}), /check could not be confirmed/i],
  ['missing choices', async () => ({status: 200, text: GTIN}), /check could not be confirmed/i],
  ['numeric revision', async () => matches({...single, revision: 1}), /check could not be confirmed/i],
  ['choice limit', async () => ({status: 409}), /check could not be confirmed/i],
  ['unexpected status', async () => ({status: 500}), /check could not be confirmed/i],
  ['network loss', async () => { throw new Error('private failure'); }, /check could not be confirmed/i],
]) {
  test(`${outcome} reports barcode recovery without retrying or blocking bottle review`, async () => {
    const {mount, state} = setup();
    let checks = 0;
    const cleanup = mount(() => assert.fail('not saving'), () => { checks++; return respond(); });
    const {nodes} = state.mounted;
    const code = barcode(nodes);
    code.choose('EAN_8');
    code.type('00000116');
    code.check();
    await turn();
    assert.match(code.result.textContent, expected);
    assert.doesNotMatch(code.result.textContent, /00000000000116|not-a-gtin|private failure/);
    assertNoBarcodeError(code);
    fill(nodes);
    review(nodes);
    assert.equal(checks, 1);
    cleanup();
  });
}

test('editing either barcode field clears feedback and ignores superseded responses', async () => {
  const {mount, state} = setup();
  const replies = [];
  const cleanup = mount(() => assert.fail('not saving'), () => new Promise(resolve => replies.push(resolve)));
  const code = barcode(state.mounted.nodes);
  code.choose('EAN_8');
  code.type('00000116');
  code.check();
  code.choose('UPC_E');
  code.check();
  replies[1](matches(single));
  await turn();
  assert.match(code.result.textContent, /00000100000016/);
  replies[0]({...matches({...single, package_ml: 700}), text: '00000000000116'});
  await turn();
  assert.equal(state.mounted.nodes.capacity.value, '750');
  assertNoBarcodeError(code);
  assert.match(code.result.textContent, /00000100000016/);

  code.check();
  code.type('00000117');
  assert.equal(code.result.textContent, '');
  replies[2](matches(single));
  await turn();
  assert.equal(code.result.textContent, '');
  assert.equal(state.mounted.nodes.matches.hidden, true);
  assert.equal(code.digits.value, '00000117');
  assert.equal(replies.length, 3);
  cleanup();
});

test('a pending check cannot update feedback after entering bottle review or exiting the page', async () => {
  const {mount, state} = setup();
  const replies = [];
  const cleanup = mount(() => assert.fail('not saving'), () => new Promise(resolve => replies.push(resolve)));
  const {nodes} = state.mounted;
  const code = barcode(nodes);
  code.choose('EAN_8');
  code.type('00000116');
  code.check();
  fill(nodes);
  review(nodes);
  assert.equal(nodes.barcode.hidden, true);
  nodes.edit.fire('click');
  assert.equal(nodes.barcode.hidden, false);
  replies[0](matches(single));
  await turn();
  assert.equal(code.result.textContent, '');
  assert.equal(nodes.matches.hidden, true);
  assert.equal(nodes.name.value, 'Cask sample');
  assert.equal(state.focused, nodes.name);

  code.check();
  const pending = code.result.textContent;
  cleanup();
  const nextCleanup = mount(() => assert.fail('not saving'), () => assert.fail('not checking'));
  const next = state.mounted.nodes;
  replies[1](matches(single));
  await turn();
  assert.equal(next.matches.hidden, true);
  assertNoBarcodeError(code);
  assert.equal(code.result.textContent, pending);
  assert.equal(barcode(next).result.textContent, '');
  assert.equal(state.focused, next.title);
  nextCleanup();
});

async function lookup(nodes) {
  const code = barcode(nodes);
  code.choose(originalCode.format);
  code.type(originalCode.digits);
  code.button.focus();
  code.check();
  await turn();
  return code;
}

function pick(nodes, value) {
  nodes.choice.value = value;
  nodes.choice.fire('change');
}

test('Jump to bottle details follows the visible barcode decision without choosing or requesting anything', async () => {
  const {mount, state} = setup();
  let checks = 0;
  const saves = [];
  const save = draft => { saves.push(draft); return 201; };
  const cleanup = mount(save, async () => ++checks === 1 ? matches(single, {...single, package_ml: 700}) : matches(single), save);
  const {nodes} = state.mounted;
  fill(nodes, {name: 'Manual rye', capacity: '375', purchased: '2024-02-29', location: 'Shelf A'});
  await lookup(nodes);
  nodes.jump.fire('click');
  assert.equal(state.focused, nodes.choice);
  assert.equal(nodes.choice.selectedIndex, -1);
  assert.equal(nodes.choice.getAttribute('aria-invalid'), null, 'jump is not validation');
  assert.equal(nodes.review.hidden, true);

  pick(nodes, '1');
  nodes.jump.fire('click');
  assert.equal(state.focused, nodes.purchased);
  assert.equal(nodes.purchased.readOnly, false);
  assert.equal(nodes.capacity.readOnly, true);
  assert.equal(nodes.capacity.value, '700');
  assert.equal(nodes.purchased.value, '2024-02-29');
  assert.equal(nodes.location.value, 'Shelf A');

  pick(nodes, '');
  nodes.jump.fire('click');
  assert.equal(state.focused, nodes.name);
  assert.equal(nodes['name-field'].hidden, false);
  assert.equal(nodes.name.value, 'Manual rye');
  assert.equal(nodes.capacity.value, '375');
  assert.equal(checks, 1);

  await lookup(nodes);
  nodes.jump.fire('click');
  assert.equal(state.focused, nodes.purchased, 'a single automatic match also skips locked capacity');
  assert.equal(nodes.choice.value, '0');
  assert.equal(checks, 2);
  assert.deepEqual(saves, []);
  assert.equal(state.randomCalls, 0);
  cleanup();
});

test('paired heading and bottle details jump stay in sync through save and page exit', async () => {
  const requests = [];
  const redeem = Promise.withResolvers();
  const save = Promise.withResolvers();
  const {state, view, pairing, pairPhone} = setup({fetch(path) {
    requests.push(path);
    if (path === '/pair/redeem') return redeem.promise;
    if (path === '/scan/choices') return Response.json({gtin14: GTIN, choices: [single]});
    if (path === '/bottles/mapped') return save.promise;
    assert.fail(`Unexpected request: ${path}`);
  }});
  const unpairedTitle = pairing.title.textContent;
  pairPhone();
  assert.equal(state.mounted, null, 'entry is not mounted while pairing is pending');
  assert.equal(pairing.title.textContent, unpairedTitle);
  assert.equal(pairing.hint.hidden, false);
  redeem.resolve(new Response('ca'.repeat(32)));
  await turn();

  const {nodes} = state.mounted;
  assert.equal(pairing.title.textContent, 'Phone paired');
  assert.equal(pairing.hint.hidden, true);
  assert.equal(pairing.form.hidden, true);
  await lookup(nodes);
  nodes.jump.fire('click');
  assert.equal(state.focused, nodes.purchased);
  review(nodes);
  assert.equal(nodes.jump.hidden, true);
  assert.deepEqual(requests, ['/pair/redeem', '/scan/choices']);

  nodes.save.fire('click');
  assert.equal(nodes.jump.hidden, true, 'no jump while a confirmed save is pending');
  assert.equal(state.focused, nodes.result);
  assert.equal(nodes.result.textContent, 'Saving…');
  save.resolve(new Response(null, {status: 201}));
  await turn();
  assert.match(nodes.result.textContent, /Bottle saved/);
  assert.equal(pairing.title.textContent, 'Phone paired');
  assert.equal(nodes.jump.hidden, false);
  assert.equal(nodes.matches.hidden, true);
  nodes.jump.fire('click');
  assert.equal(state.focused, nodes.name);
  assert.equal(nodes.name.value, '');

  view.dispatchEvent(new Event('pagehide'));
  assert.equal(state.mounted, null);
  assert.equal(pairing.title.textContent, unpairedTitle);
  assert.equal(pairing.hint.hidden, false);
  assert.equal(pairing.form.hidden, false);
  const actions = state.actions.length;
  nodes.jump.fire('click');
  assert.equal(state.actions.length, actions, 'the removed shortcut cannot focus a stale draft');
  assert.deepEqual(requests, ['/pair/redeem', '/scan/choices', '/bottles/mapped']);
});

test('unknown leaves the manual draft editable and sends only the manual JSON on Save', async () => {
  const {mount, state} = setup();
  const saves = [];
  const cleanup = mount(async draft => { saves.push(structuredClone(draft)); return 201; },
    async () => matches(), () => assert.fail('an unknown code must not save a match'));
  const {nodes} = state.mounted;
  fill(nodes, {name: 'Manual rye', brand: 'Manual brand', capacity: '700', location: 'Shelf A'});
  const code = await lookup(nodes);
  assert.match(code.result.textContent, /no .*match.*manual/i);
  assert.equal(nodes.matches.hidden, true);
  assert.equal(nodes.name.readOnly, false);
  assert.equal(nodes.name.value, 'Manual rye');
  assert.equal(nodes['reviewed-code'].hidden, true);
  review(nodes);
  assert.equal(saves.length, 0);
  nodes.save.fire('click');
  await turn();
  assert.deepEqual(saves, [{
    draft: 'c0c1c2c3c4c546c788c9cacbcccdcecfd0d1d2d3d4d546d798d9dadbdcdddedf',
    confirm: true, name: 'Manual rye', brand: 'Manual brand', capacity_ml: 700, location: 'Shelf A',
  }]);
  cleanup();
});

test('candidate denied save clears the private review and allows fresh pairing', async () => {
  let writes = 0;
  const ui = setup({explicitChoice: true, fetch: async path => {
    if (path === '/pair/redeem') return new Response('ab'.repeat(32));
    assert.equal(path, '/bottles'); writes++;
    return new Response(null, {status: 403});
  }});
  ui.pairPhone(); await turn();
  const {nodes} = ui.state.mounted;
  fill(nodes, {name: 'Private draft', capacity: '750'});
  nodes.form.fire('submit'); nodes.save.fire('click'); await turn();
  assert.equal(writes, 1);
  assert.ok(!ui.state.mounted);
  assert.equal(ui.pairing.form.hidden, false);
  assert.match(ui.pairStatus.textContent, /denied.*fresh PIN/i);
  ui.pairPhone(); await turn();
  assert.equal(ui.state.mounted.nodes.name.value, '');
  assert.equal(writes, 1);
});

test('candidate requires an explicit package choice even when only one code matches', async () => {
  const {mount, state} = setup({explicitChoice: true});
  const cleanup = mount(assert.fail, async () => matches(single), assert.fail);
  const {nodes} = state.mounted;
  await lookup(nodes);
  nodes.jump.fire('click');
  assert.equal(nodes.choice.selectedIndex, -1);
  assert.equal(state.focused, nodes.choice);
  assert.equal(nodes.capacity.value, '');
  pick(nodes, '0');
  assert.equal(nodes.capacity.value, '750');
  pick(nodes, '');
  assert.equal(nodes.capacity.value, '');
  assert.equal(nodes.currency.value, 'USD');
  fill(nodes, {name: 'No known cost', capacity: '700'});
  nodes.form.fire('submit');
  assert.equal(nodes['price-value'].textContent, 'Unknown');
  cleanup();
});

test('single match fills locked fields, edits location, and saves only the exact reviewed snapshot', async () => {
  const {mount, state} = setup();
  const saves = [];
  let finish;
  const cleanup = mount(() => assert.fail('wrong save route'), async () => matches(single), draft => {
    saves.push(structuredClone(draft));
    return new Promise(resolve => { finish = resolve; });
  });
  const {nodes} = state.mounted;
  fill(nodes, {name: 'Retained manual name', location: 'Shelf <A>', age: '0', abv: '0.01'});
  const code = await lookup(nodes);
  for (const id of strengthIds) assert.equal(nodes[`${id}-field`].hidden, true);
  assert.equal(state.focused, code.button, 'lookup does not steal focus');
  assert.equal(nodes.matches.hidden, false);
  assert.equal(nodes.choice.options[0].value, '');
  assert.match(nodes.choice.options[0].textContent, /manual/i);
  assert.equal(nodes.choice.value, '0');
  assert.ok(nodes.choice.options[1].textContent.includes(single.name));
  assert.ok(nodes.choice.options[1].textContent.includes(single.brand));
  assert.match(nodes.choice.options[1].textContent, /750 mL/);
  assert.match(nodes.legend.textContent, /existing|match/i);
  for (const [field, value] of [['name', single.name], ['brand', single.brand], ['capacity', '750']]) {
    assert.equal(nodes[field].value, value);
    assert.equal(nodes[field].readOnly, true);
  }
  assert.equal(nodes.location.value, 'Shelf <A>');
  assert.equal(nodes.location.readOnly, false);
  assert.equal(nodes.review.hidden, true);
  assert.equal(saves.length, 0);

  review(nodes);
  assert.equal(state.focused, nodes['review-title']);
  assert.match(nodes['review-title'].textContent, /existing|match/i);
  assert.equal(nodes['reviewed-code'].hidden, false);
  for (const text of ['UPC-E', originalCode.digits, GTIN]) {
    assert.ok(nodes['reviewed-code'].textContent.includes(text));
  }
  assert.equal(nodes['name-value'].textContent, single.name);
  assert.equal(nodes['brand-value'].textContent, single.brand);
  assert.equal(nodes['capacity-value'].textContent, '750 mL');
  assert.equal(nodes['location-value'].textContent, 'Shelf <A>');
  for (const id of strengthIds) assert.equal(nodes[`${id}-review`].hidden, true);
  nodes.edit.fire('click');
  assert.equal(state.focused, nodes.location);
  assert.equal(nodes['reviewed-code'].hidden, true);
  assert.equal(nodes.name.readOnly, true);
  assert.equal(nodes.choice.value, '0');
  nodes.save.fire('click');
  nodes.location.value = '<Shelf B>';
  nodes.age.value = 'not an age';
  nodes.abv.value = '101';
  review(nodes);
  assert.equal(nodes['location-value'].textContent, '<Shelf B>');
  assert.equal(saves.length, 0);

  code.format.value = 'EAN_8';
  code.digits.value = '99999999';
  nodes.choice.value = '';
  nodes.capacity.value = '700';
  nodes.location.value = 'Not reviewed';
  nodes.save.fire('click');
  nodes.save.fire('click');
  assert.deepEqual(saves, [{
    draft: 'c0c1c2c3c4c546c788c9cacbcccdcecf', confirm: true,
    release: single.release, revision: single.revision, ...originalCode, package_ml: 750,
    location: '<Shelf B>',
  }]);
  finish(201);
  await turn();
  assert.equal(nodes.review.hidden, true);
  assert.equal(nodes['reviewed-code'].hidden, true);
  assert.equal(nodes['reviewed-code'].textContent, '');
  assert.equal(nodes.matches.hidden, true);
  assert.equal(nodes.choice.options.length, 0);
  assert.equal(nodes.legend.textContent, 'New release and sealed bottle');
  assert.equal(nodes['review-title'].textContent, 'Confirm new release and sealed bottle');
  assert.equal(code.result.textContent, '');
  assertNoBarcodeError(code);
  assert.equal(code.format.value, '');
  assert.equal(code.digits.value, '');
  for (const id of [...fieldIds, ...strengthIds]) {
    assert.equal(nodes[id].value, '');
    assert.equal(nodes[id].readOnly, false);
  }
  for (const id of strengthIds) assert.equal(nodes[`${id}-field`].hidden, false);
  assert.equal(state.focused, nodes.result);
  cleanup();
});

for (const matched of [false, true]) {
  test(`${matched ? 'matched' : 'manual'} review focuses and reveals the heading after hiding entry`, async () => {
    const {mount, state} = setup();
    const saves = [];
    const save = draft => { saves.push(draft); return 201; };
    const cleanup = mount(save, async () => matches(single), save);
    const {nodes} = state.mounted;
    fill(nodes);
    if (matched) await lookup(nodes);
    const heading = nodes['review-title'];
    const scroll = heading.scrollIntoView.bind(heading);
    const layoutAtScroll = [];
    heading.scrollIntoView = options => {
      layoutAtScroll.push([nodes.fields.hidden, nodes.barcode.hidden, nodes.review.hidden]);
      scroll(options);
    };
    const before = state.actions.length;

    review(nodes);

    assert.deepEqual(layoutAtScroll, [[true, true, false]], 'reveal only after the layout changes');
    assert.equal(state.focused, heading);
    assert.deepEqual(state.actions.slice(before), [
      ['focus', heading.id, true], ['scroll', heading.id, 'nearest'],
    ]);
    assert.deepEqual(saves, [], 'review never sends a write');
    cleanup();
  });
}

test('a late single match moves focus only if it hides the focused manual release input', async () => {
  for (const [active, expected] of [
    ['name', 'choice'], ['brand', 'choice'], ['age', 'choice'], ['abv', 'choice'],
    ['capacity', 'capacity'], ['purchased', 'purchased'], ['location', 'location'],
    ['amount', 'amount'], ['currency', 'currency'],
  ]) {
    let finish;
    const {mount, state} = setup();
    const cleanup = mount(() => assert.fail('not saving'), () => new Promise(resolve => { finish = resolve; }),
      () => assert.fail('not saving'));
    const {nodes} = state.mounted;
    await lookup(nodes);
    const scrolls = [];
    nodes[active].scrollIntoView = ({block}) => scrolls.push(block);
    nodes[active].focus();
    finish(matches({...single, name: 'Long\n' + 'X'.repeat(450)}));
    await turn();
    assert.equal(nodes['matched-identity'].hidden, false);
    assert.equal(state.focused?.id, nodes[expected].id, `focus after matching while on ${active}`);
    assert.deepEqual(scrolls, active === expected ? ['nearest'] : [], `keep ${active} in view after reflow`);
    cleanup();
  }
});

for (const [active, choices] of [
  ['name', [single]], ['location', [single]], ['label-read', [single]],
  ['label-read', [single, {...single, package_ml: 700}]],
]) {
  test(`an unfocused document does not move focus or scroll from ${active} on ${choices.length === 1 ? 'a single match' : 'multiple choices'}`, async () => {
    let finish;
    const {mount, state} = setup({labelMarkup: true});
    const cleanup = mount(noAction, () => new Promise(resolve => { finish = resolve; }), noAction,
      undefined, noAction);
    const {nodes} = state.mounted;
    const code = await lookup(nodes);
    assert.match(code.result.textContent, /checking barcode/i);
    nodes[active].focus();
    // The document can retain an activeElement after its tab or window loses focus.
    state.documentFocused = false;
    const before = state.actions.length;

    finish(matches(...choices));
    await turn();

    assert.equal(nodes.matches.hidden, false);
    assert.equal(nodes['label-panel'].hidden, true);
    if (choices.length === 1) {
      assert.equal(nodes['matched-identity'].hidden, false);
      assert.equal(nodes['name-field'].hidden, true);
      assert.match(code.result.textContent, /one local match/i);
    } else {
      assert.equal(nodes.choice.selectedIndex, -1);
      assert.match(code.result.textContent, /multiple local matches/i);
    }
    assert.deepEqual(state.actions.slice(before), []);
    cleanup();
  });
}

test('matched identity preserves multiline literal catalog text through review, edit and confirmed reset', async () => {
  const multiline = {...single, name: 'First\n<em>Second</em>', brand: 'Brand &\n<b>Co</b>'};
  const saves = [];
  const {mount, state} = setup();
  const cleanup = mount(() => assert.fail('wrong save route'), async () => matches(multiline),
    async draft => { saves.push(structuredClone(draft)); return 201; });
  const {nodes} = state.mounted;
  fill(nodes, {name: 'Manual name', brand: 'Manual brand'});
  assert.equal(nodes['matched-identity'].hidden, true);
  assert.equal(nodes['name-field'].hidden, false);
  assert.equal(nodes['brand-field'].hidden, false);
  await lookup(nodes);
  assert.equal(nodes['matched-identity'].hidden, false);
  assert.equal(nodes['matched-name'].textContent, multiline.name);
  assert.equal(nodes['matched-brand'].textContent, multiline.brand);
  assert.equal(nodes['name-field'].hidden, true);
  assert.equal(nodes['brand-field'].hidden, true);
  assert.deepEqual(saves, []);
  review(nodes);
  assert.equal(nodes['name-value'].textContent, multiline.name);
  assert.equal(nodes['brand-value'].textContent, multiline.brand);
  assert.deepEqual(saves, []);
  nodes.edit.fire('click');
  assert.equal(nodes['matched-identity'].hidden, false);
  assert.equal(nodes['matched-name'].textContent, multiline.name);
  assert.equal(nodes['matched-brand'].textContent, multiline.brand);
  nodes.save.fire('click');
  assert.deepEqual(saves, []);
  review(nodes);
  nodes.save.fire('click');
  await turn();
  assert.equal(saves.length, 1);
  assert.equal(nodes['matched-identity'].hidden, true);
  assert.equal(nodes['matched-name'].textContent, '');
  assert.equal(nodes['matched-brand'].textContent, '');
  assert.equal(nodes['name-field'].hidden, false);
  assert.equal(nodes['brand-field'].hidden, false);
  cleanup();
});

test('ambiguous identity selection displays exact text and restores manual controls on deselection or code edit', async () => {
  const first = {...single, name: 'Oak\n<script>literal</script>', brand: null, package_ml: 700};
  const second = {...single, name: 'Rye\n<i>literal</i>', brand: 'B\n& <b>C</b>'};
  const saves = [];
  const {mount, state} = setup();
  const cleanup = mount(() => assert.fail('wrong save route'), async () => matches(first, second),
    async draft => { saves.push(structuredClone(draft)); return 201; });
  const {nodes} = state.mounted;
  fill(nodes, {name: 'Manual name', brand: 'Manual brand', capacity: '375'});
  const code = await lookup(nodes);
  assert.equal(nodes.choice.selectedIndex, -1);
  assert.equal(nodes['matched-identity'].hidden, true);
  assert.equal(nodes['name-field'].hidden, false);
  assert.equal(nodes['brand-field'].hidden, false);
  pick(nodes, '0');
  assert.equal(nodes['matched-identity'].hidden, false);
  assert.equal(nodes['matched-name'].textContent, first.name);
  assert.equal(nodes['matched-brand'].textContent, 'Not specified');
  assert.equal(nodes['name-field'].hidden, true);
  assert.equal(nodes['brand-field'].hidden, true);
  review(nodes);
  assert.equal(nodes['name-value'].textContent, first.name);
  assert.equal(nodes['brand-value'].textContent, 'Not specified');
  nodes.edit.fire('click');
  pick(nodes, '1');
  assert.equal(nodes['matched-name'].textContent, second.name);
  assert.equal(nodes['matched-brand'].textContent, second.brand);
  pick(nodes, '');
  assert.equal(nodes['matched-identity'].hidden, true);
  assert.equal(nodes['name-field'].hidden, false);
  assert.equal(nodes['brand-field'].hidden, false);
  assert.equal(nodes.name.value, 'Manual name');
  assert.equal(nodes.brand.value, 'Manual brand');
  pick(nodes, '1');
  code.type('00000117');
  assert.equal(nodes['matched-identity'].hidden, true);
  assert.equal(nodes['name-field'].hidden, false);
  assert.equal(nodes['brand-field'].hidden, false);
  assert.equal(nodes.name.value, 'Manual name');
  assert.equal(nodes.brand.value, 'Manual brand');
  assert.deepEqual(saves, []);
  cleanup();
});

test('mapped entry keeps purchase details across barcode choices and sends only the reviewed date and price', async () => {
  const saves = [];
  const csrf = 'ca'.repeat(32);
  const {state, pairPhone} = setup({async fetch(path, options) {
    if (path === '/pair/redeem') return new Response(csrf);
    if (path === '/scan/choices') {
      return Response.json({gtin14: GTIN, choices: [{...single, package_ml: 700}, single]});
    }
    saves.push({path, csrf: options.headers['X-Caskhead-Csrf'], body: JSON.parse(options.body)});
    return new Response(null, {status: 201});
  }});
  pairPhone();
  await turn();
  const {nodes} = state.mounted;
  const date = nodes.purchased;
  const value = nodes['purchased-value'];
  fill(nodes, {purchased: '1900-02-29'});
  editPrice(nodes, 'currency', 'USD');
  editPrice(nodes, 'amount', '49.05');
  const code = await lookup(nodes);
  pick(nodes, '0');
  assert.equal(date.value, '1900-02-29');
  assert.equal(date.readOnly, false);
  assert.equal(nodes.form.fire('submit'), true);
  assert.equal(nodes.review.hidden, true);
  assert.equal(state.focused, date);
  assert.equal(date.getAttribute('aria-invalid'), 'true');
  assert.equal(nodes['error-link'].getAttribute('href'), `#${date.id}`);
  assert.match(nodes['error-link'].textContent, /YYYY-MM-DD/);
  pick(nodes, '1');
  pick(nodes, '');
  assert.equal(date.value, '1900-02-29');
  assert.equal(date.getAttribute('aria-describedby'), `${nodes['purchased-hint'].id} ${nodes.error.id}`);
  date.value = '2000-02-29';
  nodes.form.fire('input', date);
  pick(nodes, '1');
  code.type('00000117');
  assert.equal(date.value, '2000-02-29');
  await lookup(nodes);
  pick(nodes, '1');
  review(nodes);
  assert.equal(value.textContent, '2000-02-29');
  assert.equal(nodes['price-value'].textContent, '$49.05');
  nodes.edit.fire('click');
  assert.equal(date.value, '2000-02-29');
  assert.equal(nodes.amount.value, '49.05');
  assert.equal(value.textContent, '');
  nodes.save.fire('click');
  assert.deepEqual(saves, []);

  date.value = '2024-02-29';
  nodes.form.fire('input', date);
  review(nodes);
  assert.equal(value.textContent, '2024-02-29');
  assert.deepEqual(saves, []);
  // The save sends the reviewed draft, not the live fields.
  date.value = '2024-03-01';
  nodes.amount.value = '777';
  nodes.save.fire('click');
  await turn();
  const expected = {
    draft: 'c0c1c2c3c4c546c788c9cacbcccdcecf', confirm: true,
    release: single.release, revision: single.revision, ...originalCode, package_ml: 750, location: '',
  };
  const pricedSave = {path: '/bottles/mapped', csrf, body: {
    ...expected, purchase_date: '2024-02-29', cost_minor: '4905', currency: 'USD',
  }};
  assert.deepEqual(saves, [pricedSave]);
  assert.match(nodes.result.textContent, /bottle saved/i);
  assert.equal(date.value, '');
  assert.equal(value.textContent, '');

  await lookup(nodes);
  pick(nodes, '1');
  review(nodes);
  assert.equal(value.textContent, 'Not specified');
  assert.equal(saves.length, 1);
  nodes.save.fire('click');
  await turn();
  assert.deepEqual(saves, [pricedSave, {path: '/bottles/mapped', csrf, body: expected}]);
});

test('identically labelled releases can be distinguished at selection and confirmation', async () => {
  const {mount, state} = setup();
  const other = {...single, release: '00000000000000000000000000000002'};
  const cleanup = mount(() => assert.fail('not saving'), async () => matches(single, other));
  const {nodes} = state.mounted;
  await lookup(nodes);
  assert.equal(nodes.choice.selectedIndex, -1);
  assert.ok(nodes.choice.options[1].textContent.includes(single.release));
  assert.ok(nodes.choice.options[2].textContent.includes(other.release));
  assert.notEqual(nodes.choice.options[1].textContent, nodes.choice.options[2].textContent);
  pick(nodes, '1');
  review(nodes);
  assert.ok(nodes['reviewed-code'].textContent.includes(other.release));
  assert.ok(!nodes['reviewed-code'].textContent.includes(single.release));
  cleanup();
});

test('ambiguous sizes require selection (including manual) and code edits restore the manual draft', async () => {
  const {mount, state} = setup();
  const saves = [];
  let checks = 0;
  const cleanup = mount(() => assert.fail('wrong save route'), async () => {
    checks++;
    return matches({...single, package_ml: 700, brand: null}, single);
  }, async draft => { saves.push(structuredClone(draft)); return 201; });
  const {nodes} = state.mounted;
  fill(nodes, {name: 'Manual name', brand: 'Manual brand', capacity: '375', location: 'Cellar', age: '12', abv: '46.25'});
  const code = await lookup(nodes);
  assert.equal(nodes.matches.hidden, false);
  assert.deepEqual(nodes.choice.options.map(option => option.value), ['', '0', '1']);
  assert.match(nodes.choice.options[1].textContent, /700 mL/);
  assert.match(nodes.choice.options[2].textContent, /750 mL/);
  assert.equal(nodes.choice.selectedIndex, -1);
  assert.equal(nodes.name.value, 'Manual name');
  assert.equal(nodes.form.fire('submit'), true);
  assert.equal(nodes.review.hidden, true);
  assert.equal(state.focused, nodes.choice);
  assert.equal(code.link.getAttribute('href'), `#${nodes.choice.id}`);
  assert.equal(nodes.choice.getAttribute('aria-invalid'), 'true');
  nodes.location.focus();
  assert.equal(code.link.fire('click'), true);
  assert.equal(state.focused, nodes.choice);
  assert.equal(state.randomCalls, 0);

  pick(nodes, '0');
  assert.equal(nodes.choice.getAttribute('aria-invalid'), null);
  assertNoBarcodeError(code);
  assert.equal(nodes.brand.value, '');
  assert.equal(nodes.capacity.value, '700');
  pick(nodes, '1');
  assert.equal(nodes.capacity.value, '750');
  nodes.location.value = 'Cellar 2';
  pick(nodes, '');
  assert.equal(nodes.name.value, 'Manual name');
  assert.equal(nodes.brand.value, 'Manual brand');
  assert.equal(nodes.capacity.value, '375');
  assert.equal(nodes.age.value, '12');
  assert.equal(nodes.abv.value, '46.25');
  for (const id of strengthIds) assert.equal(nodes[`${id}-field`].hidden, false);
  assert.equal(nodes.location.value, 'Cellar 2');
  assert.equal(nodes.capacity.readOnly, false);
  review(nodes);
  assert.equal(nodes['reviewed-code'].hidden, true);
  assert.equal(nodes['review-title'].textContent, 'Confirm new release and sealed bottle');
  for (const id of strengthIds) assert.equal(nodes[`${id}-review`].hidden, false);
  assert.equal(nodes['age-value'].textContent, '12 years');
  assert.equal(nodes['abv-value'].textContent, '46.25%');
  nodes.edit.fire('click');
  nodes.name.value = 'Edited manual name';
  nodes.abv.value = '0';
  pick(nodes, '1');
  code.type('00000117');
  assert.equal(nodes.matches.hidden, true);
  assert.equal(nodes.choice.options.length, 0);
  assert.equal(nodes.name.value, 'Edited manual name');
  assert.equal(nodes.age.value, '12');
  assert.equal(nodes.abv.value, '0');
  assert.equal(nodes.capacity.readOnly, false);
  code.type(originalCode.digits);
  assert.equal(nodes.matches.hidden, true, 'restoring digits does not restore a discarded choice');
  assert.equal(checks, 1);
  code.check();
  await turn();
  pick(nodes, '0');
  code.choose('EAN_8');
  assert.equal(nodes.matches.hidden, true);
  assert.equal(nodes.name.value, 'Edited manual name');
  await lookup(nodes);
  pick(nodes, '1');
  review(nodes);
  assert.equal(saves.length, 0);
  nodes.save.fire('click');
  await turn();
  assert.equal(saves.length, 1);
  assert.equal(saves[0].package_ml, 750);
  cleanup();
});

const pngSignature = Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10);
const png = Object.freeze({name: 'synth.png', type: 'image/png', size: 10 * 1024 * 1024,
  slice: (start, end) => new Blob([pngSignature.slice(start, end)])});
const renamedJpeg = new File([Uint8Array.of(0xff, 0xd8, 0xff, 0xe1), 'Synthetic JPEG metadata',
  Uint8Array.of(0xff, 0xd9)], 'renamed.png', {type: 'image/png'});
const decoded = {status: 200, ...originalCode, gtin14: GTIN};

function scanner(nodes) {
  const file = nodes['scan-file'];
  const button = nodes['scan-button'];
  return {
    file, button, status: nodes['scan-status'],
    choose(selected) {
      file.files = selected ? [selected] : [];
      file.value = selected ? selected.name : '';
      file.fire('change');
    },
    scan() { button.fire('click'); },
  };
}

function label(nodes) {
  const get = id => nodes[`label-${id}`];
  const file = get('file');
  return {
    file, panel: get('panel'), status: get('status'), results: get('results'),
    text: get('text'), options: get('options'),
    choose(selected) {
      file.files = selected ? [selected] : [];
      file.value = selected?.name ?? '';
      file.fire('change');
    },
    read() { get('read').fire('click'); },
    buttons() { return get('options').children.flatMap(row => row.children).filter(node => node.tagName === 'button'); },
  };
}

const labelReply = {
  status: 200,
  text: '  Name: Élan <img src=x>\r\nName: Oak\n8 years / 12 years\n46.25% / 60%\n70 cl / 750 mL / .75 L / 75 cl\n',
  names: [{value: 'Élan <img src=x>', source: 'Name: Élan <img src=x>'}, {value: 'Oak', source: 'Name: Oak'}],
  age_years: [{value: 8, source: '8 years'}, {value: 12, source: '12 years'}],
  abv: [{value: 4625, source: '46.25%'}, {value: 6000, source: '60%'}],
  volume_ml: [{value: 700, source: '70 cl'}, {value: 750, source: '750 mL'}, {value: 750, source: '75 cl'}],
};

test('Jump to bottle details preserves the manual draft, image selections and review boundary', async () => {
  const {mount, state, view} = setup({labelMarkup: true});
  const requests = [];
  const request = kind => async () => { requests.push(kind); return {status: 500}; };
  const cleanup = mount(request('save'), request('lookup'), request('mapped save'), request('scan'), request('OCR'));
  const {nodes} = state.mounted;
  const scan = scanner(nodes);
  const photo = label(nodes);
  fill(nodes, {name: 'Manual rye', capacity: '0', location: 'Shelf A'});
  // Leave an existing validation message and optional work for the jump to preserve.
  assert.equal(nodes.form.fire('submit'), true);
  assert.equal(state.focused, nodes.capacity);
  scan.choose(png);
  photo.choose(png);
  const before = state.actions.length;
  const url = view.location.href;
  assert.equal(nodes.jump.hidden, false);

  nodes.jump.fire('click');
  await turn();

  assert.equal(state.focused, nodes.name);
  assert.deepEqual(state.actions.slice(before), [
    ['focus', nodes.name.id, true], ['scroll', nodes.name.id, 'nearest'],
  ]);
  assert.equal(nodes['name-field'].hidden, false);
  assert.equal(nodes.name.value, 'Manual rye');
  assert.equal(nodes.capacity.value, '0');
  assert.equal(nodes.location.value, 'Shelf A');
  assert.equal(nodes.capacity.getAttribute('aria-invalid'), 'true');
  assert.equal(nodes.barcode.hidden, false);
  assert.equal(photo.panel.hidden, false);
  assert.equal(scan.file.files[0], png);
  assert.equal(photo.file.files[0], png);
  assert.equal(view.location.href, url, 'jump does not navigate or add a fragment');
  assert.equal(nodes.review.hidden, true);
  assert.equal(state.randomCalls, 0);

  nodes.capacity.value = '375';
  review(nodes);
  assert.equal(nodes.jump.hidden, true);
  nodes.jump.fire('click');
  assert.equal(state.focused, nodes['review-title'], 'jump cannot leave review');
  assert.equal(nodes.review.hidden, false);
  nodes.edit.fire('click');
  assert.equal(nodes.jump.hidden, false);
  assert.equal(nodes.name.value, 'Manual rye');
  assert.equal(nodes.capacity.value, '375');
  assert.deepEqual(requests, []);
  cleanup();
});

function noAction() { assert.fail('unexpected barcode lookup or save'); }

test('label OCR remains hidden with no optional reader', () => {
  const {mount, state} = setup({labelMarkup: true});
  const cleanup = mount(noAction);
  const photo = label(state.mounted.nodes);
  assert.equal(photo.panel.hidden, true);
  photo.choose(png);
  photo.read();
  assert.equal(photo.status.textContent, '');
  assert.equal(photo.results.hidden, true);
  cleanup();
});

test('label OCR shows exact text and every sourced proposal; Use edits just one field, Save is separate', async () => {
  const {mount, state} = setup({labelMarkup: true});
  const uploads = [], saves = [];
  let finish;
  const cleanup = mount(async draft => { saves.push(structuredClone(draft)); return 201; }, noAction,
    noAction, noAction, (file, signal) => {
      uploads.push({file, signal});
      return new Promise(resolve => { finish = resolve; });
    });
  const {nodes} = state.mounted;
  const photo = label(nodes);
  fill(nodes, {name: 'Draft', brand: 'Keep brand', capacity: '375', location: 'Keep shelf'});
  assert.equal(photo.panel.hidden, false);
  assert.equal(photo.results.hidden, true);
  photo.choose(png);
  assert.equal(uploads.length, 0);
  nodes['label-read'].focus();
  photo.read();
  photo.read();
  await turn();
  assert.equal(uploads.length, 1);
  assert.equal(uploads[0].file, png);
  assert.equal(uploads[0].signal.aborted, false);
  finish(labelReply);
  await turn();
  assert.equal(state.focused, nodes['label-read']);
  assert.equal(photo.results.hidden, false);
  assert.equal(photo.text.textContent, labelReply.text);
  for (const [value, source] of [['Élan <img src=x>', 'Name: Élan <img src=x>'], ['Oak', 'Name: Oak'],
    ['8 years', '8 years'], ['12 years', '12 years'], ['ABV: 46.25%', '46.25%'],
    ['ABV: 60.00%', '60%'], ['700 mL', '70 cl'], ['750 mL', '750 mL'], ['750 mL', '75 cl']]) {
    assert.ok(photo.options.children.some(row => row.textContent.includes(value) && row.textContent.endsWith(`Source: ${source}`)),
      `Missing sourced suggestion: ${value} from ${source}`);
  }
  assert.deepEqual(fieldIds.map(id => nodes[id].value), ['Draft', 'Keep brand', '375', 'Keep shelf']);
  const buttons = photo.buttons();
  assert.equal(buttons.length, 9, 'each sourced proposal can be applied separately');
  assert.ok(buttons.every(button => button.type === 'button'));
  buttons.find(button => button.textContent.includes('Élan')).fire('click');
  assert.equal(state.focused, nodes.name);
  assert.equal(nodes.name.readOnly, false);
  assert.match(photo.status.textContent, /name.*draft.*not saved/i);
  assert.deepEqual(fieldIds.map(id => nodes[id].value), ['Élan <img src=x>', 'Keep brand', '375', 'Keep shelf']);
  nodes.name.value = 'Edited name';
  nodes.form.fire('input', nodes.name);
  buttons.find(button => button.textContent.includes('75 cl')).fire('click');
  assert.equal(state.focused, nodes.capacity);
  assert.equal(nodes.capacity.readOnly, false);
  assert.match(photo.status.textContent, /capacity.*draft.*not saved/i);
  assert.deepEqual(fieldIds.map(id => nodes[id].value), ['Edited name', 'Keep brand', '750', 'Keep shelf']);
  nodes.capacity.value = '751';
  nodes.form.fire('input', nodes.capacity);
  assert.deepEqual([nodes.age.value, nodes.abv.value], ['', '']);
  buttons.find(button => button.textContent.includes('12 years')).fire('click');
  assert.equal(state.focused, nodes.age);
  assert.match(photo.status.textContent, /age.*draft.*not saved/i);
  assert.deepEqual([nodes.age.value, nodes.abv.value], ['12', '']);
  nodes.age.value = '13';
  nodes.form.fire('input', nodes.age);
  buttons.find(button => button.textContent.includes('46.25%')).fire('click');
  assert.equal(state.focused, nodes.abv);
  assert.match(photo.status.textContent, /ABV.*draft.*not saved/i);
  assert.deepEqual([nodes.age.value, nodes.abv.value], ['13', '46.25']);
  nodes.abv.value = '46.29';
  nodes.form.fire('input', nodes.abv);
  assert.equal(nodes.review.hidden, true);
  assert.equal(state.randomCalls, 0);
  assert.deepEqual(saves, []);
  review(nodes);
  assert.equal(photo.panel.hidden, true);
  assert.equal(photo.results.hidden, true);
  assert.equal(saves.length, 0);
  nodes.edit.fire('click');
  assert.equal(photo.panel.hidden, false);
  assert.equal(photo.text.textContent, '');
  for (const button of buttons) button.fire('click');
  assert.equal(nodes.name.value, 'Edited name', 'a detached suggestion cannot act on the reopened draft');
  review(nodes);
  assert.equal(nodes['age-value'].textContent, '13 years');
  assert.equal(nodes['abv-value'].textContent, '46.29%');
  nodes.save.fire('click');
  await turn();
  assert.equal(saves.length, 1);
  assert.deepEqual(saves[0], {draft: 'c0c1c2c3c4c546c788c9cacbcccdcecfd0d1d2d3d4d546d798d9dadbdcdddedf',
    confirm: true, name: 'Edited name', brand: 'Keep brand', capacity_ml: 751, location: 'Keep shelf',
    age_years: 13, abv_bp: 4629});
  assert.equal(photo.file.value, '');
  assert.equal(uploads.length, 1);
  cleanup();
});

test('label age and ABV accept zero, clear errors and reject invalid proposals', async () => {
  const {mount, state} = setup({labelMarkup: true});
  const response = {status: 200, text: '0 years 0%', names: [], volume_ml: [],
    age_years: [{value: 0, source: '0 years'}], abv: [{value: 0, source: '0%'}]};
  const cleanup = mount(noAction, noAction, noAction, undefined, async () => response);
  const {nodes} = state.mounted;
  const photo = label(nodes);
  fill(nodes, {age: 'invalid', abv: '101'});
  photo.choose(png);
  for (const [key, invalid] of [['age_years', 65536], ['abv', 10001]]) {
    response[key][0].value = invalid;
    photo.read();
    await turn();
    assert.deepEqual(photo.buttons(), []);
    response[key][0].value = 0;
  }
  photo.read();
  await turn();
  for (const [id, value] of [['age', '0'], ['abv', '0.00']]) {
    nodes.form.fire('submit');
    assert.equal(nodes[id].getAttribute('aria-invalid'), 'true');
    photo.buttons().find(b => b.textContent.toLowerCase().startsWith(`use ${id}:`)).fire('click');
    assert.equal(nodes[id].value, value);
    assert.equal(nodes[id].getAttribute('aria-invalid'), null);
    assert.equal(nodes[id].getAttribute('aria-describedby'), `${prefix}${id}-hint`);
  }
  review(nodes);
  assert.equal(nodes['age-value'].textContent, '0 years');
  assert.equal(nodes['abv-value'].textContent, '0.00%');
  cleanup();
});

test('label OCR validates the selected PNG and leaves a usable manual draft on denial, absence or failure', async () => {
  const {mount, state} = setup({labelMarkup: true});
  let uploads = 0, response;
  const cleanup = mount(noAction, noAction, noAction, undefined, async () => {
    uploads++;
    if (response instanceof Error) throw response;
    return response;
  });
  const {nodes} = state.mounted;
  const photo = label(nodes);
  fill(nodes, {name: 'Keep draft'});
  for (const invalid of [undefined, {...png, size: 0}, {...png, size: png.size + 1}, {...png, type: 'image/heic'}]) {
    photo.choose(invalid);
    photo.read();
    assert.match(photo.status.textContent, /PNG.*10 MiB/i);
    assert.match(photo.status.textContent, /manual/i);
  }
  assert.equal(uploads, 0);
  photo.choose(png);
  const outcomes = [
    [{status: 401, text: 'private details'}, /pair again/i],
    [{status: 403, text: 'private details'}, /pair again/i],
    [{status: 404}, /not available/i],
    [{status: 503}, /not available/i],
    [{status: 204}, /no readable.*text/i],
    [{...labelReply, volume_ml: [{value: 1.5, source: 'private details'}]}, /not be confirmed/i],
    [new Error('private details'), /not be confirmed/i],
  ];
  for (const [reply, message] of outcomes) {
    response = reply;
    photo.read();
    await turn();
    assert.match(photo.status.textContent, message);
    assert.match(photo.status.textContent, /manual/i);
    assert.doesNotMatch(photo.status.textContent, /private/);
    assert.equal(photo.results.hidden, true);
    assert.equal(photo.options.children.length, 0);
    assert.equal(photo.text.textContent, '');
    assert.equal(nodes.name.value, 'Keep draft');
  }
  assert.equal(uploads, outcomes.length, 'do not retry automatically');
  response = {...labelReply, text: 'Unlabelled text\n', names: [], age_years: [], abv: [], volume_ml: []};
  photo.read();
  await turn();
  assert.equal(photo.text.textContent, 'Unlabelled text\n');
  assert.equal(photo.results.hidden, false);
  assert.match(photo.status.textContent, /no suggestions.*manual/i);
  assert.deepEqual(photo.buttons(), []);
  review(nodes);
  cleanup();
});

test('label OCR never uploads disguised JPEGs, incomplete PNG signatures or unreadable files', async () => {
  const {mount, state} = setup({labelMarkup: true});
  const uploads = [];
  const cleanup = mount(noAction, noAction, noAction, undefined, async file => uploads.push(file));
  const {nodes} = state.mounted;
  const photo = label(nodes);
  fill(nodes, {name: 'Keep draft'});
  for (const file of [
    new File([Uint8Array.of(255, 216, 255, 225), 'Exif metadata', Uint8Array.of(255, 217)], 'label.png', {type: 'image/png'}),
    new File([pngSignature.slice(0, 7)], 'short.png', {type: 'image/png'}),
    new File([pngSignature.slice(0, 7), 'X'], 'wrong.png', {type: 'image/png'}),
    {...png, slice() { throw Error('private details'); }},
  ]) {
    photo.choose(file);
    photo.read();
    await turn();
    assert.deepEqual(uploads, []);
    assert.match(photo.status.textContent, /PNG.*manual/i);
    assert.doesNotMatch(photo.status.textContent, /private/);
    assert.equal(nodes.name.value, 'Keep draft');
  }
  review(nodes);
  cleanup();
});

test('a pending PNG header check cannot upload a replaced file or overwrite a newer read', async () => {
  const {mount, state} = setup({labelMarkup: true});
  const uploads = [];
  const cleanup = mount(noAction, noAction, noAction, undefined, async file => {
    uploads.push(file);
    return labelReply;
  });
  const photo = label(state.mounted.nodes);
  let finish;
  const slices = [];
  const held = {...png, slice(start, end) {
    slices.push([start, end]);
    return {arrayBuffer: () => new Promise(resolve => { finish = resolve; })};
  }};
  photo.choose(held);
  photo.read();
  assert.deepEqual(slices, [[0, 8]]);
  photo.file.files = [png];
  finish(pngSignature.buffer);
  await turn();
  assert.deepEqual(uploads, []);
  photo.choose(held);
  photo.read();
  photo.choose(png);
  photo.read();
  await turn();
  finish(new ArrayBuffer(0));
  await turn();
  assert.deepEqual(uploads, [png]);
  assert.equal(photo.text.textContent, labelReply.text);
  assert.doesNotMatch(photo.status.textContent, /manual/i);
  cleanup();
});

test('label OCR drops superseded results across file, draft, barcode, review and cleanup transitions', async () => {
  const {mount, state} = setup({labelMarkup: true});
  const reads = [];
  let finishCheck;
  const cleanup = mount(noAction, () => new Promise(resolve => { finishCheck = resolve; }), noAction,
    async () => ({status: 204}), (file, signal) => new Promise(finish => reads.push({file, signal, finish})));
  const {nodes} = state.mounted;
  const code = barcode(nodes);
  const photo = label(nodes);
  fill(nodes, {name: 'Draft'});
  photo.choose(png);
  const start = async () => {
    const before = reads.length;
    photo.read();
    await turn();
    assert.equal(reads.length, before + 1);
    return reads.at(-1);
  };
  async function late({signal, finish}, hidden = false, feedback = /^$/) {
    assert.equal(signal.aborted, true);
    finish(labelReply);
    await turn();
    assert.equal(photo.panel.hidden, hidden);
    assert.equal(photo.results.hidden, true);
    assert.equal(photo.text.textContent, '');
    assert.match(photo.status.textContent, feedback);
  }

  const first = await start();
  photo.choose({...png});
  const second = await start();
  await late(first, false, /reading/i);
  nodes.location.value = 'Edited shelf';
  nodes.form.fire('input', nodes.location);
  await late(second, false, /^$/);

  let pending = await start();
  code.choose(originalCode.format);
  code.type(originalCode.digits);
  await late(pending);
  pending = await start();
  code.check();
  await late(pending);
  pending = await start();
  nodes['label-read'].focus();
  finishCheck(matches(single));
  await turn();
  await late(pending, true);
  assert.equal(state.focused, nodes.choice, 'focus moves to the visible chooser when the focused panel hides');
  const uploads = reads.length;
  photo.read();
  assert.equal(reads.length, uploads, 'matched draft cannot read label OCR');
  assert.equal(nodes.name.value, single.name);
  pick(nodes, '');
  assert.equal(photo.panel.hidden, false);
  assert.equal(nodes.name.value, 'Draft');

  code.check();
  pending = await start();
  finishCheck(matches(single, {...single, package_ml: 700}));
  await turn();
  await late(pending, true);
  assert.equal(nodes.choice.selectedIndex, -1);
  pick(nodes, '');
  assert.equal(photo.panel.hidden, false);
  pending = await start();
  scanner(nodes).choose(png);
  await late(pending);
  pending = await start();
  scanner(nodes).scan();
  await late(pending);
  pending = await start();
  review(nodes);
  photo.read();
  assert.equal(pending, reads.at(-1), 'review cannot start a label read');
  nodes.edit.fire('click');
  await late(pending);
  pending = await start();
  cleanup();
  const nextCleanup = mount(noAction, noAction, noAction, undefined, noAction);
  await late(pending);
  assert.equal(label(state.mounted.nodes).status.textContent, '');
  assert.equal(label(state.mounted.nodes).results.hidden, true);
  assert.equal(state.focused, state.mounted.nodes.title);
  nextCleanup();
});

test('paired scripts enable label reading only for the advertised reader and never save on a read', async () => {
  const file = new File([pngSignature], 'label.png', {type: 'image/png'});
  const csrf = 'ca'.repeat(32);
  for (const labelEnabled of [false, true]) {
    const requests = [];
    const {state, pairPhone} = setup({labelMarkup: true, labelEnabled, async fetch(path, options) {
      requests.push(path);
      if (path === '/pair/redeem') return {status: 200, text: async () => csrf};
      assert.equal(path, '/ocr');
      assert.equal(options.body, file);
      assert.equal(options.headers['X-Caskhead-Csrf'], csrf);
      const {status, ...body} = labelReply;
      return Response.json(body, {status});
    }});
    pairPhone();
    await turn();
    const {nodes} = state.mounted;
    const photo = label(nodes);
    assert.equal(photo.panel.hidden, !labelEnabled);
    fill(nodes, {name: 'Unchanged draft'});
    photo.choose(file);
    assert.deepEqual(requests, ['/pair/redeem']);
    photo.read();
    await turn();
    if (labelEnabled) {
      assert.equal(photo.text.textContent, labelReply.text);
      assert.deepEqual(requests, ['/pair/redeem', '/ocr']);
    } else {
      assert.equal(photo.results.hidden, true);
      assert.deepEqual(requests, ['/pair/redeem']);
    }
    assert.equal(nodes.name.value, 'Unchanged draft');
    review(nodes);
    assert.ok(requests.every(path => !path.startsWith('/bottles')));
  }
});

test('explicit Read label uses the shipped JPEG converter and sends only its PNG to /ocr', async () => {
  // Synthetic 4096×2048 JPEG framing. Pixel decoding and PNG encoding are browser doubles.
  const source = Uint8Array.of(
    0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 8, 0, 16, 0, 1, 1, 0x11, 0,
    0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0, 0x3f, 0xff, 0xd9,
  );
  const jpeg = new File([source], 'private-label.jpg', {type: 'image/jpeg'});
  const bytes = Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10);
  const converted = new Blob([bytes], {type: 'image/png'});
  const csrf = 'ca'.repeat(32);
  const requests = [], decodes = [], draws = [], encodes = [];
  let finish, closed = false;
  const bitmap = {width: 4096, height: 2048, close() { closed = true; }};
  const canvas = {
    getContext: () => ({drawImage: (...args) => draws.push(args)}),
    toBlob(done, type) { encodes.push(type); finish = done; },
  };
  const {state, pairPhone} = setup({
    labelMarkup: true,
    labelEnabled: true,
    jpegBrowser: {canvas, async decode(blob) { decodes.push(blob); return bitmap; }},
    async fetch(path, options) {
      requests.push({path, options});
      if (path === '/pair/redeem') return new Response(csrf);
      const {status, ...body} = labelReply;
      return Response.json(body, {status});
    },
  });
  pairPhone();
  await turn();
  const {nodes} = state.mounted;
  const photo = label(nodes);
  fill(nodes, {name: 'Unchanged draft', capacity: '375'});
  photo.choose(jpeg);
  await turn();
  assert.deepEqual(decodes, [], 'selection alone never decodes');
  assert.deepEqual(requests.map(({path}) => path), ['/pair/redeem'], 'selection alone never uploads');
  photo.read();
  photo.read();
  await turn();
  assert.equal(decodes.length, 1, 'double Read cannot start a second conversion');
  assert.equal(decodes[0].type, 'image/jpeg');
  assert.deepEqual(new Uint8Array(await decodes[0].arrayBuffer()), source);
  assert.deepEqual(draws, [[bitmap, 0, 0, 2048, 1024]]);
  assert.equal(closed, true);
  assert.deepEqual(encodes, ['image/png']);
  assert.deepEqual(requests.map(({path}) => path), ['/pair/redeem'], 'no upload during conversion');
  finish(converted);
  await turn();
  assert.equal(canvas.width, 0);
  assert.equal(canvas.height, 0);

  assert.deepEqual(requests.map(({path}) => path), ['/pair/redeem', '/ocr']);
  const {options} = requests[1];
  assert.equal(options.method, 'POST');
  assert.equal(options.credentials, 'same-origin');
  assert.equal(options.headers['Content-Type'], 'image/png');
  assert.equal(options.headers['X-Caskhead-Csrf'], csrf);
  assert.equal(options.body, converted);
  assert.notEqual(options.body, jpeg);
  assert.deepEqual(new Uint8Array(await options.body.arrayBuffer()), bytes);
  assert.equal(photo.results.hidden, false);
  assert.equal(photo.text.textContent, labelReply.text);
  assert.equal(nodes.name.value, 'Unchanged draft');
  assert.equal(nodes.capacity.value, '375');
  photo.buttons().find(button => button.textContent.startsWith('Use Capacity: 700 mL')).fire('click');
  assert.equal(nodes.capacity.value, '700');
  assert.equal(nodes.capacity.readOnly, false);

  photo.choose(new File([source.subarray(0, -2)], 'truncated.jpg', {type: 'image/jpeg'}));
  photo.read();
  await turn();
  assert.match(photo.status.textContent, /could not prepare.*manual/i);
  assert.equal(decodes.length, 1, 'invalid framing never reaches the browser decoder');
  assert.deepEqual(requests.map(({path}) => path), ['/pair/redeem', '/ocr'], 'invalid framing never uploads');
  review(nodes);
  assert.equal(requests.length, 2, 'reading, applying and reviewing never save');
});

test('label OCR rejects invalid JPEG sizes and invalid or failed local conversions without uploading', async () => {
  const conversions = [], uploads = [], saves = [];
  let result;
  const {mount, state} = setup({labelMarkup: true, async convert(file) {
    conversions.push(file);
    if (result instanceof Error) throw result;
    return result;
  }});
  const cleanup = mount(async draft => { saves.push(draft); return 201; }, noAction, noAction, undefined,
    async body => { uploads.push(body); return {status: 204}; });
  const {nodes} = state.mounted;
  const photo = label(nodes);
  fill(nodes, {name: 'Keep draft'});
  for (const size of [0, 1.5, png.size + 1]) {
    photo.choose({...jpegFile, size});
    photo.read();
    assert.match(photo.status.textContent, /JPEG.*10 MiB.*manual/i);
  }
  assert.deepEqual(conversions, []);

  const jpeg = new File(['original JPEG'], 'label.jpg', {type: 'image/jpeg'});
  photo.choose(jpeg);
  const rejected = [new Error('private decode details'), null, jpeg,
    new Blob([], {type: 'image/png'}),
    new Blob([new Uint8Array(png.size + 1)], {type: 'image/png'}),
    {type: 'image/png', size: 8}];
  for (result of rejected) {
    photo.read();
    await turn();
    assert.match(photo.status.textContent, /JPEG.*manual/i);
    assert.doesNotMatch(photo.status.textContent, /private/);
    assert.equal(photo.results.hidden, true);
    assert.equal(photo.text.textContent, '');
    assert.equal(nodes.name.value, 'Keep draft');
  }
  assert.deepEqual(conversions, rejected.map(() => jpeg), 'no automatic retries');
  assert.deepEqual(uploads, []);
  review(nodes);
  assert.deepEqual(saves, []);
  nodes.save.fire('click');
  await turn();
  assert.equal(saves.length, 1);
  assert.equal(saves[0].name, 'Keep draft');
  cleanup();
});

for (const transition of ['file change', 'file replacement without change event', 'draft edit', 'review', 'cleanup']) {
  test(`label OCR discards unfinished JPEG conversion on ${transition}`, async () => {
    let finish;
    const uploads = [];
    const {mount, state} = setup({labelMarkup: true, convert: () => new Promise(resolve => { finish = resolve; })});
    const cleanup = mount(noAction, noAction, noAction, undefined, async body => {
      uploads.push(body);
      return labelReply;
    });
    const {nodes} = state.mounted;
    const photo = label(nodes);
    fill(nodes, {name: 'Draft'});
    photo.choose(jpegFile);
    photo.read();
    assert.equal(typeof finish, 'function', 'local conversion has started');
    assert.deepEqual(uploads, []);
    let nextCleanup;
    if (transition === 'file change') photo.choose(png);
    if (transition === 'file replacement without change event') photo.file.files = [png];
    if (transition === 'draft edit') {
      nodes.name.value = 'Edited draft';
      nodes.form.fire('input', nodes.name);
    }
    if (transition === 'review') {
      review(nodes);
      photo.read();
      nodes.edit.fire('click');
    }
    if (transition === 'cleanup') {
      cleanup();
      nextCleanup = mount(noAction, noAction, noAction, undefined, noAction);
    }

    finish(new Blob(['converted PNG'], {type: 'image/png'}));
    await turn();
    assert.deepEqual(uploads, []);
    assert.equal(photo.status.textContent, '');
    assert.equal(photo.results.hidden, true);
    assert.equal(photo.text.textContent, '');
    assert.equal(photo.options.children.length, 0);
    assert.equal(nodes.name.value, transition === 'draft edit' ? 'Edited draft' : 'Draft');
    if (nextCleanup) {
      const next = label(state.mounted.nodes);
      assert.equal(next.status.textContent, '');
      assert.equal(next.results.hidden, true);
      nextCleanup();
    } else {
      photo.choose(png);
      photo.read();
      await turn();
      assert.deepEqual(uploads, [png], 'another explicit Read still works');
      cleanup();
    }
  });
}

test('paired scripts send only a signature-checked original PNG and leave typed Check available when the route is missing', async () => {
  const requests = [];
  const csrf = 'ca'.repeat(32);
  // Synthetic 1×1 grayscale PNG; the scan response is stubbed.
  const bytes = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAsTj2FAAAAABJRU5ErkJggg==', 'base64');
  const file = new File([bytes], 'synthetic.png', {type: 'image/png'});
  let available = false;
  const {state, pairPhone} = setup({labelMarkup: true, async fetch(path, options) {
    requests.push(path);
    if (path === '/pair/redeem') {
      assert.equal(options.body, '00012345');
      return new Response(csrf);
    }
    assert.equal(options.headers['X-Caskhead-Csrf'], csrf);
    if (path === '/scan/png') {
      assert.equal(options.headers['Content-Type'], 'image/png');
      assert.equal(options.body, file);
      const {format, digits, gtin14} = decoded;
      return available ? Response.json({format, digits, gtin14}) : new Response(null, {status: 404});
    }
    assert.equal(path, '/scan/choices');
    assert.deepEqual(JSON.parse(options.body), originalCode);
    return Response.json({gtin14: GTIN, choices: [single]});
  }});
  assert.equal(state.mounted, null);
  pairPhone();
  await turn();
  const {nodes} = state.mounted;
  const scan = scanner(nodes);
  const code = barcode(nodes);
  scan.choose(renamedJpeg);
  scan.scan();
  await turn();
  assert.deepEqual(requests, ['/pair/redeem'], 'rejected bytes never reach fetch');
  assert.match(scan.status.textContent, /could not verify.*manual/i);

  scan.choose(file);
  await turn();
  assert.deepEqual(requests, ['/pair/redeem']);
  scan.scan();
  await turn();
  assert.match(scan.status.textContent, /scanning is not available on this server.*type the barcode/i);
  assert.deepEqual(requests, ['/pair/redeem', '/scan/png']);

  code.choose(originalCode.format);
  code.type(originalCode.digits);
  code.check();
  await turn();
  assert.equal(nodes.name.value, single.name);

  available = true;
  code.type('');
  scan.scan();
  await turn();
  review(nodes);
  assert.equal(code.digits.value, originalCode.digits);
  assert.equal(nodes.name.value, single.name);
  assert.deepEqual(requests, ['/pair/redeem', '/scan/png', '/scan/choices', '/scan/png', '/scan/choices']);
});

test('only explicit Scan submits the selected PNG; a match flows into review but not Save', async () => {
  const {mount, state} = setup();
  const uploads = [];
  const checks = [];
  const writes = [];
  let finishScan;
  let finishCheck;
  const cleanup = mount(() => assert.fail('not a new release'), payload => {
    checks.push(structuredClone(payload));
    return new Promise(resolve => { finishCheck = resolve; });
  }, async payload => { writes.push(structuredClone(payload)); return 201; }, file => {
    uploads.push(file);
    return new Promise(resolve => { finishScan = resolve; });
  });
  const {nodes} = state.mounted;
  const code = barcode(nodes);
  const scan = scanner(nodes);
  fill(nodes, {name: 'Manual rye', brand: 'Manual brand', capacity: '700', location: 'Shelf A'});
  scan.choose(png);
  review(nodes);
  scan.scan(); // Hidden during review, even if a click is dispatched.
  nodes.edit.fire('click');
  assert.equal(uploads.length, 0);
  assert.equal(checks.length, 0);

  scan.button.focus();
  scan.scan();
  scan.scan();
  await turn();
  assert.equal(uploads.length, 1);
  assert.equal(uploads[0], png);
  assert.match(scan.status.textContent, /scanning/i);
  finishScan(decoded);
  await turn();
  scan.scan(); // The scan still owns the pending lookup.
  assert.equal(uploads.length, 1);
  assert.deepEqual(checks, [originalCode]);
  assert.equal(code.format.value, originalCode.format);
  assert.equal(code.digits.value, originalCode.digits);
  assert.equal(nodes.name.value, 'Manual rye');
  finishCheck(matches(single));
  await turn();
  assert.equal(state.focused, scan.button, 'asynchronous feedback does not move focus');
  assert.match(code.result.textContent, /one local match/i);
  assert.equal(nodes.name.value, single.name);
  assert.equal(nodes.review.hidden, true);
  assert.equal(writes.length, 0);

  pick(nodes, '');
  assert.deepEqual(fieldIds.map(id => nodes[id].value), ['Manual rye', 'Manual brand', '700', 'Shelf A']);
  pick(nodes, '0');
  review(nodes);
  assert.match(nodes['reviewed-code'].textContent, /UPC-E 00000116 \(GTIN-14: 00000100000016\)/);
  assert.equal(writes.length, 0);
  nodes.save.fire('click');
  await turn();
  assert.deepEqual(writes, [{
    draft: 'c0c1c2c3c4c546c788c9cacbcccdcecf', confirm: true,
    release: single.release, revision: single.revision, ...originalCode, package_ml: 750,
    location: 'Shelf A',
  }]);
  assert.equal(scan.file.value, '', 'the previous image is cleared for the next bottle');
  assert.equal(scan.status.textContent, '');
  cleanup();
});

test('scanned ambiguity requires a choice; an unknown scan leaves the manual draft unchanged', async () => {
  const {mount, state} = setup();
  const other = {...single, package_ml: 700};
  let response = matches(single, other);
  const cleanup = mount(() => assert.fail('not saving'), async () => response,
    () => assert.fail('not saving'), async () => decoded);
  const {nodes} = state.mounted;
  const scan = scanner(nodes);
  fill(nodes, {name: 'Manual rye', brand: 'Manual brand', capacity: '375', location: 'Shelf B'});
  scan.choose(png);
  scan.scan();
  await turn();
  assert.equal(nodes.choice.selectedIndex, -1);
  assert.equal(nodes.form.fire('submit'), true);
  assert.equal(state.focused, nodes.choice);
  assert.equal(nodes.review.hidden, true);
  pick(nodes, '');
  review(nodes);
  assert.equal(nodes['reviewed-code'].hidden, true);
  nodes.edit.fire('click');

  response = matches();
  scan.scan();
  await turn();
  assert.match(barcode(nodes).result.textContent, /no .*match.*manual/i);
  assert.equal(nodes.matches.hidden, true);
  assert.equal(nodes.name.readOnly, false);
  assert.deepEqual(fieldIds.map(id => nodes[id].value), ['Manual rye', 'Manual brand', '375', 'Shelf B']);
  review(nodes);
  assert.equal(nodes['reviewed-code'].hidden, true);
  cleanup();
});

test('missing, empty, oversized and non-PNG selections are not sent and do not clear earlier choices', async () => {
  const {mount, state} = setup();
  let uploads = 0;
  const cleanup = mount(() => assert.fail('not saving'), async () => matches(single), undefined,
    async () => { uploads++; return decoded; });
  const {nodes} = state.mounted;
  const scan = scanner(nodes);
  await lookup(nodes);
  for (const [file, message] of [
    [undefined, /choose.*PNG/i],
    [{...png, size: 0}, /nonempty.*PNG/i],
    [{...png, size: png.size + 1}, /10 MiB/i],
    [{...png, type: 'image/jpeg'}, /PNG/i],
  ]) {
    scan.choose(file);
    scan.scan();
    assert.match(scan.status.textContent, message);
    assert.match(scan.status.textContent, /manual/i);
    assert.equal(nodes.choice.value, '0');
    assert.equal(nodes.name.value, single.name);
  }
  assert.equal(uploads, 0);
  cleanup();
});

for (const [outcome, file] of [
  ['renamed JPEG', renamedJpeg],
  ['truncated PNG signature', new File([pngSignature.subarray(0, 7)], 'short.png', {type: 'image/png'})],
  ['failed header read', {...png, slice: () => ({async arrayBuffer() { throw new Error('private read details'); }})}],
]) {
  test(`Scan PNG never sends a ${outcome} or looks it up, and manual entry still saves`, async () => {
    const {mount, state} = setup();
    const calls = [], saves = [];
    const cleanup = mount(async draft => { saves.push(structuredClone(draft)); return 201; },
      async () => { calls.push('lookup'); return matches(single); }, noAction,
      async () => { calls.push('scan'); return decoded; });
    const {nodes} = state.mounted;
    const code = barcode(nodes);
    const scan = scanner(nodes);
    fill(nodes, {name: 'Manual rye', capacity: '700', location: 'Shelf C'});
    code.choose('EAN_8');
    code.type('01234565');
    scan.choose(file);
    await turn();
    assert.deepEqual(calls, [], 'selection alone sends nothing');
    scan.scan();
    await turn();
    assert.deepEqual(calls, [], 'rejected headers never reach scan transport or lookup');
    assert.match(scan.status.textContent, /manual/i);
    assert.doesNotMatch(scan.status.textContent, /private read details/);
    assert.equal(code.format.value, 'EAN_8');
    assert.equal(code.digits.value, '01234565');
    assert.equal(nodes.name.value, 'Manual rye');
    assert.equal(nodes.name.readOnly, false);

    nodes.name.value = 'Edited rye';
    nodes.form.fire('input', nodes.name);
    review(nodes);
    assert.equal(nodes['reviewed-code'].hidden, true);
    assert.deepEqual(saves, []);
    nodes.save.fire('click');
    await turn();
    assert.deepEqual(saves.map(({draft, ...details}) => details), [{
      confirm: true, name: 'Edited rye', brand: '', capacity_ml: 700, location: 'Shelf C',
    }]);
    assert.deepEqual(calls, []);
    cleanup();
  });
}

for (const dispatchChange of [true, false]) {
  test(`Scan PNG drops a valid stale header after file replacement ${dispatchChange ? 'with' : 'without'} change`, async () => {
    let finishHeader;
    const held = {...png, slice: () => ({arrayBuffer: () => new Promise(resolve => { finishHeader = resolve; })})};
    const replacement = {...png};
    const uploads = [], checks = [];
    const {mount, state} = setup();
    const cleanup = mount(noAction, async payload => { checks.push(structuredClone(payload)); return matches(); },
      noAction, async file => { uploads.push(file); return decoded; });
    const {nodes} = state.mounted;
    const scan = scanner(nodes);
    fill(nodes, {name: 'Keep draft'});
    scan.choose(held);
    scan.scan();
    await turn();
    assert.equal(uploads.length, 0, 'scan transport must wait for header verification');
    assert.deepEqual(checks, []);
    assert.equal(typeof finishHeader, 'function', 'the header read is pending');

    if (dispatchChange) scan.choose(replacement);
    else scan.file.files = [replacement];
    finishHeader(pngSignature.buffer);
    await turn();
    assert.deepEqual(uploads, [], 'late verification cannot upload either file');
    assert.deepEqual(checks, []);
    assert.equal(barcode(nodes).digits.value, '');
    assert.equal(nodes.name.value, 'Keep draft');

    scan.scan();
    await turn();
    assert.equal(uploads.length, 1);
    assert.equal(uploads[0], replacement, 'a fresh click sends the original selected object');
    assert.deepEqual(checks, [originalCode]);
    review(nodes);
    assert.equal(nodes['name-value'].textContent, 'Keep draft');
    cleanup();
  });
}

test('candidate replacement scans cannot carry an old package through failure or denial', async () => {
  for (const status of [204, 403, 422, 0]) {
    const {mount, state} = setup({explicitChoice: true});
    const cleanup = mount(assert.fail, async () => matches(single), assert.fail, async () => ({status}));
    const {nodes} = state.mounted;
    fill(nodes, {name: 'Manual rye', capacity: '700', location: 'Shelf C'});
    await lookup(nodes);
    pick(nodes, '0');
    assert.equal(nodes.capacity.value, '750');
    const scan = scanner(nodes);
    scan.choose(status ? png : {...png, size: 0});
    scan.scan();
    await turn();
    assert.equal(nodes.matches.hidden, true);
    assert.equal(nodes.choice.options.length, 0);
    assert.equal(nodes.name.value, 'Manual rye');
    assert.equal(nodes.capacity.value, '700');
    assert.equal(nodes.location.value, 'Shelf C');
    nodes.form.fire('submit');
    assert.equal(nodes.review.hidden, false);
    assert.equal(nodes['reviewed-code'].hidden, true);
    cleanup();
  }
});

test('scan failures explain recovery without clobbering typed code or a manual bottle draft', async () => {
  const {mount, state} = setup();
  let response;
  let uploads = 0;
  let checks = 0;
  const cleanup = mount(() => assert.fail('not saving'), async () => { checks++; return matches(); }, undefined,
    async () => { uploads++; if (response) return response; throw new Error('private failure'); });
  const {nodes} = state.mounted;
  const code = barcode(nodes);
  const scan = scanner(nodes);
  fill(nodes, {name: 'Manual rye', location: 'Shelf C'});
  code.choose('EAN_8');
  code.type('00000116');
  scan.choose({...png, name: 'private.png'});
  const cases = [
    [{status: 204}, /no .*barcode/i],
    [{status: 403}, /pair again/i],
    [{status: 413}, /smaller|limits/i],
    [{status: 415}, /PNG/i],
    [{status: 422}, /still PNG/i],
    [{status: 429}, /busy/i],
    [{status: 408}, /time/i],
    [{status: 500}, /could not/i],
    [{...decoded, format: 'bad'}, /could not/i],
    [{...decoded, digits: 116}, /could not/i],
    [{...decoded, digits: '0000116\n'}, /could not/i],
    [{...decoded, gtin14: '0000010000001\n'}, /could not/i],
    [null, /could not/i],
  ];
  for (const [reply, message] of cases) {
    response = reply;
    scan.scan();
    await turn();
    assert.match(scan.status.textContent, message);
    assert.match(scan.status.textContent, /manual/i);
    assert.doesNotMatch(scan.status.textContent, /private/);
    assert.equal(code.format.value, 'EAN_8');
    assert.equal(code.digits.value, '00000116');
    assert.deepEqual(fieldIds.map(id => nodes[id].value), ['Manual rye', '', '750', 'Shelf C']);
    assert.equal(nodes.review.hidden, true);
  }
  assert.equal(uploads, cases.length, 'never retry a read automatically');
  assert.equal(checks, 0, 'failures never look up the typed or malformed code');
  review(nodes);
  cleanup();
});

test('a mismatched GTIN from catalog lookup is not treated as a decoded match', async () => {
  const {mount, state} = setup();
  const cleanup = mount(() => assert.fail('not saving'), async () => ({...matches(single), text: '00000000000116'}),
    undefined, async () => decoded);
  const {nodes} = state.mounted;
  fill(nodes);
  const scan = scanner(nodes);
  scan.choose(png);
  scan.scan();
  await turn();
  assert.match(barcode(nodes).result.textContent, /could not be confirmed.*manual/i);
  assert.equal(nodes.matches.hidden, true);
  assert.equal(nodes.name.value, 'Cask sample');
  review(nodes);
  cleanup();
});

for (const phase of ['decoding', 'looking up']) {
  test(`file replacement, typed edits, review and unmount make a scan stale while ${phase}`, async () => {
    const {mount, state} = setup();
    const scans = [];
    const checks = [];
    const cleanup = mount(() => assert.fail('not saving'), () => new Promise(resolve => checks.push(resolve)),
      undefined, () => new Promise(resolve => scans.push(resolve)));
    const {nodes} = state.mounted;
    const code = barcode(nodes);
    const scan = scanner(nodes);
    fill(nodes);
    scan.choose(png);

    async function start() {
      scan.scan();
      await turn();
      if (phase === 'looking up') {
        scans.at(-1)(decoded);
        await turn();
        assert.match(code.result.textContent, /checking/i);
        return checks.at(-1);
      }
      return scans.at(-1);
    }
    const reply = phase === 'looking up' ? matches(single) : decoded;
    let finish = await start();
    scan.choose({...png}); // Even another file with the same name and size invalidates the result.
    const replaced = await start();
    finish(reply);
    await turn();
    assert.equal(nodes.matches.hidden, true);
    assert.match((phase === 'looking up' ? code.result : scan.status).textContent, /checking|scanning/i);
    assert.equal(scans.length, 2);

    code.choose('EAN_8');
    code.type('00000116');
    replaced(reply);
    await turn();
    assert.equal(code.format.value, 'EAN_8');
    assert.equal(code.digits.value, '00000116');
    assert.equal(nodes.matches.hidden, true);
    assert.equal(scan.status.textContent, '');

    finish = await start();
    nodes.name.value = 'Edited rye';
    nodes.form.fire('input', nodes.name);
    finish(reply);
    await turn();
    assert.equal(nodes.name.value, 'Edited rye');
    assert.equal(nodes.matches.hidden, true);
    assert.equal(scan.status.textContent, '');

    finish = await start();
    review(nodes);
    nodes.edit.fire('click');
    finish(reply);
    await turn();
    assert.equal(nodes.name.value, 'Edited rye');
    assert.equal(nodes.matches.hidden, true);
    assert.equal(scan.status.textContent, '');

    finish = await start();
    const pending = scan.status.textContent;
    cleanup();
    const next = mount(() => assert.fail('not saving'), undefined, undefined, () => assert.fail('not scanning'));
    finish(reply);
    await turn();
    assert.equal(nodes.matches.hidden, true);
    assert.equal(scan.status.textContent, pending);
    assert.equal(scanner(state.mounted.nodes).status.textContent, '');
    assert.equal(state.focused, state.mounted.nodes.title);
    assert.equal(checks.length, phase === 'looking up' ? 5 : 0);
    next();
  });
}

test('explicit typed Check supersedes a pending scan even for the same code', async () => {
  const {mount, state} = setup();
  let finishScan;
  let checks = 0;
  const cleanup = mount(() => assert.fail('not saving'), async () => { checks++; return matches(single); },
    undefined, () => new Promise(resolve => { finishScan = resolve; }));
  const {nodes} = state.mounted;
  const scan = scanner(nodes);
  const code = barcode(nodes);
  code.choose(originalCode.format);
  code.type(originalCode.digits);
  scan.choose(png);
  scan.scan();
  await turn();
  code.check();
  await turn();
  finishScan({status: 422});
  await turn();
  assert.equal(scan.status.textContent, '');
  assert.equal(nodes.name.value, single.name);
  assert.equal(checks, 1);
  cleanup();
});

const deniedSave = /access was denied.*reload.*owner.*fresh PIN.*pair again.*reloading.*discards unsaved details/i;
for (const matched of [false, true]) {
  for (const [status, context, message] of [
    [201, 'waiting', /bottle saved/i],
    [403, 'waiting', deniedSave],
    [409, 'waiting', /check.*desktop/i],
    [undefined, 'waiting', /not confirmed.*check.*desktop/i],
    [201, 'focus moved', /bottle saved/i],
    [403, 'focus moved', deniedSave],
    [201, 'window unfocused', /bottle saved/i],
    [403, 'tab hidden', deniedSave],
  ]) {
    const outcome = status ?? 'lost reply';
    test(`${matched ? 'mapped' : 'manual'} save result after ${outcome} with ${context}`, async () => {
      const {mount, state} = setup();
      const writes = [];
      let respond;
      const send = route => () => {
        writes.push(route);
        return new Promise((resolve, reject) => {
          respond = () => status === undefined ? reject(new Error('offline')) : resolve(status);
        });
      };
      const expectedWrites = [matched ? 'mapped' : 'manual'];
      const cleanup = mount(send('manual'), async () => matches(single), send('mapped'));
      const {nodes} = state.mounted;
      fill(nodes, {location: 'Shelf A'});
      if (matched) await lookup(nodes);
      editPrice(nodes, 'amount', '1250');
      editPrice(nodes, 'currency', 'USD');
      review(nodes);
      const saved = status === 201;
      const beforeSave = state.actions.length;
      nodes.save.fire('click');
      nodes.save.fire('click');
      assert.deepEqual(writes, expectedWrites);
      assert.equal(nodes.result.textContent, 'Saving…');
      assert.equal(state.focused, nodes.result);
      assert.equal(state.actions.slice(beforeSave).filter(([action]) => action === 'focus').length, 1);

      if (context === 'focus moved') nodes.title.focus();
      if (context === 'window unfocused') state.documentFocused = false;
      if (context === 'tab hidden') state.visibility = 'hidden';
      const active = state.focused;
      const beforeReply = state.actions.length;
      const layoutAtScroll = [];
      const scroll = nodes.result.scrollIntoView.bind(nodes.result);
      nodes.result.scrollIntoView = options => {
        layoutAtScroll.push([nodes.result.textContent, nodes.fields.hidden, nodes.review.hidden, nodes.location.value]);
        scroll(options);
      };
      respond();
      await turn();

      assert.match(nodes.result.textContent, message);
      assert.equal(state.focused, active);
      const waiting = context === 'waiting';
      assert.deepEqual(state.actions.slice(beforeReply), waiting ? [['scroll', nodes.result.id, 'nearest']] : []);
      assert.deepEqual(layoutAtScroll, waiting ? [[nodes.result.textContent, !saved, saved, saved ? '' : 'Shelf A']] : [],
        'reveal the final text after the layout or draft reset');
      assert.equal(nodes.fields.hidden, !saved);
      assert.equal(nodes.review.hidden, saved);
      assert.equal(nodes['reviewed-code'].hidden, saved || !matched);
      assert.equal(nodes.location.value, saved ? '' : 'Shelf A');
      assert.equal(nodes['name-value'].textContent, saved ? '' : matched ? single.name : 'Cask sample');
      assert.equal(nodes['location-value'].textContent, saved ? '' : 'Shelf A');
      assert.equal(nodes['price-value'].textContent, saved ? '' : '$1250.00');
      assert.deepEqual(priceIds.map(id => nodes[id].value), saved ? ['', ''] : ['1250', 'USD']);
      assert.equal(nodes.save.disabled, !saved);
      assert.equal(nodes.edit.disabled, !saved);
      nodes.edit.fire('click');
      if (!saved) nodes.form.fire('submit');
      nodes.save.fire('click');
      assert.deepEqual(writes, expectedWrites, 'no retry or fallback, even if Save is activated again');
      cleanup();
    });
  }
}

test('page exit ignores a late mapped save completion', async () => {
  const {mount, state} = setup();
  let finish;
  const cleanup = mount(() => assert.fail('wrong save route'), async () => matches(single),
    () => new Promise(resolve => { finish = resolve; }));
  const old = state.mounted.nodes;
  await lookup(old);
  review(old);
  old.save.fire('click');
  const pending = old.result.textContent;
  cleanup();
  const nextCleanup = mount(() => assert.fail('no new save'));
  const next = state.mounted.nodes;
  const beforeReply = state.actions.length;
  finish(201);
  await turn();
  assert.equal(old.result.textContent, pending);
  assert.equal(next.result.textContent, '');
  assert.equal(state.focused, next.title);
  assert.deepEqual(state.actions.slice(beforeReply), []);
  nextCleanup();
});

test('review is editable, renders literal text and writes only on explicit Save', async () => {
  const {mount, state} = setup();
  assert.equal(state.mounted, null);
  assert.equal(state.randomCalls, 0);
  const payloads = [];
  let finish;
  const cleanup = mount(draft => {
    payloads.push(structuredClone(draft));
    return new Promise(resolve => { finish = resolve; });
  });
  const {nodes} = state.mounted;
  assert.equal(state.focused, nodes.title);
  assert.equal(nodes.review.hidden, true);
  nodes.save.fire('click');
  assert.equal(payloads.length, 0);

  fill(nodes, {name: '<img src=x onerror=alert(1)>', brand: '<b>Brand</b>', capacity: '4294967295'});
  review(nodes);
  assert.equal(state.focused, nodes['review-title']);
  assert.equal(nodes.fields.hidden, true);
  assert.equal(nodes['name-value'].textContent, nodes.name.value);
  assert.equal(nodes['brand-value'].textContent, nodes.brand.value);
  assert.equal(nodes['capacity-value'].textContent, '4294967295 mL');
  assert.equal(nodes['location-value'].textContent, 'Not specified');
  assert.equal(payloads.length, 0);
  nodes.edit.fire('click');
  assert.equal(state.focused, nodes.name);
  assert.equal(nodes.fields.hidden, false);
  assert.equal(nodes.name.value, '<img src=x onerror=alert(1)>');
  nodes.location.value = '<Shelf>';
  review(nodes);
  assert.equal(nodes['location-value'].textContent, '<Shelf>');
  nodes.name.value = 'Not the reviewed name';
  nodes.save.fire('click');
  nodes.save.fire('click');
  nodes.edit.fire('click');
  nodes.form.fire('submit');
  assert.equal(nodes.save.disabled, true);
  assert.equal(nodes.edit.disabled, true);
  assert.match(nodes.result.textContent, /saving/i);
  assert.deepEqual(payloads, [{
    draft: 'c0c1c2c3c4c546c788c9cacbcccdcecfd0d1d2d3d4d546d798d9dadbdcdddedf',
    confirm: true,
    name: '<img src=x onerror=alert(1)>',
    brand: '<b>Brand</b>',
    capacity_ml: 4294967295,
    location: '<Shelf>',
  }]);

  finish(201);
  await turn();
  assert.match(nodes.result.textContent, /bottle saved/i);
  assert.equal(state.focused, nodes.result);
  assert.equal(nodes.review.hidden, true);
  assert.equal(nodes.fields.hidden, false);
  assert.equal(nodes.name.value, '');
  nodes.save.fire('click');
  assert.equal(payloads.length, 1);
  cleanup();
});

test('manual age and ABV are editable, saved as exact JSON integers, and cleared after Save', async () => {
  const requests = [];
  const csrf = 'ca'.repeat(32);
  const {state, pairPhone} = setup({async fetch(path, options) {
    if (path === '/pair/redeem') return new Response(csrf);
    requests.push({path, headers: options.headers, body: JSON.parse(options.body)});
    return new Response(null, {status: 201});
  }});
  pairPhone();
  await turn();
  const {nodes} = state.mounted;
  fill(nodes, {age: '12', abv: '46.25'});
  review(nodes);
  assert.equal(nodes['age-value'].textContent, '12 years');
  assert.equal(nodes['abv-value'].textContent, '46.25%');
  nodes.edit.fire('click');
  assert.equal(nodes.age.value, '12');
  assert.equal(nodes.abv.value, '46.25');
  assert.equal(nodes['age-value'].textContent, '');
  assert.equal(nodes['abv-value'].textContent, '');
  nodes.save.fire('click');
  assert.equal(requests.length, 0);

  for (const [age, abv, ageText, abvText, expected] of [
    ['', '', 'Not specified', 'Not specified', {}],
    ['65535', '0.29', '65535 years', '0.29%', {age_years: 65535, abv_bp: 29}],
    ['0', '0', '0 years', '0%', {age_years: 0, abv_bp: 0}],
    ['', '100.00', 'Not specified', '100.00%', {abv_bp: 10000}],
    ['1', '', '1 year', 'Not specified', {age_years: 1}],
    ['', '46.2', 'Not specified', '46.2%', {abv_bp: 4620}],
  ]) {
    fill(nodes, {age, abv});
    const before = requests.length;
    review(nodes);
    assert.equal(nodes['age-value'].textContent, ageText);
    assert.equal(nodes['abv-value'].textContent, abvText);
    assert.equal(requests.length, before);
    nodes.age.value = '7';
    nodes.abv.value = '50';
    nodes.save.fire('click');
    await turn();
    assert.equal(requests.length, before + 1);
    const {path, headers, body} = requests.at(-1);
    assert.equal(path, '/bottles');
    assert.equal(headers['X-Caskhead-Csrf'], csrf);
    assert.deepEqual(body, {
      draft: 'c0c1c2c3c4c546c788c9cacbcccdcecfd0d1d2d3d4d546d798d9dadbdcdddedf',
      confirm: true, name: 'Cask sample', brand: '', capacity_ml: 750, location: '', ...expected,
    });
    assert.match(nodes.result.textContent, /bottle saved/i);
    for (const id of strengthIds) {
      assert.equal(nodes[id].value, '');
      assert.equal(nodes[`${id}-value`].textContent, '');
    }
  }
});

function editPrice(nodes, id, value) {
  nodes[id].value = value;
  nodes.form.fire(id === 'currency' ? 'change' : 'input', nodes[id]);
}

function assertPriceError(nodes, id, message) {
  assert.equal(nodes[id].getAttribute('aria-invalid'), 'true');
  assert.equal(nodes[id].getAttribute('aria-describedby'),
    id === 'amount' ? `${nodes['amount-hint'].id} ${nodes.error.id}` : nodes.error.id);
  assert.equal(nodes['error-link'].getAttribute('href'), `#${nodes[id].id}`);
  assert.match(nodes['error-link'].textContent, message);
}

function assertPriceUnmarked(nodes, id) {
  assert.equal(nodes[id].getAttribute('aria-invalid'), null);
  assert.equal(nodes[id].getAttribute('aria-describedby'), id === 'amount' ? nodes['amount-hint'].id : null);
}

const maxPrice = '9223372036854775807';
const amountWarning = /USD.*decimal.*minor units/i;

test('phone price rejects noncanonical amounts or i64 overflow before review', () => {
  const {mount, state} = setup();
  const cleanup = mount(noAction);
  const {nodes} = state.mounted;
  fill(nodes);
  editPrice(nodes, 'currency', 'USD');
  for (const value of ['00', '01', '-0', '-1', '+1', '1.001', '1e3', '1,000', '１', ' ', '1 ', '1\n',
    '92233720368547758.08', '10000000000000000000']) {
    editPrice(nodes, 'amount', value);
    assert.equal(nodes.form.fire('submit'), true);
    assert.equal(nodes.review.hidden, true, JSON.stringify(value));
    assert.equal(state.focused, nodes.amount);
    assertPriceError(nodes, 'amount', amountWarning);
  }
  assert.equal(state.randomCalls, 0);
  cleanup();
});

test('other currencies retain whole minor units and reject decimals or overflow', () => {
  const {mount, state} = setup();
  const cleanup = mount(noAction);
  const {nodes} = state.mounted;
  fill(nodes);
  editPrice(nodes, 'currency', 'JPY');
  for (const value of ['1.0', '9223372036854775808']) {
    editPrice(nodes, 'amount', value);
    nodes.form.fire('submit');
    assert.equal(nodes.review.hidden, true);
    assertPriceError(nodes, 'amount', amountWarning);
  }
  editPrice(nodes, 'amount', maxPrice);
  review(nodes);
  assert.equal(nodes['price-value'].textContent, `${maxPrice} JPY (minor units)`);
  cleanup();
});

test('phone price correction retargets or clears the linked error without moving focus or saving', () => {
  const {mount, state} = setup();
  const cleanup = mount(noAction);
  const {nodes} = state.mounted;
  const link = nodes['error-link'];
  fill(nodes);
  editPrice(nodes, 'amount', '00');
  assert.equal(link.getAttribute('href'), null, 'feedback starts only after attempting review');
  nodes.form.fire('submit');
  assert.equal(state.focused, nodes.amount);
  assertPriceError(nodes, 'amount', amountWarning);

  nodes.location.focus();
  nodes.form.fire('input', nodes.location);
  assertPriceError(nodes, 'amount', amountWarning);
  assert.equal(state.focused, nodes.location);
  nodes.amount.focus();
  editPrice(nodes, 'amount', '0.05');
  assertPriceError(nodes, 'currency', /choose a currency/i);
  assertPriceUnmarked(nodes, 'amount');
  assert.equal(state.focused, nodes.amount);
  assert.equal(link.fire('click'), true);
  assert.equal(state.focused, nodes.currency);
  editPrice(nodes, 'amount', '');
  assertPriceUnmarked(nodes, 'currency');
  assert.equal(link.getAttribute('href'), null);
  assert.equal(link.textContent, '');
  assert.equal(state.focused, nodes.currency);

  editPrice(nodes, 'currency', 'JPY');
  nodes.form.fire('submit');
  assert.equal(state.focused, nodes.amount);
  assertPriceError(nodes, 'amount', /enter a price or choose unknown/i);
  nodes.currency.focus();
  editPrice(nodes, 'currency', '');
  assertPriceUnmarked(nodes, 'amount');
  assert.equal(link.getAttribute('href'), null);
  assert.equal(link.textContent, '');
  assert.equal(state.focused, nodes.currency);
  assert.equal(nodes.review.hidden, true);
  assert.equal(state.randomCalls, 0);
  cleanup();
});

test('manual phone price is reviewed exactly and sent as strings only on Save, or omitted when unknown', async () => {
  const requests = [];
  const csrf = 'ca'.repeat(32);
  const {state, pairPhone} = setup({async fetch(path, options) {
    if (path === '/pair/redeem') return new Response(csrf);
    requests.push({path, body: JSON.parse(options.body)});
    return new Response(null, {status: 201});
  }});
  pairPhone();
  await turn();
  const {nodes} = state.mounted;
  fill(nodes);
  editPrice(nodes, 'amount', '0');
  editPrice(nodes, 'currency', 'JPY');
  review(nodes);
  assert.equal(nodes['price-value'].textContent, '0 JPY (minor units)');
  nodes.edit.fire('click');
  assert.deepEqual(priceIds.map(id => nodes[id].value), ['0', 'JPY']);
  assert.equal(nodes['price-value'].textContent, '');
  editPrice(nodes, 'amount', '');
  editPrice(nodes, 'currency', 'USD');
  editPrice(nodes, 'amount', '92233720368547758.07');
  review(nodes);
  assert.equal(nodes['price-value'].textContent, '$92233720368547758.07');
  assert.deepEqual(requests, []);
  nodes.amount.value = '1';
  nodes.currency.value = 'JPY';
  nodes.save.fire('click');
  await turn();
  assert.deepEqual(priceIds.map(id => nodes[id].value), ['', '']);
  assert.equal(nodes['price-value'].textContent, '');

  fill(nodes);
  review(nodes);
  assert.equal(nodes['price-value'].textContent, 'Unknown');
  assert.equal(requests.length, 1);
  nodes.save.fire('click');
  await turn();
  const manual = {draft: 'c0c1c2c3c4c546c788c9cacbcccdcecfd0d1d2d3d4d546d798d9dadbdcdddedf',
    confirm: true, name: 'Cask sample', brand: '', capacity_ml: 750, location: ''};
  assert.deepEqual(requests, [
    {path: '/bottles', body: {...manual, cost_minor: maxPrice, currency: 'USD'}},
    {path: '/bottles', body: manual},
  ]);
});

for (const matched of [false, true]) {
  test(`${matched ? 'matched' : 'manual'} USD prices convert exactly and currency changes cannot reinterpret`, async () => {
    const saves = [];
    const {mount, state} = setup();
    const save = async payload => { saves.push(structuredClone(payload)); return 201; };
    const cleanup = mount(save, async () => matches(single), save);
    const {nodes} = state.mounted;
    for (const [input, minor, label] of [['49', '4900', '$49.00'], ['0', '0', '$0.00'],
      ['0.05', '5', '$0.05'], ['12.5', '1250', '$12.50'],
      ['92233720368547758.07', maxPrice, '$92233720368547758.07']]) {
      fill(nodes);
      if (matched) await lookup(nodes);
      editPrice(nodes, 'currency', 'USD');
      editPrice(nodes, 'amount', input);
      review(nodes);
      assert.equal(nodes['price-value'].textContent, label);
      assert.equal(saves.length, 0);
      nodes.save.fire('click');
      await turn();
      assert.equal(saves.pop().cost_minor, minor);
    }
    fill(nodes);
    editPrice(nodes, 'currency', 'USD');
    editPrice(nodes, 'amount', '49');
    nodes.currency.value = 'JPY'; // Review also checks changes without an event.
    nodes.form.fire('submit');
    assert.equal(nodes.review.hidden, true);
    assertPriceError(nodes, 'currency', /clear.*amount|restore.*currency/i);
    editPrice(nodes, 'amount', '50');
    assertPriceError(nodes, 'currency', /clear.*amount|restore.*currency/i);
    editPrice(nodes, 'currency', 'USD');
    assertPriceUnmarked(nodes, 'currency');
    editPrice(nodes, 'currency', 'JPY');
    editPrice(nodes, 'amount', '');
    editPrice(nodes, 'amount', '49');
    review(nodes);
    assert.equal(nodes['price-value'].textContent, '49 JPY (minor units)');
    cleanup();
  });
}

test('matched phone price survives barcode choices and Edit, validates the pair, and clears only on success', async () => {
  const checks = [], saves = [];
  let finish;
  const {mount, state} = setup();
  const cleanup = mount(noAction, code => {
    checks.push(structuredClone(code));
    return matches(single, {...single, package_ml: 700});
  }, draft => {
    saves.push(structuredClone(draft));
    return new Promise(resolve => { finish = resolve; });
  });
  const {nodes} = state.mounted;
  fill(nodes);
  editPrice(nodes, 'amount', '0');
  await lookup(nodes);
  for (const choice of ['0', '1', '', '0']) {
    pick(nodes, choice);
    assert.equal(nodes.amount.value, '0');
    assert.equal(nodes.amount.readOnly, false);
    assert.equal(nodes.currency.disabled, false);
  }
  nodes.form.fire('submit');
  assert.equal(nodes.review.hidden, true);
  assert.equal(state.focused, nodes.currency);
  assertPriceError(nodes, 'currency', /choose a currency/i);
  editPrice(nodes, 'currency', 'USD');
  assertPriceUnmarked(nodes, 'currency');
  assert.equal(nodes['error-link'].getAttribute('href'), null);
  review(nodes);
  assert.equal(nodes['price-value'].textContent, '$0.00');
  nodes.edit.fire('click');
  assert.deepEqual(priceIds.map(id => nodes[id].value), ['0', 'USD']);
  pick(nodes, '1');
  review(nodes);
  assert.deepEqual(checks, [originalCode]);
  assert.deepEqual(saves, []);
  nodes.save.fire('click');
  assert.deepEqual(saves, [{draft: 'c0c1c2c3c4c546c788c9cacbcccdcecf', confirm: true,
    release: single.release, revision: single.revision, ...originalCode, package_ml: 700, location: '',
    cost_minor: '0', currency: 'USD'}]);
  assert.deepEqual(priceIds.map(id => nodes[id].value), ['0', 'USD']);
  finish(201);
  await turn();
  assert.deepEqual(priceIds.map(id => nodes[id].value), ['', '']);
  assert.equal(nodes['price-value'].textContent, '');
  cleanup();
});

test('manual purchase date is optional and the paired request sends only the reviewed date', async () => {
  const requests = [];
  const csrf = 'ca'.repeat(32);
  const {state, pairPhone} = setup({async fetch(path, options) {
    if (path === '/pair/redeem') return new Response(csrf);
    requests.push({path, headers: options.headers, body: JSON.parse(options.body)});
    return new Response(null, {status: 201});
  }});
  pairPhone();
  await turn();
  const {nodes} = state.mounted;
  fill(nodes, {purchased: '0001-01-01'});
  review(nodes);
  assert.equal(nodes['purchased-value'].textContent, '0001-01-01');
  nodes.edit.fire('click');
  assert.equal(nodes.purchased.value, '0001-01-01');
  assert.equal(nodes['purchased-value'].textContent, '');
  nodes.save.fire('click');
  assert.deepEqual(requests, []);

  for (const purchased of ['0001-01-01', '2000-02-29', '9999-12-31', '']) {
    fill(nodes, {purchased});
    nodes.form.fire('input', nodes.purchased);
    const before = requests.length;
    review(nodes);
    assert.equal(nodes['purchased-value'].textContent, purchased || 'Not specified');
    assert.equal(requests.length, before);
    nodes.purchased.value = '2026-09-17';
    nodes.save.fire('click');
    await turn();
    assert.equal(requests.length, before + 1);
    const {path, headers, body} = requests.at(-1);
    assert.equal(path, '/bottles');
    assert.equal(headers['X-Caskhead-Csrf'], csrf);
    assert.deepEqual(body, {
      draft: 'c0c1c2c3c4c546c788c9cacbcccdcecfd0d1d2d3d4d546d798d9dadbdcdddedf',
      confirm: true, name: 'Cask sample', brand: '', capacity_ml: 750, location: '',
      ...(purchased ? {purchase_date: purchased} : {}),
    });
    assert.equal(nodes.purchased.value, '');
    assert.equal(nodes['purchased-value'].textContent, '');
  }
});

test('a second bottle after success requires a new review and a fresh draft', async () => {
  let draw = 0;
  const {mount, state} = setup({random: bytes => bytes.fill(draw++)});
  const saved = [];
  const cleanup = mount(async payload => { saved.push(structuredClone(payload)); return 201; });
  const {nodes} = state.mounted;
  for (const name of ['First bottle', 'Second bottle']) {
    fill(nodes, {name, capacity: '1'});
    review(nodes);
    nodes.save.fire('click');
    await turn();
    assert.equal(nodes.review.hidden, true);
  }
  assert.deepEqual(saved, [
    {draft: '00000000000040008000000000000000'.repeat(2), confirm: true,
      name: 'First bottle', brand: '', capacity_ml: 1, location: ''},
    {draft: '01010101010141018101010101010101'.repeat(2), confirm: true,
      name: 'Second bottle', brand: '', capacity_ml: 1, location: ''},
  ]);
  cleanup();
});

test('validates text, capacity, age, ABV and purchase date with linked errors', () => {
  const {mount, state} = setup();
  const cleanup = mount(() => assert.fail('review must not save'));
  const {nodes} = state.mounted;
  for (const [field, value] of [
    ['name', ''], ['name', '\u2003'], ['name', 'a'.repeat(513)], ['name', 'é'.repeat(257)],
    ['brand', '🍷'.repeat(129)], ['brand', ' '], ['location', 'é'.repeat(257)], ['location', 'a\0b'],
    ['capacity', ''], ['capacity', '0'], ['capacity', '4294967296'], ['capacity', '-1'],
    ['capacity', '1e3'], ['capacity', '1.5'], ['capacity', '01'],
    ['age', '65536'], ['age', '-1'], ['age', '1.0'], ['age', '1e2'], ['age', '２'], ['age', ' '],
    ['abv', '100.01'], ['abv', '-0.01'], ['abv', '46.250'], ['abv', '1e2'], ['abv', '46,25'],
    ['abv', '46.25%'], ['abv', '40\n'], ['abv', ' '],
    ...['0000-01-01', '10000-01-01', '1900-02-29', '2023-02-29', '2024-02-30', '2024-04-31',
      '2024-00-01', '2024-13-01', '2024-01-00', '2024-01-32', '2024-1-01', '2024/01/01',
      '２０２４-01-01', ' 2024-01-01', '2024-01-01 ', '2024-01-01\n', ' '].map(value => ['purchased', value]),
  ]) {
    fill(nodes);
    const validValue = nodes[field].value;
    const hint = nodes[`${field}-hint`]?.id ?? null;
    assert.equal(nodes[field].getAttribute('aria-describedby'), hint);
    nodes[field].value = value;
    assert.equal(nodes.form.fire('submit'), true);
    assert.equal(nodes.review.hidden, true);
    assert.equal(nodes[field].getAttribute('aria-invalid'), 'true');
    assert.equal(nodes[field].getAttribute('aria-describedby'), hint ? `${hint} ${nodes.error.id}` : nodes.error.id);
    assert.equal(nodes['error-link'].getAttribute('href'), `#${nodes[field].id}`);
    assert.notEqual(nodes['error-link'].textContent, '');
    assert.equal(state.focused, nodes[field]);
    const other = nodes[field === 'name' ? 'brand' : 'name'];
    other.focus();
    nodes.form.fire('input', other);
    assert.equal(nodes[field].getAttribute('aria-invalid'), 'true');
    assert.equal(nodes['error-link'].fire('click'), true);
    assert.equal(state.focused, nodes[field]);
    nodes[field].value = validValue;
    nodes.form.fire('input', nodes[field]);
    assert.equal(nodes[field].getAttribute('aria-invalid'), null);
    assert.equal(nodes[field].getAttribute('aria-describedby'), hint);
  }
  fill(nodes, {capacity: '', age: '65536', abv: '101'});
  for (const field of ['age', 'abv', 'capacity']) {
    assert.equal(nodes.form.fire('submit'), true);
    assert.equal(state.focused, nodes[field], 'focus follows the visible field order');
    nodes[field].value = '';
    nodes.form.fire('input', nodes[field]);
  }
  assert.equal(state.randomCalls, 0);
  fill(nodes, {name: 'é'.repeat(256), brand: '🍷'.repeat(128), capacity: '1', location: 'a'.repeat(512)});
  review(nodes);
  assert.equal(nodes['capacity-value'].textContent, '1 mL');
  cleanup();
});

for (const [field, initial, stillInvalid, corrected] of [
  ['capacity', '00', '0', '1'],
  ['name', 'é'.repeat(258), 'é'.repeat(257), 'é'.repeat(256)],
  ['abv', '101', '100.01', '100'],
  ['purchased', '1900-02-29', '2000-02-30', '2000-02-29'],
]) {
  test(`a reported ${field} error stays linked until the input is valid`, () => {
    const {mount, state} = setup();
    let writes = 0;
    const cleanup = mount(() => { writes++; });
    const {nodes} = state.mounted;
    const input = nodes[field];
    const other = nodes[field === 'name' ? 'capacity' : 'name'];
    const link = nodes['error-link'];
    fill(nodes, {[field]: initial});
    assert.equal(nodes.form.fire('submit'), true);
    assert.equal(state.focused, input);
    const message = link.textContent;
    assert.notEqual(message, '');

    other.focus();
    other.value = '';
    nodes.form.fire('input', other);
    input.value = stillInvalid;
    nodes.form.fire('input', input);
    assert.equal(link.getAttribute('href'), `#${input.id}`);
    assert.equal(link.textContent, message);
    assert.equal(input.getAttribute('aria-invalid'), 'true');
    const hint = nodes[`${field}-hint`]?.id ?? null;
    assert.equal(input.getAttribute('aria-describedby'), hint ? `${hint} ${nodes.error.id}` : nodes.error.id);
    assert.equal(state.focused, other);
    assert.equal(link.fire('click'), true);
    assert.equal(state.focused, input);

    other.focus();
    input.value = corrected;
    nodes.form.fire('input', input);
    assert.equal(link.getAttribute('href'), null);
    assert.equal(link.textContent, '');
    assert.equal(input.getAttribute('aria-invalid'), null);
    assert.equal(input.getAttribute('aria-describedby'), hint);
    assert.equal(other.getAttribute('aria-invalid'), null);
    assert.equal(state.focused, other);
    assert.equal(nodes.review.hidden, true);
    assert.equal(state.randomCalls, 0);
    assert.equal(writes, 0);
    cleanup();
  });
}

for (const [name, respond, message] of [
  ['403', async () => 403, /pair again/i],
  ['409', async () => 409, /check.*desktop/i],
  ['unexpected status', async () => 500, /not confirmed.*check.*desktop/i],
  ['lost response', async () => { throw new Error('offline'); }, /not confirmed.*check.*desktop/i],
]) {
  test(`${name} locks this save and gives recovery instructions`, async () => {
    const {mount, state} = setup();
    let writes = 0;
    const cleanup = mount(() => { writes++; return respond(); });
    const {nodes} = state.mounted;
    fill(nodes);
    review(nodes);
    nodes.save.fire('click');
    await turn();
    assert.match(nodes.result.textContent, message);
    assert.equal(nodes.review.hidden, false);
    assert.equal(nodes['name-value'].textContent, 'Cask sample');
    assert.equal(nodes.save.disabled, true);
    assert.equal(nodes.edit.disabled, true);
    nodes.edit.fire('click');
    nodes.form.fire('submit');
    nodes.save.fire('click');
    assert.equal(writes, 1);
    cleanup();
  });
}

test('cleanup detaches the form and ignores a stale completion after re-pairing', async () => {
  const {mount, state} = setup();
  let finish;
  const cleanup = mount(() => new Promise(resolve => { finish = resolve; }));
  const old = state.mounted.nodes;
  fill(old);
  review(old);
  old.save.fire('click');
  const pending = old.result.textContent;
  cleanup();
  assert.equal(state.mounted, null);
  const nextCleanup = mount(() => assert.fail('new form must not save'));
  const next = state.mounted.nodes;
  cleanup();
  assert.equal(state.mounted.nodes, next);
  const beforeReply = state.actions.length;
  finish(201);
  await turn();
  assert.equal(old.result.textContent, pending);
  assert.equal(next.result.textContent, '');
  assert.equal(state.focused, next.title);
  assert.deepEqual(state.actions.slice(beforeReply), []);
  nextCleanup();
  assert.equal(next.form.fire('submit'), false, 'listeners were removed');
});

test('without secure randomness the form cannot reach Save', () => {
  const {mount, state} = setup({random() { throw new Error('entropy unavailable'); }});
  const cleanup = mount(() => assert.fail('no draft to save'));
  const {nodes} = state.mounted;
  fill(nodes);
  nodes.form.fire('submit');
  assert.equal(nodes.review.hidden, true);
  assert.match(nodes.result.textContent, /nothing was sent/i);
  nodes.save.fire('click');
  cleanup();
});
