//! Offline decoder and catalog checks. Only fixed, synthetic inputs; no upload surface.

use caskhead::domain::{Barcode, Symbology};

const HEIGHT: usize = 80;

fn raster(modules: &str) -> Vec<u8> {
    let mut row = vec![255; 36];
    for module in modules.bytes() {
        let luma = match module {
            b'0' => 255,
            b'1' => 0,
            _ => panic!("invalid module"),
        };
        row.extend([luma; 3]);
    }
    row.extend([255; 36]);
    row.repeat(HEIGHT)
}

// A deterministic horizontal 3-tap blur, confined to each scanline.
fn mild_blur(pixels: &[u8], height: usize) -> Vec<u8> {
    let width = pixels.len() / height;
    let mut blurred = pixels.to_vec();
    for y in 0..height {
        for x in 1..width - 1 {
            let i = y * width + x;
            blurred[i] =
                ((u16::from(pixels[i - 1]) + 6 * u16::from(pixels[i]) + u16::from(pixels[i + 1]))
                    / 8) as u8;
        }
    }
    blurred
}

// A bright horizontal reflection and a dark vertical obstruction are applied
// separately so the decoder encounters two different forms of missing data.
fn partial_glare(pixels: &[u8], height: usize) -> Vec<u8> {
    let width = pixels.len() / height;
    let mut result = pixels.to_vec();
    result[(height / 3) * width..(height / 2 + 1) * width].fill(255);
    result
}

fn partial_obscuration(pixels: &[u8], height: usize) -> Vec<u8> {
    let width = pixels.len() / height;
    let mut result = pixels.to_vec();
    for row in result.chunks_exact_mut(width) {
        row[width * 5 / 12..width * 7 / 12].fill(0);
    }
    result
}

fn decode_code(pixels: &[u8], height: usize) -> Option<(String, Barcode)> {
    use rxing::BarcodeFormat::{EAN_8, EAN_13, UPC_A, UPC_E};
    let mut hints = rxing::DecodeHints {
        PossibleFormats: Some([EAN_8, EAN_13, UPC_A, UPC_E].into()),
        ..Default::default()
    };
    let result = rxing::helpers::detect_in_luma_slice_with_hints(
        pixels,
        (pixels.len() / height) as u32,
        height as u32,
        None,
        &mut hints,
    );
    let result = match result {
        Ok(code) => code,
        Err(rxing::Exceptions::NotFoundException(_) | rxing::Exceptions::ChecksumException(_)) => {
            return None;
        }
        Err(error) => panic!("unexpected decoder failure: {error}"),
    };
    let format = result.getBarcodeFormat();
    let symbology = match format {
        UPC_E => Symbology::UpcE,
        UPC_A => Symbology::UpcA,
        EAN_8 => Symbology::Ean8,
        EAN_13 => Symbology::Ean13,
        other => panic!("unexpected decoder symbology: {other:?}"),
    };
    // Only a decoder error can satisfy a negative raster fixture.
    let code = Barcode::new(symbology, result.getText())
        .expect("decoder reported success with an invalid retail code");
    Some((format!("{format:?}"), code))
}

fn decode(pixels: &[u8], height: usize) -> Option<(String, String, String)> {
    let (format, code) = decode_code(pixels, height)?;
    Some((format, code.original().to_owned(), code.gtin14().to_owned()))
}

fn upc_e_sample() -> Vec<u8> {
    let modules = include_str!("../fixtures/retail-codes.txt")
        .lines()
        .find(|line| line.starts_with("UPC_E 01234505 "))
        .unwrap()
        .split_whitespace()
        .nth(3)
        .unwrap();
    raster(modules)
}

#[tokio::test]
async fn validated_png_preserves_the_code_but_truncated_input_is_rejected() {
    use caskhead::media::{PhotoError, PhotoProcessor};

    let pixels = mild_blur(&upc_e_sample(), HEIGHT);
    let width = (pixels.len() / HEIGHT) as u32;
    let mut encoded = Vec::new();
    let mut encoder = png::Encoder::new(&mut encoded, width, HEIGHT as u32);
    encoder.set_color(png::ColorType::Grayscale);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();

    let processor = PhotoProcessor::default();
    let truncated = encoded[..encoded.len() / 2].to_vec();
    assert!(matches!(
        processor.prepare(truncated).await,
        Err(PhotoError::Invalid)
    ));
    let photo = processor.prepare(encoded).await.unwrap();
    assert_eq!(photo.dimensions(), (width, HEIGHT as u32));
    let mut reader = png::Decoder::new(std::io::Cursor::new(photo.png()))
        .read_info()
        .unwrap();
    let mut luma = vec![0; pixels.len()];
    let info = reader.next_frame(&mut luma).unwrap();
    assert_eq!(info.color_type, png::ColorType::Grayscale);
    assert_eq!(info.buffer_size(), pixels.len());
    assert_eq!(
        decode(&luma, HEIGHT),
        Some(("UPC_E".into(), "01234505".into(), "00012000003455".into()))
    );
}

