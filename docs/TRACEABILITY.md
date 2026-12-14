# Requirement traceability
In progress means partial coverage, not phase sign-off. Rust foundation #2: [PR #22](https://github.com/sandmhan/caskhead/pull/22), [CI](https://github.com/sandmhan/caskhead/actions/runs/49202614705). Storage: [PR #23](https://github.com/sandmhan/caskhead/pull/23), [CI](https://github.com/sandmhan/caskhead/actions/runs/49205718117), [storage tests](../tests/storage.rs).

Packaging [#4](https://github.com/sandmhan/caskhead/issues/4) (N01, N02, N05):

- Nix [PR #24](https://github.com/sandmhan/caskhead/pull/24), `ab2038fb4c209b14a45bbd5d85a7f9c6c084056d`: [CI](https://github.com/sandmhan/caskhead/actions/runs/49207921711) passed `nix build` and `nix run --offline . -- serve --help` on Ubuntu and macOS, plus Linux `nix flake check` with only loopback. [Build provenance](development/CI_CD.md#nix-package-and-provenance).
- Compose [PR #25](https://github.com/sandmhan/caskhead/pull/25), `35858fdca995cb78e9a1911068331c88cfc2868a`: [Ubuntu 24.04 CI](https://github.com/sandmhan/caskhead/actions/runs/49209078559/job/151387428767) passed `bash tests/compose-smoke.sh` from the committed tree. The image served health on the loopback publication, rejected an untrusted Host, preserved a synthetic row across container recreation, then passed internal health, shutdown and SQLite checks with networking disabled. [Build provenance](development/CI_CD.md#compose-package-and-provenance).

| ID | Phase(s) | Test/evidence | Status |
|---|---|---|---|
| F01 | 01 | Pending | Planned |
| F02 | 01 | Pending | Planned |
| F03 | 01 | Pending | Planned |
| F04 | 01 | Pending | Planned |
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
| N03 | 02, 06 | Pending | Planned |
| N04 | 06 | Pending | Planned |
| N05 | 00, 06 | #4 locked [flake](../flake.nix), development shell, four-system evaluation, digest-pinned [Dockerfile](../Dockerfile), `bridge_command_requires_container_build`. #2 locked Cargo gates; `loopback_health_is_minimal_and_read_only` and binary startup smoke. #3 [unit rollback](../src/storage.rs) `migration_failure_rolls_back_all_ddl`, `rejects_incompatible_v1_before_upgrade`, `rejects_incompatible_v2_before_serving`, `rejects_partially_applied_migration_before_snapshot`, `foreign_key_check_rejects_orphans_in_matching_schema`, `rejects_existing_foreign_key_violations`, `recovers_interrupted_upgrade_before_migrating`, `leaves_newer_hot_journal_untouched`, `rejects_newer_schema_without_checkpointing_wal`, `rejects_newer_and_unrelated_databases_without_modification`, `serve_migrates_before_listening_and_refuses_downgrade`. | In progress |
| N06 | 06 | Pending | Planned |
| N07 | 00, 06 | #2 `data_directory_precedence`, `no_silent_fallback`, `global_directory_before_or_after_serve`, `invalid_data_directory_fails_before_startup`. #3 `refuses_orphaned_sidecars_without_touching_files`, `pool_enforces_foreign_keys_and_survives_restart`, `upgrade_preserves_wal_data_and_recoverable_snapshot`, `private_files_and_no_database_symlinks` (Unix). Independent backup pending. | In progress |

## Decoder experiment

N01, N05 — [#5](https://github.com/sandmhan/caskhead/issues/5), [PR #27](https://github.com/sandmhan/caskhead/pull/27), reviewed commit `4a401f35d56af6d6c50e9fafcbf39d12476e2592`.

- On Linux x86_64 without networking, [offline_retail_codes](../tests/decoder.rs) and the ZXing-C++ probe each matched 21 rotated UPC-A/E and EAN-8/13 samples and rejected 12 invalid checksums. Only rxing preserved the original digits for all positives. See [synthetic asset origins](../fixtures/README.md) and [ADR 0004](architecture/decisions/0004-retail-decoder.md) for commands, licenses and the dev-only decision.
- `nix build --no-update-lock-file -L .` with Rust package tests passed on [Ubuntu](https://github.com/sandmhan/caskhead/actions/runs/49214130532/job/151400944531) and [macOS](https://github.com/sandmhan/caskhead/actions/runs/49214130532/job/151400944522). [Ubuntu Compose](https://github.com/sandmhan/caskhead/actions/runs/49214130532/job/151403673667) passed `bash tests/compose-smoke.sh`, including the [Docker decoder-test stage](../Dockerfile) running the locked release test with `--network=none`.

Other architectures, Docker Desktop and real Android/iOS captures remain unverified. The prototype is not in the runtime and does not establish F06 or the N06 time bound.
