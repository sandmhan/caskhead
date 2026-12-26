const test = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const vm = require('node:vm');
const script = readFileSync(require.resolve('../src/web/owner/infinity.js'), 'utf8');

test('infinity review separates Edit from confirmation in keyboard order', () => {
  const page = readFileSync(require.resolve('../src/web/owner/infinity.rs'), 'utf8');
  const review = page.match(/<section id="review" hidden>([\s\S]*?)<\/section>/)?.[1];
  assert.ok(review, 'review starts hidden');
  const actions = review.match(/<p class="purchase-values"><\/p>\s*<div class="review-actions">([\s\S]*?)<\/div>\s*$/)?.[1];
  assert.ok(actions, 'the spacing wrapper sits after the review summary');
  assert.match(actions, /^\s*<button type="button" id="edit">Edit<\/button>\s*<button type="button" id="confirm">Confirm and save<\/button>\s*$/);
});

test('infinity forms wire the exact review and readback IDs outside live feedback', () => {
  const page = readFileSync(require.resolve('../src/web/owner/infinity.rs'), 'utf8');
  for (const id of ['draft', 'key']) {
    assert.match(page, new RegExp(`<form\\b[^>]*action="/owner/infinity"[^>]*id="blend"[^>]*data-infinity="\\{${id}\\}"`));
  }
  assert.match(page, /body\.push_str\(&controls\(&draft\)\);/);
  assert.match(page, /body\.push_str\(&controls\(key\)\);/);
  assert.match(page, /<\/section>\s*<p role="alert"[^>]* id="problem"><\/p><p role="status" id="progress"><\/p>/);
  assert.match(page, /<p hidden id="check"><a href="\/owner\/infinity\/\{id\}">Check saved ledger<\/a>/);
  assert.match(page, /href="\/owner\/infinity\/\{id:032x\}">\{\}<\/a><p>\{\} mL capacity<\/p><p class="bottle-id">Infinity ID: \{id:032x\}<\/p>/);
});

const desktopRecovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
const blendIds = ['00112233445546778899aabbccddeeff', 'ffeeddccbbaa49888766554433221100'];
const sourceId = '0123456789abcdef0123456789abcdef';

function setup(action, nativeRecovery, infinity = blendIds[0]) {
  let active, focused = true, resolveFetch, rejectFetch;
  const calls = [], focusCalls = [], scrolls = [];
  const window = new EventTarget();
  class Element extends EventTarget {
    constructor(id) { super(); this.id = id; this.isConnected = true; this.hidden = false; }
    focus() { active = this; focusCalls.push(this.id); }
    scrollIntoView({block}) { scrolls.push([this.id, block]); }
    setAttribute() {}
    removeAttribute() {}
    click() { this.dispatchEvent(new Event('click')); }
  }
  const nodes = Object.fromEntries(['blend', 'problem', 'progress', 'review', 'edit', 'confirm', 'check', 'heading', 'summary', 'link', 'navigation'].map(id => [id, new Element(id)]));
  const form = nodes.blend, review = nodes.review;
  form.dataset = {csrf: 'fixture', infinity, revision: '2', space: '500', volume: '300'};
  const fields = {name: {value: 'Example'}, capacity_ml: {value: '700'}, volume_ml: {value: '100'}};
  const source = {value: sourceId, dataset: {bottleRevision: '3', releaseRevision: '4', remaining: '200'}, labels: [{textContent: ' Source '}]};
  form.elements = {namedItem: name => fields[name]};
  const button = new Element(action);
  const copy = new Element('copy');
  form.querySelectorAll = () => [button, copy];
  form.querySelector = () => source;
  let reviewHidden = true;
  Object.defineProperty(review, 'hidden', {
    get: () => reviewHidden,
    set(hidden) {
      reviewHidden = hidden;
      // The browser drops heading focus when the review closes after a 422.
      if (hidden && active === nodes.heading) active = undefined;
    },
  });
  review.querySelector = selector => selector === 'h2' ? nodes.heading : nodes.summary;
  nodes.check.hidden = true;
  nodes.link.href = `/owner/infinity/${infinity}`;
  nodes.check.querySelector = () => nodes.link;
  const dataset = nativeRecovery === undefined ? {} : {nativeDesktop: '', nativeRecovery};
  const document = {documentElement: {dataset}, querySelector: () => form, getElementById: id => nodes[id], get activeElement() { return active; }, hasFocus: () => focused};
  const location = {origin: 'http://localhost', replace(url) { this.next = url; }};
  vm.runInNewContext(script, {document, window, location, TextEncoder, fetch(path, options) {
    calls.push({path, options});
    return new Promise((resolve, reject) => { resolveFetch = resolve; rejectFetch = reject; });
  }});
  return {nodes, fields, button, copy, calls, focusCalls, scrolls, location,
    active: () => active,
    background: () => { focused = false; },
    leave: () => window.dispatchEvent(new Event('pagehide')),
    finish: status => status ? resolveFetch({status}) : rejectFetch(Error('lost')),
    async settle() { await new Promise(resolve => setImmediate(resolve)); },
    start() { button.click(); nodes.confirm.click(); },
  };
}

