//! Bounded, in-memory barcode scanning without storing the source image.
use super::{PhotoError, PhotoProcessor, check_png_input, check_time, scan_luma};
use crate::{domain::Barcode, retail::decode_luma};
use std::time::{Duration, Instant};

const SCAN_BUDGET: Duration = Duration::from_secs(5);

impl PhotoProcessor {
    /// Scan a still, non-interlaced PNG for a supported retail barcode offline.
    ///
    /// Returns `Ok(None)` for a valid PNG with no readable UPC/EAN code or
    /// conflicting codes on sampled lines. Uses the same input limits as
    /// [`Self::prepare`] (including 10 MiB encoded and 20 million pixels) and
    /// shares its worker slot. After checking input size and signature, it
    /// returns [`PhotoError::Busy`] if the slot is occupied.
    ///
    /// The five-second deadline includes time in the blocking executor's queue.
    /// Synchronous decoding is not preemptible: a timed-out or cancelled scan
    /// still occupies the slot until the worker exits. No files are written,
    /// and no image bytes or metadata are retained after the scan worker exits.
    ///
    /// ```no_run
    /// # async fn example(bytes: Vec<u8>) -> Result<(), caskhead::media::PhotoError> {
    /// let processor = caskhead::media::PhotoProcessor::default();
    /// if let Some(code) = processor.scan_png(bytes).await? {
    ///     assert_eq!(code.gtin14().len(), 14);
    /// }
    /// # Ok(()) }
    /// ```
    pub async fn scan_png(&self, input: Vec<u8>) -> Result<Option<Barcode>, PhotoError> {
        self.scan_png_until(input, Instant::now() + SCAN_BUDGET)
            .await
    }

    async fn scan_png_until(
        &self,
        input: Vec<u8>,
        deadline: Instant,
    ) -> Result<Option<Barcode>, PhotoError> {
        check_png_input(&input)?;
        let permit = self
            .0
            .clone()
            .try_acquire_owned()
            .map_err(|_| PhotoError::Busy)?;
        let worker = tokio::task::spawn_blocking(move || {
            // Dropping the caller's join handle must not hand out another slot
            // while this job owns the input or is still decoding it.
            let _permit = permit;
            decode_png(input, deadline)
        });
        let result = tokio::time::timeout_at(deadline.into(), worker)
            .await
            .map_err(|_| PhotoError::Timeout)?;
        // A ready worker can win the timer race even when polled after expiry.
        check_time(deadline)?;
        result.map_err(|_| PhotoError::Failed)?
    }
}

