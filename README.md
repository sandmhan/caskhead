# Caskhead
Local-first whiskey collection software in development. The Rust build initializes persistent SQLite storage and serves a loopback health check. There is no collection UI yet.

## Try the health check

With current stable Rust, Cargo and a C compiler for bundled SQLite, run `cargo run --locked -- serve --data-dir ./data` from the checkout. In another terminal, `curl --fail http://127.0.0.1:8080/healthz` should print `ok`. If port 8080 is busy, append `--port 0` to the launch command and use the URL it prints. Stop with Ctrl+C. See [CLI reference](docs/user/CLI_REFERENCE.md) for data directory selection and [upgrade snapshots](docs/user/BACKUP_RESTORE.md) before changing versions.

Start with [AGENTS.md](AGENTS.md), [charter](docs/PROJECT_CHARTER.md), [requirements](docs/PRODUCT_REQUIREMENTS.md), and [roadmap](docs/ROADMAP.md). Phase 00 is in progress. Packaging and later features remain targets.

Target launch: `nix run . -- serve` or `docker compose up --build`. Browse http://localhost:8080. No accounts, cloud services or external metadata APIs. MIT license; recipient may fork and extend.
