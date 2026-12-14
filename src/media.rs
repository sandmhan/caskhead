//! Local photo validation. Never pass through bytes from an upload as an asset.
use std::{
    io::{self, Cursor, Write},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

/// Maximum encoded photo size in bytes. Also enforce this while reading a body.
pub const MAX_PHOTO_BYTES: usize = 10 * 1024 * 1024;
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
        if input.len() > MAX_PHOTO_BYTES {
            return Err(PhotoError::TooLarge);
        }
        if !input.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(PhotoError::Invalid);
        }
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
            transcode(&input, deadline)
        });
        tokio::time::timeout(BUDGET, worker)
            .await
            .map_err(|_| PhotoError::Timeout)?
            .map_err(|_| PhotoError::Failed)?
    }
}

fn check_time(deadline: Instant) -> Result<(), PhotoError> {
    if Instant::now() >= deadline {
        Err(PhotoError::Timeout)
    } else {
        Ok(())
    }
}

fn transcode(input: &[u8], deadline: Instant) -> Result<Photo, PhotoError> {
    check_time(deadline)?;
    let mut cursor = Cursor::new(input);
    let mut options = png::DecodeOptions::default();
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    options.set_ignore_text_chunk(true);
    options.set_ignore_iccp_chunk(true);
    let mut decoder = png::Decoder::new_with_options(&mut cursor, options);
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
    let mut reader = decoder.read_info().map_err(|_| PhotoError::Invalid)?;
    if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
        return Err(PhotoError::Invalid);
    }

    let mut output = LimitedOutput::default();
    let mut encoder = png::Encoder::new(&mut output, width, height);
    let (color, depth) = reader.output_color_type();
    encoder.set_color(color);
    encoder.set_depth(depth);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(encoding_error)?;
    let mut stream = writer.stream_writer().map_err(encoding_error)?;
    for _ in 0..height {
        check_time(deadline)?;
        let row = reader
            .next_row()
            .map_err(|_| PhotoError::Invalid)?
            .ok_or(PhotoError::Invalid)?;
        stream.write_all(row.data()).map_err(io_error)?;
    }
    if reader
        .next_row()
        .map_err(|_| PhotoError::Invalid)?
        .is_some()
    {
        return Err(PhotoError::Invalid);
    }
    reader.finish().map_err(|_| PhotoError::Invalid)?;
    if cursor.position() != input.len() as u64 {
        return Err(PhotoError::Invalid);
    }
    stream.finish().map_err(encoding_error)?;
    writer.finish().map_err(encoding_error)?;
    check_time(deadline)?;
    Ok(Photo {
        dimensions: (width, height),
        png: output.bytes,
    })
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
