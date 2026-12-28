# Delivery sequence · reversible until retirement

**Historical redesign delivery plan.** This sequence is not an execution queue or current status report. See [the default owner UI](../user/OWNER_UI.md) for the promoted interface. Each milestone has its own review gate. Use the [acceptance ledger](REQUIREMENTS.md) for AC IDs and [review request](REVIEW.md) for each visual decision. Phases are redesign milestones, not changes to the [product roadmap](../ROADMAP.md). The plan itself does not award acceptance.

Each phase follows the preceding one. Require personal exact-head approval of each linked visual set before dependent work or merge. For subsequent phases use G1–G9 respectively. Keep incremental `ui/*` redesign PRs on `ui/redesign` or an unmerged PR branch in a stack rooted there, never `develop` or `main`. No `review-push`, feature/bugfix autopush or auto-integration. A new head requires renewed review. Separate owner authorization is required to start implementation, retire the old UI and finally promote; none follows automatically from a gate.

## 0 · Decide the visual direction on this PR

**Deliver:** dossier and one complete set of Collection, Details, Overview, Mobile and Tasting PNGs linked in the [index](README.md). Assemble the independently supplied plates and text on the same candidate. Check filenames, rendering at actual size, synthetic content, provenance, caption accuracy, IA, typography, photo treatment and narrow-screen scope. Discuss which aspects are illustrative versus supported.

**Exit:** AC-01 visual portion only. @sandmhan personally covers all five on this PR's exact full head via a clear personal PR comment (plain “approved” is sufficient) or GitHub Approve on that SHA where allowed. No owner self-review workaround through an agent. Missing or changed visuals, new head commits, partial approval or outstanding requested changes keep work blocked. **Risk/fallback:** attractive artwork can promise unsupported data. Annotate or redraw, relink and request a fresh G0; no product change to reverse.

## 1 · Design system and isolated prototype

**After G0 and explicit implementation authority:** prepare a scoped stack decision, pinned dependency/license inventory, token sheet and synthetic-only prototype without production cookies or storage. Demonstrate the rail, photo well, search, three layouts, details, tasting review, dialogs, narrow menu and loading/empty/error/conflict states. Include typography and control samples at both densities in both themes. Compare screen captures with the approved plates and document intentional differences.

**Exit:** AC-01, prototype portions of AC-19/22. Strict TS, interaction tests, keyboard walkthrough, contrast and reflow; show that representative primitives work without inline styles under the real policy. **Risk/fallback:** component defaults obscure the cellar or break focus. Substitute native controls, revise the token map or discard the isolated prototype; do not loosen CSP.

## 2 · API seam and embedded builds

**After G1:** baseline current behavior and timings. Specify guarded collection projection, capability flags, draft issuance, status/redirect handling and client decoding in paired contract fixtures. Add a dormant server-selected renderer in a candidate build; keep legacy default. Serve a real authenticated read and external manifest assets under existing owner policy. Prepare reproducible Nix, OCI and native packaging paths with Node only while building. No new listener, database schema or frontend login.

**Exit:** AC-17/18/21 foundation. Compare legacy and projected reads including expiry, malformed selectors, changed filters, signed-out HTML and deadline. Exercise exact WebKit startup, missing chunk, offline restart, dependency closure and bundle hash. **Risk/fallback:** blank window or security drift. Stop rollout; choose the legacy build at next launch and remove candidate routes from that build, not a client-side bypass.

## 3 · Read the collection

**After G2:** move search, applied filters, pagination and view switching together. Show bounded photo previews, distinct references, detail read and Back to results. Retain existing editor links/actions and versioned print/export paths until replacements pass. No fake client sort or all-collection fetch. Capture three layouts, same-release purchases, archived state, no matches, missing media and filter race.

**Exit:** AC-02, read portions of AC-03/05/14, AC-19/20 list baseline. Compare exact ID order across layouts and pages, rapid selection changes, two tabs, disabled clipboard and 10k list performance. **Risk/fallback:** scope mismatch or image contention. Disable new previews first if isolated; otherwise route complete Collection documents back to legacy, preserving server filters where the same session remains valid.

## 4 · Create, correct and protect media

**After G3:** migrate new and reused release entry, Save and add next, purchase, contents, metadata, shared release edits and retirement, archive/restore, mapping and optional native label review. Then enable photo view/replacement. Each vertical path gets validation, immutable review, confirmed write and uncertain-outcome read-back before the next replaces its old form.

**Exit:** AC-03–05, desktop AC-07, AC-18/21. Test large integers, zero/unknown price, invalid images, stale count, simultaneous edits, timeout after commit and restart persistence. **Risk/fallback:** duplicate purchase or wrong scope. Stop new submissions, reconcile outstanding IDs and photo revision, return that editor to the old document. Never undo committed purchases via database rollback.

