# Acceptance evidence dashboard

## Overview

This dashboard reconciles the [normative requirements](PRODUCT_REQUIREMENTS.md) with evidence recorded for the develop snapshot `626aa58`. The F15 and F17 rows also include JSON CLI evidence from [PR #150](https://github.com/sandmhan/caskhead/pull/150), integrated at `57b86c9`. F16 and N07 include [library recovery](https://github.com/sandmhan/caskhead/pull/151) integrated at `f3543b5`. F16, F17 and N07 also include [CLI recovery](https://github.com/sandmhan/caskhead/pull/152) integrated at `7e716db`; F02 and F17 include [CLI browsing](https://github.com/sandmhan/caskhead/pull/153) integrated at `d32e766`. F01, F04 and F17 include [CLI entry](https://github.com/sandmhan/caskhead/pull/154) integrated at `c9ceed3`. F10 and F17 include local Linux statistics evidence through `058d7c1`. F09 and F17 include local Linux wishlist evidence from `9c4323f`. It is a navigation and prioritization aid, not a test report or a phase sign-off. [Traceability](TRACEABILITY.md) contains the test names, environments, PRs, CI runs and limitations behind each partial result. Roadmap issue state at this snapshot: [#1–6](https://github.com/sandmhan/caskhead/issues?q=is%3Aissue+is%3Aclosed) closed; [#7–20](https://github.com/sandmhan/caskhead/issues?q=is%3Aissue+is%3Aopen) open. A closed issue does not imply all related requirements or a phase are accepted.

| Measure | Snapshot |
|---|---:|
| Requirements with partial evidence | 25 / 25 |
| Roadmap issues closed | 6 / 20 |
| Roadmap issues still open | 14 / 20 |

## How to read the dashboard

Every row below is **partial / not formally accepted**: evidence exists for some behavior, but full requirement acceptance and applicable sequential gates are not established here. A linked test describes coverage; a recorded CI or device result in traceability is historical evidence for its stated revision and environment, not a fresh run at this snapshot. Synthetic, loopback and automated browser checks do not substitute for physical devices, human accessibility review or cross-platform qualification. Missing evidence is not a failure claim, but is not a pass either.

### Functional requirements

| ID and issue | Concrete evidence | Residual acceptance work |
|---|---|---|
| F01 — [#6](https://github.com/sandmhan/caskhead/issues/6), [#7](https://github.com/sandmhan/caskhead/issues/7) | [Inventory tests](../tests/inventory.rs); [desktop entry and edits](TRACEABILITY.md#desktop-bottle-entry); [CLI entry](TRACEABILITY.md#confirmed-cli-bottle-entry) | Complete remaining edits and demonstrate full CRUD, distinct histories and reversible archive through applicable interfaces. |
| F02 — [#7](https://github.com/sandmhan/caskhead/issues/7) | [Collection tests](../tests/collection.rs); [desktop smoke](TRACEABILITY.md#desktop-collection-smoke); [CLI list and search](TRACEABILITY.md#command-line-collection-browsing) | Complete end-to-end qualification, including human accessibility. |
| F03 — [#7](https://github.com/sandmhan/caskhead/issues/7) | [Photo upload](TRACEABILITY.md#native-photo-upload); [tags and fields](TRACEABILITY.md#desktop-tags-and-fields); [JSON round trips](TRACEABILITY.md#logical-json-round-trip-coverage) | Qualify complete photo and metadata workflows and export coverage; CSV excludes custom fields, logical JSON excludes photos. |
| F04 — [#6](https://github.com/sandmhan/caskhead/issues/6), [#7](https://github.com/sandmhan/caskhead/issues/7) | [Domain status rules](../src/domain.rs); [desktop contents](TRACEABILITY.md#desktop-contents-correction) and [purchase details](TRACEABILITY.md#desktop-purchase-details); [sealed CLI entry](TRACEABILITY.md#confirmed-cli-bottle-entry) | Complete interface-level qualification of acquisition and status changes. |
| F05 — [#9](https://github.com/sandmhan/caskhead/issues/9) | [Pairing tests](../tests/pairing.rs); [phone entry](TRACEABILITY.md#phone-entry) | Verify pairing, write and revocation on physical LAN devices; loopback is not device qualification. |
| F06 — [#10](https://github.com/sandmhan/caskhead/issues/10) | [Decoder tests](../tests/decoder.rs); [offline PNG scan](TRACEABILITY.md#offline-png-scan) | Exercise actual camera capture and known, unknown and ambiguous flows on physical phones. |
| F07 — [#10](https://github.com/sandmhan/caskhead/issues/10) | [OCR tests](../tests/ocr.rs); [phone label review](TRACEABILITY.md#phone-label-review) | Qualify physical capture, editable suggestions and manual fallback with OCR absent or unavailable. |
| F08 — [#11](https://github.com/sandmhan/caskhead/issues/11) | [Tasting persistence tests](../tests/tasting_journal.rs); [desktop tasting history](TRACEABILITY.md#desktop-tasting-history) | Complete journal acceptance and applicable phase-gate review. |
| F09 — [#11](https://github.com/sandmhan/caskhead/issues/11) | [Wishlist tests](../tests/wishlist.rs); [desktop conversion](TRACEABILITY.md#desktop-wish-conversion); [CLI wishlist paging](TRACEABILITY.md#command-line-wishlist-browsing) | Complete workflow acceptance remains pending. |
| F10 — [#12](https://github.com/sandmhan/caskhead/issues/12) | [Analytics snapshot](TRACEABILITY.md#library-analytics-snapshot); [desktop dashboard](TRACEABILITY.md#desktop-collection-dashboard); [CLI statistics and recovery comparison](TRACEABILITY.md#command-line-collection-statistics) | Verify all required summaries and missing-value behavior in the accepted workflow. |
| F11 — [#13](https://github.com/sandmhan/caskhead/issues/13) | [Flight reveal tests](../tests/flight_reveal.rs); [desktop scoring](TRACEABILITY.md#desktop-flight-scoring); [private CLI draw tests, run pending](TRACEABILITY.md#command-line-private-flight-draw) | Complete end-to-end blind privacy and phase acceptance; the private CLI output is not a participant response. |
| F12 — [#13](https://github.com/sandmhan/caskhead/issues/13) | [Ledger tests](../tests/infinity_ledger.rs); [desktop infinity bottles](TRACEABILITY.md#desktop-infinity-bottles) | Complete workflow and phase acceptance, including replay and withdrawals. |
| F13 — [#14](https://github.com/sandmhan/caskhead/issues/14) | [Set upgrade tests](../tests/set_upgrade.rs); [desktop sets](TRACEABILITY.md#desktop-collectible-sets) | Complete user workflow and phase qualification. |
| F14 — [#8](https://github.com/sandmhan/caskhead/issues/8), [#15](https://github.com/sandmhan/caskhead/issues/15) | [Desktop CSV import and filtered round trip](TRACEABILITY.md#desktop-csv-import); [CSV export tests](../tests/collection.rs) | Complete portability acceptance across supported environments; handle uncertain confirmation outcomes as documented. |
| F15 — [#15](https://github.com/sandmhan/caskhead/issues/15) | [Version 1 export](TRACEABILITY.md#private-logical-json-export); [library round trip](TRACEABILITY.md#logical-json-round-trip-coverage); [confirmed CLI import and recovery drills](TRACEABILITY.md#confirmed-cli-json-import) | Full portability acceptance pending; JSON deliberately excludes photos, so use ZIP for recovery. |
| F16 — [#8](https://github.com/sandmhan/caskhead/issues/8), [#16](https://github.com/sandmhan/caskhead/issues/16) | [Backup](TRACEABILITY.md#desktop-backup); [scratch restore](TRACEABILITY.md#scratch-restore); [restore tests](../tests/restore.rs); [new-directory recovery](TRACEABILITY.md#recovery-to-a-new-directory); [CLI interruption and disk-full retry](TRACEABILITY.md#confirmed-cli-recovery) | Live replacement, preservation during a failed switch and platform recovery drills remain pending. |
| F17 — [#17](https://github.com/sandmhan/caskhead/issues/17) | [CLI list and search](TRACEABILITY.md#command-line-collection-browsing), [CLI CSV export](TRACEABILITY.md#command-line-csv-export), [confirmed CSV import](TRACEABILITY.md#confirmed-cli-import), [JSON import](TRACEABILITY.md#confirmed-cli-json-import), [backup](TRACEABILITY.md#command-line-backup), [confirmed recovery](TRACEABILITY.md#confirmed-cli-recovery), [CLI add](TRACEABILITY.md#confirmed-cli-bottle-entry), [CLI stats](TRACEABILITY.md#command-line-collection-statistics), [CLI wishlist](TRACEABILITY.md#command-line-wishlist-browsing), [private CLI draw tests, run pending](TRACEABILITY.md#command-line-private-flight-draw) | Run the private flight CLI tests; finish JSON parity and live restore; check exit codes. |
| F18 — [#14](https://github.com/sandmhan/caskhead/issues/14) | [Printable catalog](TRACEABILITY.md#native-printable-catalog): filtered Linux PDF and private-field checks | Physical printer, cross-platform and human accessibility qualification are not established. |

### Nonfunctional requirements

| ID and issue | Concrete evidence | Residual acceptance work |
|---|---|---|
| N01 — [#4](https://github.com/sandmhan/caskhead/issues/4), [#18–20](https://github.com/sandmhan/caskhead/issues?q=is%3Aissue+is%3Aopen) | [Package smoke](../tests/package-smoke.sh); [Compose smoke](../tests/compose-smoke.sh) | Verify browser assets and no CDN/runtime requests in a network-disabled full workflow. |
| N02 — [#4](https://github.com/sandmhan/caskhead/issues/4), [#18–20](https://github.com/sandmhan/caskhead/issues?q=is%3Aissue+is%3Aopen) | [Recorded Nix and Compose CI](TRACEABILITY.md) | Fresh install, restart and persistence across the full supported platform matrix, including Docker Desktop, remain to qualify. |
| N03 — [#9](https://github.com/sandmhan/caskhead/issues/9), [#18–20](https://github.com/sandmhan/caskhead/issues?q=is%3Aissue+is%3Aopen) | [Owner security tests](../tests/owner.rs); [pairing tests](../tests/pairing.rs) | Complete physical LAN/device checks and release security review; loopback checks alone are insufficient. |
| N04 — [#7](https://github.com/sandmhan/caskhead/issues/7), [#18–20](https://github.com/sandmhan/caskhead/issues?q=is%3Aissue+is%3Aopen) | [Desktop smoke](TRACEABILITY.md#desktop-collection-smoke); [accessibility qualification procedure](design/ACCESSIBILITY.md#human-keyboard-and-screen-reader-qualification) | Run and record human keyboard and screen-reader qualification and address findings; automated checks are not WCAG sign-off. |
| N05 — [#2](https://github.com/sandmhan/caskhead/issues/2)–[#4](https://github.com/sandmhan/caskhead/issues/4), [#18–20](https://github.com/sandmhan/caskhead/issues?q=is%3Aissue+is%3Aopen) | [Engineering standards](development/ENGINEERING_STANDARDS.md); [migration tests](../tests/storage.rs); [CI provenance](development/CI_CD.md) | Confirm full locked regression, interfaces, migrations and release evidence on the final candidate. |
| N06 — [#18–20](https://github.com/sandmhan/caskhead/issues?q=is%3Aissue+is%3Aopen) | [Bounded PNG scan](TRACEABILITY.md#offline-png-scan) | Measure and report 10k-bottle list/search p95 under 500 ms and barcode decode within 5 s on documented reference hardware. No benchmark pass is recorded. |
| N07 — [#3](https://github.com/sandmhan/caskhead/issues/3), [#18–20](https://github.com/sandmhan/caskhead/issues?q=is%3Aissue+is%3Aopen) | [Storage tests](../tests/storage.rs); [scratch restore](TRACEABILITY.md#scratch-restore); [private independent copy](TRACEABILITY.md#recovery-to-a-new-directory); [CLI restart without the original](TRACEABILITY.md#confirmed-cli-recovery) | Verify independent recovery across supported platforms and data/secret hygiene for release. |

## Priorities and gates

1. **Unblock sequential gates:** reconcile foundation and inventory exit criteria with actual evidence, including offline browser assets and platform installation; finish open inventory work. The [roadmap](ROADMAP.md) permits independent work ahead, not skipping predecessor sign-off.
2. **Obtain external evidence:** execute the [physical phone runbook](development/PHONE_CAPTURE.md) separately on Android and iOS; record failures and not-run checks. Run the documented human keyboard and screen-reader qualification and supported-platform install/recovery drills. None is claimed by this dashboard.
3. **Close portability and release gaps:** finish required CLI parity and safe live restore; run failure-preservation and cross-platform drills. Measure N06 on documented hardware, then run final regression, security and license review and seek owner release approval. Keep [#15](https://github.com/sandmhan/caskhead/issues/15)–[#20](https://github.com/sandmhan/caskhead/issues/20) open until their own acceptance is demonstrated.

[Phase exit criteria](ROADMAP.md) are sequential; evidence for later implemented features does not itself close an earlier gate. [Definition of done](development/DEFINITION_OF_DONE.md) also requires review, tests, documentation and applicable security/accessibility evidence. Release additionally requires owner approval and the release artifacts; no release or phase approval is asserted here.

## References

- [Requirements and acceptance criteria](PRODUCT_REQUIREMENTS.md)
- [Detailed evidence and historical CI links](TRACEABILITY.md)
- [Roadmap and phase documents](ROADMAP.md)
- [Autonomous delivery and issue mapping](development/AGENT_WORKFLOW.md)
- [Phone qualification procedure](development/PHONE_CAPTURE.md)
- [Backup and restore guide](user/BACKUP_RESTORE.md)
