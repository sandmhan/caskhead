# Production dependency and fixture license audit

[#18](https://github.com/sandmhan/caskhead/issues/18), 2026-12-26. Source snapshot `6f4d885f6a2c7f61797ec18edeb62a45aa1a2c91`; `Cargo.lock` SHA-256 `3151434361b49e8b056a74f189a38bf3e4932357889c45dae8545b918e059d49`. This is source audit evidence, not a third-party notice bundle or approval to distribute a binary.

## Locked Rust build inputs

With the lockfile's sources already cached, run the following from the repository root. No build, dependency updates or dev dependency edges are needed. `normal,build` covers Rust dependencies and build inputs, including proc macros; it is not a list of objects linked into the executable.

```sh
for target in x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu \
              x86_64-apple-darwin aarch64-apple-darwin; do
  for features in '' '--features=container' '--features=ocr'; do
    cargo tree --locked --offline --target "$target" -e normal,build \
      --prefix none --no-dedupe -f '{p}|{l}' $features || exit
  done
done
```

Deduplicate the output by crate and version, excluding Caskhead itself. For each entry compare the expression to the exact version's registry `Cargo.toml` and inspect the corresponding license and notice files in the crate source. For separately bundled sources inspect the selected feature and the upstream source notice, not just the crate's manifest. Repeat for other actual target triples if the artifact changes (Docker Desktop here runs Linux containers).

The three feature selections returned the same crate set per target at this revision: 163 third-party entries per Linux target, 164 per Darwin target, and 165 in the union. Every entry matched the unpacked manifest and had a top-level license file. The following are the **declared** expressions, not selections of licenses for redistribution:

| Crates | Declared expression(s) |
| ---: | --- |
| 104 | MIT/Apache-2.0 alternatives, including the two legacy slash spellings |
| 28 | MIT only |
| 18 | Unicode-3.0 only |
| 3 | Unlicense or MIT, including the two legacy slash spellings |
| 2 | Apache-2.0 with LLVM exception, Apache-2.0, or MIT |
| 2 | MIT, Zlib, or Apache-2.0 |
| 1 each | Apache-2.0 only; Zlib only; MPL-2.0 only; MIT **and** BSD-3-Clause; (MIT or Apache-2.0) **and** Unicode-3.0; 0BSD or MIT or Apache-2.0; Apache-2.0 or BSL-1.0; CC0-1.0 or MIT-0 or Apache-2.0 |

Specific findings:

- [`option-ext` 0.2.0](https://docs.rs/crate/option-ext/0.2.0/source/) is MPL-2.0 (`dirs` → `dirs-sys` → `option-ext`). Keep its license and tell executable recipients how to obtain the covered source under MPL §3.2. MPL applies to the covered files, not automatically to all of Caskhead. Keep the exact source accessible, including any changes if made.
- [`matchit` 0.8.4](https://docs.rs/crate/matchit/0.8.4/source/) has both `LICENSE` and `LICENSE.httprouter`. [`unicode-ident` 1.0.27](https://docs.rs/crate/unicode-ident/1.0.27/source/) also carries a separate `LICENSE-UNICODE`; choosing MIT for its code does not remove that notice. Preserve the Unicode notices for the ICU4X crates and data as well.
- `libsqlite3-sys` 0.40.0 is MIT for the Rust wrapper. The selected `sqlite-bundled` feature builds the separate SQLite 3.54.1 amalgamation, whose source header dedicates it to the public domain. It does not select the bundled SQLCipher feature.
- `rxing` is the dev-only decoder probe. Playwright Core 1.66.1 (Apache-2.0) and its Chromium install are test inputs, not served frontend assets or bundled browser binaries. The production browser serves repository-authored JS and CSS; no external app request was seen in the [offline run](../TRACEABILITY.md#isolated-owner-browser-offline-regression). The optional Tesseract adapter does not ship an engine or model.

## Fixtures and remaining artifact checks

See the [fixture origin inventory](../../fixtures/README.md), including the demo illustrations and their source generator. No third-party photo, font, OCR model or product database was identified in the checked-in fixture set.

**Third-party notices for generated artifacts: outstanding.** The [OCI recipe](../../Dockerfile) installs only the Caskhead MIT license with the application. The [Debian](../../packaging/debian/build.sh) and [Arch](../../packaging/arch/PKGBUILD) recipes likewise install the project license, not a complete set of notices for the executable. This audit does not change packaging or qualify those outputs for release. Before publication, derive the notice set from the actual distributed components, include the applicable upstream texts and attributions and MPL source-access instructions, then inspect them in each final artifact. Include the pinned OCI base's packages and license/source terms and any runtime libraries actually distributed by the native packaging; an OS-provided library or separately installed OCR engine/model is not necessarily shipped. A source dependency graph cannot verify that artifact-level work.
