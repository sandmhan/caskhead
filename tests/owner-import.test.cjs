'use strict';

// Run with node --test tests/owner-import.test.cjs using the shipped template.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const root = join(__dirname, '..');
const origin = 'http://localhost:8080';
const csrf = 'a'.repeat(64);
const token = '0f'.repeat(32);
const privateText = '<img src=x onerror=alert(1)>private';
const csv = new File(['name,notes\r\nSample,"one\ntwo"\r\n'], `${privateText}.csv`, {type: 'application/octet-stream'});
const other = new File(['different'], csv.name);
const maxSize = 64 * 1024 * 1024;
const nativeRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
const settle = () => new Promise(setImmediate);
const template = () => readFileSync(join(root, 'src/web/owner/import.html'), 'utf8');

function setup(nativeRecovery, nativeFilesUnavailable = false) {
  const html = template();
  const script = readFileSync(join(root, 'src/web/owner/import.js'), 'utf8');
  let focused, pageFocused = true;
  const reveals = [];
  class Element extends EventTarget {
    scrollIntoView({block}) { reveals.push([this, block]); }
    attrs = new Map();
    children = [];
    checked = false;
    textContent = '';
    focus() { focused = this; }
    fire(event) { this.dispatchEvent(new Event(event)); }
    setAttribute(name, value) { this.attrs.set(name, value); }
    getAttribute(name) { return this.attrs.get(name) ?? null; }
    removeAttribute(name) { this.attrs.delete(name); }
    replaceChildren(...nodes) { this.children = nodes; }
  }
  const elements = new Map(Array.from(html.matchAll(/<[^>]+\bid="([\w-]+)"[^>]*>/g), ([tag, id]) => {
    const el = Object.assign(new Element(), {
      id, hidden: /\shidden(?:\s|>)/.test(tag), disabled: /\sdisabled(?:\s|>)/.test(tag),
      value: tag.match(/\svalue="([^"]*)"/)?.[1] ?? '',
      dataset: /\bdata-csrf="\{\{csrf\}\}"/.test(tag) ? {csrf} : {},
    });
    const description = tag.match(/\saria-describedby="([^"]*)"/)?.[1];
    if (description) el.setAttribute('aria-describedby', description);
    return [id, el];
  }));
  const get = (id) => assertElement(elements, `import-${id}`);
  get('file').files = [];
  assert.match(html, /<\/section>\s*<a href="\/owner\/collection">Return to collection<\/a>/);
  const returnLink = get('review').nextElementSibling = new Element();
  const window = new Element();
  const requests = [];
  runInNewContext(script, {
    document: {
      documentElement: {
        dataset: nativeRecovery ? {nativeRecovery} : {},
        hasAttribute: name => name === 'data-native-desktop' ? Boolean(nativeRecovery || nativeFilesUnavailable)
          : name === 'data-native-files-unavailable' && nativeFilesUnavailable,
      },
      get activeElement() { return focused; },
      hasFocus: () => pageFocused,
      getElementById: (id) => assertElement(elements, id),
      createElement: (tag) => {
        assert.equal(tag, 'li');
        return new Element();
      },
    },
    window, location: {origin},
    fetch: (url, options) => new Promise((reply, reject) => requests.push({
      url, options, reply, reject, draftState: elements.get('csv-import').dataset.draftState,
    })),
  }, {filename: 'import.js'});
  return {
    get, window, requests, dataset: elements.get('csv-import').dataset, focused: () => focused?.id,
    unconfirmedVisible: () => elements.get('import-unconfirmed')?.hidden === false,
    returnLink, reveals, activeElement: () => focused, blurPage() { pageFocused = false; },
    focusHeaderLink(href) {
      const header = html.match(/<header\b[^>]*>([\s\S]*?)<\/header>/)?.[1];
      assert.ok(header?.includes(`<a href="${href}">`), `missing header link to ${href}`);
      const link = new Element();
      link.focus();
      return link;
    },
    select(file) { get('file').files = file ? [file] : []; get('file').fire('change'); },
    choose(policy) {
      get('reject').checked = policy === 'reject';
      get('skip').checked = policy === 'skip';
      get(policy).fire('change');
    },
    click(button) { get(button).fire('click'); return requests.at(-1); },
  };
}

function assertElement(elements, id) {
  assert.ok(elements.has(id), `missing template element ${id}`);
  return elements.get(id);
}

function response(body, {status = 200, type = 'application/json'} = {}) {
  return new Response(JSON.stringify(body), {status, headers: {'Content-Type': type}});
}

function report(issues = []) { return {data_records: 3, issues, token}; }

async function reply(request, value) { request.reply(value); await settle(); }

async function preview(ui, value = report()) {
  ui.select(csv);
  await reply(ui.click('preview'), response(value));
}

function assertPost(request, action, file, extra = {}) {
  assert.equal(request.url, `/owner/import/${action}`);
  assert.equal(request.options.method, 'POST');
  assert.equal(request.options.mode, 'same-origin');
  assert.equal(request.options.credentials, 'same-origin');
  assert.equal(request.options.cache, 'no-store');
  assert.equal(request.options.redirect, 'error');
  assert.equal(request.options.referrer, `${origin}/`);
  assert.equal(request.options.referrerPolicy, 'same-origin');
  assert.equal(request.options.body, file, 'send the original File, without reading or re-encoding it');
  assert.deepEqual({...request.options.headers}, {'Content-Type': 'text/csv', 'X-Caskhead-Csrf': csrf, ...extra});
}

