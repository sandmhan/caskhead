//! Synthetic, in-memory PNGs exercising the offline scan boundary.
use caskhead::{
    domain::Symbology,
    media::{PhotoError, PhotoProcessor},
};

const HEIGHT: usize = 80;

fn raster(modules: &str) -> (usize, usize, Vec<u8>) {
    let mut row = vec![255; 36];
    for module in modules.bytes() {
        row.extend(
            [match module {
                b'0' => 255,
                b'1' => 0,
                _ => panic!("invalid fixture module"),
            }; 3],
        );
    }
    row.extend([255; 36]);
    (row.len(), HEIGHT, row.repeat(HEIGHT))
}

fn rotate(width: usize, height: usize, pixels: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut result = vec![0; pixels.len()];
    for y in 0..height {
        for x in 0..width {
            result[x * height + (height - 1 - y)] = pixels[y * width + x];
        }
    }
    (height, width, result)
}

fn png(width: usize, height: usize, color: png::ColorType, pixels: &[u8]) -> Vec<u8> {
    let mut encoded = Vec::new();
    let mut encoder = png::Encoder::new(&mut encoded, width as u32, height as u32);
    encoder.set_color(color);
    encoder
        .add_text_chunk("Comment".into(), "synthetic private metadata".into())
        .unwrap();
    let mut writer = encoder.write_header().unwrap();
    if !pixels.is_empty() {
        writer.write_image_data(pixels).unwrap();
    }
    writer.finish().unwrap();
    encoded
}

fn symbology(format: &str) -> Symbology {
    match format {
        "UPC_A" => Symbology::UpcA,
        "UPC_E" => Symbology::UpcE,
        "EAN_8" => Symbology::Ean8,
        "EAN_13" => Symbology::Ean13,
        _ => panic!("unknown fixture symbology: {format}"),
    }
}

#[tokio::test]
async fn retail_fixtures_preserve_format_digits_and_gtin_at_each_orientation() {
    let processor = PhotoProcessor::default();
    let mut counts = (0, 0);
    for line in include_str!("../fixtures/retail-codes.txt").lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        let &[format, digits, gtin, modules] = fields.as_slice() else {
            panic!("malformed fixture: {line}");
        };
        if gtin == "reject" {
            counts.1 += 1;
        } else {
            counts.0 += 1;
        }
        let (mut width, mut height, mut pixels) = raster(modules);
        for angle in [0, 90, 180, 270] {
            let encoded = png(width, height, png::ColorType::Grayscale, &pixels);
            let result = processor
                .scan_png(encoded)
                .await
                .unwrap_or_else(|error| panic!("{format} {digits}, {angle} degrees: {error}"));
            if gtin == "reject" {
                assert!(result.is_none(), "bad checksum {format} {digits}, {angle}");
            } else {
                let code = result.unwrap_or_else(|| panic!("missing {format} {digits}, {angle}"));
                assert_eq!(code.symbology(), symbology(format), "{digits}, {angle}");
                assert_eq!(code.original(), digits, "{format}, {angle}");
                assert_eq!(code.gtin14(), gtin, "{format} {digits}, {angle}");
            }
            (width, height, pixels) = rotate(width, height, &pixels);
        }
    }
    assert_eq!(counts, (7, 4));
}

