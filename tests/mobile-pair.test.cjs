(() => {
  'use strict';
  const { readFileSync } = require('node:fs');
  const { runInNewContext } = require('node:vm');
  const script = readFileSync(`${__dirname}/../src/web/mobile-pair.js`, 'utf8');
  const test = require('node:test');
  const assert = require('node:assert/strict');
  const unpairedHeading = 'Pair this phone with Caskhead';

  function fixture(fetch, mountPhoneEntry, labelEnabled = false) {
    const events = {};
    const attributes = new Map([['aria-describedby', 'pairing-hint']]);
    let documentFocused = true;
    let visibility = 'visible';
    let pinFocusCalls = 0;
    const pin = {
      value: '',
      focus() { pinFocusCalls++; },
      getAttribute: (name) => attributes.get(name) ?? null,
      hasAttribute: (name) => attributes.has(name),
      setAttribute: (name, value) => attributes.set(name, value),
      removeAttribute: (name) => attributes.delete(name),
      addEventListener: (name, handler) => { events[name] = handler; },
    };
    const button = { disabled: false };
    const heading = { textContent: unpairedHeading };
    const hint = { hidden: false };
    const status = { id: 'pairing-status', textContent: '', focus() {} };
    const form = {
      hidden: false,
      querySelector: (selector) => ({ '#pairing-pin': pin, 'button': button }[selector]),
      addEventListener: (name, handler) => { events[name] = handler; },
    };
    const elements = {
      'pairing-template': {
        content: { querySelector: () => form },
        replaceWith: (element) => assert.equal(element, form),
      },
      'pairing-title': heading,
      'pairing-hint': hint,
      'pairing-status': status,
      'mobile-entry': { hasAttribute: name => labelEnabled && name === 'data-label-reader' },
    };
    runInNewContext(script, {
      AbortController, TextEncoder, mountPhoneEntry,
      document: {
        getElementById: (id) => elements[id],
        get visibilityState() { return visibility; },
        hasFocus: () => documentFocused,
      },
      window: {
        location: { origin: 'http://192.168.1.10:8080' },
        fetch,
        addEventListener: (name, handler) => { events[name] = handler; },
      },
    });
    return {
      pin, button, heading, hint, status, form,
      get pinFocusCalls() { return pinFocusCalls; },
      setDocumentFocus(focused) { documentFocused = focused; },
      setVisibility(state) { visibility = state; },
      input(value) {
        pin.value = value;
        events.input?.({ target: pin });
      },
      submit(value = pin.value) {
        pin.value = value;
        let prevented = false;
        const done = events.submit({ preventDefault() { prevented = true; } });
        assert.equal(prevented, true);
        return done;
      },
      pagehide: () => events.pagehide(),
    };
  }

  function assertPairingState(page, paired) {
    assert.equal(page.heading.textContent, paired ? 'Phone paired' : unpairedHeading);
    assert.equal(page.hint.hidden, paired);
  }

  test('PIN controls are inert without JavaScript and have a label and live outcome', () => {
    const html = readFileSync(`${__dirname}/../src/web/mobile-pair.html`, 'utf8');
    const template = html.match(/<template id="pairing-template">([\s\S]*?)<\/template>/);
    assert.ok(template);
    assert.match(template[1], /<form method="post" autocomplete="off" novalidate>/);
    assert.match(template[1], /<label for="pairing-pin">/);
    assert.match(template[1], /<input[^>]*id="pairing-pin"[^>]*inputmode="numeric"/);
    assert.match(template[1], /<input[^>]*id="pairing-pin"[^>]*aria-describedby="pairing-hint"/);
    assert.doesNotMatch(template[1], /\b(?:name|action|formaction)=/);
    assert.doesNotMatch(html.replace(template[0], ''), /<(?:form|input)\b/);
    assert.match(html, /id="pairing-status"[^>]*role="status"/);
    // The network warning is a visible sibling, not part of the title, PIN hint or inert form.
    assert.match(html, /<main>\s*<h1 id="pairing-title">Pair this phone with Caskhead<\/h1>\s*<p><strong>Use only trusted, private Wi-Fi\.<\/strong> This connection is not encrypted\.<\/p>\s*<p id="pairing-hint">[^<]+<\/p>\s*<template/);
  });

  test('correcting a reported PIN format error clears only the error and waits for submission', async () => {
    const requests = [];
    const page = fixture(async (target, options) => {
      requests.push({ target, body: options.body });
      return { status: 401 };
    });

    page.input('0123');
    assert.equal(page.pin.getAttribute('aria-invalid'), null);
    assert.equal(page.status.textContent, '');
    await page.submit();
    assert.equal(page.pin.value, '');
    const error = page.status.textContent;
    assert.match(error, /eight digits/i);
    assert.doesNotMatch(error, /0123/);
    for (const draft of ['0123456', '０1234567', '012345678', '01234567\n']) {
      page.input(draft);
      assert.equal(page.pin.getAttribute('aria-invalid'), 'true');
      assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint pairing-status');
      assert.equal(page.pin.value, draft);
      assert.equal(page.status.textContent, error);
    }

    page.input('01234567');
    assert.equal(page.pin.getAttribute('aria-invalid'), null);
    assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint');
    assert.equal(page.status.textContent, '');
    assert.equal(page.pin.value, '01234567');
    assert.equal(requests.length, 0);
    await page.submit();
    assert.deepEqual(requests, [{ target: '/pair/redeem', body: '01234567' }]);
    assert.equal(page.pin.value, '');
    assert.match(page.status.textContent, /declined/);
  });

  test('only eight ASCII digits produce one exact same-origin POST, with no token in the outcome', async () => {
    const requests = [];
    let reply;
    const page = fixture((target, options) => {
      requests.push({ target, options });
      return new Promise((resolve) => { reply = resolve; });
    });
    for (const invalid of ['1234567', '012345678', '０1234567', '01234567\n']) {
      await page.submit(invalid);
      assert.equal(page.pin.value, '');
      assert.match(page.status.textContent, /eight digits/i);
    }
    assert.equal(requests.length, 0);

    const done = page.submit('01234567');
    assertPairingState(page, false);
    assert.equal(page.pin.value, '');
    assert.equal(page.pin.getAttribute('aria-invalid'), null);
    assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint');
    assert.equal(page.button.disabled, true);
    await page.submit('01234567');
    assert.equal(page.pin.value, '');
    assert.equal(requests.length, 1);
    const { target, options } = requests[0];
    assert.equal(target, '/pair/redeem');
    assert.equal(options.method, 'POST');
    assert.equal(options.mode, 'same-origin');
    assert.equal(options.credentials, 'same-origin');
    assert.equal(options.redirect, 'error');
    assert.equal(options.cache, 'no-store');
    assert.equal(options.referrer, 'http://192.168.1.10:8080/');
    assert.equal(options.referrerPolicy, 'same-origin');
    assert.deepEqual({ ...options.headers }, { 'Content-Type': 'text/plain' });
    assert.equal(options.body, '01234567');

    const token = 'a9'.repeat(32);
    reply({ status: 200, text: async () => token });
    await done;
    assertPairingState(page, true);
    assert.equal(page.form.hidden, true);
    assert.match(page.status.textContent, /Phone paired/);
    assert.match(page.status.textContent, /entry is not available/);
    assert.notEqual(page.status.className, 'paired-announcement');
    assert.ok(!page.status.textContent.includes(token));
    assert.ok(!page.status.textContent.includes(options.body));
    await page.submit('01234567');
    assert.equal(requests.length, 1);
    assertPairingState(page, true);

    page.pagehide();
    assertPairingState(page, false);
    assert.equal(page.form.hidden, false);
    assert.equal(page.button.disabled, false);
    assert.match(page.status.textContent, /fresh PIN/);
    const freshAttempt = page.submit('02345678');
    assert.equal(requests.length, 2);
    reply({ status: 401 });
    await freshAttempt;
  });

  const code = { format: 'EAN_8', digits: '00000116' };
  const gtin14 = '00000000000116';
  const choice = {
    release: '00000000000000000000000000000001', revision: '9007199254740993',
    name: 'Sample <Rye>', brand: null, package_ml: 750,
  };
  const mappedDraft = {
    draft: '00000000000040008000000000000002', confirm: true,
    release: choice.release, revision: choice.revision, ...code,
    package_ml: choice.package_ml, location: ' Shelf A',
  };

  const scanResult = { ...code, gtin14 };
  const png = new File([Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10)], 'synthetic-private.png');

  function assertSameOriginPost(request, path) {
    const { target, options } = request;
    assert.equal(target, path);
    assert.equal(options.method, 'POST');
    assert.equal(options.mode, 'same-origin');
    assert.equal(options.credentials, 'same-origin');
    assert.equal(options.redirect, 'error');
    assert.equal(options.cache, 'no-store');
    assert.equal(options.referrer, 'http://192.168.1.10:8080/');
    assert.equal(options.referrerPolicy, 'same-origin');
    assert.equal(options.signal.aborted, false);
    return options;
  }

  function assertEntryPost(request, path, body, csrf) {
    const options = assertSameOriginPost(request, path);
    assert.deepEqual({ ...options.headers }, { 'Content-Type': 'application/json', 'X-Caskhead-Csrf': csrf });
    assert.deepEqual(JSON.parse(options.body), body);
  }

  test('the current paired page alone can send a confirmed draft with its CSRF', async () => {
    const writes = [];
    const csrf = 'ca'.repeat(32);
    const draft = { draft: 'synthetic', confirm: true, name: 'New purchase' };
    let save;
    let removed = 0;
    const page = fixture(async (target, options) => {
      if (target === '/pair/redeem') return { status: 200, text: async () => csrf };
      writes.push({ target, options });
      return { status: 201 };
    }, callback => { save = callback; return () => removed++; });
    assert.equal(save, undefined);
    await page.submit('00012345');
    assertPairingState(page, true);
    assert.equal(page.status.className, 'paired-announcement');
    assert.equal(page.status.textContent, 'Phone paired.');
    assert.equal(typeof save, 'function');
    assert.equal(writes.length, 0);
    assert.equal(await save(draft), 201);
    assertEntryPost(writes[0], '/bottles', draft, csrf);
    const { options } = writes[0];
    const stale = save;
    page.pagehide();
    assertPairingState(page, false);
    assert.notEqual(page.status.className, 'paired-announcement');
    assert.match(page.status.textContent, /fresh PIN/);
    assert.equal(removed, 1);
    assert.equal(options.signal.aborted, true);
    await page.submit('00012346');
    assertPairingState(page, true);
    assert.equal(await stale(draft), 403);
    assert.equal(writes.length, 1);
  });

  test('paired lookup preserves empty, single and multiple choices; only explicit save posts the exact mapped draft', async () => {
    const requests = [];
    const csrf = 'ca'.repeat(32);
    const second = { ...choice, package_ml: 4294967295 };
    const matches = [[], [choice], [choice, second]];
    const errors = [422, 403, 409, 500];
    const replies = [
      ...matches.map(choices => Response.json({ gtin14, choices })),
      ...errors.map(status => ({ status, json() { assert.fail('Read an error body'); } })),
      { status: 201, json() { assert.fail('Read a save body'); } },
      { status: 409, json() { assert.fail('Read a save body'); } },
    ];
    const lostSave = new Error('save response lost');
    let check;
    let saveMapped;
    const page = fixture(async (target, options) => {
      if (target === '/pair/redeem') return { status: 200, text: async () => csrf };
      requests.push({ target, options });
      if (!replies.length) throw lostSave;
      return replies.shift();
    }, (_save, lookup, writeMapped) => {
      check = lookup;
      saveMapped = writeMapped;
      return () => {};
    });
    assert.equal(check, undefined);
    assert.equal(saveMapped, undefined);
    await page.submit('00012345');
    assert.equal(typeof check, 'function');
    assert.equal(typeof saveMapped, 'function');
    assert.equal(requests.length, 0, 'pairing alone sends no lookup or save');
    for (const choices of matches) {
      const before = requests.length;
      assert.deepEqual(structuredClone(await check(code)), { status: 200, text: gtin14, choices });
      assert.equal(requests.length, before + 1, 'lookup never saves or sends a follow-up request');
    }
    for (const status of errors) {
      const before = requests.length;
      assert.deepEqual(structuredClone(await check(code)), { status });
      assert.equal(requests.length, before + 1, 'lookup never retries');
    }
    for (const request of requests) assertEntryPost(request, '/scan/choices', code, csrf);

    // Only transport fields go on the wire: labels and the normalized key are not selectors.
    const draft = { ...mappedDraft, package_ml: second.package_ml, purchase_date: '2024-02-29' };
    const pricedDraft = { ...draft, cost_minor: '9223372036854775807', currency: 'KWD' };
    const before = requests.length;
    assert.equal(await saveMapped({ ...pricedDraft, gtin14, name: second.name, brand: second.brand }), 201);
    assert.equal(requests.length, before + 1);
    assertEntryPost(requests[before], '/bottles/mapped', pricedDraft, csrf);
    assert.equal(requests[before].options.signal, requests[0].options.signal);
    assert.equal(await saveMapped(draft), 409);
    assert.equal(requests.length, before + 2, 'a conflict never retries');
    assertEntryPost(requests[before + 1], '/bottles/mapped', draft, csrf);
    await assert.rejects(saveMapped(draft), lostSave);
    assert.equal(requests.length, before + 3, 'an uncertain save never retries');
  });

  test('malformed lookup successes and connection loss are unavailable, never an unknown code', async () => {
    const badChoices = [
      null,
      { ...choice, release: 'F'.repeat(32) },
      { ...choice, revision: 1 },
      { ...choice, revision: '01' },
      { ...choice, revision: '9223372036854775808' },
      { ...choice, name: null },
      { ...choice, brand: 0 },
      { ...choice, package_ml: '750' },
      { ...choice, package_ml: 1.5 },
      { ...choice, package_ml: 0 },
      { ...choice, package_ml: 4294967296 },
    ];
    const replies = [
      () => { throw new Error('network lost'); },
      () => new Response('{', { status: 200 }),
      ...[
        null, { gtin14 }, { gtin14, choices: {} },
        { gtin14: `${gtin14}\n`, choices: [] },
        { gtin14, choices: Array(257).fill(choice) },
        ...badChoices.map(bad => ({ gtin14, choices: [choice, bad] })),
      ].map(body => () => Response.json(body)),
    ];
    let check;
    let requests = 0;
    const page = fixture(async target => {
      if (target === '/pair/redeem') return { status: 200, text: async () => 'ca'.repeat(32) };
      assert.equal(target, '/scan/choices');
      return replies[requests++]();
    }, (_save, lookup) => { check = lookup; return () => {}; });
    await page.submit('00012345');
    for (let i = 0; i < replies.length; i++) {
      assert.deepEqual(structuredClone(await check(code)), { status: 502 }, `reply ${i}`);
      assert.equal(requests, i + 1);
    }
  });

  test('paired PNG scan sends only the raw file and preserves a decoded code or empty status', async () => {
    const decoded = [
      scanResult,
      { format: 'UPC_A', digits: '001234567895', gtin14: '00001234567895' },
      { format: 'UPC_E', digits: '01234505', gtin14: '00012000003455' },
      { format: 'EAN_13', digits: '9123456789013', gtin14: '09123456789013' },
    ];
    const statuses = [204, 403, 408, 413, 415, 422, 429, 500];
    const responses = [
      ...decoded.map(result => Response.json(result)),
      ...statuses.map(status => ({ status, json() { assert.fail('Read a non-200 body'); } })),
    ];
    const csrf = 'ca'.repeat(32);
    const requests = [];
    let scanPng;
    const page = fixture(async (target, options) => {
      if (target === '/pair/redeem') return { status: 200, text: async () => csrf };
      requests.push({ target, options });
      return responses.shift();
    }, (_save, _lookup, _saveMapped, scan) => { scanPng = scan; });
    assert.equal(scanPng, undefined);
    await page.submit('00012345');
    assert.equal(typeof scanPng, 'function');
    assert.equal(requests.length, 0, 'pairing does not upload');

    const results = [
      ...decoded.map(result => ({ status: 200, ...result })),
      ...statuses.map(status => ({ status })),
    ];
    for (const expected of results) {
      const before = requests.length;
      assert.deepEqual(structuredClone(await scanPng(png)), expected);
      assert.equal(requests.length, before + 1, 'scan sends no retry, lookup or save');
      const options = assertSameOriginPost(requests[before], '/scan/png');
      assert.deepEqual({ ...options.headers }, { 'Content-Type': 'image/png', 'X-Caskhead-Csrf': csrf });
      // A raw body carries the file bytes, not the File.name used by multipart forms.
      assert.equal(options.body, png);
    }
  });

  test('malformed PNG scan successes and connection loss are unavailable, not no code', async () => {
    const replies = [
      () => { throw new Error('network lost'); },
      () => new Response('{', { status: 200 }),
      ...[
        null, ['EAN_8', code.digits, gtin14], code,
        { ...scanResult, filename: png.name },
        { ...scanResult, format: 'QR_CODE' },
        { ...scanResult, format: 'UPC_A' },
        { ...scanResult, digits: 116 },
        { ...scanResult, digits: '０0000116' },
        { ...scanResult, digits: `${code.digits}\n` },
        { ...scanResult, gtin14: gtin14.slice(1) },
        { ...scanResult, gtin14: `${gtin14}\n` },
        { ...scanResult, gtin14: Number(gtin14) },
      ].map(result => () => Response.json(result)),
    ];
    let requests = 0;
    let scanPng;
    const page = fixture(async target => {
      if (target === '/pair/redeem') return { status: 200, text: async () => 'ca'.repeat(32) };
      assert.equal(target, '/scan/png');
      return replies[requests++]();
    }, (_save, _lookup, _saveMapped, scan) => { scanPng = scan; });
    await page.submit('00012345');
    for (let i = 0; i < replies.length; i++) {
      assert.deepEqual(structuredClone(await scanPng(png)), { status: 502 }, `reply ${i}`);
      assert.equal(requests, i + 1);
    }
  });

  test('pagehide invalidates PNG scans waiting for either fetch or JSON and prevents stale uploads', async () => {
    const requests = [];
    let token = 'ca'.repeat(32);
    let scanPng;
    let finishFetch;
    let finishJson;
    const page = fixture(async (target, options) => {
      if (target === '/pair/redeem') return { status: 200, text: async () => token };
      requests.push({ target, options });
      if (requests.length === 1) return new Promise(resolve => { finishFetch = resolve; });
      if (requests.length === 2) {
        return { status: 200, json: () => new Promise(resolve => { finishJson = resolve; }) };
      }
      return Response.json(scanResult);
    }, (_save, _lookup, _saveMapped, scan) => { scanPng = scan; });
    await page.submit('00012345');
    const staleScan = scanPng;
    const awaitingFetch = staleScan(png);
    const awaitingJson = staleScan(png);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(typeof finishJson, 'function');
    assert.equal(requests.length, 2);
    assert.equal(requests[0].options.signal, requests[1].options.signal);
    page.pagehide();
    assert.ok(requests.every(({ options }) => options.signal.aborted));
    token = 'cb'.repeat(32);
    await page.submit('00012346');
    assert.notEqual(scanPng, staleScan);
    let readLateBody = false;
    finishFetch({ status: 200, json() { readLateBody = true; return scanResult; } });
    finishJson(scanResult);
    for (const result of [await awaitingFetch, await awaitingJson, await staleScan(png)]) {
      assert.deepEqual(structuredClone(result), { status: 403 });
    }
    assert.equal(readLateBody, false);
    assert.equal(requests.length, 2);

    assert.deepEqual(structuredClone(await scanPng(png)), { status: 200, ...scanResult });
    assert.equal(requests.length, 3);
    const options = assertSameOriginPost(requests[2], '/scan/png');
    assert.equal(options.headers['X-Caskhead-Csrf'], token);
    assert.notEqual(options.signal, requests[0].options.signal);
  });

  test('pagehide aborts lookup and mapped save and old callbacks cannot use replacement credentials', async () => {
    let check;
    let saveMapped;
    let finishLookup;
    let finishSave;
    const requests = [];
    let token = 'ca'.repeat(32);
    const page = fixture(async (target, options) => {
      if (target === '/pair/redeem') return { status: 200, text: async () => token };
      requests.push({ target, options });
      if (target === '/scan/choices') {
        return { status: 200, json: () => new Promise(resolve => { finishLookup = resolve; }) };
      }
      assert.equal(target, '/bottles/mapped');
      return new Promise(resolve => { finishSave = resolve; });
    }, (_save, lookup, writeMapped) => {
      check = lookup;
      saveMapped = writeMapped;
      return () => {};
    });
    await page.submit('00012345');
    const staleCheck = check;
    const staleSave = saveMapped;
    assert.equal(typeof staleCheck, 'function');
    assert.equal(typeof staleSave, 'function');
    const lookup = staleCheck(code);
    const write = staleSave(mappedDraft);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(typeof finishLookup, 'function');
    assert.equal(typeof finishSave, 'function');
    assert.equal(requests.length, 2);
    page.pagehide();
    assert.ok(requests.every(({ options }) => options.signal.aborted));
    token = 'cb'.repeat(32);
    await page.submit('00012346');
    assert.notEqual(check, staleCheck);
    assert.notEqual(saveMapped, staleSave);
    finishLookup({ gtin14, choices: [choice] });
    finishSave({ status: 201 });
    assert.deepEqual(structuredClone(await lookup), { status: 403 });
    assert.equal(await write, 403);
    assert.deepEqual(structuredClone(await staleCheck(code)), { status: 403 });
    assert.equal(await staleSave(mappedDraft), 403);
    assert.equal(requests.length, 2);

    const current = saveMapped(mappedDraft);
    assert.equal(requests.length, 3);
    assertEntryPost(requests[2], '/bottles/mapped', mappedDraft, token);
    finishSave({ status: 201 });
    assert.equal(await current, 201);
  });

  test('paired scan posts only raw PNG, handles decode outcomes, and cannot reuse replacement credentials', async () => {
    const requests = [];
    let csrf = 'ca'.repeat(32);
    const png = new Blob(['synthetic PNG'], {type: 'image/png'});
    const decoded = {...code, gtin14};
    let scan, finishFetch, finishBody;
    const replies = [
      {status: 200, json: async () => decoded},
      ...[204, 403, 408, 413, 422, 429].map(status => ({status, json() { assert.fail('Read a non-200 scan body'); }})),
      {status: 200, json: async () => { throw new Error('invalid JSON'); }},
      new Promise(resolve => { finishFetch = resolve; }),
      {status: 200, json: () => new Promise(resolve => { finishBody = resolve; })},
    ];
    const page = fixture(async (target, options) => {
      if (target === '/pair/redeem') return {status: 200, text: async () => csrf};
      requests.push({target, options});
      return replies.shift();
    }, (_save, _lookup, _mapped, readPng) => { scan = readPng; return () => {}; });
    await page.submit('00012345');
    assert.equal(requests.length, 0);
    assert.deepEqual(structuredClone(await scan(png)), {status: 200, ...decoded});
    for (const status of [204, 403, 408, 413, 422, 429, 502]) {
      assert.deepEqual(structuredClone(await scan(png)), {status});
    }
    assert.equal(requests.length, 8);
    for (const {target, options} of requests) {
      assert.equal(target, '/scan/png');
      assert.equal(options.body, png);
      assert.deepEqual({...options.headers}, {'Content-Type': 'image/png', 'X-Caskhead-Csrf': csrf});
      assert.equal(options.method, 'POST');
      assert.equal(options.mode, 'same-origin');
      assert.equal(options.credentials, 'same-origin');
      assert.equal(options.redirect, 'error');
      assert.equal(options.cache, 'no-store');
      assert.equal(options.referrer, 'http://192.168.1.10:8080/');
      assert.equal(options.referrerPolicy, 'same-origin');
    }
    const cancelled = new AbortController();
    const staleFetch = scan(png, cancelled.signal);
    assert.equal(requests.at(-1).options.signal, cancelled.signal);
    cancelled.abort();
    let cancelledReads = 0;
    finishFetch({status: 200, json() { cancelledReads++; return decoded; }});
    assert.deepEqual(structuredClone(await staleFetch), {status: 403});
    assert.equal(cancelledReads, 0);
    assert.deepEqual(structuredClone(await scan(png, cancelled.signal)), {status: 403});
    assert.equal(requests.length, 9);
    const stale = scan;
    const pending = stale(png);
    await new Promise(resolve => setImmediate(resolve));
    page.pagehide();
    assert.equal(requests.at(-1).options.signal.aborted, true);
    csrf = 'cb'.repeat(32);
    await page.submit('00012346');
    finishBody(decoded);
    assert.deepEqual(structuredClone(await pending), {status: 403});
    assert.deepEqual(structuredClone(await stale(png)), {status: 403});
    assert.equal(requests.length, 10);
  });

  const label = {
    text: '🥃\nName: Édition <Rye>\nName: Reserve\n0 years / 65535 years\n0% / 100% / 0%\n1 ml / 4294967295 ml',
    names: [
      { value: 'Édition <Rye>', source: 'Name: Édition <Rye>' },
      { value: 'Reserve', source: 'Name: Reserve' },
    ],
    age_years: [{ value: 0, source: '0 years' }, { value: 65535, source: '65535 years' }],
    abv: [{ value: 0, source: '0%' }, { value: 10000, source: '100%' }, { value: 0, source: '0%' }],
    volume_ml: [{ value: 1, source: '1 ml' }, { value: 4294967295, source: '4294967295 ml' }],
  };
  const emptyLabel = { text: '', names: [], age_years: [], abv: [], volume_ml: [] };

  test('only a requested paired label read posts raw PNG; all conflicting suggestions survive for review', async () => {
    const csrf = 'ca'.repeat(32);
    const requests = [];
    const name = 'é'.repeat(256);
    const source = `Name: ${name}`;
    const boundary = {
      ...emptyLabel, text: `${source}\n${'a'.repeat(16384 - Buffer.byteLength(source) - 1)}`,
      names: [{ value: name, source }],
    };
    const statuses = [204, 403, 404, 408, 413, 415, 422, 429, 500, 503];
    let non200BodyReads = 0;
    const replies = [
      ...[label, emptyLabel, boundary].map(body => Response.json(body)),
      ...statuses.map(status => ({ status, json() { non200BodyReads++; } })),
    ];
    let readLabel;
    const page = fixture(async (target, options) => {
      if (target === '/pair/redeem') {
        return options.body === '00012345' ? { status: 401 } : { status: 200, text: async () => csrf };
      }
      requests.push({ target, options });
      return replies.shift();
    }, (_save, _lookup, _saveMapped, _scan, read) => { readLabel = read; }, true);

    assert.equal(readLabel, undefined);
    await page.submit('00012345');
    assert.equal(readLabel, undefined, 'a denied PIN cannot mount a read callback');
    await page.submit('00012346');
    assert.equal(typeof readLabel, 'function');
    assert.equal(requests.length, 0, 'pairing alone sends no image or save');

    const signal = new AbortController().signal;
    for (const expected of [
      ...[label, emptyLabel, boundary].map(body => ({ status: 200, ...body })),
      ...statuses.map(status => ({ status })),
    ]) {
      const before = requests.length;
      assert.deepEqual(structuredClone(await readLabel(png, signal)), expected);
      assert.equal(requests.length, before + 1, 'read never retries, looks up a barcode or saves');
      const options = assertSameOriginPost(requests[before], '/ocr');
      assert.deepEqual({ ...options.headers }, { 'Content-Type': 'image/png', 'X-Caskhead-Csrf': csrf });
      assert.equal(options.body, png, 'the raw file is sent without a multipart filename');
      assert.equal(options.signal, signal);
    }
    assert.equal(non200BodyReads, 0);
  });

  test('malformed or out-of-bounds OCR successes and a lost response return only 502 without retry', async () => {
    const longName = 'é'.repeat(257);
    const missingVolume = { ...label };
    delete missingVolume.volume_ml;
    const replies = [
      () => { throw new Error('network lost'); },
      () => new Response('{', { status: 200 }),
      ...[
        null, [], missingVolume, { ...label, filename: png.name }, { ...label, text: 1 },
        { ...emptyLabel, text: 'é'.repeat(8192) + 'a' },
        { ...emptyLabel, text: '\uD800' },
        { ...label, names: {} },
        { ...label, age_years: [null] },
        { ...label, abv: [{ value: 10000 }] },
        { ...label, abv: [{ value: 10000, source: '100%', unit: '%' }] },
        { ...label, abv: [{ value: 0, source: '' }] },
        { ...label, abv: [{ value: 0, source: '40%' }] },
        { ...label, abv: [{ value: 0, source: '\uD83E' }] }, // A code unit, not a UTF-8 slice of 🥃.
        { ...label, abv: [{ value: 0, source: [0, 2] }] },
        { ...label, names: [{ value: 1, source: 'Name: Reserve' }] },
        { ...label, names: [{ value: ' ', source: 'Name: Reserve' }] },
        { ...label, names: [{ value: 'Bad\u0000name', source: 'Name: Reserve' }] },
        { ...label, names: [{ value: '\uD800', source: 'Name: Reserve' }] },
        { ...emptyLabel, text: `Name: ${longName}`, names: [{ value: longName, source: `Name: ${longName}` }] },
        ...[-1, 2.5, 65536, '0'].map(value => ({ ...label, age_years: [{ value, source: '0 years' }] })),
        ...[-1, 0.5, 10001, '0'].map(value => ({ ...label, abv: [{ value, source: '0%' }] })),
        ...[0, 1.5, 4294967296, '1'].map(value => ({ ...label, volume_ml: [{ value, source: '1 ml' }] })),
        { ...emptyLabel, text: '0%', abv: Array(3).fill({ value: 0, source: '0%' }) },
        { ...label, names: [label.names[0], label.names[0]] }, // Only one such span.
        { ...label, volume_ml: [...label.volume_ml].reverse() },
        { ...label, names: [{ value: 'Reserve', source: 'Name: Édition <Rye>' }] },
        { ...label, abv: [...label.abv, { value: 0, source: 'Not in the label' }] },
      ].map(body => () => Response.json(body)),
    ];
    const requests = [];
    let readLabel;
    const page = fixture(async target => {
      if (target === '/pair/redeem') return { status: 200, text: async () => 'ca'.repeat(32) };
      return replies[requests.push(target) - 1]();
    }, (_save, _lookup, _saveMapped, _scan, read) => { readLabel = read; }, true);
    await page.submit('00012345');
    for (let i = 0; i < replies.length; i++) {
      assert.deepEqual(structuredClone(await readLabel(png)), { status: 502 }, `reply ${i}`);
      assert.equal(requests.length, i + 1);
      assert.equal(requests[i], '/ocr');
    }
  });

  test('caller abort and pagehide ignore late OCR replies; old reads cannot reuse a new pairing', async () => {
    const requests = [];
    let csrf = 'ca'.repeat(32);
    let readLabel;
    let finishFetch;
    let finishBody;
    const replies = [
      () => new Promise(resolve => { finishFetch = resolve; }),
      () => ({ status: 200, json: () => new Promise(resolve => { finishBody = resolve; }) }),
      () => Response.json(label),
    ];
    const page = fixture(async (target, options) => {
      if (target === '/pair/redeem') return { status: 200, text: async () => csrf };
      return replies[requests.push({ target, options }) - 1]();
    }, (_save, _lookup, _saveMapped, _scan, read) => { readLabel = read; }, true);
    await page.submit('00012345');
    const staleRead = readLabel;
    const cancelled = new AbortController();
    const waitingForFetch = staleRead(png, cancelled.signal);
    const waitingForJson = staleRead(png);
    await new Promise(resolve => setImmediate(resolve));
    cancelled.abort();
    assert.equal(requests[0].options.signal, cancelled.signal);
    let lateReads = 0;
    finishFetch({ status: 200, json() { lateReads++; return label; } });
    assert.deepEqual(structuredClone(await waitingForFetch), { status: 403 });
    assert.equal(lateReads, 0);
    assert.deepEqual(structuredClone(await staleRead(png, cancelled.signal)), { status: 403 });
    assert.equal(requests.length, 2);

    page.pagehide();
    assert.equal(requests[1].options.signal.aborted, true);
    csrf = 'cb'.repeat(32);
    await page.submit('00012346');
    assert.notEqual(readLabel, staleRead);
    finishBody(label);
    assert.deepEqual(structuredClone(await waitingForJson), { status: 403 });
    assert.deepEqual(structuredClone(await staleRead(png, new AbortController().signal)), { status: 403 });
    assert.equal(requests.length, 2);

    assert.deepEqual(structuredClone(await readLabel(png)), { status: 200, ...label });
    assert.deepEqual(requests.map(request => request.target), ['/ocr', '/ocr', '/ocr']);
    assert.equal(assertSameOriginPost(requests[2], '/ocr').headers['X-Caskhead-Csrf'], csrf);
  });

  test('denial, malformed success, and network loss allow a manual retry only', async () => {
    const replies = [
      () => ({ status: 401, text: () => assert.fail('Read a rejection body') }),
      () => ({ status: 200, text: async () => 'a'.repeat(64) + '\n' }),
      () => { throw new Error('not for display'); },
    ];
    let requests = 0;
    const page = fixture(async () => replies[requests++]());
    for (const outcome of [/declined/, /could not be confirmed/, /could not be confirmed/]) {
      const previous = requests;
      const focusBefore = page.pinFocusCalls;
      await page.submit('01234567');
      assert.equal(requests, previous + 1);
      assert.equal(page.pin.value, '');
      assert.equal(page.pin.readOnly, false);
      assert.equal(page.button.disabled, false);
      assert.equal(page.pinFocusCalls, focusBefore + 1, 'an active page focuses the PIN for retry');
      assertPairingState(page, false);
      assert.equal(page.form.hidden, false);
      const feedback = page.status.textContent;
      assert.match(feedback, outcome);
      assert.doesNotMatch(feedback, /not for display|01234567/);
      assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint pairing-status');
      assert.equal(page.pin.getAttribute('aria-invalid'), null);
      page.input('0');
      assert.equal(page.status.textContent, '');
      assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint');
      assert.equal(page.pin.getAttribute('aria-invalid'), null);
      assert.equal(page.pin.value, '0');
      page.input('00123456');
      assert.equal(page.pin.value, '00123456');
      assert.equal(page.status.textContent, '');
      assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint');
      assert.equal(requests, previous + 1);
    }
  });

  for (const [outcome, finish, feedback, leave] of [
    ['declined PIN in an unfocused window', reply => reply.resolve({ status: 401 }), /declined.*fresh PIN/,
      page => page.setDocumentFocus(false)],
    ['lost response in an unfocused window', reply => reply.reject(new Error('not for display')), /could not be confirmed.*fresh PIN/,
      page => page.setDocumentFocus(false)],
    ['declined PIN in a hidden tab', reply => reply.resolve({ status: 401 }), /declined.*fresh PIN/,
      page => page.setVisibility('hidden')],
  ]) {
    test(`late ${outcome} leaves the PIN ready without focusing an inactive page`, async () => {
      const reply = Promise.withResolvers();
      let requests = 0;
      const page = fixture(() => { requests++; return reply.promise; });
      const done = page.submit('01234567');
      assert.equal(page.pin.value, '');
      assert.equal(page.button.disabled, true);
      assert.equal(page.pin.readOnly, true);

      leave(page);
      finish(reply);
      await done;
      assert.match(page.status.textContent, feedback);
      assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint pairing-status');
      assert.equal(page.pin.getAttribute('aria-invalid'), null);
      assert.doesNotMatch(page.status.textContent, /not for display|01234567/);
      assert.equal(page.form.hidden, false);
      assert.equal(page.pin.value, '');
      assert.equal(page.pin.readOnly, false);
      assert.equal(page.button.disabled, false);
      assert.equal(requests, 1);
      assert.equal(page.pinFocusCalls, 0, 'no focus call that could scroll the inactive page');
    });
  }

  test('retry and pagehide remove stale retry advice without replay', async () => {
    const replies = [];
    const page = fixture(() => {
      const reply = Promise.withResolvers();
      replies.push(reply);
      return reply.promise;
    });
    const first = page.submit('01234567');
    replies[0].resolve({ status: 401 });
    await first;
    assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint pairing-status');
    const second = page.submit('02345678');
    assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint');
    assert.match(page.status.textContent, /Pairing phone/);
    assert.equal(replies.length, 2);
    replies[1].reject(new Error('private'));
    await second;
    assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint pairing-status');
    page.pagehide();
    assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint');
    assert.equal(page.status.textContent, '');
    assert.equal(replies.length, 2);
  });

  test('pagehide clears PIN and ignores a late pairing response', async () => {
    let finish;
    let signal;
    const page = fixture((target, options) => {
      signal = options.signal;
      return new Promise((resolve) => { finish = resolve; });
    });
    await page.submit('123');
    assert.equal(page.pin.getAttribute('aria-invalid'), 'true');
    assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint pairing-status');
    assert.equal(page.pinFocusCalls, 1, 'a format error still focuses the PIN immediately');
    page.input('0123');
    page.pagehide();
    assert.equal(signal, undefined);
    assert.equal(page.pin.value, '');
    assert.equal(page.pin.getAttribute('aria-invalid'), null);
    assert.equal(page.pin.getAttribute('aria-describedby'), 'pairing-hint');
    assert.equal(page.status.textContent, '');
    const done = page.submit('01234567');
    page.pagehide();
    assert.equal(signal.aborted, true);
    assert.equal(page.pin.value, '');
    finish({ status: 200, text: async () => 'a'.repeat(64) });
    await done;
    assertPairingState(page, false);
    assert.equal(page.form.hidden, false);
    assert.equal(page.button.disabled, false);
    assert.equal(page.pinFocusCalls, 1, 'a stale response never returns focus');
    assert.match(page.status.textContent, /fresh PIN/);
    assert.doesNotMatch(page.status.textContent, /Phone paired/);
  });
})();
