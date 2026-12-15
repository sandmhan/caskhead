# ADR 0013: Decode straight retail bars from bounded grayscale rasters

Status: accepted for the grayscale library (#10, F06). The [paired PNG endpoint](../BARCODE_PIPELINE.md#paired-png-decoding-api) is a separate adapter. No device qualification.

## Context

The [prototype comparison](0004-retail-decoder.md) established the required representation, not a runtime dependency. Moving rxing out of the test graph would bring in an unmaintained chrono version. ZXing-C++ adds native packaging and normalizes some original digits away. Neither is required to read the limited set of straight, high-contrast symbols tested here.

## Decision

Keep rxing dev-only as an independent comparison. Use a first-party Rust [reader](../../../src/retail.rs) for already decoded, tightly packed grayscale pixels. Sample both axes without rotating or copying the raster. Keep only enough run starts for the longest symbol and its margins, then check guards, digit patterns and parity in both directions. Reuse `Barcode::new` for validation and normalization. Conflicting observed codes are not a catalog choice: return no result even if they normalize to one key. Never infer a product or write a mapping from pixels.

## Consequences and verification

We maintain the symbol tables and accept narrower coverage in exchange for no new dependencies, bounded work and constant scratch space. A small, skewed, damaged or poorly lit symbol can be missed. A checksum alone does not prove the right symbol was read. Keep manual entry and explicit review. Run `cargo test --locked --lib retail` and `cargo test --locked --test retail_rasters --test decoder` against [synthetic inputs](../../TRACEABILITY.md#offline-grayscale-barcode-reader).

This library API neither parses files nor enforces elapsed time. The upload adapter enforces separate [input and worker limits](../BARCODE_PIPELINE.md#paired-png-decoding-api), including a five-second processing deadline. Test actual Android and iOS captures before claiming camera support. Replacing the reader requires no data migration; preserve the [representation and ambiguity contract](../BARCODE_PIPELINE.md#offline-grayscale-reader-library-only).
