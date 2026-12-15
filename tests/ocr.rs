//! Offline OCR contract using synthetic pixels and a temporary executable double.
#![cfg(unix)]

use caskhead::{
    domain::label_suggestions::{MAX_OCR_BYTES, suggest_label},
    media::{
        Photo, PhotoProcessor,
        ocr::{OcrError, Tesseract},
    },
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tempfile::TempDir;

const TEXT: &str = "Name: First\nName: Second\n12 years 15 years\n46% 50%\n750 ml 1 l\n";

async fn photo() -> Photo {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[17, 42, 91]).unwrap();
        writer.finish().unwrap();
    }
    PhotoProcessor::default().prepare(bytes).await.unwrap()
}

// The only process launched by the adapter is this local script, never an
// installed OCR engine. Its input and arguments are recorded under tessdata.
fn double(dir: &Path, body: &str) -> std::path::PathBuf {
    // The adapter clears PATH, and Nix does not provide /bin/cat. Resolve
    // the test utility before launch without interpolating a path into sh.
    let cat = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("cat"))
        .find(|path| path.is_file())
        .unwrap();
    std::os::unix::fs::symlink(cat.canonicalize().unwrap(), dir.join("cat")).unwrap();
    let executable = dir.join("ocr double");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$4/args\"\n\"$4/cat\" > \"$4/input.png\" || exit 1\n{body}\n"
    );
    fs::write(&executable, script).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    executable
}

fn temp() -> TempDir {
    tempfile::Builder::new()
        .prefix("caskhead ocr ")
        .tempdir()
        .unwrap()
}

#[tokio::test]
async fn sends_prepared_png_and_exact_arguments_and_retains_conflicts() {
    let dir = temp();
    let executable = double(
        dir.path(),
        "printf 'Name: First\\nName: Second\\n12 years 15 years\\n46%% 50%%\\n750 ml 1 l\\n'",
    );
    let adapter = Tesseract::new(executable, dir.path().to_path_buf()).unwrap();
    let photo = photo().await;
    let review = tokio::time::timeout(Duration::from_secs(15), adapter.read(&photo))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(fs::read(dir.path().join("input.png")).unwrap(), photo.png());
    let args = fs::read_to_string(dir.path().join("args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        vec![
            "stdin",
            "stdout",
            "--tessdata-dir",
            dir.path().to_str().unwrap(),
            "-l",
            "eng"
        ]
    );
    assert_eq!(review.text, TEXT);
    assert_eq!(review.suggestions, suggest_label(Some(TEXT)).unwrap());
    assert_eq!(review.suggestions.names.len(), 2);
    assert_eq!(
        review
            .suggestions
            .age_years
            .iter()
            .map(|c| c.value)
            .collect::<Vec<_>>(),
        [12, 15]
    );
    assert_eq!(
        review
            .suggestions
            .abv
            .iter()
            .map(|c| c.value)
            .collect::<Vec<_>>(),
        [4600, 5000]
    );
    assert_eq!(
        review
            .suggestions
            .volume
            .iter()
            .map(|c| c.value)
            .collect::<Vec<_>>(),
        [750, 1000]
    );
}

#[test]
fn rejects_relative_executable_or_tessdata_paths() {
    let dir = temp();
    let executable = double(dir.path(), "exit 0");
    assert!(Tesseract::new("relative-ocr".into(), dir.path().to_path_buf()).is_err());
    assert!(Tesseract::new(executable, "relative-tessdata".into()).is_err());
}

#[tokio::test]
async fn missing_executable_is_unavailable() {
    let dir = temp();
    let adapter = match Tesseract::new(dir.path().join("missing"), dir.path().to_path_buf()) {
        Ok(adapter) => adapter,
        Err(error) => {
            assert_eq!(error, OcrError::Unavailable);
            return;
        }
    };
    let photo = photo().await;
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(15), adapter.read(&photo))
            .await
            .unwrap(),
        Err(OcrError::Unavailable)
    ));
}

#[tokio::test]
async fn nonzero_exit_is_failed() {
    let dir = temp();
    let executable = double(dir.path(), "printf 'untrusted diagnostic' >&2\nexit 7");
    let adapter = Tesseract::new(executable, dir.path().to_path_buf()).unwrap();
    let photo = photo().await;
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(15), adapter.read(&photo))
            .await
            .unwrap(),
        Err(OcrError::Failed)
    ));
}

#[tokio::test]
async fn invalid_utf8_and_oversize_stdout_are_output_errors() {
    let photo = photo().await;
    for body in [
        "printf '\\377'".to_owned(),
        format!(
            "i=0; while [ \"$i\" -lt {} ]; do printf x; i=$((i + 1)); done",
            MAX_OCR_BYTES + 1
        ),
    ] {
        let dir = temp();
        let executable = double(dir.path(), &body);
        let adapter = Tesseract::new(executable, dir.path().to_path_buf()).unwrap();
        assert!(matches!(
            tokio::time::timeout(Duration::from_secs(15), adapter.read(&photo))
                .await
                .unwrap(),
            Err(OcrError::Output)
        ));
    }
}
