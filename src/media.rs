//! Local PNG validation for photo storage and barcode scans.
//! Never pass through bytes from an upload as an asset.
use std::{
    io::{self, Cursor, Write},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

#[cfg(feature = "ocr")]
pub mod ocr;
mod scan;

/// Maximum encoded photo size in bytes. Also enforce this while reading a body.
pub const MAX_PHOTO_BYTES: usize = 10 * 1024 * 1024;
#[cfg(feature = "ocr")]
pub(crate) const LABEL_THUMBNAIL_SIDE: u32 = 192;
const MAX_PIXELS: u64 = 20_000_000;
const BUDGET: Duration = Duration::from_secs(10);

/// No path, metadata, image bytes or codec diagnostics in public errors.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PhotoError {
    /// Not a supported, complete raster image.
    #[error("expected a non-interlaced, still PNG image")]
    Invalid,
    /// Input, decoded image or re-encoded file exceeded limits.
    #[error("photo exceeds size limits")]
    TooLarge,
    /// Retry later instead of queueing more image buffers.
    #[error("photo processor is busy")]
    Busy,
    /// Processing exceeded the time budget.
    #[error("photo took too long to process")]
    Timeout,
    /// Worker or encoder failure.
    #[error("could not process photo")]
    Failed,
}

/// Freshly encoded PNG, without the original metadata or filename.
pub struct Photo {
    dimensions: (u32, u32),
    png: Vec<u8>,
}

impl Photo {
    /// Width and height in pixels.
    pub fn dimensions(&self) -> (u32, u32) {
        self.dimensions
    }

    /// Safe raster bytes for storage as `image/png`.
    pub fn png(&self) -> &[u8] {
        &self.png
    }
}

/// Create once at startup and share between clients. Clones share one worker slot.
#[derive(Clone)]
pub struct PhotoProcessor(Arc<Semaphore>);

impl Default for PhotoProcessor {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(1)))
    }
}

impl PhotoProcessor {
    /// Validate and re-encode a single bounded PNG on a Tokio blocking worker.
    ///
    /// ```no_run
    /// # async fn example(bytes: Vec<u8>) -> Result<(), caskhead::media::PhotoError> {
    /// let processor = caskhead::media::PhotoProcessor::default();
    /// let photo = processor.prepare(bytes).await?;
    /// assert!(photo.png().starts_with(b"\x89PNG"));
    /// # Ok(()) }
    /// ```
    pub async fn prepare(&self, input: Vec<u8>) -> Result<Photo, PhotoError> {
        self.prepare_raster(input, u32::MAX).await
    }

    #[cfg(feature = "ocr")]
    pub(crate) async fn label_thumbnail(&self, photo: &Photo) -> Result<Photo, PhotoError> {
        self.prepare_raster(photo.png.to_vec(), LABEL_THUMBNAIL_SIDE)
            .await
    }

    async fn prepare_raster(&self, input: Vec<u8>, max_side: u32) -> Result<Photo, PhotoError> {
        check_png_input(&input)?;
        let permit = self
            .0
            .clone()
            .try_acquire_owned()
            .map_err(|_| PhotoError::Busy)?;
        let deadline = Instant::now() + BUDGET;
        let worker = tokio::task::spawn_blocking(move || {
            // Cancellation or timeout of the caller must not release capacity
            // while the synchronous codec is still running.
            let _permit = permit;
            transcode_raster(&input, deadline, max_side)
        });
        tokio::time::timeout(BUDGET, worker)
            .await
            .map_err(|_| PhotoError::Timeout)?
            .map_err(|_| PhotoError::Failed)?
    }
}

fn check_png_input(input: &[u8]) -> Result<(), PhotoError> {
    if input.len() > MAX_PHOTO_BYTES {
        return Err(PhotoError::TooLarge);
    }
    if !input.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(PhotoError::Invalid);
    }
    Ok(())
}

fn check_time(deadline: Instant) -> Result<(), PhotoError> {
    if Instant::now() >= deadline {
        Err(PhotoError::Timeout)
    } else {
        Ok(())
    }
}

type PngReader<'cursor, 'input> = png::Reader<&'cursor mut Cursor<&'input [u8]>>;

