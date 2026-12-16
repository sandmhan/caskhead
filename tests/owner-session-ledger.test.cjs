'use strict';

// Template contracts; these do not replace rendered browser or security tests.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');

const page = readFileSync(join(__dirname, '../src/web/account.html'), 'utf8');

function ordered(source, ...markers) {
  let position = 0;
  for (const marker of markers) {
    const found = source.indexOf(marker, position);
    assert.notEqual(found, -1, `missing or misplaced: ${marker}`);
    position = found + marker.length;
  }
}

test('owner session presents the brand, collection return and sign-out before secondary tools', () => {
  ordered(page, '<main class="session">', '<header class="cellar-header">', '<strong>Caskhead</strong>', '</header>',
    '<h1>Signed in to Caskhead</h1>', 'href="/owner/collection">View collection</a>',
    '<form action="/owner/logout" method="post">', 'name="csrf" value="{csrf}"', '>Sign out</button>', '</form>',
    '<p role="alert"></p>', '<nav class="cellar-nav" aria-label="Cellar tools">',
    'href="/owner/dashboard">View dashboard</a>', 'href="/owner/flights">Set up a blind flight</a>',
    'href="/owner/infinity">Infinity bottles</a>', 'href="/owner/sets">Collectible sets</a>', '</nav>', '{pairing}');
  assert.equal((page.match(/<form\b/g) || []).length, 1);
  assert.match(page, /Your session ends after 30 minutes of inactivity or eight hours total\./);
});

test('pairing and full backup retain their template and client hooks', () => {
  ordered(page, '{pairing}', '<h2>Full backup</h2>', 'id="backup-warning"', '<fieldset id="backup">',
    'id="backup-confirm" type="checkbox" autocomplete="off" aria-describedby="backup-warning"',
    'id="backup-download" type="button" disabled', 'id="backup-result" role="status" tabindex="-1"');
  for (const script of ['history.js', 'form.js', 'backup.js']) {
    assert.ok(page.includes(`/owner/${script}`), script);
  }
});
