# Changelog

## [Unreleased]

### Added
- Build and run the local server with Nix flakes and keep the built package for offline restarts.
- Keep a local SQLite database across restarts. Startup saves a checked snapshot before a schema upgrade and refuses newer databases.
- Run a local-only health check with `caskhead serve` and select a data directory by flag or environment.
- Established a phased issue queue, independent automated review, PR evidence and CI-gated develop integration.
- Initial project specification.
- Added an offline UPC/EAN decoder comparison with synthetic barcodes. Phone scanning is not yet available.
