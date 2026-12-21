'use strict';

// Dependency-free markup contracts; rendered cases are covered by the Rust tests.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');

const owner = file => readFileSync(join(__dirname, '../src/web/owner', file), 'utf8');
const collection = owner('collection.rs');
const filters = owner('filters.rs');

function ordered(source, ...markers) {
  let position = 0;
  for (const marker of markers) {
    const found = source.indexOf(marker, position);
    assert.notEqual(found, -1, `missing or misplaced: ${marker}`);
    position = found + marker.length;
  }
}

test('collection keeps navigation compact, with a direct add action and a direct path to results', () => {
  const nav = collection.match(/<nav class="cellar-nav"[^>]*>([\s\S]*?)<\/nav>/)?.[1];
  assert.ok(nav, 'collection navigation');
  ordered(nav, 'href="#results">Skip to results', '{skip_pages}', 'href="/owner/dashboard"', 'id="show-wishlist"', '<summary>Cellar menu</summary>', '<a href="/owner">{owner_label}</a>');
  assert.match(collection, /fn settings_label\(desktop: bool\) -> &'static str \{\s*if desktop\s*\{\s*"Desktop settings"\s*\} else\s*\{\s*"Owner session"\s*\}/);
  for (const renderer of ['fn render(', 'fn problem(']) {
    const body = collection.split(renderer)[1].split('\n}')[0];
    ordered(body, 'let owner_label = settings_label(desktop);', '<a href="/owner">{owner_label}</a>');
  }
  const advanced = nav.match(/<details\b[^>]*>\s*<summary>Cellar menu<\/summary>([\s\S]*?)<\/details>/)?.[1];
  assert.ok(advanced, 'cellar menu uses native disclosure');
  ordered(advanced, 'Collector tools', 'href="/owner/sets"', 'Cellar management', '{import_link}', 'data-wish=""');
  assert.doesNotMatch(advanced, /id="show-wishlist"|href="\/owner\/dashboard"/);
  ordered(collection, 'desktop && cfg!(target_os = "macos")', 'let import_link = if native_files_unavailable',
    '""', 'else', '<a href="/owner/import">Import CSV</a>');
  for (const route of ['flights', 'infinity', 'sets']) {
    assert.ok(advanced.includes(`href="/owner/${route}"`), route);
  }
  assert.match(advanced, /<button type="button" hidden data-wish="" data-draft="\{named_wish\}">/);
  // The shelf menu must leave with main's children, including one-use draft buttons.
  ordered(collection, '<main>', '<header class="cellar-header">', '<nav class="cellar-nav"', '</header>', '<h1>Collection</h1>',
    '<a class="cellar-add" href="/owner/new">Add bottle</a>', '<div class="cellar-tools">',
    '{controls}', 'id="results" tabindex="-1"', '<ul class="cellar-grid" role="list">');
});

test('search is visible and advanced controls stay in the same private POST and disabled fieldset', () => {
  const form = filters.match(/<form\b[^>]*method="post" action="\/owner\/filters"[^>]*>([\s\S]*?)<\/form>/)?.[1];
  assert.ok(form, 'private filter form');
  ordered(form, 'name="csrf"', '<fieldset', 'for="filter-search"',
    '<textarea id="filter-search" name="search" rows="1"', '<button type="submit">Apply filters</button>', '<details class="cellar-advanced">',
    '<summary>Advanced filters</summary>', 'name="kind"', 'name="location"', 'name="tag"',
    'name="status"', 'name="sort"', 'name="archived"', '</details>',
    'name="clear" formnovalidate',
    '</fieldset>', 'id="filter-progress" role="status" tabindex="-1"', 'id="filter-error" role="alert" tabindex="-1"');
});

test('print and CSV are secondary without changing versioned print and CSV consent hooks', () => {
  const output = collection.match(/<details class="cellar-output">\s*<summary>Print and export<\/summary>([\s\S]*?)<\/details>/)?.[1];
  assert.ok(output);
  ordered(output, 'href="/owner/print/{filter_version}">Print catalog</a>',
    'id="csv" data-filter-version="{filter_version}"', 'id="csv-scope"',
    'id="csv-raw" autocomplete="off"', 'aria-describedby="csv-scope" id="csv-download"',
    'id="csv-result" aria-live="polite" tabindex="-1"');
  assert.match(output, /Never open raw CSV in a spreadsheet/);
});
