# Roadmap

[Acceptance dashboard](ACCEPTANCE.md) — evidence, outstanding work and qualification gaps for all 25 requirements.

The work packages below describe v1 scope and gates, not the current feature list. Current builds open the [redesigned owner UI](user/OWNER_UI.md) by default in the Nix desktop Alpha and authenticated browser paths. See [installation](user/INSTALLATION.md) for prerequisites and platform limits. The Alpha does not certify native release installers, physical phone capture, human accessibility or cross-platform recovery.

## Current delivery priority

1. Unblock the recipient on macOS with local rootless Podman Machine. The urgent launcher fix leads delivery; recipient workflow verification is still required.
2. Make the versioned prebuilt OCI browser application the primary portable distribution, with Docker Compose standard and rootless Podman first-class. Defer new features. The [container guide](user/CONTAINERS.md) covers source builds and temporary, commit-matched Linux CI archives for Docker Compose and rootless Podman. These are trial paths, not versioned releases or [portable acceptance](ACCEPTANCE.md#portable-oci-qualification). Nix remains the reproducible development and native path; graphical installers are additional and their release gates still apply.

## v1 work packages

Gate sign-off stays sequential. Independent implementation may proceed ahead of a blocked gate when its actual technical prerequisites are met. Record missing evidence and keep downstream sign-off pending. See [queue and execution rules](development/AGENT_WORKFLOW.md).

- [00_FOUNDATION](phases/00_FOUNDATION.md): Initialize Cargo, module skeleton, config, health endpoint, migrations harness, flake/lock, Docker/Compose, CI, test fixtures and asset provenance. Prototype decoder on target platforms; ADR selection.
- [01_INVENTORY](phases/01_INVENTORY.md): Implement catalog/bottle CRUD, tags/photos, filters, basic CSV export and consistent backup; desktop responsive UI.
- [02_MOBILE_SCANNING](phases/02_MOBILE_SCANNING.md): Owner session, LAN opt-in, PIN pairing, capture, decoder, catalog lookup, manual fallback, optional OCR, security tests.
- [03_TASTING_AND_WISHLIST](phases/03_TASTING_AND_WISHLIST.md): Journal, wishlist conversion, dashboard analytics and flavor summaries.
- [04_COLLECTOR_TOOLS](phases/04_COLLECTOR_TOOLS.md): Blind flights, infinity ledger, collectible sets, print view.
- [05_DATA_PORTABILITY](phases/05_DATA_PORTABILITY.md): Complete CSV import, JSON schema, full backup/restore, CLI parity and cross-platform migration.
- [06_RELEASE_HARDENING](phases/06_RELEASE_HARDENING.md): Full regression, security, accessibility, performance, platform tests, docs and release artifacts.