fn open_png<'cursor, 'input>(
    cursor: &'cursor mut Cursor<&'input [u8]>,
    deadline: Instant,
) -> Result<PngReader<'cursor, 'input>, PhotoError> {
    check_time(deadline)?;
    check_png_input(cursor.get_ref())?;
    let mut options = png::DecodeOptions::default();
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    options.set_ignore_text_chunk(true);
    options.set_ignore_iccp_chunk(true);
    let mut decoder = png::Decoder::new_with_options(cursor, options);
    decoder.set_limits(png::Limits {
        bytes: 16 * 1024 * 1024,
    });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let header = decoder
        .read_header_info()
        .map_err(|_| PhotoError::Invalid)?;
    let (width, height) = (header.width, header.height);
    // Check before read_info allocates row buffers. Bound even a one-row image.
    if u64::from(width) * u64::from(height) > MAX_PIXELS || width > 131_072 {
        return Err(PhotoError::TooLarge);
    }
    if header.interlaced {
        return Err(PhotoError::Invalid);
    }
    check_time(deadline)?;
    let reader = decoder.read_info().map_err(|_| PhotoError::Invalid)?;
    check_still_png(reader.info())?;
    Ok(reader)
}

fn check_still_png(info: &png::Info<'_>) -> Result<(), PhotoError> {
    if info.animation_control.is_some() || info.frame_control.is_some() {
        return Err(PhotoError::Invalid);
    }
    Ok(())
}

fn read_png_rows(
    mut reader: PngReader<'_, '_>,
    deadline: Instant,
    mut consume: impl FnMut(&[u8]) -> Result<(), PhotoError>,
) -> Result<(), PhotoError> {
    for _ in 0..reader.info().height {
        check_time(deadline)?;
        let row = reader
            .next_row()
            .map_err(|_| PhotoError::Invalid)?
            .ok_or(PhotoError::Invalid)?;
        consume(row.data())?;
    }
    check_time(deadline)?;
    if reader
        .next_row()
        .map_err(|_| PhotoError::Invalid)?
        .is_some()
    {
        return Err(PhotoError::Invalid);
    }
    reader.finish().map_err(|_| PhotoError::Invalid)?;
    check_still_png(reader.info())
}

fn check_png_end(cursor: &Cursor<&[u8]>) -> Result<(), PhotoError> {
    if cursor.position() != cursor.get_ref().len() as u64 {
        return Err(PhotoError::Invalid);
    }
    Ok(())
}

#[cfg(test)]
fn transcode(input: &[u8], deadline: Instant) -> Result<Photo, PhotoError> {
    transcode_raster(input, deadline, u32::MAX)
}

fn transcode_raster(input: &[u8], deadline: Instant, max_side: u32) -> Result<Photo, PhotoError> {
    let mut cursor = Cursor::new(input);
    let reader = open_png(&mut cursor, deadline)?;
    let (width, height) = (reader.info().width, reader.info().height);
    let span = width.max(height);
    let scale = |side: u32| {
        ((u64::from(side) * u64::from(max_side.min(span))) / u64::from(span)).max(1) as u32
    };
    let (out_width, out_height) = (scale(width), scale(height));
    let mut output = LimitedOutput::default();
    let mut encoder = png::Encoder::new(&mut output, out_width, out_height);
    let (color, depth) = reader.output_color_type();
    encoder.set_color(color);
    encoder.set_depth(depth);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(encoding_error)?;
    let mut stream = writer.stream_writer().map_err(encoding_error)?;
    let (mut source_y, mut target_y) = (0, 0);
    let mut sampled = Vec::new();
    let source_index = |target, source, extent| {
        (u64::from(target) * u64::from(source) / u64::from(extent)) as usize
    };
    read_png_rows(reader, deadline, |row| {
        if width == out_width && height == out_height {
            return stream.write_all(row).map_err(io_error);
        }
        if target_y < out_height && source_y == source_index(target_y, height, out_height) {
            sampled.clear();
            let channels = color.samples();
            for x in 0..out_width {
                let start = source_index(x, width, out_width) * channels;
                let pixel = row
                    .get(start..start + channels)
                    .ok_or(PhotoError::Invalid)?;
                sampled.extend_from_slice(pixel);
            }
            stream.write_all(&sampled).map_err(io_error)?;
            target_y += 1;
        }
        source_y += 1;
        Ok(())
    })?;
    check_png_end(&cursor)?;
    stream.finish().map_err(encoding_error)?;
    writer.finish().map_err(encoding_error)?;
    check_time(deadline)?;
    Ok(Photo {
        dimensions: (out_width, out_height),
        png: output.bytes,
    })
}

