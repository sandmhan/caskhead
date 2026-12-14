# Changelog

## [Unreleased]

### Added
- Create, edit, archive and restore catalog releases in the library. Stale changes are rejected instead of overwriting a newer edit.
- Prepare local storage for shared releases and separate bottle histories, with a rollback snapshot before upgrading existing databases.
- Validate bottle contents and reject pours that exceed the remaining volume in the library. Inventory entry is not yet available.
- Run the server with Docker Compose on loopback and keep data in a private `./data` folder across container replacements.
- Build and run the local server with Nix flakes and keep the built package for offline restarts.
- Keep a local SQLite database across restarts. Startup saves a checked snapshot before a schema upgrade and refuses newer databases.
- Run a local-only health check with `caskhead serve` and select a data directory by flag or environment.
- Established a phased issue queue, independent automated review, PR evidence and CI-gated develop integration.
- Initial project specification.
