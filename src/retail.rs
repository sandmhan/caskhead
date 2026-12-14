//! Offline retail barcode reading from grayscale rasters.

use crate::domain::Barcode;

mod modules;

const MAX_PIXELS: usize = 20_000_000;
const MAX_LINES_PER_AXIS: usize = 17;
const MIN_CONTRAST: u8 = 32;
const QUIET_MODULES: usize = 7;
const MAX_MODULES: usize = 95;
// (Number of alternating runs, number of modules), including guards.
const LAYOUTS: [(usize, usize); 3] = [(33, 51), (43, 67), (59, MAX_MODULES)];
const RUN_WINDOW: usize = 59 + 2; // Largest layout and both quiet runs.

/// Read UPC-A, UPC-E, EAN-8 or EAN-13 from an offline grayscale raster.
///
/// Pixels are tightly packed, row-major 8-bit luma, with dark bars on a light
/// background. Dimensions must be nonzero, match the slice, and fit within
/// 20 million pixels. This reader is for clean, axis-aligned bars, not a general
/// image or camera decoder.
///
/// Reads up to 17 evenly spaced rows and columns each, in both directions.
/// A candidate needs a light margin of at least seven module widths on both
/// sides. Returns `None` on malformed input, no match, or different decoded
/// barcodes among the sampled lines. Agreement does not rule out symbols on
/// unsampled lines.
pub fn decode_luma(width: u32, height: u32, pixels: &[u8]) -> Option<Barcode> {
    let (width, height) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    let len = width.checked_mul(height)?;
    if len == 0 || len > MAX_PIXELS || len != pixels.len() {
        return None;
    }

    let mut found = None;
    for (line_len, across, step, spacing) in [(width, height, 1, width), (height, width, width, 1)]
    {
        if line_len < LAYOUTS[0].1 + 2 * QUIET_MODULES {
            continue;
        }
        let count = across.min(MAX_LINES_PER_AXIS);
        for sample in 0..count {
            let line_index = sample * (across - 1) / (count - 1).max(1);
            let start = line_index * spacing;
            let end = start + (line_len - 1) * step;
            read_line(&pixels[start..=end], step, &mut found).ok()?;
        }
    }
    found
}

// Keep only the latest run starts, even for a multi-megapixel single row or
// column. Searching once per line avoids separate forward and reverse scans.
struct RunWindow {
    starts: [usize; RUN_WINDOW],
    next: usize,
    kept: usize,
}

impl RunWindow {
    fn push(&mut self, start: usize) {
        self.starts[self.next] = start;
        self.next = (self.next + 1) % RUN_WINDOW;
        self.kept = (self.kept + 1).min(RUN_WINDOW);
    }

    fn back(&self, offset: usize) -> usize {
        self.starts[(self.next + RUN_WINDOW - 1 - offset) % RUN_WINDOW]
    }
}

fn read_line(line: &[u8], step: usize, found: &mut Option<Barcode>) -> Result<(), ()> {
    let samples = line.iter().copied().step_by(step);
    let (darkest, lightest) = samples.clone().fold((u8::MAX, 0u8), |(low, high), pixel| {
        (low.min(pixel), high.max(pixel))
    });
    let contrast = lightest - darkest;
    if contrast < MIN_CONTRAST {
        return Ok(());
    }
    let threshold = darkest + contrast / 2;

    let mut window = RunWindow {
        starts: [0; RUN_WINDOW],
        next: 0,
        kept: 0,
    };
    window.push(0);
    let mut light = line[0] > threshold;
    // A dark sentinel evaluates a trailing quiet run as well as interior ones.
    for (position, pixel) in samples.chain([0]).enumerate() {
        let next_light = pixel > threshold;
        if light == next_light {
            continue;
        }
        if light && position - window.back(0) >= QUIET_MODULES {
            check_candidates(&window, position, found)?;
        }
        window.push(position);
        light = next_light;
    }
    Ok(())
}