/// Validate a still PNG and return only its dimensions and row-major luma.
/// Transparent pixels are composited over white; metadata is not returned.
fn scan_luma(input: &[u8], deadline: Instant) -> Result<(u32, u32, Vec<u8>), PhotoError> {
    let mut cursor = Cursor::new(input);
    let reader = open_png(&mut cursor, deadline)?;
    let (width, height) = (reader.info().width, reader.info().height);
    let (color, depth) = reader.output_color_type();
    if depth != png::BitDepth::Eight {
        return Err(PhotoError::Invalid);
    }

    check_time(deadline)?;
    let mut pixels = Vec::with_capacity(width as usize * height as usize);
    read_png_rows(reader, deadline, |row| {
        if row.len() != width as usize * color.samples() {
            return Err(PhotoError::Invalid);
        }
        append_luma(&mut pixels, color, row)
    })?;
    check_png_end(&cursor)?;
    check_time(deadline)?;
    Ok((width, height, pixels))
}

fn append_luma(pixels: &mut Vec<u8>, color: png::ColorType, row: &[u8]) -> Result<(), PhotoError> {
    use png::ColorType::{Grayscale, GrayscaleAlpha, Indexed, Rgb, Rgba};
    match color {
        Grayscale => pixels.extend_from_slice(row),
        GrayscaleAlpha => pixels.extend(
            row.as_chunks::<2>()
                .0
                .iter()
                .map(|&[gray, a]| over_white(gray, a)),
        ),
        Rgb => pixels.extend(
            row.as_chunks::<3>()
                .0
                .iter()
                .map(|&[r, g, b]| rgb_luma(r, g, b)),
        ),
        Rgba => pixels.extend(
            row.as_chunks::<4>()
                .0
                .iter()
                .map(|&[r, g, b, a]| over_white(rgb_luma(r, g, b), a)),
        ),
        Indexed => return Err(PhotoError::Invalid), // Normalization expands palettes.
    }
    Ok(())
}

fn rgb_luma(r: u8, g: u8, b: u8) -> u8 {
    // BT.601 luma, rounded to the nearest byte.
    let (r, g, b) = (u32::from(r), u32::from(g), u32::from(b));
    ((299 * r + 587 * g + 114 * b + 500) / 1000) as u8
}

fn over_white(luma: u8, alpha: u8) -> u8 {
    let alpha = u16::from(alpha);
    ((u16::from(luma) * alpha + 255 * (255 - alpha) + 127) / 255) as u8
}

// Compressed input size is not an upper bound on re-encoded size.
#[derive(Default)]
struct LimitedOutput {
    bytes: Vec<u8>,
    overflow: bool,
}