fn decode_png(input: Vec<u8>, deadline: Instant) -> Result<Option<Barcode>, PhotoError> {
    check_time(deadline)?;
    let (width, height, pixels) = scan_luma(&input, deadline)?;
    drop(input);
    check_time(deadline)?;
    let code = decode_luma(width, height, &pixels);
    check_time(deadline)?;
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::{
        super::{MAX_PHOTO_BYTES, PhotoError, PhotoProcessor},
        decode_png,
    };
    use crate::domain::Symbology;
    use std::{
        future::Future,
        sync::mpsc,
        task::{Context, Waker},
        time::{Duration, Instant},
    };
    use tokio::{
        runtime::{Builder, Runtime},
        task::JoinHandle,
    };

    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

    fn runtime() -> Runtime {
        Builder::new_current_thread()
            .enable_time()
            .max_blocking_threads(1)
            .build()
            .unwrap()
    }

    fn encode_gray(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
        let mut encoded = Vec::new();
        let mut encoder = png::Encoder::new(&mut encoded, width, height);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        encoded
    }

    fn upc_e_png() -> Vec<u8> {
        let modules = include_str!("../../fixtures/retail-codes.txt")
            .lines()
            .find(|line| line.starts_with("UPC_E 01234505 "))
            .unwrap()
            .split_ascii_whitespace()
            .nth(3)
            .unwrap();
        let mut row = vec![255; 36];
        for module in modules.bytes() {
            row.extend([if module == b'1' { 0 } else { 255 }; 3]);
        }
        row.extend([255; 36]);
        encode_gray(row.len() as u32, 80, &row.repeat(80))
    }

    #[test]
    fn scans_valid_png_and_distinguishes_no_code_from_malformed() {
        runtime().block_on(async {
            let processor = PhotoProcessor::default();
            let encoded = upc_e_png();
            let barcode = processor.scan_png(encoded.clone()).await.unwrap().unwrap();
            assert_eq!(barcode.symbology(), Symbology::UpcE);
            assert_eq!(barcode.original(), "01234505");
            assert_eq!(barcode.gtin14(), "00012000003455");

            let blank = encode_gray(160, 80, &[255; 160 * 80]);
            assert_eq!(processor.scan_png(blank).await, Ok(None));
            // Read the whole PNG even when its pixels contain a known code.
            let truncated = encoded[..encoded.len() - 1].to_vec();
            let mut trailing = encoded;
            trailing.push(0);
            for invalid in [SIGNATURE.to_vec(), truncated, trailing] {
                assert_eq!(processor.scan_png(invalid).await, Err(PhotoError::Invalid));
            }
        });
    }

    #[test]
    fn validates_encoded_input_before_trying_the_shared_slot() {
        runtime().block_on(async {
            let processor = PhotoProcessor::default();
            let _permit = processor.0.try_acquire().unwrap();
            let scan = processor.clone();
            assert_eq!(
                scan.scan_png(vec![0; MAX_PHOTO_BYTES + 1]).await,
                Err(PhotoError::TooLarge)
            );
            assert_eq!(scan.scan_png(vec![0]).await, Err(PhotoError::Invalid));
            let mut at_limit = vec![0; MAX_PHOTO_BYTES];
            at_limit[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
            assert_eq!(scan.scan_png(at_limit).await, Err(PhotoError::Busy));
        });
    }

    #[test]
    fn expired_worker_rejects_before_reading_png() {
        assert_eq!(
            decode_png(SIGNATURE.to_vec(), Instant::now()),
            Err(PhotoError::Timeout)
        );
    }

    // The receiver keeps the runtime's sole blocking thread occupied; dropping
    // the sender releases it even if an assertion unwinds the test.
    fn occupy_blocking_thread() -> (mpsc::Sender<()>, JoinHandle<()>) {
        let (release, wait) = mpsc::channel();
        let blocker = tokio::task::spawn_blocking(move || {
            let _ = wait.recv();
        });
        (release, blocker)
    }

    async fn assert_slot_released(
        processor: &PhotoProcessor,
        release: mpsc::Sender<()>,
        blocker: JoinHandle<()>,
    ) {
        drop(release);
        blocker.await.unwrap();
        let _permit = tokio::time::timeout(Duration::from_secs(5), processor.0.acquire())
            .await
            .expect("scan did not release its slot")
            .unwrap();
    }

    #[test]
    fn queue_time_counts_and_caller_timeout_does_not_release_slot() {
        runtime().block_on(async {
            let processor = PhotoProcessor::default();
            let (release, blocker) = occupy_blocking_thread();
            let result = tokio::time::timeout(
                Duration::from_secs(5),
                processor.scan_png_until(SIGNATURE.to_vec(), Instant::now()),
            )
            .await
            .expect("scan waited for the blocking queue");
            assert_eq!(result, Err(PhotoError::Timeout));
            assert_eq!(
                processor.clone().scan_png(SIGNATURE.to_vec()).await,
                Err(PhotoError::Busy)
            );
            assert_slot_released(&processor, release, blocker).await;
        });
    }

    #[test]
    fn cancelling_a_queued_scan_does_not_release_slot_to_prepare() {
        runtime().block_on(async {
            let processor = PhotoProcessor::default();
            let (release, blocker) = occupy_blocking_thread();
            let scan = processor.clone();
            let mut pending = Box::pin(scan.scan_png(SIGNATURE.to_vec()));
            assert!(
                pending
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
            drop(pending);
            assert!(matches!(
                processor.prepare(SIGNATURE.to_vec()).await,
                Err(PhotoError::Busy)
            ));
            assert_slot_released(&processor, release, blocker).await;
        });
    }
}
