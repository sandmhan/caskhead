//! Optional local label OCR for validated, re-encoded PNGs (`ocr` feature).
//! This library adapter does not configure or expose a server endpoint.

use super::Photo;
use crate::domain::label_suggestions::{LabelSuggestions, suggest_label};
use std::{path::PathBuf, sync::Arc};
use tokio::sync::Semaphore;

mod process;

/// OCR failures without paths, image bytes, label text or process diagnostics.
#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub enum OcrError {
    /// Invalid configuration or the configured OCR engine is unavailable.
    #[error("label OCR is unavailable")]
    Unavailable,
    /// OCR did not run to completion successfully.
    #[error("could not read label")]
    Failed,
    /// OCR exceeded its process time budget.
    #[error("label OCR took too long")]
    Timeout,
    /// The recognized text was invalid or exceeded its size limit.
    #[error("invalid label OCR output")]
    Output,
    /// Another job owns the adapter's only slot. Retry or enter details manually.
    #[error("label OCR is busy")]
    Busy,
}

/// Untrusted OCR output for explicit review, not a selected or saved label.
pub struct LabelReview {
    /// Original recognized text. Render as plain text and keep unchanged for spans.
    pub text: String,
    /// All tentative suggestions in source order, including conflicts.
    pub suggestions: LabelSuggestions,
}

/// Opt-in adapter for a local Tesseract executable and English (`eng`) language data.
/// Create one instance per service and share its single worker slot by cloning it.
#[derive(Clone)]
pub struct Tesseract {
    executable: PathBuf,
    tessdata: PathBuf,
    slot: Arc<Semaphore>,
}

impl Tesseract {
    /// Configure OCR with trusted absolute paths to the executable and tessdata
    /// directory containing `eng.traineddata`. Never accept either path from a
    /// request or uploaded photo. Use the trusted engine itself, not a wrapper:
    /// timeout cleanup covers only the direct child. This does not probe the
    /// installation, run the executable or download data.
    ///
    /// # Errors
    ///
    /// Returns [`OcrError::Unavailable`] if either path is not absolute.
    pub fn new(executable: PathBuf, tessdata: PathBuf) -> Result<Self, OcrError> {
        if !executable.is_absolute() || !tessdata.is_absolute() {
            return Err(OcrError::Unavailable);
        }
        Ok(Self {
            executable,
            tessdata,
            slot: Arc::new(Semaphore::new(1)),
        })
    }

    /// Read only the re-encoded PNG and return original text and suggestions.
    /// No photo is saved, no suggestion is selected and the collection is not
    /// changed. Cancelling an admitted call does not interrupt the subprocess or
    /// free its slot early. A Tokio task owns the PNG copy and the slot until
    /// process cleanup finishes.
    ///
    /// # Errors
    ///
    /// Returns [`OcrError::Busy`] immediately rather than queueing behind another
    /// OCR call. Unavailable, failed, timed-out or invalid output returns an error
    /// rather than a partial review. Callers should keep manual entry available.
    ///
    /// # Panics
    ///
    /// Polling an admitted call outside a Tokio runtime panics.
    pub async fn read(&self, photo: &Photo) -> Result<LabelReview, OcrError> {
        self.read_with(photo, |executable, tessdata, png| async move {
            process::recognize(&executable, &tessdata, &png).await
        })
        .await
    }

    async fn read_with<F>(
        &self,
        photo: &Photo,
        recognize: impl FnOnce(PathBuf, PathBuf, Vec<u8>) -> F + Send + 'static,
    ) -> Result<LabelReview, OcrError>
    where
        F: Future<Output = Result<String, OcrError>> + Send + 'static,
    {
        let permit = Arc::clone(&self.slot)
            .try_acquire_owned()
            .map_err(|_| OcrError::Busy)?;
        let executable = self.executable.clone();
        let tessdata = self.tessdata.clone();
        let png = photo.png().to_vec();
        tokio::spawn(async move {
            // The detached worker, not the caller's future, owns admission.
            let _permit = permit;
            let text = recognize(executable, tessdata, png).await?;
            let suggestions = suggest_label(Some(&text)).map_err(|_| OcrError::Output)?;
            Ok(LabelReview { text, suggestions })
        })
        .await
        .map_err(|_| OcrError::Failed)?
    }
}

#[cfg(test)]
mod tests {
    use super::{OcrError, Tesseract};
    use crate::{
        domain::label_suggestions::MAX_OCR_BYTES,
        media::{Photo, PhotoProcessor},
    };
    use std::{
        future::Future,
        path::PathBuf,
        task::{Context, Poll, Waker},
        time::Duration,
    };
    use tokio::sync::oneshot;