function assertLocked(ui) {
  for (const id of ['file', 'preview', 'policy', 'confirm']) assert.equal(ui.get(id).disabled, true, id);
}

test('the import page exposes labeled, initially locked controls and keyboard feedback', () => {
  const html = template();
  assert.match(html, /<a href="\/owner\/collection">[^<]*<\/a>/);
  assert.match(html, /<script src="\/owner\/history\.js"><\/script>/);
  assert.match(html, /<script defer src="\/owner\/import\.js"><\/script>/);
  assert.doesNotMatch(html, /<form\b|\schecked\b/);
  assert.match(html, /<label for="import-file">[^<]+<\/label>/);
  assert.match(html, /<input type="file" id="import-file"[^>]+ disabled>/);
  assert.match(html, /<fieldset id="import-policy" hidden disabled[^>]*>\s*<legend>[^<]+<\/legend>/);
  for (const name of ['reject', 'skip']) {
    assert.match(html, new RegExp(`<label [^>]*for="import-${name}"><input type="radio" id="import-${name}" name="duplicate-policy" value="${name}">[^<]+</label>`));
  }
  for (const name of ['preview', 'confirm']) {
    assert.match(html, new RegExp(`<button type="button" id="import-${name}" disabled>`));
  }
  assert.match(html, /id="import-review-title" tabindex="-1"/);
  assert.match(html, /id="import-status" role="status" tabindex="-1"/);
  assert.match(html, /id="import-error" role="alert" tabindex="-1"/);
});

test('macOS desktop preview explains unavailable CSV import without requests or a draft', () => {
  const ui = setup(undefined, true);
  assertLocked(ui);
  assert.equal(ui.get('selection').hidden, true);
  assert.equal(ui.unconfirmedVisible(), false);
  assert.match(template(), /<div id="import-selection">\s*<p class="ledger-lead">Make a full ZIP backup[\s\S]*?<\/fieldset>\s*<\/div>\s*<p id="import-status"/);
  assert.equal(setup().get('selection').hidden, false);
  assert.match(ui.get('status').textContent, /macOS.*preview/i);
  assert.match(ui.get('status').textContent, /CSV.*(?:unavailable|not available)/i);
  assert.equal(ui.get('error').textContent, '');
  ui.select(csv); // Synthetic events cannot bypass disabled controls.
  ui.click('preview');
  ui.choose('skip');
  ui.click('confirm');
  assertLocked(ui);
  assert.match(ui.get('status').textContent, /macOS.*preview/i);
  assert.equal(ui.dataset.draftState, undefined);
  assert.equal(ui.requests.length, 0);
  assert.equal(ui.activeElement(), undefined, 'do not move focus to the unavailable message');
  assert.deepEqual(ui.reveals, []);
  ui.returnLink.focus();
  assert.equal(ui.activeElement(), ui.returnLink);
});

test('only the draft state is exposed on the import landmark; clearing an unsubmitted selection removes it', () => {
  const ui = setup();
  assert.deepEqual(ui.dataset, {csrf});
  ui.select(csv);
  assert.deepEqual(ui.dataset, {csrf, draftState: 'dirty'});
  ui.select();
  assert.deepEqual(ui.dataset, {csrf});
  assert.equal(ui.requests.length, 0);
});

for (const policy of ['reject', 'skip']) {
  test(`only explicit Preview and Confirm POST, with the exact File and ${policy} policy`, async () => {
    const ui = setup();
    ui.click('preview');
    ui.select(csv);
    ui.choose(policy); // Not a choice on a completed preview.
    ui.click('confirm');
    assert.equal(ui.requests.length, 0);
    assert.equal(ui.get('preview').disabled, false);
    const req = ui.click('preview');
    assertPost(req, 'preview', csv);
    assert.equal(req.draftState, 'dirty', 'read-only preview is not a pending save');
    assertLocked(ui);
    ui.click('preview');
    ui.choose(policy);
    ui.click('confirm');
    assert.equal(ui.requests.length, 1);
    const issues = policy === 'skip' ? [{record: 3, kind: 'existing_bottle'}] : [];
    await reply(req, response(report(issues), {type: 'application/json; charset=utf-8'}));
    assert.equal(ui.get('review').hidden, false);
    assert.equal(ui.get('policy').hidden, false);
    assert.equal(ui.get('policy').disabled, false);
    assert.equal(ui.get('confirm').disabled, true);
    assert.equal(ui.get('reject').checked, false);
    assert.equal(ui.get('skip').checked, false);
    assert.equal(ui.get('total').textContent, '3');
    assert.equal(ui.get('eligible').textContent, String(3 - issues.length));
    assert.equal(ui.get('issue-count').textContent, String(issues.length));
    assert.match(ui.get('status').textContent, /preview ready.*choose a duplicate policy/i);
    assert.doesNotMatch(ui.get('status').textContent, /all bottle IDs already exist/i);
    assert.equal(ui.focused(), 'import-review-title');
    assert.deepEqual(ui.dataset, {csrf, draftState: 'dirty'}, 'do not expose the preview token in the dataset');
    ui.click('confirm');
    ui.choose(policy);
    assert.deepEqual(ui.dataset, {csrf, draftState: 'dirty'});
    assert.equal(ui.get('confirm').disabled, false);
    assert.equal(ui.requests.length, 1);
    const commit = ui.click('confirm');
    assert.equal(commit.draftState, 'saving', 'the guard can see the save before it is sent');
    assertPost(commit, 'commit', csv, {
      'X-Caskhead-Preview': token, 'X-Caskhead-Duplicates': policy, 'X-Caskhead-Confirm': 'import',
    });
    assertLocked(ui);
    ui.click('confirm');
    ui.click('preview');
    assert.equal(ui.requests.length, 2);
    assert.equal(ui.dataset.draftState, 'saving');
    await reply(commit, response({inserted: 3 - issues.length, skipped: issues.length}));
    assert.deepEqual(ui.dataset, {csrf}, 'verified success removes the guard attribute even with the file still selected');
    assert.match(ui.get('status').textContent, new RegExp(`inserted ${3 - issues.length}.*skipped ${issues.length}`, 'i'));
    assert.equal(ui.focused(), 'import-status');
    assert.equal(ui.get('preview').disabled, false);
    assert.equal(ui.get('file').disabled, false);
    ui.click('confirm');
    assert.equal(ui.requests.length, 2);
    const next = ui.click('preview');
    assertPost(next, 'preview', csv);
    assert.equal(next.draftState, 'dirty', 'reusing the selected file starts a new draft');
    await reply(next, response(report()));
    assert.equal(ui.dataset.draftState, 'dirty');
  });
}

