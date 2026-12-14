# Installation (development build)

## Nix

Use a Git checkout with a recent Nix and the `nix-command` and `flakes` features enabled. Start in the checkout directory. The first build needs internet access for pinned sources and tools. Run as your normal user:

```sh
nix run . -- serve
```

Open http://127.0.0.1:8080/healthz or run `curl --fail http://127.0.0.1:8080/healthz`. Expect `ok`, not a collection UI. For a busy port, append `--port 0` and use the printed URL. The server listens only on this computer. Stop with Ctrl+C. LAN mode is not available; never forward the port to the internet.

The [OS data directory](CLI_REFERENCE.md) persists independently of the package. To choose your own, append `--data-dir /absolute/private/path` on **every** launch. Keep this directory outside the checkout and the Nix store. [Back up before upgrading](BACKUP_RESTORE.md).

For repeat offline use, run `nix build .` while online, keep the resulting `result` symlink and run `./result/bin/caskhead serve` without network access. `nix run --offline . -- serve` also works with an unchanged checkout and all inputs and build outputs still cached. Garbage collection can remove unrooted store paths; rebuild online if needed. Neither command downloads assets at runtime.

Linux x86_64 has been exercised locally. The flake also defines Linux ARM64 and macOS ARM64 and Intel outputs. Evaluation alone is not a platform test. Intel Mac uses the last supported Nixpkgs series (26.05); security maintenance is due to end in 2026. Platform qualification remains open.

## Development

`nix develop` provides Cargo, Rust, a C compiler, rustfmt, Clippy, SQLite CLI, curl and nixfmt. See [CI checks](../development/CI_CD.md) and the [Cargo alternative](../../README.md#try-the-health-check).

## Docker Compose

Not implemented yet. The target is `docker compose up --build` with `./data` mounted at `/data`. Do not use real collection data during development.