    fn paths() -> (PathBuf, PathBuf) {
        let cwd = std::env::current_dir().unwrap();
        (
            cwd.join("synthetic-tesseract"),
            cwd.join("synthetic-tessdata"),
        )
    }

    async fn photo_with_metadata() -> (Vec<u8>, Photo) {
        let mut upload = Vec::new();
        let mut encoder = png::Encoder::new(&mut upload, 1, 1);
        encoder.set_color(png::ColorType::Grayscale);
        encoder
            .add_text_chunk("Comment".into(), "synthetic upload metadata".into())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[127]).unwrap();
        writer.finish().unwrap();
        let photo = PhotoProcessor::default()
            .prepare(upload.clone())
            .await
            .unwrap();
        (upload, photo)
    }

    #[test]
    fn rejects_each_relative_path_without_probing_absolute_paths() {
        let (executable, tessdata) = paths();
        for (relative_executable, relative_tessdata) in [
            (PathBuf::from("tesseract"), tessdata.clone()),
            (executable.clone(), PathBuf::from("./tessdata")),
        ] {
            assert!(matches!(
                Tesseract::new(relative_executable, relative_tessdata),
                Err(OcrError::Unavailable)
            ));
        }
        assert!(Tesseract::new(executable, tessdata).is_ok());
    }

    #[tokio::test]
    async fn recognizes_only_reencoded_png_and_returns_unselected_review() {
        const TEXT: &str = "Name: Sample <Rye>\n12 years\n40%\n46.25%\n75 cl\n";
        let (upload, photo) = photo_with_metadata().await;
        assert!(upload.windows(4).any(|w| w == b"tEXt"));
        assert!(!photo.png().windows(4).any(|w| w == b"tEXt"));
        let expected_png = photo.png().to_vec();
        let (executable, tessdata) = paths();
        let ocr = Tesseract::new(executable.clone(), tessdata.clone()).unwrap();
        let review = ocr
            .read_with(&photo, move |command, data, png| async move {
                assert_eq!(command, executable);
                assert_eq!(data, tessdata);
                assert_eq!(png, expected_png);
                Ok(TEXT.to_owned())
            })
            .await
            .unwrap();
        assert_eq!(review.text, TEXT);
        let suggestions = review.suggestions;
        assert_eq!(suggestions.names[0].value, "Sample <Rye>");
        assert_eq!(suggestions.age_years[0].value, 12);
        assert_eq!(suggestions.volume[0].value, 750);
        let abv = suggestions
            .abv
            .iter()
            .map(|candidate| (&review.text[candidate.source.clone()], candidate.value))
            .collect::<Vec<_>>();
        assert_eq!(abv, [("40%", 4000), ("46.25%", 4625)]);
    }

    #[tokio::test]
    async fn rejects_oversized_text_and_preserves_process_timeout() {
        let (_, photo) = photo_with_metadata().await;
        let (executable, tessdata) = paths();
        let ocr = Tesseract::new(executable, tessdata).unwrap();
        let result = ocr
            .read_with(&photo, |_, _, _| async {
                Ok("x".repeat(MAX_OCR_BYTES + 1))
            })
            .await;
        assert!(matches!(result, Err(OcrError::Output)));
        let result = ocr
            .read_with(&photo, |_, _, _| async { Err(OcrError::Timeout) })
            .await;
        assert!(matches!(result, Err(OcrError::Timeout)));
    }

    #[tokio::test]
    async fn cancelled_read_keeps_clones_busy_until_worker_exits() {
        let (_, photo) = photo_with_metadata().await;
        let (executable, tessdata) = paths();
        let ocr = Tesseract::new(executable, tessdata).unwrap();
        let clone = ocr.clone();
        let (started, running) = oneshot::channel();
        let (release, wait) = oneshot::channel::<()>();
        let mut read = Box::pin(ocr.read_with(&photo, move |_, _, _| async move {
            started.send(()).unwrap();
            // Dropping the sender on test failure also releases the worker.
            let _ = wait.await;
            Ok(String::new())
        }));
        assert!(
            read.as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_pending()
        );
        tokio::time::timeout(Duration::from_secs(5), running)
            .await
            .expect("recognizer did not start")
            .unwrap();
        drop(read);

        let mut competing = Box::pin(clone.read(&photo));
        assert!(matches!(
            competing
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop())),
            Poll::Ready(Err(OcrError::Busy))
        ));
        drop(competing);
        drop(release);
        let permit = tokio::time::timeout(Duration::from_secs(5), clone.slot.acquire())
            .await
            .expect("recognizer did not release its slot")
            .unwrap();
        drop(permit);
        let review = clone
            .read_with(&photo, |_, _, _| async { Ok(String::new()) })
            .await
            .unwrap();
        assert!(review.text.is_empty());
        assert_eq!(review.suggestions, Default::default());
    }
}