#[tokio::test]
async fn blank_and_fully_transparent_hidden_bars_are_not_codes() {
    let processor = PhotoProcessor::default();
    let blank = png(160, HEIGHT, png::ColorType::Grayscale, &[255; 160 * HEIGHT]);
    assert!(processor.scan_png(blank).await.unwrap().is_none());

    let modules = include_str!("../fixtures/retail-codes.txt")
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(3)
        .unwrap();
    let (width, height, luma) = raster(modules);
    // The underlying RGB is a complete barcode, but every pixel is transparent.
    // Compositing against white must make it indistinguishable from blank.
    let rgba: Vec<_> = luma.iter().flat_map(|&p| [p, p, p, 0]).collect();
    let encoded = png(width, height, png::ColorType::Rgba, &rgba);
    assert!(processor.scan_png(encoded.clone()).await.unwrap().is_none());

    // The shared PNG validator must not apply scan compositing to stored photos.
    let photo = processor.prepare(encoded).await.unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(photo.png()))
        .read_info()
        .unwrap();
    let mut restored = vec![0; rgba.len()];
    let frame = reader.next_frame(&mut restored).unwrap();
    reader.finish().unwrap();
    assert_eq!(frame.color_type, png::ColorType::Rgba);
    assert_eq!(restored, rgba);
    let canonical = processor.prepare(photo.png().to_vec()).await.unwrap();
    assert_eq!(canonical.png(), photo.png());

    // An opaque alpha channel must not suppress an otherwise valid barcode.
    let opaque: Vec<_> = luma.iter().flat_map(|&p| [p, p, p, 255]).collect();
    let code = processor
        .scan_png(png(width, height, png::ColorType::Rgba, &opaque))
        .await
        .unwrap()
        .expect("opaque barcode");
    assert_eq!(code.symbology(), Symbology::UpcA);
    assert_eq!(code.original(), "001234567895");
    assert_eq!(code.gtin14(), "00001234567895");
}

#[tokio::test]
async fn invalid_images_are_errors_not_blank_results() {
    let processor = PhotoProcessor::default();
    let good = png(1, 1, png::ColorType::Grayscale, &[255]);
    let mut bad_idat = good.clone();
    let idat = bad_idat.windows(4).position(|w| w == b"IDAT").unwrap();
    bad_idat[idat + 4] ^= 1;
    let mut bad_text_crc = good.clone();
    let text = bad_text_crc.windows(4).position(|w| w == b"tEXt").unwrap();
    let length = u32::from_be_bytes(bad_text_crc[text - 4..text].try_into().unwrap()) as usize;
    bad_text_crc[text + 4 + length] ^= 1;
    let mut bad_iend_crc = good.clone();
    let iend = bad_iend_crc.windows(4).position(|w| w == b"IEND").unwrap();
    bad_iend_crc[iend + 4] ^= 1;
    let mut animated = Vec::new();
    let mut encoder = png::Encoder::new(&mut animated, 1, 1);
    encoder.set_animated(2, 0).unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[0]).unwrap();
    writer.write_image_data(&[255]).unwrap();
    writer.finish().unwrap();
    for (name, input) in [
        ("empty", vec![]),
        ("non-PNG", b"<svg/>".to_vec()),
        ("malformed", b"\x89PNG\r\n\x1a\n<html>".to_vec()),
        ("truncated", good[..good.len() - 1].to_vec()),
        ("truncated image", good[..good.len() / 2].to_vec()),
        ("trailing bytes", [good.as_slice(), b"extra"].concat()),
        ("IDAT damage", bad_idat),
        ("ancillary CRC", bad_text_crc),
        ("IEND CRC", bad_iend_crc),
        ("animated", animated),
        ("missing pixels", png(1, 1, png::ColorType::Grayscale, &[])),
    ] {
        assert!(
            matches!(processor.scan_png(input).await, Err(PhotoError::Invalid)),
            "{name}"
        );
    }
    assert!(processor.scan_png(good).await.unwrap().is_none());
}

#[tokio::test]
async fn size_limits_are_errors_even_when_image_data_is_missing() {
    let processor = PhotoProcessor::default();
    for (name, input) in [
        ("encoded", vec![0; 10 * 1024 * 1024 + 1]),
        ("pixels", png(5000, 4001, png::ColorType::Grayscale, &[])),
        ("width", png(131073, 1, png::ColorType::Grayscale, &[])),
        (
            "dimensions",
            png(65536, 65536, png::ColorType::Grayscale, &[]),
        ),
    ] {
        assert!(
            matches!(processor.scan_png(input).await, Err(PhotoError::TooLarge)),
            "{name}"
        );
    }
}
