// Run with node --test tests/owner-desktop-settings.test.cjs.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const root = join(__dirname, '..');
const html = readFileSync(join(root, 'src/desktop/settings.html'), 'utf8');
const css = readFileSync(join(root, 'src/web/owner/collection.css'), 'utf8');

test('desktop settings separate access from private backup and offer a keyboard shortcut', () => {
  assert.match(html, /<main class="session desktop-settings">/);
  assert.match(html, /<a href="#full-backup">Skip to full backup<\/a>/);
  assert.match(html, /<section aria-labelledby="desktop-access">[\s\S]*?<h2 id="desktop-access">[^<]*access[^<]*<\/h2>[\s\S]*?data-desktop-disconnect[\s\S]*?<\/form>\s*<p role="alert" tabindex="-1"><\/p>[\s\S]*?<\/section>/i);
  assert.match(html, /<section aria-labelledby="full-backup">\s*<h2 id="full-backup" tabindex="-1">Full backup<\/h2>[\s\S]*?id="backup-warning"[\s\S]*?id="backup"[\s\S]*?id="backup-confirm"[\s\S]*?id="backup-download"[\s\S]*?id="backup-result" role="status" tabindex="-1"[\s\S]*?<\/section>/);
  assert.ok(html.indexOf('Skip to full backup') < html.indexOf('data-desktop-disconnect'));
  assert.ok(html.indexOf('{pairing}') < html.indexOf('id="full-backup"'));
});

test('settings retain navigation, security-sensitive controls and script order', () => {
  assert.match(html, /<form action="\/owner\/logout" method="post" data-desktop-disconnect>\s*<input type="hidden" name="csrf" value="\{csrf\}">/);
  assert.match(html, /id="backup-confirm" type="checkbox" autocomplete="off" aria-describedby="backup-warning"/);
  assert.match(html, /id="backup-download" type="button" disabled/);
  assert.match(html, /not encrypted/i);
  for (const path of ['/owner/collection', '/owner/dashboard', '/owner/flights', '/owner/infinity', '/owner/sets']) assert.ok(html.includes(`href="${path}"`), path);
  assert.match(html, /<script src="\/owner\/history\.js"><\/script>\s*<script defer src="\/owner\/form\.js"><\/script>\s*<script defer src="\/owner\/backup\.js"><\/script>/);
  assert.ok(html.includes('{draft_links_mode}'));
});

test('settings-specific styles protect wrapping, focus and distinguish disconnect', () => {
  assert.match(html, /<link rel="stylesheet" href="\/owner\/collection.css">/);
  assert.match(css, /\.desktop-settings\s+\[role="alert"\][^{]*\{[^}]*scroll-margin-block:\s*8px/);
  assert.match(css, /\.desktop-settings\s+\.cellar-nav\s+a\s*\{[^}]*max-width:\s*100%[^}]*outline-offset:\s*-/);
  assert.match(css, /\.desktop-settings\s+\[data-desktop-disconnect\]\s+button\s*\{[^}]*color:\s*var\(--accent\)[^}]*background:\s*var\(--surface\)/);
  assert.match(css, /\.desktop-settings\s+#full-backup[^\{]*\{[^}]*scroll-margin-block:/);
});
