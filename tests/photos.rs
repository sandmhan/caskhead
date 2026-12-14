//! Synthetic pixels and invalid byte strings only; no image files or paths.
use caskhead::media::{PhotoError, PhotoProcessor};
use std::io::Cursor;

fn fixture(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .add_text_chunk("Comment".into(), "private-label".into())
        .unwrap();
    let mut writer = encoder.write_header().unwrap();
    if !pixels.is_empty() {
        writer.write_image_data(pixels).unwrap();
    }
    writer.finish().unwrap();
    bytes
}

#[tokio::test]
async fn reencodes_only_pixels() {
    let pixels = [255, 0, 7, 0, 0, 0, 0, 255, 13, 1, 2, 3];
    let input = fixture(2, 2, &pixels);
    assert!(input.windows(13).any(|w| w == b"private-label"));
    let photo = PhotoProcessor::default().prepare(input).await.unwrap();
    assert_eq!(photo.dimensions(), (2, 2));
    assert!(!photo.png().windows(13).any(|w| w == b"private-label"));
    let mut reader = png::Decoder::new(Cursor::new(photo.png()))
        .read_info()
        .unwrap();
    let mut decoded = [0; 12];
    let frame = reader.next_frame(&mut decoded).unwrap();
    assert_eq!((frame.width, frame.height), (2, 2));
    assert_eq!(decoded, pixels);
    reader.finish().unwrap();
}

#[tokio::test]
async fn roundtrips_multiple_chunks_and_rejects_animation() {
    // Reproducible noise makes the compressed output cross stream buffers.
    let mut state = 1_u32;
    let pixels: Vec<u8> = (0..256 * 256 * 3)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 24) as u8
        })
        .collect();
    let processor = PhotoProcessor::default();
    let photo = processor.prepare(fixture(256, 256, &pixels)).await.unwrap();
    assert!(photo.png().len() > 64 * 1024);
    let mut reader = png::Decoder::new(Cursor::new(photo.png()))
        .read_info()
        .unwrap();
    let mut decoded = vec![0; pixels.len()];
    reader.next_frame(&mut decoded).unwrap();
    reader.finish().unwrap();
    assert_eq!(decoded, pixels);

    let mut animated = Vec::new();
    let mut encoder = png::Encoder::new(&mut animated, 1, 1);
    encoder.set_animated(2, 0).unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[0]).unwrap();
    writer.write_image_data(&[255]).unwrap();
    writer.finish().unwrap();
    assert!(matches!(
        processor.prepare(animated).await,
        Err(PhotoError::Invalid)
    ));
}

#[tokio::test]
async fn rejects_malformed_or_disguised_files() {
    let processor = PhotoProcessor::default();
    let good = fixture(1, 1, &[10, 20, 30]);
    let mut corrupt = good.clone();
    let idat = corrupt.windows(4).position(|w| w == b"IDAT").unwrap();
    corrupt[idat + 4] ^= 1;
    for input in [
        vec![],
        b"<svg/>".to_vec(),
        b"<html>".to_vec(),
        b"\x89PNG\r\n\x1a\n<html>".to_vec(),
        corrupt,
        good[..good.len() - 1].to_vec(),
        [good.as_slice(), b"<svg/>"].concat(),
        fixture(1, 1, &[]),
    ] {
        assert!(matches!(
            processor.prepare(input).await,
            Err(PhotoError::Invalid)
        ));
    }
    processor.prepare(good).await.unwrap();
}

#[tokio::test]
async fn rejects_size_before_decoding_pixels() {
    let processor = PhotoProcessor::default();
    for input in [
        vec![0; 10 * 1024 * 1024 + 1],
        fixture(5000, 4001, &[]),
        fixture(131073, 1, &[]),
        fixture(65536, 65536, &[]),
    ] {
        assert!(matches!(
            processor.prepare(input).await,
            Err(PhotoError::TooLarge)
        ));
    }
}