#[test]
fn decoded_upc_e_uses_expanded_catalog_key_without_losing_manual_fallback() {
    use caskhead::domain::{
        ReleaseId,
        catalog_matches::{CatalogChoice, CatalogMapping, CatalogMatches, match_catalog},
    };
    use std::num::NonZeroU32;

    let (_, scanned) = decode_code(&upc_e_sample(), HEIGHT).unwrap();
    let manual = match_catalog(&scanned, &[]);
    assert_eq!(manual.matches, CatalogMatches::Unknown);
    assert_eq!(manual.scanned.original(), "01234505");
    assert_eq!(manual.scanned.symbology(), Symbology::UpcE);

    let mapping = |ml| CatalogMapping {
        barcode: Barcode::new(Symbology::UpcA, "012000003455").unwrap(),
        choice: CatalogChoice {
            release_id: ReleaseId([3; 16]),
            package_ml: NonZeroU32::new(ml).unwrap(),
        },
    };
    let catalog = [mapping(750), mapping(700)];
    assert_eq!(
        match_catalog(&scanned, &catalog[..1]).matches,
        CatalogMatches::Single(catalog[0].choice)
    );
    assert_eq!(
        match_catalog(&scanned, &catalog).matches,
        CatalogMatches::Ambiguous(vec![catalog[1].choice, catalog[0].choice])
    );
}

#[test]
fn degraded_retail_codes_never_report_a_different_code() {
    let mut valid_cases = 0;
    for line in include_str!("../fixtures/retail-codes.txt").lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        let &[format, digits, gtin, modules] = fields.as_slice() else {
            panic!("malformed fixture: {line}");
        };
        if gtin == "reject" {
            continue;
        }
        valid_cases += 1;
        let expected = (format.to_owned(), digits.to_owned(), gtin.to_owned());
        let clear = raster(modules);
        assert_eq!(
            decode(&clear, HEIGHT),
            Some(expected.clone()),
            "clear {digits}"
        );
        assert_eq!(
            decode(&mild_blur(&clear, HEIGHT), HEIGHT),
            Some(expected.clone()),
            "mild blur {digits}"
        );
        // Glare destroys the central scanline but leaves other complete rows.
        assert_eq!(
            decode(&partial_glare(&clear, HEIGHT), HEIGHT),
            Some(expected.clone()),
            "glare {digits}"
        );
        if let Some(actual) = decode(&partial_obscuration(&clear, HEIGHT), HEIGHT) {
            assert_eq!(actual, expected, "obscuration {digits}");
        }
    }
    assert_eq!(valid_cases, 7);
}

#[test]
fn blank_raster_returns_no_code() {
    // No successful decode means the caller must fall back to manual entry;
    // there is no capture UI in this offline experiment.
    let unreadable = vec![255; 160 * HEIGHT];
    assert_eq!(decode(&unreadable, HEIGHT), None);
}

#[test]
fn offline_retail_codes() {
    let mut counts = (0, 0);
    for line in include_str!("../fixtures/retail-codes.txt").lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        let &[format, digits, gtin, modules] = fields.as_slice() else {
            panic!("malformed fixture: {line}");
        };
        let expected = if gtin == "reject" {
            counts.1 += 1;
            None
        } else {
            counts.0 += 1;
            Some((format.to_owned(), digits.to_owned(), gtin.to_owned()))
        };
        let pixels = raster(modules);
        assert_eq!(decode(&pixels, HEIGHT), expected, "{format} {digits}");
        let width = pixels.len() / HEIGHT;
        // Each row is identical, so one column of the rotated image is the original row.
        let sideways: Vec<_> = pixels[..width].iter().flat_map(|&p| [p; HEIGHT]).collect();
        assert_eq!(decode(&sideways, width), expected, "90° {format} {digits}");
        let reversed: Vec<_> = pixels.into_iter().rev().collect();
        assert_eq!(
            decode(&reversed, HEIGHT),
            expected,
            "180° {format} {digits}"
        );
    }
    assert_eq!(counts, (7, 4));
}
