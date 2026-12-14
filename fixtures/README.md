# Fixture and asset origins

These fixtures are original Caskhead test material under the [repository license](../LICENSE). No owner records, third-party photos or online product data. No frontend bundles, fonts or OCR models are installed in phase 00. Record source, version, digest, license and notices before adding any such assets. See [build provenance](../docs/development/CI_CD.md) for packages and [Cargo.lock](../Cargo.lock) for crate checksums.

- [storage-v1.sql](storage-v1.sql): v1 schema and one invented distillery, used for upgrade and restart tests. Never generated from a user database.
- [storage-v2-upgrade.sql](storage-v2-upgrade.sql): applies the v2 origin columns and a synthetic region and revision to the v1 fixture for the inventory migration and rollback test.
- [retail-codes.txt](retail-codes.txt): synthetic decimal sequences encoded directly as UPC/EAN modules, independently of either decoder. Each row is `format digits expected_gtin14_or_reject modules`. A `1` is a black bar module; `0` is white. No graphics or encoder library is needed. The [Rust probe](../tests/decoder.rs) renders three pixels per module, 12 white modules on either side, 80 identical rows, then tests rotations.

For the retail vectors, compute the check digit by weighting the body from the right by 3, 1 alternately and rounding the sum up to a multiple of ten. For UPC-E use the expanded body. The four compact codes exercise final payload digits 0, 3, 4 and 6, including number systems 0 and 1. The negative cases increment the check digit by one, changing the rightmost symbol or UPC-E parity, not the payload. These numbers test syntax only, not actual product assignments. See [ADR 0004](../docs/architecture/decisions/0004-retail-decoder.md) for results.
