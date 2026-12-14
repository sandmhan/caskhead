# ADR 0007: Re-encode still PNGs before storage

Status: accepted for the library (#7, F03, N03). No change to the database or network surface.

## Decision

Use the pure Rust `png` crate rather than a general format detector or passing through uploads. An explicit narrow format keeps the number of codecs small and supports row-by-row processing without a full decoded frame. This is not a decision about camera capture formats. JPEG, interlaced PNG and animation are not supported here.

[PhotoProcessor](../../../src/media.rs) takes bytes, never names, URLs or paths. Check the signature, read dimensions before allocating rows and reject more than 20 million pixels. Cap width at 131,072 so even a 16-bit RGBA row has at most 1 MiB of samples. Set a 16 MiB decoder allocation budget (not a total process memory bound). Check checksums, skip text and ICC parsing, decode all rows, require the end chunk and reject trailing data. Stream normalized 8-bit samples into a fresh PNG with no user metadata. Enforce 10 MiB on both encoded input and output; compression can change. Keep errors independent of input data.

Share one processor across the application. Refuse concurrent work instead of queueing images. Use a Tokio blocking worker with a ten-second caller timeout and cooperative deadline checks between rows. An individual codec call is not preemptible. The worker holds the permit until it exits, including after timeout or cancellation. It never writes files or changes inventory.

The [library PNG scan](../BARCODE_PIPELINE.md#offline-png-scan-library-only) shares the input validator and worker slot but has its own five-second deadline. It validates all rows and the end of the PNG, then reads a grayscale raster instead of re-encoding a photo. The stored photo format is unchanged.

## Evidence and remaining boundaries

Run `cargo test --locked --lib media::` and `cargo test --locked --test photos` with [synthetic fixtures](../../../fixtures/README.md). [Cargo.lock](../../../Cargo.lock) pins `png` 0.18.1 (MIT or Apache-2.0). The nine added lock entries offer MIT except `zlib-rs` (Zlib, not enabled); retain applicable notices. No native image library. `cargo audit` found no vulnerabilities at adoption; the pre-existing dev-only `chrono` warning remains.

Do not expose an upload route based on this alone. [Network security](../NETWORK_SECURITY.md) also requires authentication and scope checks, Host, Origin and CSRF validation, bounded request concurrency and body limits **before** buffering, random server filenames, traversal protection and safe responses. Only the new raster may be stored. Persistence, restart, backup coordination and HTTP-level tests remain pending. Rollback now requires only reverting the library and dependency changes.
