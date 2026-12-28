# Project charter

This charter defines the v1 target and governance, not the Alpha support matrix. See the [current implementation](user/CASKHEAD.md), [launch modes](user/OWNER_UI.md) and [qualification status](ACCEPTANCE.md). The [normative packaging requirement](PRODUCT_REQUIREMENTS.md) and [portable-first roadmap](ROADMAP.md#current-delivery-priority) govern delivery priorities.

## Purpose
Deliver a gift-quality, offline-capable, single-owner whiskey cellar manager that the recipient can run on demand, own, fork and maintain independently. No ongoing infrastructure or support commitment from the gift giver.
## Scope
Inventory, release catalog, mobile barcode capture, optional offline OCR, tasting journal, wishlist, analytics, blind flights, infinity bottles, collectible sets, CLI, CSV/JSON portability, printable catalog and complete backup/restore. No scraping, external APIs, telemetry, cloud sync, payments, public hosting or multi-tenant accounts.
## Constraints
Rust primary language; Linux/macOS Nix and Linux/macOS/Windows Docker Desktop (Linux containers). Desktop browser and phone browser on trusted LAN. SQLite and local photos. Offline after installation, including assets and OCR models when installed. Reproducible locked dependencies; no mandatory paid tools.
## Success
A fresh user can launch with one documented command after prerequisites, add a bottle on desktop and phone, stop/restart without loss, export and restore on another supported machine. All requirements pass, no unresolved critical/high security defects, release tagged v1.0.0 with documented limitations. Recipient owns data and may fork.
## Governance
Owner approves scope/security/schema-breaking changes and release; agents implement issues; reviewer verifies evidence. No deadline assumed. Phase gates are quality gates, not calendar commitments. Absolute maintenance-free operation cannot be guaranteed as platforms and dependencies age.
