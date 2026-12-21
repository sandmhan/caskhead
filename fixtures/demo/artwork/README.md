# Original Alpha bottle illustrations

`01.png`–`14.png` correspond to the physical bottle rows in `../generate.py`, not release rows. The two Starlit Rye purchases get separate portraits. All shapes, labels, lettering and backgrounds come from `../artwork.py`; no photographs, logos, font files or downloaded artwork are used.

The checked-in PNGs are the small, metadata-free source fixtures used by normal demo ZIP generation. For artwork changes, run `python3 -B fixtures/demo/artwork.py "$SCRATCH/svg"` from the checkout, with `SCRATCH` an existing private directory outside the checkout. Rasterize the numbered SVGs with `rsvg-convert` (these used librsvg 2.61.4). Do not use the SVGs as Caskhead photos.

Normalize each raster before replacing a fixture. The Alpha backup verifier requires the same bytes after re-encoding, not just an equivalent picture. For batch authoring, copy `normalize.rs` into `src/main.rs` of a scratch Cargo project with `png = "=0.18.1"` (default features, use the release's dependency versions), then run `rsvg-convert "$SCRATCH/svg/01.svg" | demo-png > "$SCRATCH/01.png"` with the resulting executable. This small PNG-only utility is for authored input, not an upload validator. It is not needed for the demo generator or smoke test. Verify any changed fixtures by generating and restoring with the packaged Alpha CLI before handing them off.
