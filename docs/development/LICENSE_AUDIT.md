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

## Assemble and verify Rust notices offline

This stages **only** the reviewed normal/build input union for unmodified root
Cargo builds on the four targets above. It does not build software, resolve new
dependencies, choose license alternatives, inspect binary linkage or approve a
release. Keep Caskhead's own [MIT license](../../LICENSE) separately. Stop if
the build uses patched sources, source replacement, another dependency set or
other targets. Never substitute an older bundle when a check fails.

From the checkout use Python 3.11+ with the standard library, a trusted local
Cargo cache of original crates.io `.crate` archives and a new output directory
outside the checkout. `CACHE` must name the **one** registry cache directory
containing the archives (not the unpacked `registry/src` directory). Use a
private staging parent and one writer. For example:

```sh
CACHE="${CARGO_HOME:-$HOME/.cargo}/registry/cache/index.crates.io-1949cf8c6b5b557f"
STAGE=$(mktemp -d)
python3 -I -B tests/test_rust_notices.py
python3 -I -B packaging/rust_notices.py assemble "$STAGE/rust-notices" --cache "$CACHE"
python3 -I -B packaging/rust_notices.py verify "$STAGE/rust-notices" --cache "$CACHE"
```

Expect 309 files. `assemble` checks inputs before creating the directory and
never merges or overwrites. If interrupted or out of space, discard the incomplete
staging directory and use a fresh one. `verify` independently regenerates the
expected bytes from the cache; it does not trust a shipped manifest. It rejects
missing, extra or changed files, symlinks and special files. Repeat `verify` on
the **actual notice directory extracted from each final artifact** with the
same audited checkout and trusted cache. Verify recipient permissions as well.
Do not commit this generated directory.

- [The tool](../../packaging/rust_notices.py) pins `Cargo.toml`, `Cargo.lock`
  and the sorted union of 165 distinct `name-version` keys (UTF-8, one per
  line, LF including final LF). `OUTSIDE` excludes only names outside the
  recorded graph in this exact lockfile; it is not a reusable license policy.
  For updates repeat the locked tree audit above on a qualified builder,
  including all actual shipped feature combinations. Compare the union with
  `manifest.json` → `crates` and recheck each exclusion, included source and
  embedded line range before changing any pins. Do not merely refresh hashes.
- Archives are checked against Cargo's SHA-256 before parsing. `manifest.json`
  records versions, declared expressions, archive digests and copied-file
  digests. `crates/` preserves upstream license alternatives, copyright and
  notice files, including nested files. Pinned excerpts retain the SQLite
  amalgamation header, the futures-channel queue conditions and disclaimer,
  the axum WebSocket attribution and the Tower Finagle attribution. Inclusion
  is conservative, not evidence that a feature is linked or that all embedded
  obligations have been identified. Review other source headers and bundled
  native code for the actual build.

### Export a pre-build CycloneDX inventory

For [#20](https://github.com/sandmhan/caskhead/issues/20), use the same `CACHE`
and private `STAGE` variables as above. The optional [source BOM exporter](../../packaging/rust_sbom.py)
needs only Python 3.11+ and the trusted local archives. No downloaded schema,
Cargo invocation, network access or installed notice directory is needed.

```sh
python3 -I -B tests/test_rust_sbom.py
python3 -I -B packaging/rust_sbom.py "$STAGE/rust-sources.cdx.json" --cache "$CACHE"
```

Expect `165 source archives` and a new CycloneDX 1.6 JSON file. Use a fresh
filename; discard partial output after an interrupted write. Do not commit it.
This regenerates the notice manifest **in memory** using the same audited pins,
archive checksums, manifests and required texts as notice assembly. The export
checks the inventory and archive digests against the locked packages. It does
not verify a staged directory: still run the separate notice `verify` command.
The metadata includes SHA-256 digests for the Cargo inputs and notice manifest.

The components describe **files**, not linked libraries. Each exact Cargo
name/version has a `pkg:cargo/` purl, the original `.crate` SHA-256 and a
unique reference. `scope: excluded` applies to those pre-build archive files
only, not to code compiled from them. Readers filtering out excluded files
will miss the inventory. No runtime dependency edges are inferred. Declarations
are not license selections: the four legacy slash spellings remain verbatim
in `caskhead:cargo:declared-license` properties instead of guessed SPDX
expressions. Missing declarations stop export.

For an independent format check, validate locally against the official
[CycloneDX 1.6 draft-07 schema](https://cyclonedx.org/schema/bom-1.6.schema.json)
with its [SPDX](https://cyclonedx.org/schema/spdx.schema.json) and
[JSF](https://cyclonedx.org/schema/jsf-0.82.schema.json) references registered
by their schema IDs. Do not upload the BOM. Schema validation alone does not
prove inventory completeness, correct licenses or linkage.

This is **not a release SBOM**. It covers the four-target Rust union above,
not the application binary, compiler/runtime, frontend, separately identified
native components inside crates (including SQLite), base image, OS packages,
installers or delivered artifacts. Inspect the actual outputs separately;
this file replaces neither recipient notices nor source delivery.

### Give recipients the covered source

Keep the **whole directory** accessible alongside the executable. Point users
from the installer or release instructions to its actual installed location
and `README.txt`. The unmodified `option-ext` 0.2.0 archive is included at
`source/option-ext-0.2.0.crate`, SHA-256
`04744f49eae99ab78e0d5c0b603ab218f515ea8cfe5a456d7629ad883a3b6e7d`.
The covered source is under MPL 2.0, included at
`crates/option-ext-0.2.0/LICENSE.txt`. From a writable copy of the notice
directory, create an empty folder and unpack the gzip-compressed tar:

```sh
mkdir covered-source
tar -xzf source/option-ext-0.2.0.crate -C covered-source
```

Check `covered-source/option-ext-0.2.0/src/` and the license before delivery.
Under MPL §§3.1–3.4, preserve notices and inform recipients how to get the
covered source by reasonable means in a timely manner, at no more than the
cost of distribution. Do not restrict their MPL rights. If covered files
change, this archive alone is insufficient: supply the exact corresponding
source including modifications under MPL, update instructions and repeat review.
A cache path, upstream homepage or digest alone is not source delivery.

## Fixtures and remaining artifact checks

See the [fixture origin inventory](../../fixtures/README.md), including the demo illustrations and their source generator. No third-party photo, font, OCR model or product database was identified in the checked-in fixture set.

**Installation and verification of third-party notices in generated artifacts: outstanding.** The [OCI recipe](../../Dockerfile) installs only the Caskhead MIT license with the application. The [Debian](../../packaging/debian/build.sh) and [Arch](../../packaging/arch/PKGBUILD) recipes likewise install the project license, not a complete set of notices for the executable. This audit does not change packaging or qualify those outputs for release. Before publication, derive the notice set from the actual distributed components, include the applicable upstream texts and attributions and MPL source-access instructions, then inspect them in each final artifact. Include the pinned OCI base's packages and license/source terms and any runtime libraries actually distributed by the native packaging; an OS-provided library or separately installed OCR engine/model is not necessarily shipped. A source dependency graph cannot verify that artifact-level work.
