# System design

Caskhead is a single-owner, offline-capable Rust application. The [Cargo package](../../Cargo.toml) provides a library and CLI. The application doesn't require a separate database, a cloud service, a Node.js runtime or a background daemon.

## Runtime boundaries

| Component | Responsibility |
| --- | --- |
| [`src/domain.rs`](../../src/domain.rs) and `src/domain/` | Typed identities, units, invariants and calculations. No dependency on Axum or SQLx. |
| [`src/application.rs`](../../src/application.rs) and `src/application/` | Use cases and transaction boundaries shared by the CLI and HTTP adapters. |
| [`src/storage.rs`](../../src/storage.rs), `src/storage/` and [`migrations/`](../../migrations/) | SQLx with bundled SQLite, foreign keys, a bounded pool and WAL. Validate startup, stage a database snapshot before a supported upgrade, and refuse an unsupported newer schema. [Schema and rollback](decisions/0002-sqlite-upgrades.md). |
| [`src/web.rs`](../../src/web.rs) and `src/web/` | Axum/Tokio listeners, server-rendered HTML, local JavaScript and CSS. The default [owner renderer](../../frontend/README.md#embedded-owner-ui) combines guarded HTML documents with embedded JavaScript and CSS built from local sources. Legacy templates and specialist forms still ship in the binary; the phone listener does not serve the owner bundle. The [interface reference](API_CONTRACTS.md) describes the actual owner and phone routes. |
| [`src/desktop.rs`](../../src/desktop.rs), [`desktop/`](../../desktop/) | Private per-window loopback authority; Linux WebKitGTK helper, macOS WKWebView qualification preview. The window is separate from the optional browser owner service and does not enable LAN. [Window authorization](decisions/0015-native-window.md). |
| [`src/media.rs`](../../src/media.rs), [`src/retail.rs`](../../src/retail.rs) and `src/media/` | Bounded blocking image preparation, offline retail decoding, optional local OCR. No external lookup. [Image and barcode pipeline](BARCODE_PIPELINE.md). |
| [`src/cli.rs`](../../src/cli.rs) and `src/cli/` | Clap argument parsing and local terminal use cases. [Command and GUI reference](../user/CASKHEAD.md). |

Use revisions to reject stale updates and transactions for related changes. Keep data in the [configured private directory](../user/CASKHEAD.md#configuration-and-files), not the Nix store or source tree. SQLite contains collection records and pointers to immutable PNG versions; a [full ZIP](DATA_PORTABILITY.md#full-backup) keeps both. The library prefers concrete types over a generic repository framework; use async for I/O and bounded blocking workers for CPU/native operations.

## Packaging and qualification

The [portable distribution target](../ROADMAP.md#current-delivery-priority) is a versioned prebuilt OCI browser app. [Docker Compose and rootless Podman](../user/CONTAINERS.md) provide source-build and commit-specific Linux trial paths today, not release qualification. The [locked flake](../../flake.nix) defines default CLI/service, separate OCR-enabled CLI and native desktop outputs for its target Linux and Darwin architectures. The Linux desktop launcher uses the OCR-enabled build, but the engine and English model aren't bundled or required for normal use. The Nix development shell supplies the toolchain, including build-time Node.js 24. Both container launchers run the image as a non-root user and publish the authenticated owner UI and health to host loopback only from a private bridge, with persistent `/data`. LAN is an explicit standalone service option, not a container mapping. Evaluation or a Linux smoke test isn't platform qualification; see the [acceptance dashboard](../ACCEPTANCE.md) for remaining checks and the [charter](../PROJECT_CHARTER.md) for v1 scope.