test('row issues render as labeled counts and text in file order; a blocking issue prevents commit', async () => {
  const ui = setup();
  await preview(ui, {...report([
    {record: 2, kind: 'invalid_field', field: 'name', value: privateText},
    {record: 3, kind: 'repeated_bottle_id'},
    {record: 4, kind: 'existing_bottle'},
  ]), token: null});
  assert.equal(ui.get('total').textContent, '3');
  assert.equal(ui.get('eligible').textContent, '0');
  assert.equal(ui.get('issue-count').textContent, '3');
  assert.match(ui.get('status').textContent, /correct the listed issues/i);
  assert.doesNotMatch(ui.get('status').textContent, /all bottle IDs already exist/i);
  assert.equal(ui.get('issue-details').hidden, false);
  const issues = ui.get('issues').children.map(item => item.textContent);
  assert.match(issues[0], /^Record 2: .*invalid.*name/i);
  assert.match(issues[1], /^Record 3: .*repeated bottle ID/i);
  assert.match(issues[2], /^Record 4: .*already exists/i);
  assert.equal(issues.length, 3);
  assert.ok(!issues.join(' ').includes(privateText));
  assert.equal(ui.focused(), 'import-review-title');
  assert.equal(ui.get('policy').hidden, true);
  assert.equal(ui.get('policy').disabled, true);
  ui.choose('skip');
  ui.click('confirm');
  assert.equal(ui.requests.length, 1);
});

test('a nonempty preview of only existing bottles can explicitly skip them all', async () => {
  const ui = setup();
  await preview(ui, {data_records: 1, issues: [{record: 2, kind: 'existing_bottle'}], token});
  assert.equal(ui.get('eligible').textContent, '0');
  assert.equal(ui.get('policy').hidden, false);
  assert.match(ui.get('status').textContent, /return to the collection without confirming/i);
  ui.choose('skip');
  const commit = ui.click('confirm');
  assert.equal(commit.options.headers['X-Caskhead-Duplicates'], 'skip');
  await reply(commit, response({inserted: 0, skipped: 1}));
  assert.match(ui.get('status').textContent, /inserted 0.*skipped 1/i);
});

for (const policy of ['skip', 'reject']) {
  test(`an all-existing preview only confirms ID presence and still allows explicit ${policy}`, async () => {
    const ui = setup();
    await preview(ui, report([2, 3, 4].map(record => ({record, kind: 'existing_bottle'}))));
    assert.match(ui.get('status').textContent, /all bottle IDs already exist/i);
    assert.match(ui.get('status').textContent, /does not prove.*earlier import succeeded.*stored fields match/i);
    assert.equal(ui.get('eligible').textContent, '0');
    assert.equal(ui.get('policy').hidden, false);
    assert.equal(ui.get('skip').checked, false);
    assert.equal(ui.get('reject').checked, false);
    assert.equal(ui.get('confirm').disabled, true);
    ui.click('confirm');
    ui.choose(policy);
    assert.equal(ui.requests.length, 1);
    assert.equal(ui.get('confirm').disabled, false);
    const commit = ui.click('confirm');
    assertPost(commit, 'commit', csv, {
      'X-Caskhead-Preview': token, 'X-Caskhead-Duplicates': policy, 'X-Caskhead-Confirm': 'import',
    });
    if (policy === 'skip') {
      await reply(commit, response({inserted: 0, skipped: 3}));
      assert.match(ui.get('status').textContent, /inserted 0.*skipped 3/i);
    } else {
      await reply(commit, response(null, {status: 409}));
      assert.match(ui.get('error').textContent, /conflict/i);
      assert.equal(ui.get('status').textContent, '');
    }
  });
}

