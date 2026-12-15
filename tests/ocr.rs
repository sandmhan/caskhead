//! Offline OCR contract using synthetic pixels and a temporary executable double.
#![cfg(all(feature = "ocr", unix))]

use caskhead::{
    domain::label_suggestions::{MAX_OCR_BYTES, suggest_label},
    media::{
        Photo, PhotoProcessor,
        ocr::{OcrError, Tesseract},
    },
};
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::TempDir;

const TEXT: &str = "Name: First\nName: Second\n12 years 15 years\n46% 50%\n750 ml 1 l\n";

async fn photo() -> Photo {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .add_text_chunk("Comment".into(), "synthetic upload metadata".into())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[17, 42, 91]).unwrap();
        writer.finish().unwrap();
    }
    assert!(bytes.windows(4).any(|chunk| chunk == b"tEXt"));
    PhotoProcessor::default().prepare(bytes).await.unwrap()
}

// During a concurrent fork, another child can inherit a writable script
// descriptor until exec. Keep creation through reaping together so starting
// the new script cannot fail with ETXTBSY. This lock is test-binary local.
static FIXTURE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// The only process launched by the adapter is this local script, never an
// installed OCR engine. Its input and arguments are recorded under tessdata.
fn test_command(name: &str) -> PathBuf {
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("the OCR fixture needs {name}"))
}

fn double(dir: &Path, body: &str) -> PathBuf {
    // The adapter clears PATH. Resolve fixture commands before launch.
    let shell = Path::new("/bin/sh");
    let shell = if shell.is_file() {
        shell.to_path_buf()
    } else {
        test_command("sh")
    };
    std::os::unix::fs::symlink(test_command("cat"), dir.join("cat")).unwrap();
    let executable = dir.join("ocr double");
    let script = format!(
        "#!{}\nprintf '%s\\n' \"$@\" > \"$4/args\"\n\"$4/cat\" > \"$4/input.png\" || exit 1\n{body}\n",
        shell.display()
    );
    fs::write(&executable, script).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    executable
}

fn temp() -> TempDir {
    tempfile::Builder::new()
        .prefix("caskhead ocr ")
        .tempdir_in(env::temp_dir().canonicalize().unwrap())
        .unwrap()
}

#[tokio::test]
async fn sends_prepared_png_and_exact_arguments_and_retains_conflicts() {
    let _fixture = FIXTURE_LOCK.lock().await;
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

    let input = fs::read(dir.path().join("input.png")).unwrap();
    assert_eq!(input, photo.png());
    assert!(!input.windows(4).any(|chunk| chunk == b"tEXt"));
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
    let root = dir.path();
    assert!(matches!(
        Tesseract::new("relative-ocr".into(), root.to_path_buf()),
        Err(OcrError::Unavailable)
    ));
    assert!(matches!(
        Tesseract::new(root.join("ocr double"), "relative-tessdata".into()),
        Err(OcrError::Unavailable)
    ));
}

#[tokio::test]
async fn missing_executable_is_unavailable_without_holding_the_worker_slot() {
    let _fixture = FIXTURE_LOCK.lock().await;
    let dir = temp();
    let root = dir.path();
    let adapter = Tesseract::new(root.join("ocr double"), root.to_path_buf()).unwrap();
    let photo = photo().await;
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(15), adapter.read(&photo))
            .await
            .unwrap(),
        Err(OcrError::Unavailable)
    ));

    double(root, "exit 0");
    let review = tokio::time::timeout(Duration::from_secs(15), adapter.read(&photo))
        .await
        .unwrap()
        .unwrap();
    assert!(review.text.is_empty());
    assert_eq!(review.suggestions, Default::default());
}

#[tokio::test]
async fn nonzero_exit_discards_partial_text_and_redacts_diagnostics() {
    let _fixture = FIXTURE_LOCK.lock().await;
    let dir = temp();
    let executable = double(
        dir.path(),
        "printf 'Name: Incomplete\\n'; printf 'untrusted diagnostic' >&2; exit 7",
    );
    let adapter = Tesseract::new(executable, dir.path().to_path_buf()).unwrap();
    let photo = photo().await;
    let result = tokio::time::timeout(Duration::from_secs(15), adapter.read(&photo))
        .await
        .unwrap();
    let Err(error) = result else {
        panic!("a failing engine must not return a review");
    };
    assert_eq!(error, OcrError::Failed);
    assert_eq!(error.to_string(), "could not read label");
}

#[tokio::test]
async fn invalid_utf8_and_oversize_stdout_are_output_errors() {
    let _fixture = FIXTURE_LOCK.lock().await;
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