test('candidate review shows irreversible source debit and proportional withdrawal totals without posting', () => {
  for (const action of ['add', 'withdraw']) {
    const {nodes, button, calls} = setup(action);
    nodes.blend.dataset.previewVolume = '';
    button.click();
    const text = nodes.summary.textContent;
    if (action === 'add') assert.match(text, /Source after: 100 mL.*Blend after: 400 mL/s);
    else assert.match(text, /proportionally.*Blend after: 200 mL/s);
    assert.equal(calls.length, 0);
  }
});

test('copy controls inside the infinity form do not validate or change the draft', () => {
  const {nodes, fields, copy, calls} = setup('add');
  fields.volume_ml.value = '';
  nodes.problem.textContent = 'Keep the existing form feedback';
  copy.click();
  assert.equal(nodes.problem.textContent, 'Keep the existing form feedback');
  assert.equal(nodes.review.hidden, true);
  assert.equal(calls.length, 0);
});

for (const action of ['create', 'add', 'withdraw']) {
  test(`${action}: native review keeps the exact Infinity ID for an unconfirmed save`, async () => {
    for (const [index, infinity] of blendIds.entries()) {
      const ui = setup(action, desktopRecovery, infinity);
      const {blend, review, summary, confirm, edit, progress, problem, check, link} = ui.nodes;
      ui.fields.name.value = 'Same <blend> & Batch';
      const label = action === 'create' ? 'Proposed Infinity ID' : 'Saved Infinity ID';
      const idLine = `${label}: ${infinity}`;
      ui.button.click();
      assert.ok(summary.textContent.includes(idLine), 'ID can be noted before leaving a pending save');
      if (action === 'add') assert.ok(summary.textContent.includes(`Bottle ID: ${sourceId}`));
      assert.equal(ui.calls.length, 0);
      confirm.click();
      assert.equal(JSON.parse(ui.calls[0].options.body).infinity, infinity);
      if (action === 'add') assert.equal(JSON.parse(ui.calls[0].options.body).source, sourceId);
      assert.equal(progress.textContent, 'Saving…');
      ui.finish(index === 0 ? 0 : 408);
      await ui.settle();
      assert.ok(summary.textContent.includes(idLine));
      assert.ok(!summary.textContent.includes(blendIds[1 - index]), 'the other blend ID is absent');
      if (action === 'create') assert.match(summary.textContent, /Same <blend> & Batch/);
      assert.match(summary.textContent, /same collection.*match.*ID/i);
      assert.match(summary.textContent, /does not prove the save failed/i);
      if (action === 'add') assert.match(summary.textContent, /check the source bottle/i);
      assert.equal(problem.textContent, 'Save not confirmed. Do not resubmit. See the review.');
      assert.equal(progress.textContent, '');
      assert.equal(blend.hidden, true);
      assert.equal(review.hidden, false);
      assert.equal(confirm.disabled, true);
      assert.equal(edit.disabled, true);
      assert.equal(blend.dataset.draftState, 'uncertain');
      assert.equal(check.hidden, false);
      assert.equal(link.href, `/owner/infinity/${infinity}`);
      edit.click();
      confirm.click();
      assert.equal(ui.calls.length, 1, 'no automatic readback, retry or second confirmation');
      assert.equal(ui.location.next, undefined);
    }
  });
}

test('browser lost reply keeps the existing message and review', async () => {
  const ui = setup('create');
  ui.start();
  const summary = ui.nodes.summary.textContent;
  ui.finish(0);
  await ui.settle();
  assert.equal(summary, 'Create an empty infinity bottle named Example with capacity 700 mL.');
  assert.equal(ui.nodes.summary.textContent, summary);
  assert.equal(ui.nodes.problem.textContent, 'Save not confirmed. The change may have been saved. Do not resubmit. Check the saved ledger first.');
  assert.equal(ui.nodes.check.hidden, false);
});