test('header-only preview shows zero counts and cannot be committed', async () => {
  const ui = setup();
  await preview(ui, {data_records: 0, issues: [], token: null});
  assert.equal(ui.get('review').hidden, false);
  for (const id of ['total', 'eligible', 'issue-count']) assert.equal(ui.get(id).textContent, '0');
  assert.equal(ui.get('issue-details').hidden, true);
  assert.equal(ui.get('policy').hidden, true);
  assert.match(ui.get('status').textContent, /no data records/i);
  ui.choose('reject');
  ui.click('confirm');
  assert.equal(ui.requests.length, 1);
});

test('size limit is local, accepts exactly 64 MiB, and links the picker error without uploading', () => {
  const ui = setup();
  ui.select({name: privateText, size: maxSize + 1});
  assert.equal(ui.dataset.draftState, 'dirty', 'even an invalid selected file is a draft');
  assert.equal(ui.get('preview').disabled, true);
  ui.click('preview');
  assert.equal(ui.requests.length, 0);
  assert.match(ui.get('error').textContent, /64 MiB/);
  assert.ok(!ui.get('error').textContent.includes(privateText));
  assert.equal(ui.get('file').getAttribute('aria-invalid'), 'true');
  assert.equal(ui.get('file').getAttribute('aria-describedby'), 'import-format import-limits import-error');
  const atLimit = {name: 'test.csv', size: maxSize};
  ui.select(atLimit);
  assert.equal(ui.get('error').textContent, '');
  assert.equal(ui.get('file').getAttribute('aria-invalid'), null);
  assert.equal(ui.get('file').getAttribute('aria-describedby'), 'import-format import-limits');
  assert.equal(ui.requests.length, 0);
  assertPost(ui.click('preview'), 'preview', atLimit);
});

test('changing the selection clears a completed preview and its choice even for the same filename', async () => {
  const ui = setup();
  await preview(ui);
  ui.choose('skip');
  ui.select(other);
  assert.equal(ui.get('review').hidden, true);
  assert.equal(ui.get('skip').checked, false);
  assert.equal(ui.get('confirm').disabled, true);
  assert.equal(ui.get('total').textContent, '');
  ui.click('confirm');
  assert.equal(ui.requests.length, 1);
  assertPost(ui.click('preview'), 'preview', other);
});

test('a changed selection ignores late preview JSON and cannot start another request until it settles', async () => {
  const ui = setup();
  ui.select(csv);
  let finishJson;
  const req = ui.click('preview');
  req.reply({status: 200, headers: new Headers({'Content-Type': 'application/json'}),
    json: () => new Promise(resolve => { finishJson = resolve; })});
  await settle();
  assert.equal(typeof finishJson, 'function');
  ui.select(other);
  assertLocked(ui);
  ui.click('preview');
  assert.equal(ui.requests.length, 1);
  finishJson(report());
  await settle();
  assert.equal(ui.get('review').hidden, true);
  assert.equal(ui.get('confirm').disabled, true);
  assert.equal(ui.focused(), 'import-status');
  assertPost(ui.click('preview'), 'preview', other);
});

test('replacing the picker File without a change event cannot commit with the old token', async () => {
  const ui = setup();
  await preview(ui);
  ui.choose('skip');
  ui.get('file').files = [other];
  ui.click('confirm');
  assert.equal(ui.requests.length, 1);
  assert.equal(ui.get('review').hidden, true);
  assertPost(ui.click('preview'), 'preview', other);
});

for (const changeEvent of [true, false]) {
  test(`a changed selection ${changeEvent ? 'with' : 'without'} a change event cannot settle a stale commit as confirmed`, async () => {
    const ui = setup();
    await preview(ui);
    ui.choose('skip');
    const commit = ui.click('confirm');
    let finishJson;
    commit.reply({status: 200, headers: new Headers({'Content-Type': 'application/json'}),
      json: () => new Promise(resolve => { finishJson = resolve; })});
    await settle();
    assert.equal(typeof finishJson, 'function');
    if (changeEvent) ui.select(other);
    else ui.get('file').files = [other];
    assertLocked(ui);
    assert.equal(ui.dataset.draftState, 'saving');
    finishJson({inserted: 3, skipped: 0});
    await settle();
    assert.equal(ui.dataset.draftState, 'uncertain');
    assert.match(ui.get('error').textContent, /previous file.*check the collection/i);
    assert.doesNotMatch(ui.get('status').textContent, /inserted/i);
    assert.equal(ui.focused(), 'import-status');
    assert.equal(ui.requests.length, 2);
    const req = ui.click('preview');
    assertPost(req, 'preview', other);
    assert.equal(req.draftState, 'uncertain');
    await reply(req, response(report()));
    ui.choose('reject');
    assert.deepEqual(ui.dataset, {csrf, draftState: 'uncertain'});
    assert.equal(ui.requests.length, 3);
  });
}