impl Write for LimitedOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.overflow || bytes.len() > MAX_PHOTO_BYTES - self.bytes.len() {
            // A stream buffer may flush on drop. Preserve any failure for
            // the outer PNG writer's explicit finish, including its IEND.
            self.overflow = true;
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn io_error(error: io::Error) -> PhotoError {
    match error.kind() {
        io::ErrorKind::FileTooLarge => PhotoError::TooLarge,
        _ => PhotoError::Failed,
    }
}

fn encoding_error(error: png::EncodingError) -> PhotoError {
    match error {
        png::EncodingError::IoError(e) => io_error(e),
        _ => PhotoError::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan_fixture(
        (width, height): (u32, u32),
        color: png::ColorType,
        depth: png::BitDepth,
        data: &[u8],
        configure: impl FnOnce(&mut png::Encoder<'_, &mut Vec<u8>>),
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        encoder.set_depth(depth);
        configure(&mut encoder);
        let mut writer = encoder.write_header().unwrap();
        if !data.is_empty() {
            writer.write_image_data(data).unwrap();
        }
        writer.finish().unwrap();
        bytes
    }

    #[test]
    fn scan_normalizes_color_and_composites_alpha_over_white() {
        use png::{BitDepth::*, ColorType::*};

        let deadline = Instant::now() + BUDGET;
        for (color, depth, data, expected) in [
            (
                Grayscale,
                One,
                &[0b1000_0000, 0b0100_0000][..],
                [255, 0, 0, 255],
            ),
            (
                Grayscale,
                Sixteen,
                &[1, 255, 73, 0, 216, 128, 254, 255],
                [1, 73, 216, 254],
            ),
            (
                GrayscaleAlpha,
                Eight,
                &[0, 0, 0, 128, 42, 255, 127, 128],
                [255, 127, 42, 191],
            ),
            (
                Rgb,
                Eight,
                &[255, 0, 0, 0, 255, 0, 0, 0, 255, 17, 17, 17],
                [76, 150, 29, 17],
            ),
            (
                Rgba,
                Eight,
                &[255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 0, 0, 0, 0, 255],
                [76, 202, 255, 0],
            ),
        ] {
            let input = scan_fixture((2, 2), color, depth, data, |_| {});
            assert_eq!(
                scan_luma(&input, deadline),
                Ok((2, 2, expected.to_vec())),
                "{color:?} {depth:?}"
            );
        }

        let palette = scan_fixture(
            (2, 2),
            Indexed,
            Two,
            &[0b0001_0000, 0b1011_0000],
            |encoder| {
                encoder.set_palette([255, 0, 0, 0, 255, 0, 0, 0, 255, 17, 17, 17].to_vec());
                encoder.set_trns([255, 128, 0].to_vec());
            },
        );
        assert_eq!(
            scan_luma(&palette, deadline),
            Ok((2, 2, vec![76, 202, 255, 17]))
        );
    }

    #[test]
    fn scan_requires_a_complete_still_png_with_valid_checksums() {
        let good = scan_fixture(
            (1, 1),
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &[31],
            |encoder| {
                encoder
                    .add_text_chunk("Comment".into(), "synthetic".into())
                    .unwrap();
            },
        );
        let animated = scan_fixture(
            (1, 1),
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &[31],
            |encoder| {
                encoder.set_animated(1, 0).unwrap();
            },
        );
        let mut interlaced = good.clone();
        // A single pixel uses the same scanline in Adam7's single nonempty pass.
        interlaced[28..33].copy_from_slice(&[1, 77, 121, 171, 195]);
        let deadline = Instant::now() + BUDGET;
        assert_eq!(scan_luma(&good, deadline), Ok((1, 1, vec![31])));
        for input in [
            b"<svg/>".to_vec(),
            good[..good.len() - 1].to_vec(),
            [good.as_slice(), b"trailing"].concat(),
            animated,
            interlaced,
        ] {
            assert_eq!(scan_luma(&input, deadline), Err(PhotoError::Invalid));
        }
        for kind in [b"IDAT", b"tEXt", b"IEND"] {
            let mut corrupt = good.clone();
            let offset = good.windows(4).position(|w| w == kind).unwrap();
            let size = u32::from_be_bytes(good[offset - 4..offset].try_into().unwrap()) as usize;
            corrupt[offset + 4 + size] ^= 1; // Corrupt only the chunk CRC.
            assert_eq!(
                scan_luma(&corrupt, deadline),
                Err(PhotoError::Invalid),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn scan_enforces_encoded_pixel_width_and_time_limits() {
        let deadline = Instant::now() + BUDGET;
        for dimensions in [(5000, 4001), (131_073, 1)] {
            let input = scan_fixture(
                dimensions,
                png::ColorType::Grayscale,
                png::BitDepth::Eight,
                &[],
                |_| {},
            );
            assert_eq!(scan_luma(&input, deadline), Err(PhotoError::TooLarge));
        }
        assert_eq!(
            scan_luma(&vec![0; MAX_PHOTO_BYTES + 1], deadline),
            Err(PhotoError::TooLarge)
        );
        assert_eq!(scan_luma(&[], Instant::now()), Err(PhotoError::Timeout));
    }

    #[tokio::test]
    async fn busy_worker_does_not_queue_more_input() {
        let processor = PhotoProcessor::default();
        let _permit = processor.0.try_acquire().unwrap();
        assert!(matches!(
            processor
                .clone()
                .prepare(b"\x89PNG\r\n\x1a\n".to_vec())
                .await,
            Err(PhotoError::Busy)
        ));
    }

    #[test]
    fn enforces_deadline_and_output_cap() {
        assert!(matches!(
            transcode(&[], Instant::now()),
            Err(PhotoError::Timeout)
        ));
        let mut output = LimitedOutput::default();
        output.bytes.resize(MAX_PHOTO_BYTES - 1, 0);
        output.write_all(&[1]).unwrap();
        assert_eq!(
            io_error(output.write_all(&[2]).unwrap_err()),
            PhotoError::TooLarge
        );
        assert_eq!(output.bytes.len(), MAX_PHOTO_BYTES);

        // Even if a buffered chunk fails on drop, a later, smaller IEND
        // must not make a truncated image appear successful.
        let mut almost_full = LimitedOutput::default();
        almost_full.bytes.resize(MAX_PHOTO_BYTES - 12, 0);
        assert!(almost_full.write_all(&[0; 13]).is_err());
        assert!(almost_full.write_all(&[0; 12]).is_err());
    }
}
