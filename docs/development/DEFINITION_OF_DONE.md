# Definition of done

Desktop Alpha acceptance requires a first-time user to complete the [README-only first run](TESTING_STRATEGY.md#readme-only-first-run) on a clean synthetic Linux profile with Nix alone. Record observed persistence and independent recovery, not just working links. Missing evidence keeps this check open.

Requirement acceptance demonstrated; tests added and executed; lint/format pass; no regression or unapproved dependency; migrations tested with old fixture; accessibility/security reviewed for affected surfaces; docs and changelog updated; traceability records test names and CI/PR link; reviewer approves; no unresolved blocking issue. Phase exit additionally requires all listed IDs and predecessor gates. Release requires clean install, offline run, mobile real-device check, restore drill, platform matrix, dependency/license audit, version/tag consistency and owner approval. Report failures and skipped tests explicitly.
