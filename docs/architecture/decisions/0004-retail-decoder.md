# ADR 0004: Preserve retail barcode digits during offline decoding

Status: accepted for the phase 00 prototype only (#5, N01, N05).

## Decision

Use [rxing 0.9.4](https://docs.rs/crate/rxing/0.9.4) as a **dev dependency** for the [decoder contract](../../../tests/decoder.rs). Enable only `decoders`, `oned` and `no_character_set_support`; restrict the reader to UPC-A, UPC-E, EAN-8 and EAN-13. Feed it an in-memory grayscale raster. No device API, character-set tables, file codecs, OCR data, network lookup or native decoder library required. The server does not link it or accept scans.

A match must preserve the reported format and original digits separately from the GTIN-14 lookup key. Expand UPC-E to UPC-A before left-padding; never guess UPC-E vs EAN-8 by length. The same bars can denote UPC-A or zero-prefixed EAN-13: use UPC-A for this representation, not an assertion about which digits were printed under the bars.

## Comparison

Linux x86_64, Rust 1.98.1 and GCC 15.3.0. Both readers recovered the expected GTINs for seven valid [synthetic symbols](../../../fixtures/README.md) and rejected four bad checksums, each at 0°, 90° and 180° (21 matches, 12 rejections per reader, network namespace isolated). No timing or real camera claim.

| Candidate | Observed output | Build and maintenance |
|---|---|---|
| rxing, Apache-2.0 | Exact format and digits on every positive, including `001234567895` and `01234505`. Test adapter expands all four UPC-E compression cases. | Pure Rust decoder in the locked Cargo test graph, also run by Nix package tests. No extra system library. |
| [ZXing-C++ 3.1.1](https://github.com/zxing-cpp/zxing-cpp), Apache-2.0 | Default `ReadBarcode` retained EAN-8/13, but returned EAN-13 `0001234567895` for the UPC-A above and UPC-E `0012000003455` for the compact code. Correct key but additional work to recover the displayed code. | Local C++20 probe only. A binding would add an FFI boundary and native build or library packaging across Nix and Docker. Not selected or shipped. |

Reproduce after fetching locked crates. On Linux with unprivileged namespaces enabled, `unshare -Urn` denies external networking. For the optional [comparison](../../../tests/comparison/zxing.cpp), set `zx` to the installed ZXing-C++ 3.1.1 prefix (`include/ZXing`, `lib/libZXing.so`). The C++ probe checks validity and key; inspect its printed formats and strings for representation differences.

```sh
unshare -Urn cargo test --locked --offline --test decoder -j1
g++ -std=c++20 -Wall -Wextra -Werror -I"$zx/include" -L"$zx/lib" -Wl,-rpath,"$zx/lib" tests/comparison/zxing.cpp -lZXing -o target/decoder-cpp
unshare -Urn target/decoder-cpp < fixtures/retail-codes.txt
```

## Risks and next gate

Cargo metadata for the added lock entries offers MIT or Apache-2.0 terms, including Apache-2.0 for rxing and its derive macro. Preserve applicable notices and license texts before redistribution. `cargo audit` reported no vulnerabilities but flagged [unmaintained chrono 0.4.46](https://rustsec.org/advisories/RUSTSEC-2026-0543) via rxing (`cargo tree -i chrono`). Keep the experiment dev-only; recheck upstream maintenance, advisories and alternatives before any runtime adoption. Removing the dev dependency and experiment requires no data migration.

Require hosted Linux and macOS Nix tests and the [Linux Docker build-stage test](../../development/CI_CD.md#compose-package-and-provenance) before integration. To repeat just the Docker probe from a clean checkout, run `docker buildx build --target decoder-test --output=type=cacheonly .` with BuildKit. Compilation can fetch locked crates; the test runs without networking. Other architectures and Docker Desktop remain platform work. The Docker runtime deliberately excludes this test-only prototype. Before F06, verify the [capture pipeline](../BARCODE_PIPELINE.md) on Android and iOS, test glare, blur and malformed files, validate checksums independently including manual input, and enforce [upload limits](../NETWORK_SECURITY.md) and a bounded worker. Keep manual fallback available. These fixtures do not establish phone reliability or the five-second N06 bound.
