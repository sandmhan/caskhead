//! Offline decoder and catalog checks. Only fixed, synthetic inputs; no upload surface.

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

use caskhead::domain::{Barcode, Symbology};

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

#[test]
fn decoded_upc_e_uses_expanded_catalog_key_without_losing_manual_fallback() {
    use caskhead::domain::{
        ReleaseId,
        catalog_matches::{CatalogChoice, CatalogMapping, CatalogMatches, match_catalog},
    };
    use std::num::NonZeroU32;

    let modules = include_str!("../fixtures/retail-codes.txt")
        .lines()
        .find(|line| line.starts_with("UPC_E 01234505 "))
        .unwrap()
        .split_whitespace()
        .nth(3)
        .unwrap();
    let (_, scanned) = decode_code(&raster(modules), HEIGHT).unwrap();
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
