//! Phase 00 decoder experiment. Only fixed, synthetic inputs; no upload surface.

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

// Expand only a decoder-confirmed UPC-E. Eight digits alone could also be EAN-8.
fn expand_upce(digits: &str) -> String {
    assert_eq!(digits.len(), 8);
    assert!(digits.bytes().all(|b| b.is_ascii_digit()));
    let check = &digits[7..];
    match &digits[6..7] {
        f @ ("0" | "1" | "2") => format!("{}{f}0000{}{check}", &digits[..3], &digits[3..6]),
        "3" => format!("{}00000{}{check}", &digits[..4], &digits[4..6]),
        "4" => format!("{}00000{}{check}", &digits[..5], &digits[5..6]),
        _ => format!("{}0000{}", &digits[..6], &digits[6..]),
    }
}

fn decode(pixels: &[u8], height: usize) -> Option<(String, String, String)> {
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
    let raw = result.getText();
    let full = if *format == UPC_E {
        expand_upce(raw)
    } else {
        raw.to_owned()
    };
    Some((
        format!("{format:?}"),
        raw.to_owned(),
        format!("{full:0>14}"),
    ))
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
