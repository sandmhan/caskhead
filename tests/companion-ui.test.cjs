'use strict';

const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const read = file => readFileSync(join(__dirname, '..', 'src', file), 'utf8');

for (const file of ['desktop/settings.html', 'web/account.html']) {
  test(`${file}: specialist navigation is opt-in, without hiding recovery or backup`, () => {
    const page = read(file);
    const tools = page.match(/<details class="cellar-links">([\s\S]*?)<\/details>/)?.[1] ?? '';
    assert.match(tools, /<summary>Cellar tools<\/summary>/);
    assert.match(page, /<nav class="cellar-nav" aria-label="Cellar tools">/);
    for (const route of ['dashboard', 'flights', 'infinity', 'sets']) {
      assert.match(tools, new RegExp(`href="/owner/${route}"`));
    }
    assert.doesNotMatch(tools, /<form|\{pairing\}|backup-warning|\/owner\/collection/);
    assert.match(page, /id="backup-warning">[\s\S]*?not encrypted[\s\S]*?Filters do not apply[\s\S]*?outside the data folder/);
  });
}

test('sign-in puts fresh-code recovery after both input methods and explicit submission', () => {
  const page = read('web/login.html');
  const help = page.match(/<details class="release-reference">([\s\S]*?)<\/details>/)?.[1] ?? '';
  assert.match(help, /<summary>Need a fresh code\?<\/summary>/);
  assert.match(help, /stop Caskhead[\s\S]*?serve --owner[\s\S]*?new sign-in link/i);
  assert.ok(page.indexOf('</form>') < page.indexOf('<details'));
  assert.match(page, /id="signin-file-help">[^<]*Only Sign in sends the code/);
  assert.match(page, /<input type="password" id="token"[^>]*required[^>]*pattern=/);
});

test('asset-free native terminal state and browser sign-in recovery distinguish next steps', () => {
  const desktop = read('desktop/disconnected.html');
  const browser = read('web/signed-out.html');
  assert.match(desktop, /<strong>Close this window and open Caskhead again<\/strong> to return to your collection\./);
  assert.match(desktop, /interrupted save may still finish\.[\s\S]*?<strong>[^<]*check your collection[^<]*<\/strong> before trying/i);
  assert.doesNotMatch(desktop, /<(?:a|link|script|style|button|form)\b/i);
  assert.match(browser, /<header class="cellar-header"><strong>Caskhead<\/strong><\/header>/);
  assert.match(browser, /<a class="cellar-add" href="\/owner\/login">Go to sign-in<\/a>/);
});

test('phone method buttons are secondary while pairing and explicit save stay primary', () => {
  const css = read('web/mobile-entry.css');
  const secondary = css.match(/#phone-entry :is\(([^)]*)\)\s*\{[^}]*color:\s*var\(--accent\)[^}]*background:\s*var\(--surface\)/s)?.[1] ?? '';
  for (const id of ['jump', 'scan-button', 'camera-button', 'barcode-check', 'label-read', 'edit']) {
    assert.ok(secondary.includes(`#phone-entry-${id}`), id);
  }
  assert.doesNotMatch(secondary, /phone-entry-save/);
});
