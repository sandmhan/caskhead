// Simulated controls and transport for the shipped editor, not browser evidence.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const source = readFileSync(`${__dirname}/../src/web/owner/sets.js`, 'utf8');
const set = 'ab'.repeat(16), bottle = 'cd'.repeat(16), csrf = 'ef'.repeat(32);
const revision = '9007199254740993';

function editor() {
  const controls = {};
  for (const id of ['set', 'link', 'edit', 'confirm', 'review', 'problem', 'progress', 'check']) {
    controls[id] = Object.assign(new EventTarget(), {id, focus() {}, scrollIntoView() {}});
  }
  const slot = {value: '2', labels: [{textContent: '2. Reserve · Empty'}]};
  const target = {value: bottle, labels: [{textContent: 'Rye <A>'}],
    dataset: {bottleRevision: '9007199254740995', releaseRevision: '9223372036854775807'}};
  const choices = {'input[name=position]:checked': slot, 'input[name=bottle]:checked': target};
  Object.assign(controls.set, {isConnected: true, dataset: {set, csrf, revision},
    querySelector: selector => choices[selector], querySelectorAll: () => [controls.link]});
  const summary = {};
  Object.assign(controls.review, {hidden: true, querySelector: tag => tag === 'p' ? summary : controls.review});
  const href = `/owner/sets/${set}`;
  Object.assign(controls.check, {hidden: true, querySelector: () => ({href})});
  const requests = [], navigations = [];
  const location = {origin: 'http://127.0.0.1:8080', replace: url => navigations.push(url)};
  const document = {querySelector: () => controls.set, getElementById: id => controls[id]};
  const fetch = (url, options) => new Promise((resolve, reject) => {
    requests.push({url, options, resolve, reject});
  });
  runInNewContext(source, {document, window: new EventTarget(), TextEncoder, location, fetch});
  // Dispatch even on disabled controls so these checks exercise the script lock.
  const click = id => controls[id].dispatchEvent(new Event('click'));
  return {click, controls, summary, slot, target, requests, navigations, href};
}

test('link confirms the reviewed slot and exact revision strings once, not later control values', async () => {
  const {click, controls, summary, slot, target, requests, navigations, href} = editor();
  click('link');
  click('edit');
  click('confirm');
  assert.equal(requests.length, 0);
  click('link');
  assert.match(summary.textContent, /2\. Reserve · Empty[\s\S]*Rye <A>/);
  slot.value = '4';
  target.value = '11'.repeat(16);
  click('confirm');
  click('edit');
  click('confirm');
  assert.equal(requests.length, 1);
  assert.equal(controls.confirm.disabled, true);
  const [request] = requests;
  assert.equal(request.url, '/owner/sets');
  assert.equal(request.options.method, 'POST');
  assert.deepEqual(JSON.parse(request.options.body), {action: 'link', set, csrf, confirm: true,
    revision, position: 2, bottle, bottle_revision: '9007199254740995', release_revision: '9223372036854775807'});
  request.resolve({status: 204});
  await new Promise(setImmediate);
  assert.deepEqual(navigations, [href]);
});

test('lost link response offers manual readback and does not allow another write', async () => {
  const {click, controls, requests, navigations} = editor();
  click('link');
  click('confirm');
  requests[0].reject(new Error('response lost'));
  await new Promise(setImmediate);
  assert.equal(controls.check.hidden, false);
  assert.match(controls.problem.textContent, /Do not resubmit/);
  click('edit');
  click('link');
  click('confirm');
  assert.equal(requests.length, 1);
  assert.deepEqual(navigations, []);
});
