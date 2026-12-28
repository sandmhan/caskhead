# G8 · Can you keep your place and recover your work?

**Historical G8 review record.** The commands and observations below apply to the pre-promotion candidate and its opt-in renderer. For the current build and same-version fallback, use [the owner UI guide](../../user/OWNER_UI.md). This record does not establish current platform or release qualification.

**Personal visual decision requested from @sandmhan on the full G8 PR head and its inline gallery.** Compare [G7](../g7/README.md) at `9ec9fe55ebd97fc81d243b77474419f6cc80fcab`. Is the first-tab shortcut visible, can you tell what Escape will keep, and are an unapplied search, validation error and uncertain save distinguishable at narrow widths and in both themes? Review the anonymous display separately from the host. A different head or gallery requires another decision. This is not retirement or release approval.

[PR #322](https://github.com/sandmhan/caskhead/pull/322#issuecomment-8106952371) carried personal approval of G7's 23 captures; no change request. [G6](https://github.com/sandmhan/caskhead/pull/321#issuecomment-8105036929) and [G5](https://github.com/sandmhan/caskhead/pull/319#issuecomment-8102546919) were approvals only. [G4's USD request](https://github.com/sandmhan/caskhead/pull/316#issuecomment-8101186287) was resolved in `5aa9f7d9`; rechecked the initial currency, blank price and zero, not reimplemented. No outstanding earlier product request identified.

## Keyboard and recovery card

- On Collection, Overview, Collector tools or Transfers, press **Tab**, then **Enter** on **Skip to content**. Tab or Shift+Tab through the main controls. The jump focuses the landmark without adding a history entry. Use the page controls to move through results, not browser history.
- Enter criteria, expand **Filters & sort** for more, then **Apply**. Unapplied edits are not the displayed list. Choose Shelf, Cards or Table. **Focus** previews a purchase; activate its name to open it. **Back to results** returns to that purchase. If another tab changed the filters, compare the current results with your edits before applying again.
- **Add bottle** → name and capacity → **Review**. A blank price is unknown, zero is free. **Escape** from bottle review goes back to edit. On a changed form, the discard question starts on **Keep editing**. Escape there keeps the draft. **Discard** is explicit. For a tasting choose the purchase, **Add tasting**, enter the date, leave unrated or enter 0–10, then review. Use **Back to edit** to correct a review. Save only once.
- Do not close the window to dismiss a dialog. Drafts live in the document. During submission, wait. After a lost response, retain the identifiers, read the current record or history and reconcile before any new submission. A newer revision alone does not prove your write. A stale shared edit requires checking the affected purchases again.
- Linux private window: Ctrl++ / Ctrl+− changes zoom in 25-point steps, Ctrl+0 resets. Browser controls depend on the browser. Appearance and Christmas mode are independent. On a shared device, sign out of the owner service; separately revoke phone access. Closing a private window is not phone revocation. Use only trusted private networking for the optional plaintext phone service.

## What was exercised

[AC definitions](../REQUIREMENTS.md) are the acceptance criteria, not a list of passes. Below: **browser** = authenticated Linux loopback service in isolated networking; **phone** = the distinct paired listener in that namespace, not a handset; **native** = Linux private window under Xvfb; **contract** = automated tests, not a user walkthrough. Candidate renderer enabled explicitly, default renderer retained. Same synthetic inputs, sequential writers. No real collection data. The PR head identifies this qualification record, not a signed package.

| AC | Comparison and observation | Limit or next check |
|---|---|---|
| 01 | Compare the [five approved plates](../README.md) to Collection, detail, tasting, Overview and narrow captures. Existing typography, photo wells and hierarchy retained; shortcut appears on focus. | G8 personal review pending. |
| 02 | Browser: 26 `Test %_` purchases, Rye/East/review, sealed, include archived, remaining sort. Same references across three layouts and both pages; detail return, missing ID and two-tab draft conflict. | Confirm keyboard order with readers. |
| 03 | Browser: new release, Save and add next, reuse with different terms, shared edit, purchase-only changes, stale count and retirement/restore independent of archive. | Check the complete sequence on native Mac. |
| 04 | Browser: zero USD vs blank, large minor units, contents and typed metadata. Contract: invalid combinations and stale writes rejected. | No claim of localized currency entry. |
| 05 | Browser: missing, busy/retry and verified previews, replacement and restart. Contract: malformed media, revision checks, photo upload replay and backup. | Repeat interrupted replacement on hardware. |
| 06 | Phone: acknowledge plaintext risk, pair, choose package, save once. Revoke at next review; access denied, draft removed, owner shows 15 active. Contract: replay, expiry, cross-port and mode checks. | Real LAN devices outstanding. |
| 07 | Browser mapping and phone UPC-A `036000291452`, no automatic selection. Contract: stale replacement, malformed input, multiple matches, manual fallback and conditional OCR. | Camera permission and live OCR on handsets outstanding. |
| 08 | Browser: same-day unrated and 0.0, 10.1 rejected, tags, long notes, older history and archive race. Compared saved IDs after fallback. | Reader announcement of errors still needed. |
| 09 | Browser: paged wishes, both targets, conversion, stale state, linked purchase and restart. Manual links not rendered as remote embeds. | Repeat with device navigation. |
| 10 | Browser: 14 active (7 sealed, 6 opened, 1 finished), unchanged tables after restrictive filtering and in original dashboard; invalid snapshot withheld. Contract: low-volume/rating boundaries. | Check table navigation with readers. |
| 11 | Browser: draw, score, reopen order, reveal; numbered sheet response/DOM and Chromium accessibility comparison, no owner controls. Contract: results gate and scoring lock. | Inspect with a human reader; see privacy note below. |
| 12 | Browser: 20 mL debit, 10 mL withdrawal, 10 mL after restart. Contract: proportional accounting, concurrency, capacity and replay. | Not a physical pouring trial. |
| 13 | Browser: keep draft, two slots, link and reopen. Contract: duplicate assignment, replacement, archive/restore and clear. | Native device walkthrough pending. |
| 14 | Browser: page two CSV and print cover all 26 in order. Contract: formula protection, stale scope and output limits. | Printer and Mac preview unverified. |
| 15 | Browser: explicit raw download, consent resets, preview, skip all 14, zero inserts. Contract: changed bytes, duplicates, invalid records and atomic confirmation. | Not a worst-case CSV latency claim. |
| 16 | CLI: serve, list/search/stats/wishes compared with legacy, add and private flight draw, JSON export/import equality. ZIP preview and restore to fresh directory; compare JSON and 14 PNG hashes. Truncated ZIP rejected (exit 2), source unchanged. Contract: upgrade only on explicit open. | Cross-host restore still needed. |
| 17 | Embedded bundle check and disconnected launch below. No new runtime dependencies or shipped images. | Full OCI and Darwin builds outstanding. |
| 18 | Negative Host, Origin, query, CSRF, session, upload and cross-port tests; private history and redaction checks below. | Repeat real persisted-history restore and disconnect with platform tools. |
| 19 | Chromium: keyboard add/filter/detail/tasting, repeated Escape, invalid rating focus, emulated touch, forced colors and reduced motion. WebKit: 320/390 px, RTL stress, light/night. | No WCAG certification, human speech output, physical touch or full keyboard conflict walkthrough. |
| 20 | Timings below. Results do not require every photo. | Not a cold-cache, photo-heavy or reference-device benchmark. |
| 21 | Browser: dropped reply after create, one POST, read-back, no automatic replay. Archive and verify revision/photo after fallback; compare journal IDs, links and ledger on restart. | Do not infer safe power-loss behavior from a response drop. |
| 22 | System/Paper/Night, separate Christmas switch, storage denial contracts. Linux private zoom/reset and file dialog; browser downloads and sign-out. | Mac preview and device settings outstanding. |

## Repeat the checks

Use a disposable private profile, a new synthetic directory and loopback only. Build with Node 24.20.0 on PATH; use `cargo build --locked --features owner-ui` and `CASKHEAD_UI=candidate target/debug/caskhead serve --owner --port 0 --data-dir PATH`. Never put a sign-in value in a URL or bug report. The local browser trial used the [demo](../../../fixtures/demo) with synthetic variants described above. For the two-listener checks the only interface was loopback, with a private address added inside the disposable network namespace. Do not expose the service to repeat this test.

```sh
cargo fmt --check
cargo test --locked --features owner-ui
cargo test --locked --test owner --test mobile_pair
CASKHEAD_UI=candidate cargo test --locked --features owner-ui,ocr --test mobile_pair --test phone_ocr
cargo clippy --locked --features owner-ui,ocr --all-targets -- -D warnings
node --test --test-concurrency=2 tests/*.test.cjs
(cd frontend && npm ci --offline --ignore-scripts && node_modules/.bin/tsc --ignoreConfig --strict --noUncheckedIndexedAccess --exactOptionalPropertyTypes --noEmit --target es2022 --skipLibCheck owner/*.ts && node --test owner/*.test.mjs)
```

Build the candidate again after switching Cargo features. The standalone [browser regression](../../../tests/owner-keyboard.cjs) expects Node 24, `playwright-core` 1.66.1 resolvable via `NODE_PATH` (test-only, outside the application) and `CHROMIUM` pointing at a compatible executable. Run `node tests/owner-keyboard.cjs target/debug/caskhead` in an isolated environment. Chromium 158 reproduced a **non-cancelable second close request** on Escape after returning from review. Check that the nested question stays visible, Escape keeps the draft and only explicit discard loses it. Also check that repeated Escape cannot dismiss a pending submission or its unresolved receipt, and the warning not to resubmit remains intact. The test holds and aborts one request **before** the server; the separate WebKit trial discarded a successful reply **after** commit.

### Accessibility and privacy observations

- WebKitGTK 2.54.3 in private automation and the Linux helper, plus isolated Chromium 158.0.8127.0. Tab/Enter reached main without leaving a fragment entry behind. The browser drill used keyboard navigation through the purchase, search, detail and tasting paths, including 10.1 → 0.0. Chromium touch emulation at 320 CSS px opened a table result, returned and saved from a narrow review. Text input in this touch trial was automated. Ctrl+= four times in the private window kept the `star` search draft visible at 200%; Ctrl+0 restored it.
- Axe-core 4.14.1, isolated test process only, reported no violations for the WCAG 2.0/2.1/2.2 A/AA rule tags on the tested Collection, three destinations (including Overview), new bottle and tasting views. This is not a full-site audit. Repeat [the human procedure](../../design/ACCESSIBILITY.md) for focus order, announcements, contrast, high zoom, real touch and screen readers before considering retirement.
- Inspected the **names and roles** of the Chromium sheet accessibility tree before and after reveal: identical numbered content, no assignments, owner navigation or host controls. This does not mean the URL is anonymous: the host-operated sheet has a flight route. Keep browser chrome, credentials and the host window private. Chromium Back after sign-out showed sign-in required, not private records. No outside origin in the monitored Chromium page requests. Storage/history-state spot check found no synthetic purchase name. No assertion about OS caches, crash reports or every BFCache path.
- Filtered to two purchases, downloaded the full ZIP, verified with CLI preview and restored to a separate new directory: 14 active purchases and 14 PNGs. The separate CLI-only drill also compared exact logical JSON and photo hashes with the legacy binary. Browser downloads are private, unencrypted data; keep them outside the collection. Do not use CSV as a backup.
- Dependency review: no changes to locks, runtime dependencies, schema, CSP or listeners. `cargo audit` 0.22.2 against RustSec `3efcfee55` scanned 211 dependencies: no vulnerability reported, one **unmaintained** warning RUSTSEC-2026-0543 for chrono 0.4.46 via dev-only rxing 0.9.4. Track the decoder-test dependency in maintenance before release, not a redesign lock update. `npm audit` in `frontend` reported zero. No npm package enters the owner bundle. Compare `node frontend/owner/build.mjs OUT` from the full source and only the `.dockerignore`-allowed inputs; both outputs must equal the [manifest](../../../frontend/owner/manifest.json) and embedded candidate bytes. No review PNGs in application history. No shipped LFS image in this change.

### Timings, not a release benchmark

Linux 6.18.53 NixOS VM, four AMD Ryzen 5 3600 virtual CPUs, 5.75 GiB RAM, debug builds with symbols disabled, local warm reads, no simultaneous build. Measured on the `e26e3e6c` renderer before the history-only skip fix; the scan fixture run used the same unchanged Rust scan code. [10,000 purchases](../../../tests/owner/scale_fixture.rs), 1,000 Cedar matches, no photos. Alternate list and Cedar, nearest rank. Earlier G3 visible p95 was 62/53 ms; this is not a controlled regression comparison.

| Path | List | Search |
|---|---:|---:|
| Original loopback HTTP, five warmup pairs then 100 each | 47.5 ms | 32.8 ms |
| Candidate WebKit projection resource, one warmup pair then 20 each | 44 ms | 29 ms |
| Candidate Apply to 25 results plus next animation frame, same sample | 64 ms | 50 ms |
| Encoded projection | 8,087 B | 8,138 B |

The first row uses `CASKHEAD_MEASURE_COLLECTION=1 cargo test --locked --features owner-ui --test owner scale_timing::list_and_search_ten_thousand_purchases -- --exact --nocapture --test-threads=1` with the switch unset. HTTP includes transport; it is not isolated SQL time. Resource Timing and animation frames are not proof of physical paint. GNU time maximum RSS 95,796 KiB (largest process, not aggregate). Separate demo navigation: first 87,473-byte PNG response ended at 76 ms. Five timed executions after one warmup of `phone_png::paired_png_contract_and_protections` took at most 167 ms each including process startup, pairing and multiple synthetic scans. The [five-second budget](../../../src/media/scan.rs) covers queue time; timeout does not preempt synchronous work or release its slot. Repeat [release-profile measurements](../../development/TESTING_STRATEGY.md) on reference hardware.

## Rollback and remaining gates

Retain the default build separately (`cargo build --locked` without `owner-ui`); use G7 `9ec9fe55ebd97fc81d243b77474419f6cc80fcab` as the approved comparison. Stop submissions, keep any recovery IDs, check the outcome and close dirty forms deliberately. Stop the writer and wait for exit. Relaunch against **the same directory** with `CASKHEAD_UI` unset or the retained compatible legacy binary. Check saved IDs, purchase and release revisions, archive state, notes, conversions, photos and ledger before resuming. The VM drill used a separate feature-off executable built from this stack, not a live renderer swap. The full candidate SHA and fresh gallery belong together in the PR. Do not replay, downgrade, replace the database or automatically restore a backup. Stop if results disagree.

This VM lacks a managed OCI trust policy, macOS WKWebView, physical Android/iOS devices and human assistive-technology evidence. Docker input parity is **not** an OCI image run. Recheck those platforms, disconnected installation, installer provenance, live camera/OCR and reader workflows on suitable hosts. Keep both renderers and all guarded documents. G9 retirement, merge and promotion are separate decisions.
