# Fixture and asset origins

These fixtures are original Caskhead test material under the [repository MIT license](../LICENSE). They contain no owner records, third-party photos, online product data, font files or OCR models. Record source, version, digest, license and notices before adding third-party assets. See the [production license audit](../docs/development/LICENSE_AUDIT.md) and [build provenance](../docs/development/CI_CD.md) for dependencies.

- [Photo tests](../tests/photos.rs): small synthetic RGB arrays, deterministic noise, animated grayscale samples and malformed inputs created in memory. Encoded with `png` 0.18.1; no downloaded photos, production data or persistent images.
- [storage-v1.sql](storage-v1.sql): v1 schema and one invented distillery, used for upgrade and restart tests. Never generated from a user database.
- [storage-v2-upgrade.sql](storage-v2-upgrade.sql): applies the v2 origin columns and a synthetic region and revision to the v1 fixture for the inventory migration and rollback test.
- [retail-codes.txt](retail-codes.txt): synthetic decimal sequences encoded directly as UPC/EAN modules, independently of either decoder. Each row is `format digits expected_gtin14_or_reject modules`. A `1` is a black bar module; `0` is white. No graphics or encoder library is needed. The [Rust probe](../tests/decoder.rs) renders three pixels per module, 12 white modules on either side, 80 identical rows, then tests rotations. For degradation checks it separately applies a horizontal (1, 6, 1)/8 blur, a white horizontal band or a black vertical stripe. It also encodes a blurred UPC-E sample as a grayscale PNG in memory and truncates a copy halfway through. No camera images or new assets.
- [Alpha demo](demo/generate.py): invented collection records and [14 original bottle illustrations](demo/artwork/README.md) drawn with repository-authored shapes and paths. The checked-in PNGs contain no ancillary metadata. Librsvg and the PNG normalizer are authoring tools; neither tool is included in the fixture.
- [Rendered owner browser](../tests/browser/owner.cjs) and [container HTTP](../tests/container-owner-http.py): the same synthetic one-pixel RGB PNG, not a photographed product or remote download. Browser automation libraries and engines are test dependencies, not fixture assets.

For the retail vectors, compute the check digit by weighting the body from the right by 3, 1 alternately and rounding the sum up to a multiple of ten. For UPC-E use the expanded body. The four compact codes exercise final payload digits 0, 3, 4 and 6, including number systems 0 and 1. The negative cases increment the check digit by one, changing the rightmost symbol or UPC-E parity, not the payload. These numbers test syntax only, not actual product assignments. See [ADR 0004](../docs/architecture/decisions/0004-retail-decoder.md) for results.

## Phone barcode print target

From the repository root, with Node.js installed:

```sh
scratch=$(mktemp -d)
node fixtures/print-barcode.cjs EAN_8 01234565 > "$scratch/ean8.svg"
```

Select one exact format and digits pair from [retail-codes.txt](retail-codes.txt), including leading zeros. The generator runs offline and uses those modules unchanged. Print the EAN-8 card at actual size (91 × 64 mm, 100% scale); keep the white margins and photograph only one card at a time. `EAN_8 01234566` generates a card marked as an invalid checksum, not a valid code. Use the typed invalid code for a predictable checksum control.

The SVG is a print source, not an accepted upload. For a separate saved-file control with `rsvg-convert` already installed, render a non-interlaced PNG locally at an integer scale (here 16 pixels per SVG unit):

```sh
rsvg-convert --width 1456 --output "$scratch/ean8.png" "$scratch/ean8.svg"
```

See the [phone capture runbook](../docs/development/PHONE_CAPTURE.md) to distinguish physical camera capture from a saved-file control.

## Phone label OCR target

[phone-label.svg](phone-label.svg) is an original, hand-authored Caskhead test card. It contains only invented label text, no brand, product code, private data, scripts, embedded fonts or external assets.

Open the SVG locally and print it at actual size (160 × 100 mm), or display it on a second screen. Check that all four lines are dark, distinct and fully visible on white. In a disposable test collection, follow [Read a label (optional)](../docs/user/USER_GUIDE.md#read-a-label-optional) on a paired phone with OCR enabled. Photograph the whole card straight on, in focus and without glare. If the picker does not open a camera, take a JPEG separately and choose it.

For a saved-file control, render a still, non-interlaced PNG. For example, with `rsvg-convert` already installed, run from the repository root:

```sh
scratch=$(mktemp -d)
rsvg-convert --width 1600 --output "$scratch/phone-label.png" fixtures/phone-label.svg
```

Choose the generated PNG, not the SVG. The SVG is a print source, not an accepted upload.

| Printed line | Expected proposal | Expected source excerpt |
|---|---|---|
| `Name: Sample Rye` | Name: `Sample Rye` | `Name: Sample Rye` |
| `12 years` | Age: `12` years | `12 years` |
| `46% ABV` | ABV: `46.00%` (4600 basis points) | `46%` |
| `750 ml` | Capacity: `750` mL | `750 ml` |

Check that selecting the photo sends nothing. **Read label** should send one OCR request and show the recognized text and proposals without changing the draft. Choose **Use** on one proposal and check that only that field changes and stays editable. Edit it and choose **Review bottle**; verify the collection is unchanged until you explicitly choose **Save bottle**. If OCR is unavailable or the reading is wrong, check that manual entry still works.

This is a clean, single-font control, not a test of commercial labels, difficult lighting or device support. Fonts depend on the local renderer; focus, glare and the OCR engine/model can change the result. A local raster or OCR check does not qualify Android/iOS capture, LAN pairing or the save workflow.