## 5 · Tasting and wishlist

**After G4:** introduce purchase-specific tasting, tag editing, history cursor and timeline, then both wish target shapes, private details and one-time conversion. Capture unrated, long notes, archived read, converted and stale states. Reuse form review patterns, not a shared generic write endpoint.

**Exit:** AC-08/09/19/21 including same-day notes, stale conversion and dropped response. **Risk/fallback:** double conversion or lost context. Check saved links and note IDs, return journal and wishlist to their existing controls; do not issue a replacement draft to resolve uncertainty.

## 6 · Overview and insights

**After G5:** migrate the single dashboard snapshot, then layer editorial hierarchy, recent entries, cost groups, proof, type/distillery breakdowns, flavor and rating summaries, low-volume list and rated revisit suggestion. Include empty, mixed-currency, unknown and read-failed screens with numeric alternatives.

**Exit:** AC-10/19. Compare fixture totals and insight ordering to Rust results with and without filters; read charts without visual encoding. **Risk/fallback:** misleading aggregates or private data overfetch. Keep `/owner/dashboard` legacy rendering; never substitute page-local arithmetic or incomplete responses.

## 7 · Specialist tools, transfers, settings and phone

**After G6:** stage separate complete paths: flights and host-only reveal; infinity composition and ledger; sets and slots; print, CSV and ZIP; settings/session and seasonal mode; finally optional LAN pairing, phone scan/manual/OCR and reviewed save. Keep restricted documents separate. Show each mode's unavailable actions truthfully. Keep CLI-only recovery out of the UI.

**Exit:** AC-06/07/11–16/18/22. Exercise anonymous content inspection, transaction failures, transfer contention and cancelled saves, revocation mid-flow, no OCR and physical Android/iOS capture. Check Linux, browser and Mac preview differences. **Risk/fallback:** identity leak, partial transfer or privilege expansion. Withdraw the affected surface, revoke compromised access where appropriate, preserve original paired and owner routers separately; no substitute public route.

## 8 · Parity, accessibility and qualification

**After G7:** run every AC case on the exact integrated UI candidate and compare with baseline by role and platform. Include fresh start, upgrade, restart, safe shutdown, archive, transfer and recovery. Audit dependencies, advisories, private history, error redaction, external requests and artifact contents. Record actual 10k timings and bounded decode with hardware. Refresh guidance, keyboard map, accessibility record and known limitations for later review.

**Exit:** AC-01–22 evidence matrix, unresolved deltas and rollback rehearsal. Use existing locked Rust tests, rustfmt and Clippy with warnings denied, existing JS contract tests plus new type, component, browser and policy checks. Exercise keyboard only, screen readers, touch, zoom, forced colors, motion and both themes; native Linux and macOS WebKit, supported Nix and container hosts, offline installation paths and real phones. Follow [engineering standards](../development/ENGINEERING_STANDARDS.md), [testing strategy](../development/TESTING_STRATEGY.md) and [release checks](../development/RELEASE_PROCESS.md). CI does not replace device, installer or human evidence. **Risk/fallback:** parity hidden by happy-path captures. Keep both renderers and block retirement until gaps are resolved and gates satisfied.

## 9 · Retire only after approval

**After G8 and separate explicit owner authorization for retirement:** inventory references to legacy routes, scripts, styles, helper hooks and tests. Preserve shared guarded documents and public contracts; remove only superseded renderers with equivalent tested coverage. Keep the last known-good build, locked inputs and tested redeployment instructions. Document recovery before deleting any switch. Repeat parity, policy, disconnected packaging and rollback against the retirement candidate; review its visual set at G9 before merge.

**Risk/fallback:** stranded users or broken backward path. Stop the candidate, ensure the writer has exited, reopen the same synthetic data with the retained compatible binary and verify latest committed identities, histories and photos. No schema downgrade, overwrite, automatic restore or replay. If incompatible, block retirement and retain both builds. **Final promotion is a separate owner decision**, not a UI-stack merge, release or tag authorized here.

## Common evidence and rollback rule

Keep a synthetic baseline with empty, two purchases of one release, 26 filtered matches, archived and retired states, mixed currencies, large revisions, malformed inputs and a separate 10k fixture. For every cutover identify the old entry point, compare results on independent copies, and rehearse reversal after a successful write as well as an interrupted one. Never switch a live dirty form or run two writers for the comparison. Record candidate and fallback SHAs, what was actually exercised, role, platform, limits and residual risk. A visual mismatch returns to design; data loss, authorization bypass, unexplained duplicate writes or an unusable recovery path stop cutover.
