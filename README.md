# Caskhead
Local-first whiskey collection software in development. The Rust build initializes persistent SQLite storage and serves a loopback health check. There is no collection UI yet.

## Try the health check

With Nix and flakes, run `nix run . -- serve` from the Git checkout. See [installation](docs/user/INSTALLATION.md) for offline use, platform limits and the development shell.

For Docker Compose, [prepare a private `data` folder and set the container user](docs/user/INSTALLATION.md#docker-compose), then run `docker compose up --build`.

Alternatively, with current stable Rust, Cargo and a C compiler for bundled SQLite, run `cargo run --locked -- serve --data-dir ./data` from the checkout. In another terminal, `curl --fail http://127.0.0.1:8080/healthz` should print `ok`. If port 8080 is busy, append `--port 0` to the launch command and use the URL it prints. Stop with Ctrl+C. See [CLI reference](docs/user/CLI_REFERENCE.md) for data directory selection and [upgrade snapshots](docs/user/BACKUP_RESTORE.md) before changing versions.

Start with [AGENTS.md](AGENTS.md), [charter](docs/PROJECT_CHARTER.md), [requirements](docs/PRODUCT_REQUIREMENTS.md), and [roadmap](docs/ROADMAP.md). Phase 00 is in progress. Docker Desktop qualification and the browser UI remain targets.

No accounts, cloud services or external metadata APIs. MIT license; recipient may fork and extend.