test('session failures preserve browser wording and native denial with ledger check', async () => {
  for (const native of [false, true]) for (const status of [401, 403]) {
    const ui = setup('add', native ? desktopRecovery : undefined);
    ui.start();
    ui.finish(status);
    await ui.settle();
    const message = ui.nodes.problem.textContent;
    if (native) {
      assert.equal(message.includes(desktopRecovery), status === 401);
      if (status === 403) assert.match(message, /not authorized/i);
      assert.match(message, /do not resubmit/i);
      assert.ok(!message.includes(blendIds[0]));
      assert.ok(ui.nodes.summary.textContent.includes(`Saved Infinity ID: ${blendIds[0]}`));
    } else assert.equal(message, 'Check your owner session. Check the saved ledger first.');
    assert.equal(ui.nodes.blend.dataset.draftState, 'uncertain');
    assert.equal(ui.nodes.check.hidden, native && status === 401);
    if (native && status === 401) assert.match(message, /after reopening.*check the saved ledger/i);
    assert.equal(ui.active(), ui.nodes.problem);
    assert.equal(ui.location.next, undefined);
    ui.nodes.confirm.click();
    assert.equal(ui.calls.length, 1);
  }
});

const failures = [
  [422, /Change rejected/],
  [409, /The blend or source changed/],
  [0, /may have been saved\. Do not resubmit/],
];

for (const action of ['create', 'add', 'withdraw']) {
  test(`${action}: draft states track edits, review, saving and outcomes`, async () => {
    for (const status of [action === 'create' ? 201 : 204, 422, 409, 404, 401, 403, 0]) {
      const ui = setup(action);
      assert.equal(ui.nodes.blend.dataset.draftState, undefined);
      ui.nodes.blend.dispatchEvent(new Event('input'));
      assert.equal(ui.nodes.blend.dataset.draftState, 'dirty');
      ui.button.click();
      assert.equal(ui.nodes.blend.dataset.draftState, 'dirty');
      ui.nodes.confirm.click();
      assert.equal(ui.nodes.blend.dataset.draftState, 'saving');
      ui.finish(status);
      await ui.settle();
      assert.equal(ui.nodes.blend.dataset.draftState,
        status === (action === 'create' ? 201 : 204) ? undefined : status === 422 ? 'dirty' : 'uncertain');
      if (status !== 422 && status !== (action === 'create' ? 201 : 204)) {
        ui.nodes.blend.dispatchEvent(new Event('input'));
        assert.equal(ui.nodes.blend.dataset.draftState, 'uncertain');
      }
    }
  });
  test(`${action}: review and change mark a pristine form dirty`, () => {
    const reviewed = setup(action);
    reviewed.button.click();
    assert.equal(reviewed.nodes.blend.dataset.draftState, 'dirty');
    const changed = setup(action);
    changed.nodes.blend.dispatchEvent(new Event('change'));
    assert.equal(changed.nodes.blend.dataset.draftState, 'dirty');
  });
  test(`${action}: confirmed leave wins over late successful save`, async () => {
    for (const recovery of [undefined, desktopRecovery]) {
      const ui = setup(action, recovery);
      ui.start();
      ui.nodes.blend.dataset.leaveRequested = 'true';
      ui.nodes.navigation.focus();
      ui.finish(action === 'create' ? 201 : 204);
      await ui.settle();
      assert.equal(ui.nodes.blend.dataset.draftState, undefined);
      assert.equal(ui.location.next, undefined);
      assert.equal(ui.nodes.progress.textContent, 'Blend saved.');
      assert.equal(ui.nodes.check.hidden, false, 'manual readback is available if navigation stalls');
      assert.equal(ui.active(), ui.nodes.navigation);
      ui.nodes.confirm.click();
      assert.equal(ui.calls.length, 1);
    }
  });
  for (const [status, message] of failures) {
    test(`${action}: delayed ${status || 'lost reply'} only focuses an active waiting owner`, async () => {
      for (const recovery of [undefined, desktopRecovery]) for (const destination of ['waiting', 'navigation', 'background']) {
        const ui = setup(action, recovery);
        ui.start();
        assert.equal(ui.active(), ui.nodes.heading);
        assert.equal(ui.calls.length, 1);
        if (destination === 'navigation') ui.nodes.navigation.focus();
        if (destination === 'background') ui.background();
        const before = [ui.focusCalls.length, ui.scrolls.length];
        ui.finish(status);
        await ui.settle();
        assert.match(ui.nodes.problem.textContent, recovery && !status ? /Save not confirmed\. Do not resubmit/ : message);
        assert.equal(ui.nodes.progress.textContent, '');
        if (destination === 'waiting') {
          assert.equal(ui.active(), ui.nodes.problem);
          assert.deepEqual(ui.scrolls.at(-1), ['problem', 'nearest']);
        } else {
          assert.deepEqual([ui.focusCalls.length, ui.scrolls.length], before);
        }
        assert.equal(ui.nodes.blend.hidden, status !== 422);
        assert.equal(ui.nodes.check.hidden, status === 422);
        assert.equal(ui.nodes.confirm.disabled, status !== 422);
        assert.equal(ui.nodes.edit.disabled, status !== 422);
        ui.nodes.confirm.click();
        assert.equal(ui.calls.length, 1);
      }
    });
  }
  test(`${action}: pagehide ignores all late replies including success`, async () => {
    for (const recovery of [undefined, desktopRecovery]) for (const status of [action === 'create' ? 201 : 204, 422, 409, 0]) {
      const ui = setup(action, recovery);
      ui.start();
      const summary = ui.nodes.summary.textContent;
      ui.leave();
      const before = [ui.focusCalls.length, ui.scrolls.length];
      ui.finish(status);
      await ui.settle();
      assert.equal(ui.location.next, undefined);
      assert.equal(ui.nodes.progress.textContent, 'Saving…');
      assert.equal(ui.nodes.problem.textContent, '');
      assert.equal(ui.nodes.review.hidden, false);
      assert.equal(ui.nodes.summary.textContent, summary);
      assert.equal(ui.nodes.check.hidden, true);
      assert.deepEqual([ui.focusCalls.length, ui.scrolls.length], before);
      ui.nodes.confirm.click();
      assert.equal(ui.calls.length, 1);
    }
  });
  test(`${action}: detached form ignores late success and failure`, async () => {
    for (const status of [action === 'create' ? 201 : 204, 422, 409, 0]) {
      const ui = setup(action);
      ui.start();
      ui.nodes.blend.isConnected = false;
      const before = [ui.focusCalls.length, ui.scrolls.length];
      ui.finish(status);
      await ui.settle();
      assert.equal(ui.location.next, undefined);
      assert.equal(ui.nodes.progress.textContent, 'Saving…');
      assert.equal(ui.nodes.problem.textContent, '');
      assert.deepEqual([ui.focusCalls.length, ui.scrolls.length], before);
    }
  });
  test(`${action}: live success navigates and confirmation is single-shot`, async () => {
    const ui = setup(action);
    ui.start();
    ui.nodes.confirm.click();
    assert.equal(ui.calls.length, 1);
    const body = JSON.parse(ui.calls[0].options.body);
    assert.equal(body.action, action);
    assert.equal(body.confirm, true);
    ui.nodes.navigation.focus();
    ui.finish(action === 'create' ? 201 : 204);
    await ui.settle();
    assert.equal(ui.location.next, ui.nodes.link.href);
  });
}

