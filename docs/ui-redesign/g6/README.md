# G6 · Overview and insights

Draft `ui/g6` → `ui/g5` only. Please review **the exact application SHA in the inline gallery**. No ready conversion, merge or promotion. The synthetic PNGs live only in the separate review evidence history.

## Decisions for @sandmhan

- Is it clear that all 14 nonarchived bottles count, including finished bottles, even when Collection has no matches? Compare the wide night view with the private Linux window and narrow paper view.
- Can you identify the recommended purchase by its highest individual score, distinguish 32 and 75 mL from the excluded 76 mL, and return to the filtered collection using the full ID?
- Can you read each currency independently, tell unknown from zero and unrated, and read the category and flavor counts without relying on bars? Compare the empty and failed reads.

## Contract and feedback

G5 [#319](https://github.com/sandmhan/caskhead/pull/319#issuecomment-8102546919) received personal approval at `c035031a7df1e48816baba17f318b406090a9810`, no new request. G4 [#316](https://github.com/sandmhan/caskhead/pull/316#issuecomment-8101186287) requested USD by default. Already addressed by `5aa9f7d9` (`frontend/owner/editors.ts` and editor tests). A default for entry is **not** a reason to assume USD for unknown purchases or combine currencies. No earlier open owner requests found in the available checkpoints. No carryover assigned to G7.

With `owner-ui` and `CASKHEAD_UI=candidate`, Collection links to `GET /owner/ui/overview`. This is a full owner HTML navigation like `/owner/dashboard`, not the proposed additional JSON fetch. Both use the same authenticated handler, one `dashboard_snapshot` transaction and a session recheck after rendering. No secondary fetch, filter mutation, note bodies, photo reads, catalog destination or global tasting feed. The candidate reuses escaped Rust tables, exact cost formatting, collision-aware disclosures, history cleanup and the existing copy helper. A storage failure or deadline shows recovery instead of aggregates. The original dashboard remains available.

## Reproduction and limits

- `cargo test --locked --features owner-ui --test owner ui::candidate` exercises off/on routing, authentication, equality before/after a no-match filter, escaped names, unknown and zero values, 8.0 threshold, 75 vs 76 mL, denial during read, closed pool and timeout. `cargo test --locked --features owner-ui` also covers recent ordering, ties, archive exclusions, snapshot consistency and legacy rendering. `cargo fmt --check`; `cargo clippy --locked --features owner-ui,ocr --all-targets -- -D warnings`.
- `node --test tests/*.test.cjs`; in `frontend`, `npm ci --offline --ignore-scripts`, `node_modules/.bin/tsc --ignoreConfig --strict --noUncheckedIndexedAccess --exactOptionalPropertyTypes --noEmit --target es2022 --skipLibCheck owner/*.ts`, `for t in owner/*.test.mjs; do node "$t" || exit 1; done`. Compare isolated full and Docker-allowlisted `node owner/build.mjs <output>` to embedded assets; `git lfs fsck`. No shipped imagery changed.
- Linux WebKitGTK 2.54.3, loopback-only synthetic demo: set purchases 1/3/6 to 75/76/32 mL, omit final release type and strength, supply three synthetic distilleries. Check 7 sealed, 6 opened, 1 finished, Tideglass 9.1, mixed costs, unknowns and numerical tables. Apply a no-match search, compare all tables and counts, open an ID with Enter. Compare the original route and a G5 legacy restart on the same data. Separately start empty; malformed synthetic category tests recovery. Paper/night at 1440 and 390 CSS px, 320 RTL layout probe, private Linux desktop smoke. Narrow windows are not physical phones. No macOS, physical touch, full assistive technology, forced-colors, 200% zoom, OCI or Nix package qualification claimed; retain cross-platform checks for G8.

**Rollback:** open `/owner/dashboard` or relaunch with `CASKHEAD_UI=legacy` and the compatible helper on the same data. Check the original tables before continuing. No migration, data restore or write replay.