test('commit conflict consumes the preview and instructs manual re-preview and choice', async () => {
  const ui = setup();
  await preview(ui, report([{record: 2, kind: 'existing_bottle'}]));
  ui.choose('reject');
  const commit = ui.click('confirm');
  assert.equal(commit.options.headers['X-Caskhead-Duplicates'], 'reject');
  await reply(commit, response({message: privateText}, {status: 409}));
  assert.equal(ui.dataset.draftState, 'dirty', 'a definite conflict leaves a draft, not a possible write');
  assert.match(ui.get('error').textContent, /preview again/i);
  assert.ok(!ui.get('error').textContent.includes(privateText));
  assert.equal(ui.focused(), 'import-error');
  assert.equal(ui.get('review').hidden, true);
  ui.choose('reject');
  ui.click('confirm');
  assert.equal(ui.requests.length, 2);
  const req = ui.click('preview');
  assertPost(req, 'preview', csv);
  await reply(req, response({...report(), token: 'b'.repeat(64)}));
  ui.click('confirm');
  assert.equal(ui.requests.length, 3);
  ui.choose('reject');
  assert.equal(ui.click('confirm').options.headers['X-Caskhead-Preview'], 'b'.repeat(64));
});

for (const recovery of [undefined, nativeRecovery]) {
  test(`${recovery ? 'native' : 'browser'} rejection leaves the CSV selected for a new preview, not an uncertain write`, async () => {
    const ui = setup(recovery);
    for (const status of [400, 403, 413, 415, 422]) {
      await preview(ui);
      ui.choose('skip');
      const req = ui.click('confirm');
      await reply(req, response(null, {status}));
      assert.equal(ui.dataset.draftState, 'dirty', `status ${status}`);
      assert.equal(ui.unconfirmedVisible(), false);
      assert.match(ui.get('error').textContent, /import rejected.*preview again/i);
      assert.equal(ui.get('file').files[0], csv);
      assert.equal(ui.get('confirm').disabled, true);
      assert.equal(ui.requests.at(-1), req, 'nothing retries the write');
    }
  });
}

for (const button of ['preview', 'confirm']) {
  test(`busy ${button} (429) focuses wait guidance and requires a fresh Preview and choice`, async () => {
    const ui = setup();
    await preview(ui, report([{record: 2, kind: 'existing_bottle'}]));
    ui.choose('skip');
    const req = ui.click(button);
    assertPost(req, button === 'preview' ? 'preview' : 'commit', csv, button === 'preview' ? {} : {
      'X-Caskhead-Preview': token, 'X-Caskhead-Duplicates': 'skip', 'X-Caskhead-Confirm': 'import',
    });
    await reply(req, {
      status: 429,
      get headers() { assert.fail('Busy guidance must not depend on response headers'); },
      json() { assert.fail('Busy guidance must not read a response body'); },
    });

    assert.equal(ui.dataset.draftState, 'dirty', 'this busy attempt did not write');
    const message = ui.get('error').textContent;
    assert.match(message, /busy with another CSV preview, import, export, or backup/i);
    assert.match(message, /did not read the CSV or change the collection for this request/i);
    assert.match(message, /wait for the transfer to finish, then choose Preview again/i);
    assert.doesNotMatch(message, /not confirmed|check the collection|try another file/i);
    assert.equal(ui.focused(), 'import-error');
    assert.equal(ui.get('status').textContent, '');
    assert.equal(ui.get('file').files[0], csv);
    for (const id of ['file', 'preview']) assert.equal(ui.get(id).disabled, false, id);
    for (const id of ['review', 'issue-details', 'policy']) assert.equal(ui.get(id).hidden, true, id);
    for (const id of ['policy', 'confirm']) assert.equal(ui.get(id).disabled, true, id);
    for (const id of ['reject', 'skip']) assert.equal(ui.get(id).checked, false, id);
    assert.equal(ui.get('total').textContent, '');
    assert.equal(ui.get('issues').children.length, 0);
    assert.equal(ui.requests.length, 2, 'a busy reply never retries automatically');
    ui.choose('skip');
    ui.click('confirm');
    assert.equal(ui.requests.length, 2, 'a busy reply does not allow replaying an earlier confirmation');

    const freshToken = 'b'.repeat(64);
    const freshPreview = ui.click('preview');
    assertPost(freshPreview, 'preview', csv);
    await reply(freshPreview, response({...report(), token: freshToken}));
    assert.equal(ui.get('error').textContent, '');
    assert.equal(ui.focused(), 'import-review-title');
    assert.equal(ui.get('confirm').disabled, true);
    ui.click('confirm');
    assert.equal(ui.requests.length, 3, 'the fresh preview requires a fresh policy choice');
    ui.choose('reject');
    assert.equal(ui.requests.length, 3, 'choosing a policy does not confirm the import');
    assertPost(ui.click('confirm'), 'commit', csv, {
      'X-Caskhead-Preview': freshToken, 'X-Caskhead-Duplicates': 'reject', 'X-Caskhead-Confirm': 'import',
    });
  });
}