test('pagehide blocks confirmation even before an infinity save is pending', () => {
  const ui = setup('add');
  ui.button.click();
  assert.equal(ui.active(), ui.nodes.heading);
  assert.equal(ui.calls.length, 0);
  ui.leave();
  ui.nodes.confirm.click();
  assert.equal(ui.calls.length, 0);
});

test('422 preserves the draft; a fresh confirmation is not bound by earlier leave consent', async () => {
  for (const recovery of [undefined, desktopRecovery]) {
    const ui = setup('add', recovery);
    ui.start();
    ui.nodes.blend.dataset.leaveRequested = 'true';
    ui.finish(422);
    await ui.settle();
    assert.equal(ui.nodes.review.hidden, true);
    assert.equal(ui.nodes.blend.hidden, false);
    assert.equal(ui.nodes.check.hidden, true);
    assert.match(ui.nodes.problem.textContent, /Change rejected/);
    assert.equal(ui.fields.volume_ml.value, '100');
    ui.fields.volume_ml.value = '120';
    ui.button.click();
    assert.equal(ui.calls.length, 1);
    assert.match(ui.nodes.summary.textContent, /Deduct 120 mL/);
    ui.nodes.confirm.click();
    assert.equal(ui.calls.length, 2);
    assert.equal(JSON.parse(ui.calls[1].options.body).volume_ml, 120);
    ui.finish(204);
    await ui.settle();
    assert.equal(ui.location.next, ui.nodes.link.href);
  }
});
