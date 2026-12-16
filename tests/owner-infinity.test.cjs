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

function setup(action, nativeRecovery) {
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
  form.dataset = {csrf: 'fixture', infinity: 'blend-id', revision: '2', space: '500', volume: '300'};
  const fields = {name: {value: 'Example'}, capacity_ml: {value: '700'}, volume_ml: {value: '100'}};
  const source = {value: 'source-id', dataset: {bottleRevision: '3', releaseRevision: '4', remaining: '200'}, labels: [{textContent: ' Source '}]};
  form.elements = {namedItem: name => fields[name]};
  const button = new Element(action);
  form.querySelectorAll = () => [button];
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
  nodes.link.href = '/owner/infinity/blend-id';
  nodes.check.querySelector = () => nodes.link;
  const document = {documentElement: {dataset: nativeRecovery === undefined ? {} : {nativeRecovery}}, querySelector: () => form, getElementById: id => nodes[id], get activeElement() { return active; }, hasFocus: () => focused};
  const location = {origin: 'http://localhost', replace(url) { this.next = url; }};
  vm.runInNewContext(script, {document, window, location, TextEncoder, fetch(path, options) {
    calls.push({path, options});
    return new Promise((resolve, reject) => { resolveFetch = resolve; rejectFetch = reject; });
  }});
  return {nodes, fields, button, calls, focusCalls, scrolls, location,
    active: () => active,
    background: () => { focused = false; },
    leave: () => window.dispatchEvent(new Event('pagehide')),
    finish: status => status ? resolveFetch({status}) : rejectFetch(Error('lost')),
    async settle() { await new Promise(resolve => setImmediate(resolve)); },
    start() { button.click(); nodes.confirm.click(); },
  };
}

test('session failures preserve browser wording and native denial with ledger check', async () => {
  const recovery = 'Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.';
  for (const native of [false, true]) for (const status of [401, 403]) {
    const ui = setup('add', native ? recovery : undefined);
    ui.start();
    ui.finish(status);
    await ui.settle();
    const message = ui.nodes.problem.textContent;
    if (native) {
      assert.equal(message.includes(recovery), status === 401);
      if (status === 403) assert.match(message, /not authorized/i);
    } else assert.equal(message, 'Check your owner session. Check the saved ledger first.');
    assert.match(message, /check the saved ledger first/i);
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
    const ui = setup(action);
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
  });
  for (const [status, message] of failures) {
    test(`${action}: delayed ${status || 'lost reply'} only focuses an active waiting owner`, async () => {
      for (const destination of ['waiting', 'navigation', 'background']) {
        const ui = setup(action);
        ui.start();
        assert.equal(ui.active(), ui.nodes.heading);
        assert.equal(ui.calls.length, 1);
        if (destination === 'navigation') ui.nodes.navigation.focus();
        if (destination === 'background') ui.background();
        const before = [ui.focusCalls.length, ui.scrolls.length];
        ui.finish(status);
        await ui.settle();
        assert.match(ui.nodes.problem.textContent, message);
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
    for (const status of [action === 'create' ? 201 : 204, 422, 409, 0]) {
      const ui = setup(action);
      ui.start();
      ui.leave();
      const before = [ui.focusCalls.length, ui.scrolls.length];
      ui.finish(status);
      await ui.settle();
      assert.equal(ui.location.next, undefined);
      assert.equal(ui.nodes.progress.textContent, 'Saving…');
      assert.equal(ui.nodes.problem.textContent, '');
      assert.equal(ui.nodes.review.hidden, false);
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
  const ui = setup('add');
  ui.start();
  ui.nodes.blend.dataset.leaveRequested = 'true';
  ui.finish(422);
  await ui.settle();
  assert.equal(ui.fields.volume_ml.value, '100');
  ui.fields.volume_ml.value = '120';
  ui.button.click();
  assert.equal(ui.calls.length, 1);
  ui.nodes.confirm.click();
  assert.equal(ui.calls.length, 2);
  assert.equal(JSON.parse(ui.calls[1].options.body).volume_ml, 120);
  ui.finish(204);
  await ui.settle();
  assert.equal(ui.location.next, ui.nodes.link.href);
});