test('malformed previews never show partial reports or enable confirmation', async () => {
  const existing = {record: 2, kind: 'existing_bottle'};
  const cases = [
    null, {...report(), data_records: '3'}, {...report(), data_records: 10001}, {...report(), issues: null},
    {...report(), token: 'F'.repeat(64)}, {...report(), token: `${token}\n`}, {...report(), token: null},
    {data_records: 0, issues: [], token}, {data_records: 0, issues: []},
    report([{...existing, record: 1}]), report([{...existing, record: 5}]), report([existing, existing]),
    report([{...existing, record: 3}, existing]), report([{...existing, kind: 'changed_release'}]),
    {...report([{...existing, kind: privateText}]), token: null},
    {...report([{...existing, kind: 'invalid_field', field: privateText}]), token: null},
  ].map(body => response(body));
  cases.push(response(report(), {type: 'text/html'}), new Response('{', {headers: {'Content-Type': 'application/json'}}));
  for (const value of cases) {
    const ui = setup();
    ui.select(csv);
    await reply(ui.click('preview'), value);
    assert.equal(ui.get('review').hidden, true);
    assert.equal(ui.get('policy').hidden, true);
    assert.match(ui.get('error').textContent, /cannot preview/i);
    assert.ok(!ui.get('error').textContent.includes(privateText));
    assert.equal(ui.focused(), 'import-error');
    ui.choose('skip');
    ui.click('confirm');
    assert.equal(ui.requests.length, 1);
  }
});

for (const [failure, answer] of [
  ['lost reply', null],
  ['timeout (408)', response({}, {status: 408})],
  ['string count', response({inserted: '3', skipped: 0})],
  ['negative count', response({inserted: 3, skipped: -1})],
  ['wrong total', response({inserted: 2, skipped: 0})],
  ['skips with reject', response({inserted: 2, skipped: 1})],
  ['wrong media type', response({inserted: 3, skipped: 0}, {type: 'text/html'})],
  ['invalid JSON', new Response('{', {headers: {'Content-Type': 'application/json'}})],
  ['server error', response({message: privateText}, {status: 500})],
]) {
  test(`uncertain commit (${failure}) suggests manual read-only Preview, never an automatic request`, async () => {
    const ui = setup();
    await preview(ui);
    ui.choose('reject');
    const req = ui.click('confirm');
    if (answer) await reply(req, answer);
    else {
      req.reject(new Error(privateText));
      await settle();
    }
    assert.deepEqual(ui.dataset, {csrf, draftState: 'uncertain'});
    assert.equal(ui.unconfirmedVisible(), false, 'the browser service keeps its existing feedback');
    const message = ui.get('error').textContent;
    assert.match(message, /not confirmed.*check the collection/i);
    assert.match(message, /may still finish.*choose Preview.*unchanged.*without changing the collection/i);
    assert.ok(!message.includes(privateText));
    assert.equal(ui.get('status').textContent, '');
    assert.equal(ui.focused(), 'import-error');
    assert.equal(ui.get('review').hidden, true);
    assert.equal(ui.get('policy').disabled, true);
    assert.equal(ui.get('preview').disabled, false);
    ui.choose('skip');
    ui.click('confirm');
    assert.equal(ui.requests.length, 2);
    const recheck = ui.click('preview');
    assertPost(recheck, 'preview', csv);
    assert.equal(recheck.draftState, 'uncertain');
    assert.equal(ui.requests.length, 3);
    await reply(recheck, response({
      ...report([2, 3, 4].map(record => ({record, kind: 'existing_bottle'}))),
      token: 'ab'.repeat(32),
    }));
    assert.match(ui.get('status').textContent, /all bottle IDs already exist/i);
    assert.match(ui.get('status').textContent, /does not prove.*earlier import succeeded.*stored fields match/i);
    assert.equal(ui.get('error').textContent, '');
    assert.equal(ui.focused(), 'import-review-title');
    assert.equal(ui.get('confirm').disabled, true);
    ui.click('confirm');
    assert.equal(ui.requests.length, 3, 're-preview requires a fresh explicit choice before any confirmation');
    assert.equal(ui.dataset.draftState, 'uncertain', 'preview verifies IDs, not the commit outcome');
    ui.select();
    assert.equal(ui.dataset.draftState, 'uncertain', 'clearing the file does not resolve the previous write');
  });
}

test('a different file and definite preview failures do not resolve an earlier lost commit', async () => {
  const ui = setup();
  await preview(ui);
  ui.choose('skip');
  ui.click('confirm').reject(new Error(privateText));
  await settle();
  ui.select(other);
  assert.equal(ui.requests.length, 2);
  assert.equal(ui.dataset.draftState, 'uncertain');
  for (const status of [409, 429]) {
    const req = ui.click('preview');
    assertPost(req, 'preview', other);
    assert.equal(req.draftState, 'uncertain');
    await reply(req, response(null, {status}));
    assert.equal(ui.dataset.draftState, 'uncertain');
    assert.equal(ui.get('confirm').disabled, true);
  }
  assert.equal(ui.requests.length, 4);
});

test('a definite result for a different CSV does not resolve an earlier unconfirmed commit', async () => {
  const ui = setup();
  await preview(ui);
  ui.choose('skip');
  ui.click('confirm').reject(new Error(privateText));
  await settle();
  ui.select(other);
  for (const answer of [response(null, {status: 429}), response({inserted: 3, skipped: 0})]) {
    await reply(ui.click('preview'), response(report()));
    ui.choose('skip');
    const req = ui.click('confirm');
    assert.equal(req.options.body, other);
    assert.equal(ui.dataset.draftState, 'saving');
    await reply(req, answer);
    assert.equal(ui.dataset.draftState, 'uncertain');
    assert.equal(ui.get('confirm').disabled, true);
  }
  assert.equal(ui.requests.length, 6);
});

