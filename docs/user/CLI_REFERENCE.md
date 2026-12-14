# CLI reference

## Available now

`caskhead serve [--data-dir PATH] [--port PORT]` starts only the local health check. `--data-dir` also works before `serve`. Use `caskhead serve --help` for options. From a source checkout, see the [quickstart](../../README.md#try-the-health-check).

The first available setting wins:

1. `--data-dir PATH` (relative to the working directory if not absolute).
2. `CASKHEAD_DATA_DIR`.
3. The OS local data folder plus `caskhead` (Linux: `$XDG_DATA_HOME/caskhead` or `~/.local/share/caskhead`; macOS: `~/Library/Application Support/caskhead`).

An empty override or missing default without an override is a usage error (exit 2). The server validates the setting but does not yet create or check storage. Keep collection data outside version control. The server binds only `127.0.0.1` (default port 8080); LAN is not enabled. If the port is occupied (exit 1 on bind failure), use `--port 0` to select a free port automatically or choose one explicitly, e.g. `--port 18080`. The server prints its health URL to stderr. Stop with Ctrl+C (exit 0).

## Target contract (not yet implemented in full)
`caskhead serve [--lan] [--data-dir PATH]`; `collection list|search|add|stats`; `wishlist list`; `tasting generate --count 3`; `export --format csv --output FILE`; `import FILE`; `backup --output FILE`; `restore FILE`. Global --data-dir and --json where applicable. Import/restore preview and confirmation; noninteractive explicit --yes only after validation. Diagnostics stderr; machine data stdout. Phase 05 must reconcile with actual Clap help and examples.
