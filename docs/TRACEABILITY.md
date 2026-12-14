# Requirement traceability
In progress means partial coverage, not phase sign-off. Rust foundation #2: [PR #22](https://github.com/sandmhan/caskhead/pull/22), [CI](https://github.com/sandmhan/caskhead/actions/runs/49202614705). Storage: [PR #23](https://github.com/sandmhan/caskhead/pull/23), [CI](https://github.com/sandmhan/caskhead/actions/runs/49205718117), [storage tests](../tests/storage.rs).

Packaging [#4](https://github.com/sandmhan/caskhead/issues/4) (N01, N02, N05):

- Nix [PR #24](https://github.com/sandmhan/caskhead/pull/24), `ab2038fb4c209b14a45bbd5d85a7f9c6c084056d`: [CI](https://github.com/sandmhan/caskhead/actions/runs/49207921711) passed `nix build` and `nix run --offline . -- serve --help` on Ubuntu and macOS, plus Linux `nix flake check` with only loopback. [Build provenance](development/CI_CD.md#nix-package-and-provenance).
- Compose [PR #25](https://github.com/sandmhan/caskhead/pull/25), `35858fdca995cb78e9a1911068331c88cfc2868a`: [Ubuntu 24.04 CI](https://github.com/sandmhan/caskhead/actions/runs/49209078559/job/151387428767) passed `bash tests/compose-smoke.sh` from the committed tree. The image served health on the loopback publication, rejected an untrusted Host, preserved a synthetic row across container recreation, then passed internal health, shutdown and SQLite checks with networking disabled. [Build provenance](development/CI_CD.md#compose-package-and-provenance).

Inventory [#6](https://github.com/sandmhan/caskhead/issues/6) (F01, F04): [PR #29](https://github.com/sandmhan/caskhead/pull/29), `f9b53bb83c5096a59eab3d3bc4ed0bbefd8900e2`. [CI](https://github.com/sandmhan/caskhead/actions/runs/49217267603) passed all six jobs, including `cargo test --locked`, Ubuntu and macOS Nix builds and Ubuntu Compose smoke. The tests below cover shared releases, separate purchase histories, conflicting edits and restart at the library boundary, not browser or CLI entry.

| ID | Phase(s) | Test/evidence | Status |
|---|---|---|---|
| F01 | 01 | [#6](https://github.com/sandmhan/caskhead/issues/6), [branch CI](https://github.com/sandmhan/caskhead/actions/workflows/integrate.yml?query=branch%3Afeature%2F6-bottle-contents): [SQLite tests](../tests/inventory.rs) `separate_bottles_retain_history_and_price_across_restart`, `invalid_edits_leave_no_history`; [upgrade](../tests/storage.rs) `inventory_upgrade_preserves_origin_and_v2_rollback_point`. [Release application tests](../tests/catalog.rs) `catalog_survives_edits_archive_and_restart`, `competing_catalog_changes_never_overwrite`, `rejects_invalid_metadata_without_changing_revision`. [Bottle operations](../tests/bottles.rs) `duplicate_is_a_new_sealed_bottle_not_a_copy_of_history`, `concurrent_pours_only_debit_once`, `rejected_changes_leave_bottle_untouched`, `revision_lookup_isolates_purchases_across_restart`. [History contract](architecture/decisions/0005-bottle-history.md). Web and CLI pending. | In progress |
| F02 | 01 | [#7](https://github.com/sandmhan/caskhead/issues/7), [PR #30](https://github.com/sandmhan/caskhead/pull/30), `0c46793b525db3b1a972c66aad31643bd337de9c`. [CI](https://github.com/sandmhan/caskhead/actions/runs/49218988124) passed all six jobs, including `cargo test --locked`, Ubuntu and macOS Nix builds and Ubuntu Compose smoke: [collection tests](../tests/collection.rs) `combine_filters_clear_and_include_archived_after_restart`, `deterministic_pages_and_missing_dates_last`, `reject_unbounded_or_malformed_queries`. Library only; accessible collection UI pending. | In progress |
| F03 | 01 | [#7](https://github.com/sandmhan/caskhead/issues/7), [PR #31](https://github.com/sandmhan/caskhead/pull/31), `e5c9632033ed4fef93ff1e7ea9d623dc420ad7e6`. [CI](https://github.com/sandmhan/caskhead/actions/runs/49220913458) passed all six jobs, including `cargo test --locked`, Ubuntu and macOS Nix builds and Ubuntu Compose smoke: [bottle tests](../tests/bottles.rs) `reject_invalid_metadata_without_truncation`, `metadata_stays_with_its_bottle_and_revision`, `metadata_failure_rolls_back_bottle_and_history`; [F02 collection](../tests/collection.rs) `tag_filter_uses_current_set_before_paging`; [upgrade](../tests/storage.rs) `metadata_upgrade_preserves_inventory_and_v3_rollback_point`. [Metadata contract](architecture/decisions/0006-bottle-metadata.md). [Photo validation](#photo-validation) and [persistence](#photo-persistence). Browser uploads, UI and export pending. | In progress |
| F04 | 01 | [#6](https://github.com/sandmhan/caskhead/issues/6), [branch CI](https://github.com/sandmhan/caskhead/actions/workflows/integrate.yml?query=branch%3Afeature%2F6-bottle-contents): [domain](../src/domain.rs) `validates_volume_for_each_status`, `opening_and_pouring_are_one_way`, `correction_is_explicit_and_atomic`. [Acquisition](../src/domain/acquisition.rs) `purchase_dates_are_real_calendar_days`, `price_is_nonnegative_in_a_recognized_currency`, `shelf_is_bounded_in_bytes`. [SQLite constraints and restart](../tests/inventory.rs) and [bottle operations](../tests/bottles.rs). Web and CLI pending. | In progress |
| F05 | 02 | Pending | Planned |
| F06 | 02 | [Phase 00 experiment](#decoder-experiment) only; capture, lookup and manual fallback pending. | Planned |
| F07 | 02 | Pending | Planned |
| F08 | 03 | Pending | Planned |
| F09 | 03 | Pending | Planned |
| F10 | 03 | Pending | Planned |
| F11 | 04 | Pending | Planned |
| F12 | 04 | Pending | Planned |
| F13 | 04 | Pending | Planned |
| F14 | 01, 05 | Pending | Planned |
| F15 | 05 | Pending | Planned |
| F16 | 01, 05 | Pending | Planned |
| F17 | 05 | Pending | Planned |
| F18 | 04 | Pending | Planned |
| N01 | 00, 06 | #4 `nix flake check` [package smoke](../tests/package-smoke.sh) in a loopback-only Linux sandbox; [Compose smoke](../tests/compose-smoke.sh) requires image health with `--network none`. Browser assets pending. | In progress |
| N02 | 00, 06 | #4 Linux x86_64 `nix build`, `nix run --offline . -- serve`, packaged restart with synthetic SQLite row and integrity check. Linux and macOS hosted Nix builds passed. Compose CI passed on Linux with a persistent bind mount. Docker Desktop and full platform qualification pending. | In progress |
| N03 | 02, 06 | [Photo validation](#photo-validation) at library boundary only. [#7](https://github.com/sandmhan/caskhead/issues/7) [native owner](architecture/decisions/0011-desktop-owner.md): [loopback](../tests/owner.rs) `rejects_cross_origin_rebinding_replay_and_oversize`, `logout_requires_current_cookie_origin_and_csrf`; [deadlines](../src/web/owner.rs) `sign_in_deadlines_are_exclusive`. Inventory access, authenticated upload, LAN, phone pairing and revocation checks pending. | In progress |
| N04 | 06 | Pending | Planned |
| N05 | 00, 06 | #4 locked [flake](../flake.nix), development shell, four-system evaluation, digest-pinned [Dockerfile](../Dockerfile), `bridge_command_requires_container_build`. #2 locked Cargo gates; `loopback_health_is_minimal_and_read_only` and binary startup smoke. #3 [unit rollback](../src/storage.rs) `migration_failure_rolls_back_all_ddl`, `rejects_incompatible_v1_before_upgrade`, `rejects_incompatible_v2_before_serving`, `rejects_partially_applied_migration_before_snapshot`, `foreign_key_check_rejects_orphans_in_matching_schema`, `rejects_existing_foreign_key_violations`, `recovers_interrupted_upgrade_before_migrating`, `leaves_newer_hot_journal_untouched`, `rejects_newer_schema_without_checkpointing_wal`, `rejects_newer_and_unrelated_databases_without_modification`, `serve_migrates_before_listening_and_refuses_downgrade`. | In progress |
| N06 | 06 | Pending | Planned |
| N07 | 00, 06 | #2 `data_directory_precedence`, `no_silent_fallback`, `global_directory_before_or_after_serve`, `invalid_data_directory_fails_before_startup`. #3 `refuses_orphaned_sidecars_without_touching_files`, `pool_enforces_foreign_keys_and_survives_restart`, `upgrade_preserves_wal_data_and_recoverable_snapshot`, `private_files_and_no_database_symlinks` (Unix). Independent backup pending. | In progress |

## Photo validation

F03, N03 — [#7](https://github.com/sandmhan/caskhead/issues/7), [PR #32](https://github.com/sandmhan/caskhead/pull/32), `35dff38fd4125ebb8eac9885730d3baa3f940ce4`. [CI](https://github.com/sandmhan/caskhead/actions/runs/49222550983) passed all six jobs, including `cargo test --locked`, Ubuntu and macOS Nix builds and Ubuntu Compose smoke: [PNG tests](../tests/photos.rs) `reencodes_only_pixels`, `roundtrips_multiple_chunks_and_rejects_animation`, `rejects_malformed_or_disguised_files`, `rejects_size_before_decoding_pixels`; [worker limits](../src/media.rs) `busy_worker_does_not_queue_more_input`, `enforces_deadline_and_output_cap`. [ADR 0007](architecture/decisions/0007-photo-validation.md) describes remaining upload and storage controls.

## Photo persistence

F03, N03 — [#7](https://github.com/sandmhan/caskhead/issues/7), [branch CI](https://github.com/sandmhan/caskhead/actions/workflows/integrate.yml?query=branch%3Afeature%2F7-photo-storage). `cargo test --locked --test bottles photo` covers [synthetic replacements and failure cases](../tests/bottles.rs): `private_photos_follow_revisions_across_restart`, `competing_photos_publish_only_the_winning_file`, `photo_failure_leaves_no_history_or_files`. [Upgrade](../tests/storage.rs) `photo_upgrade_preserves_tags_and_v4_rollback_point`. [ADR 0008](architecture/decisions/0008-bottle-photos.md) describes commit ordering and limits. No F16 backup evidence yet.

## Decoder experiment

N01, N05 — [#5](https://github.com/sandmhan/caskhead/issues/5), [PR #27](https://github.com/sandmhan/caskhead/pull/27), reviewed commit `4a401f35d56af6d6c50e9fafcbf39d12476e2592`.

- On Linux x86_64 without networking, [offline_retail_codes](../tests/decoder.rs) and the ZXing-C++ probe each matched 21 rotated UPC-A/E and EAN-8/13 samples and rejected 12 invalid checksums. Only rxing preserved the original digits for all positives. See [synthetic asset origins](../fixtures/README.md) and [ADR 0004](architecture/decisions/0004-retail-decoder.md) for commands, licenses and the dev-only decision.
- `nix build --no-update-lock-file -L .` with Rust package tests passed on [Ubuntu](https://github.com/sandmhan/caskhead/actions/runs/49214130532/job/151400944531) and [macOS](https://github.com/sandmhan/caskhead/actions/runs/49214130532/job/151400944522). [Ubuntu Compose](https://github.com/sandmhan/caskhead/actions/runs/49214130532/job/151403673667) passed `bash tests/compose-smoke.sh`, including the [Docker decoder-test stage](../Dockerfile) running the locked release test with `--network=none`.

Other architectures, Docker Desktop and real Android/iOS captures remain unverified. The prototype is not in the runtime and does not establish F06 or the N06 time bound.