test('native timeout warning remains visible through manual previews, selection changes and later commits', async () => {
  const ui = setup(nativeRecovery);
  const assertWarning = () => assert.equal(ui.unconfirmedVisible(), true, 'the earlier import is still unconfirmed');
  assert.equal(ui.unconfirmedVisible(), false);
  await preview(ui);
  assert.equal(ui.unconfirmedVisible(), false);
  assert.equal(ui.get('review-title').getAttribute('aria-describedby'), null);
  assert.equal(ui.get('confirm').getAttribute('aria-describedby'), null);
  ui.choose('skip');
  await reply(ui.click('confirm'), response(null, {status: 408}));
  assertWarning();
  assert.equal(ui.requests.length, 2);
  assert.match(ui.get('error').textContent, /not confirmed.*choose Preview.*without changing the collection/i);

  const recheck = ui.click('preview');
  assertPost(recheck, 'preview', csv);
  assertWarning();
  await reply(recheck, response(report([2, 3, 4].map(record => ({record, kind: 'existing_bottle'})))));
  assertWarning();
  assert.match(ui.get('status').textContent, /all bottle IDs already exist.*does not prove.*stored fields match/i);
  assert.equal(ui.get('error').textContent, '');
  assert.equal(ui.dataset.draftState, 'uncertain', 'matching IDs cannot remove the departure warning');
  assert.equal(ui.requests.length, 3, 'checking the unchanged CSV does not resend confirmation');
  assert.equal(ui.focused(), 'import-review-title');
  for (const id of ['review-title', 'confirm']) {
    assert.ok(ui.get(id).getAttribute('aria-describedby')?.split(/\s+/).includes('import-unconfirmed'), id);
  }
  assert.equal(ui.get('confirm').disabled, true);

  ui.select();
  assertWarning();
  assert.equal(ui.get('preview').disabled, true);
  ui.select(other);
  assertWarning();
  ui.click('confirm');
  assert.equal(ui.requests.length, 3, 'neither selection nor the stale confirmation sends a request');

  const answers = [
    [response(null, {status: 429}), 'error', /did not read the CSV or change the collection for this request/i],
    [response({inserted: 3, skipped: 0}), 'status', /import complete.*inserted 3/i],
  ];
  for (const [index, [answer, feedback, message]] of answers.entries()) {
    const freshToken = String(index + 1).repeat(64);
    const req = ui.click('preview');
    assertPost(req, 'preview', other);
    await reply(req, response({...report(), token: freshToken}));
    assertWarning();
    assert.equal(ui.get('status').textContent, 'Preview ready. This preview made no changes.');
    assert.doesNotMatch(ui.get('status').textContent, /choose a duplicate policy|continue|retry/i);
    assert.equal(ui.get('skip').checked, false);
    assert.equal(ui.get('confirm').disabled, true);
    ui.click('confirm');
    ui.choose('skip');
    assert.equal(ui.requests.length, 4 + index * 2, 'fresh consent alone does not send a request');
    const commit = ui.click('confirm');
    assertPost(commit, 'commit', other, {
      'X-Caskhead-Preview': freshToken, 'X-Caskhead-Duplicates': 'skip', 'X-Caskhead-Confirm': 'import',
    });
    assertWarning();
    await reply(commit, answer);
    assertWarning();
    assert.match(ui.get(feedback).textContent, message);
    assert.equal(ui.dataset.draftState, 'uncertain', 'the departure guard still warns about the earlier write');
    assert.equal(ui.get('confirm').disabled, true);
    assert.equal(ui.requests.length, 5 + index * 2);
  }
});

test('a lost native import reply after Leave page does not reveal a warning or move focus', async () => {
  const ui = setup(nativeRecovery);
  await preview(ui);
  ui.choose('skip');
  const commit = ui.click('confirm');
  const link = ui.focusHeaderLink('/owner/collection');
  ui.reveals.length = 0;
  // The departure guard sets this before navigation, even before pagehide.
  ui.dataset.leaveRequested = 'true';
  commit.reject(new Error('reply lost'));
  await settle();
  assert.equal(ui.get('error').textContent, '');
  assert.equal(ui.unconfirmedVisible(), false);
  assert.equal(ui.activeElement(), link);
  assert.deepEqual(ui.reveals, []);
  assert.equal(ui.requests.length, 2);
});

test('native import recovery distinguishes a failed preview from an uncertain save', async () => {
  const read = setup(nativeRecovery);
  read.select(csv);
  await reply(read.click('preview'), response(null, {status: 401}));
  assert.equal(read.get('error').textContent, nativeRecovery);
  assert.equal(read.dataset.draftState, 'dirty');
  assert.equal(read.unconfirmedVisible(), false);
  const ui = setup(nativeRecovery);
  await preview(ui);
  ui.choose('skip');
  await reply(ui.click('confirm'), response(null, {status: 401}));
  assert.equal(ui.get('error').textContent, `${nativeRecovery} Check the collection before trying again.`);
  assert.equal(ui.unconfirmedVisible(), true);
  assert.equal(ui.dataset.draftState, 'uncertain');
  assert.equal(ui.focused(), 'import-error');
  assert.equal(ui.requests.length, 2);
});