fn check_candidates(
    window: &RunWindow,
    quiet_end: usize,
    found: &mut Option<Barcode>,
) -> Result<(), ()> {
    let end = window.back(0);
    for (run_count, module_count) in LAYOUTS {
        if window.kept < run_count + 2 {
            continue;
        }
        let start = window.back(run_count);
        let span = end - start;
        let quiet = (span * QUIET_MODULES).div_ceil(module_count);
        if span < module_count
            || quiet_end - end < quiet
            || start - window.back(run_count + 1) < quiet
        {
            continue;
        }

        let mut buffer = [0; MAX_MODULES];
        let sequence = &mut buffer[..module_count];
        if fit_modules(window, start, span, run_count, sequence) {
            // The module decoder receives the guards but neither quiet run.
            accept(sequence, found)?;
            sequence.reverse();
            accept(sequence, found)?;
        }
    }
    Ok(())
}

fn fit_modules(
    window: &RunWindow,
    start: usize,
    span: usize,
    run_count: usize,
    sequence: &mut [u8],
) -> bool {
    let module_count = sequence.len();
    let mut previous = 0;
    for run in 0..run_count {
        // Fit absolute edges to one common pitch so rounding errors do not
        // accumulate over the symbol. Quantization permits up to one pixel
        // of edge error relative to the fitted grid.
        let offset = window.back(run_count - 1 - run) - start;
        let scaled = offset * module_count;
        let edge = (scaled + span / 2) / span;
        if !(1..=4).contains(&(edge - previous)) || scaled.abs_diff(edge * span) > module_count {
            return false;
        }
        if run.is_multiple_of(2) {
            sequence[previous..edge].fill(1);
        }
        previous = edge;
    }
    true
}