test('a commit 401 cannot be treated as proof nothing was written', async () => {
  const ui = setup();
  await preview(ui);
  ui.choose('skip');
  await reply(ui.click('confirm'), response(null, {status: 401}));
  assert.equal(ui.dataset.draftState, 'uncertain');
  assert.match(ui.get('error').textContent, /session expired.*check the collection/i);
  assert.equal(ui.focused(), 'import-error');
  assert.equal(ui.get('confirm').disabled, true);
  assert.equal(ui.requests.length, 2);
});

test('preview failures restore controls; page exit discards late work without moving focus', async () => {
  const ui = setup();
  ui.select(csv);
  ui.click('preview').reject(new Error(privateText));
  await settle();
  assert.match(ui.get('error').textContent, /cannot preview/i);
  assert.equal(ui.focused(), 'import-error');
  assert.equal(ui.requests.length, 1);
  await reply(ui.click('preview'), response({message: privateText}, {status: 401}));
  assert.match(ui.get('error').textContent, /session expired/i);
  const req = ui.click('preview');
  ui.window.fire('pagehide');
  await reply(req, response(report()));
  assert.equal(ui.get('review').hidden, true);
  assert.equal(ui.focused(), 'import-status');
  ui.click('preview');
  ui.click('confirm');
  assert.equal(ui.requests.length, 3);
});

test('preview does not scroll the return link in an inactive tab', async () => {
  const ui = setup();
  ui.select(csv);
  const request = ui.click('preview');
  ui.returnLink.focus();
  ui.blurPage();
  await reply(request, response(report()));
  assert.equal(ui.activeElement(), ui.returnLink);
  assert.deepEqual(ui.reveals, []);
});

for (const action of ['preview', 'commit']) {
  for (const exit of action === 'commit' ? ['pagehide', 'Leave page before pagehide'] : ['pagehide']) {
    test(`deferred ${action} JSON after ${exit} cannot update or move focus`, async () => {
      const ui = setup();
      if (action === 'commit') {
        await preview(ui);
        ui.choose('skip');
      } else {
        ui.select(csv);
      }
      ui.reveals.length = 0; // Ignore the completed preview that enables confirmation.
      const req = ui.click(action === 'commit' ? 'confirm' : 'preview');
      let finishJson;
      req.reply({status: 200, headers: new Headers({'Content-Type': 'application/json'}),
        json: () => new Promise(resolve => { finishJson = resolve; })});
      await settle();
      assert.equal(typeof finishJson, 'function');
      ui.returnLink.focus();
      if (exit === 'pagehide') ui.window.fire('pagehide');
      else ui.dataset.leaveRequested = 'true';
      finishJson(action === 'commit' ? {inserted: 3, skipped: 0} : report());
      await settle();
      assert.equal(ui.dataset.draftState, action === 'commit' ? 'saving' : 'dirty', 'never update a discarded page');
      assert.equal(ui.activeElement(), ui.returnLink);
      assert.deepEqual(ui.reveals, []);
      assert.equal(ui.get('review').hidden, true);
      assert.match(ui.get('status').textContent, action === 'commit' ? /importing/i : /preparing preview/i);
      assert.equal(ui.requests.length, action === 'commit' ? 2 : 1);
    });
  }

  for (const outcome of ['success', 'error']) {
    for (const focusTarget of ['result', 'return link', 'header navigation']) {
      const expectation = focusTarget === 'result' ? 'focus moves to result' : `focus stays on ${focusTarget}`;
      test(`deferred ${action} ${outcome}: ${expectation}`, async () => {
        const ui = setup();
        if (action === 'commit') {
          await preview(ui);
          ui.choose('skip');
        } else {
          ui.select(csv);
        }
        const req = ui.click(action === 'commit' ? 'confirm' : 'preview');
        assertLocked(ui);
        assert.equal(ui.focused(), 'import-status');
        assert.match(ui.get('status').textContent, action === 'commit' ? /importing/i : /preparing preview/i);
        ui.reveals.length = 0;
        let movedFocus;
        if (focusTarget === 'return link') {
          ui.returnLink.focus();
          movedFocus = ui.returnLink;
        } else if (focusTarget === 'header navigation') {
          movedFocus = ui.focusHeaderLink(action === 'preview' ? '/owner/collection' : '/owner');
        }
        await reply(req, outcome === 'error'
          ? response(null, {status: 409})
          : response(action === 'commit' ? {inserted: 3, skipped: 0} : report()));
        assert.equal(ui.dataset.draftState, action === 'commit' && outcome === 'success' ? undefined : 'dirty');
        if (movedFocus) assert.equal(ui.activeElement(), movedFocus);
        else assert.equal(ui.focused(), outcome === 'error' ? 'import-error'
          : action === 'commit' ? 'import-status' : 'import-review-title');
        assert.deepEqual(ui.reveals, focusTarget === 'header navigation' ? [] : [[ui.activeElement(), 'nearest']],
          'reveal only the result or return link, not the header navigation');
        assert.equal(ui.get('file').files[0], csv);
        if (action === 'commit') {
          ui.click('confirm');
          assert.equal(ui.requests.length, 2, 'confirmation remains one-use');
        }
      });
    }
  }
}