fn accept(sequence: &[u8], found: &mut Option<Barcode>) -> Result<(), ()> {
    if let Some(barcode) = modules::decode(sequence) {
        match found {
            Some(prior) if *prior != barcode => return Err(()),
            None => *found = Some(barcode),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::decode_luma;
    use crate::domain::{Barcode, Symbology};

    const FIXTURES: &str = include_str!("../fixtures/retail-codes.txt");
    const UPC_E: &str = "01234505";
    const EAN_8: &str = "01234565";
    const DARK: u8 = 47;
    const LIGHT: u8 = 190;

    fn bars(digits: &str) -> &str {
        FIXTURES
            .lines()
            .find_map(|line| {
                let fields: Vec<_> = line.split_ascii_whitespace().collect();
                (fields[1] == digits).then_some(fields[3])
            })
            .unwrap()
    }

    fn row(bits: &str, scale: usize, left: usize, right: usize) -> Vec<u8> {
        let mut row = vec![LIGHT; left];
        for bit in bits.bytes() {
            let value = if bit == b'1' { DARK } else { LIGHT };
            row.extend(std::iter::repeat_n(value, scale));
        }
        row.extend(std::iter::repeat_n(LIGHT, right));
        row
    }

    fn across(pixels: &[u8]) -> Option<Barcode> {
        decode_luma(pixels.len() as u32, 1, pixels)
    }

    #[test]
    fn extracts_only_exact_valid_fixtures_in_all_four_directions() {
        for fixture in FIXTURES.lines() {
            let fields: Vec<_> = fixture.split_ascii_whitespace().collect();
            let &[kind, digits, gtin, bits] = fields.as_slice() else {
                panic!("bad fixture: {fixture}");
            };
            let format = match kind {
                "UPC_A" => Symbology::UpcA,
                "UPC_E" => Symbology::UpcE,
                "EAN_8" => Symbology::Ean8,
                "EAN_13" => Symbology::Ean13,
                _ => panic!("unknown format: {kind}"),
            };
            let expected = (gtin != "reject").then(|| {
                let barcode = Barcode::new(format, digits).unwrap();
                assert_eq!(barcode.gtin14(), gtin);
                barcode
            });
            for scale in [1, 3] {
                let mut line = row(bits, scale, 12 * scale, 13 * scale);
                for reverse in [false, true] {
                    if reverse {
                        line.reverse();
                    }
                    let horizontal = line.repeat(5);
                    let vertical: Vec<_> = line.iter().flat_map(|&value| [value; 5]).collect();
                    assert_eq!(
                        decode_luma(line.len() as u32, 5, &horizontal),
                        expected,
                        "horizontal (reverse={reverse}, scale={scale}): {fixture}"
                    );
                    assert_eq!(
                        decode_luma(5, line.len() as u32, &vertical),
                        expected,
                        "vertical (reverse={reverse}, scale={scale}): {fixture}"
                    );
                }
            }
        }
    }

    #[test]
    fn needs_light_quiet_space_on_both_sides_even_inside_a_line() {
        let bits = bars(EAN_8);
        let expected = Barcode::new(Symbology::Ean8, EAN_8).ok();
        for (left, right, readable) in [
            (21, 21, true),
            (20, 21, false),
            (21, 20, false),
            (0, 21, false),
            (21, 0, false),
        ] {
            let symbol = row(bits, 3, left, right);
            let want = if readable { expected.clone() } else { None };
            assert_eq!(across(&symbol), want, "image edge: {left}, {right}");
            let mut surrounded = vec![DARK; 5];
            surrounded.extend(symbol);
            surrounded.extend([DARK; 9]);
            assert_eq!(across(&surrounded), want, "clutter: {left}, {right}");
        }
    }

    #[test]
    fn fits_fractional_pixel_pitch_but_not_warped_runs() {
        let bits = bars(EAN_8);
        let mut fractional = vec![LIGHT; 20];
        for (index, bit) in bits.bytes().enumerate() {
            let luma = if bit == b'1' { DARK } else { LIGHT };
            fractional.extend(std::iter::repeat_n(luma, 2 + index % 2));
        }
        fractional.extend([LIGHT; 20]);
        assert_eq!(
            across(&fractional),
            Barcode::new(Symbology::Ean8, EAN_8).ok()
        );

        let mut warped = row(bits, 4, 40, 40);
        // Shift one edge while keeping the same total width and black/white run count.
        warped[44..46].fill(DARK);
        assert_eq!(across(&warped), None);
    }

    #[test]
    fn reconciles_duplicate_and_conflicting_symbols_on_one_line() {
        let first = row(bars(UPC_E), 2, 24, 24);
        let second = row(bars(EAN_8), 2, 24, 24);
        assert_eq!(
            across(&first.repeat(2)),
            Barcode::new(Symbology::UpcE, UPC_E).ok()
        );
        let mut line = first.clone();
        line.extend(second.iter().rev());
        assert_eq!(across(&line), None);
    }

    #[test]
    fn samples_outside_the_center_and_rejects_conflicts_across_axes() {
        let top = row(bars(UPC_E), 2, 24, 24);
        let side = row(bars(EAN_8), 2, 24, 24);
        assert_eq!(
            decode_luma(1, side.len() as u32, &side),
            Barcode::new(Symbology::Ean8, EAN_8).ok()
        );
        let (width, height) = (top.len(), side.len());
        let mut pixels = vec![LIGHT; width * height];
        pixels[..width].copy_from_slice(&top);
        assert_eq!(
            decode_luma(width as u32, height as u32, &pixels),
            Barcode::new(Symbology::UpcE, UPC_E).ok()
        );
        for (i, value) in side.into_iter().enumerate() {
            pixels[i * width] = value;
        }
        assert_eq!(decode_luma(width as u32, height as u32, &pixels), None);
    }

    #[test]
    fn rejects_bad_dimensions_and_buffers() {
        let pixels = row(bars(UPC_E), 1, 12, 12);
        let len = pixels.len() as u32;
        for (width, height, luma) in [
            (0, len, &[][..]),
            (len, 0, &[][..]),
            (len - 1, 1, &pixels[..]),
            (len + 1, 1, &pixels[..]),
            (len, 2, &pixels[..]),
            (u32::MAX, u32::MAX, &pixels[..]),
        ] {
            assert_eq!(decode_luma(width, height, luma), None, "{width}x{height}");
        }
        let mut too_large = pixels;
        too_large.resize(20_000_001, LIGHT);
        assert_eq!(across(&too_large), None);
    }

    #[test]
    fn handles_long_noisy_lines_and_rejects_blank_or_low_contrast() {
        let mut noise = [DARK, LIGHT].repeat(90_000);
        assert_eq!(across(&noise), None);
        noise.extend(row(bars(EAN_8), 1, 12, 12));
        assert_eq!(across(&noise), Barcode::new(Symbology::Ean8, EAN_8).ok());
        assert_eq!(
            decode_luma(1, noise.len() as u32, &noise),
            Barcode::new(Symbology::Ean8, EAN_8).ok()
        );
        assert_eq!(decode_luma(110, 110, &[LIGHT; 110 * 110]), None);
        let mut low_contrast = row(bars(EAN_8), 1, 12, 12);
        for luma in &mut low_contrast {
            *luma = if *luma == DARK { 121 } else { 125 };
        }
        assert_eq!(across(&low_contrast), None);
    }
}
