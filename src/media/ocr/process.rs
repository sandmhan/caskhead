//! Bounded transport to an owner-configured local Tesseract executable.

use super::OcrError;
use crate::domain::label_suggestions::MAX_OCR_BYTES;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
    time::{Instant, timeout_at},
};

const OCR_BUDGET: Duration = Duration::from_secs(5);

/// Run OCR on one already-validated, freshly encoded PNG. The caller owns
/// admission and passes trusted absolute executable and tessdata paths.
/// Success returns the exact UTF-8 output; failures expose no diagnostics.
/// A failed or timed-out request kills and reaps the direct child before
/// returning. Dropping the future uses Tokio's kill-on-drop cleanup.
pub(super) async fn recognize(
    executable: &Path,
    tessdata: &Path,
    png: &[u8],
) -> Result<String, OcrError> {
    let deadline = Instant::now() + OCR_BUDGET;
    let mut child = Command::new(executable)
        .env_clear()
        .env("OMP_THREAD_LIMIT", "1")
        .args(["stdin", "stdout", "--tessdata-dir"])
        .arg(tessdata)
        .args(["-l", "eng"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| OcrError::Unavailable)?;

    let result = match timeout_at(deadline, exchange(&mut child, png)).await {
        // The exchange can win a poll even after the deadline has elapsed.
        Ok(result) if Instant::now() < deadline => result,
        _ => Err(OcrError::Timeout),
    };
    if result.is_err() {
        // The exchange has dropped both pipe handles. Reap even if the child
        // exited before the kill attempt; don't return OS errors or status.
        let _ = child.start_kill();
        let _ = child.wait().await;
    }
    result
}

async fn exchange(child: &mut Child, png: &[u8]) -> Result<String, OcrError> {
    let mut stdin = child.stdin.take().ok_or(OcrError::Failed)?;
    let stdout = child.stdout.take().ok_or(OcrError::Failed)?;

    // Poll both pipes concurrently: a child can fill stdout before it
    // finishes reading stdin. One extra byte distinguishes overflow from EOF.
    let read = async move {
        let mut output = Vec::with_capacity(MAX_OCR_BYTES + 1);
        stdout
            .take((MAX_OCR_BYTES + 1) as u64)
            .read_to_end(&mut output)
            .await
            .map_err(|_| OcrError::Failed)?;
        decode_output(output)
    };
    let write = async move {
        let result = stdin.write_all(png).await.map_err(|_| OcrError::Failed);
        drop(stdin); // The child needs EOF to finish processing the image.
        result
    };
    let wait = async {
        let status = child.wait().await.map_err(|_| OcrError::Failed)?;
        if status.success() {
            Ok(())
        } else {
            Err(OcrError::Failed)
        }
    };
    let (text, (), ()) = tokio::try_join!(read, write, wait)?;
    Ok(text)
}

fn decode_output(bytes: Vec<u8>) -> Result<String, OcrError> {
    if bytes.len() > MAX_OCR_BYTES {
        return Err(OcrError::Output);
    }
    String::from_utf8(bytes).map_err(|_| OcrError::Output)
}

#[cfg(test)]
mod output_tests {
    use super::{MAX_OCR_BYTES, OcrError, decode_output};

    #[test]
    fn accepts_exactly_the_limit_in_utf8_bytes_without_modifying_text() {
        let text = "é".repeat(MAX_OCR_BYTES / 2);
        let result = decode_output(text.clone().into_bytes());
        assert!(result.as_deref().ok() == Some(text.as_str()));
        assert_eq!(decode_output(Vec::new()).ok().as_deref(), Some(""));
    }

    #[test]
    fn rejects_oversize_and_invalid_utf8_without_returning_partial_text() {
        for bytes in [vec![b'a'; MAX_OCR_BYTES + 1], b"name\xff".to_vec()] {
            assert!(matches!(decode_output(bytes), Err(OcrError::Output)));
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::{MAX_OCR_BYTES, OcrError, recognize};
    use std::{
        env, fs,
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        process::{Command, Stdio},
        time::Duration,
    };

    // A concurrent spawn can inherit another test's open script writer until
    // exec, causing ETXTBSY when that test launches its freshly written file.
    // Serialize just these fixtures, including setup and the reaping probe.
    static FIXTURE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    struct Fixture {
        dir: tempfile::TempDir,
        shell: PathBuf,
        executable: PathBuf,
        tessdata: PathBuf,
    }

    impl Fixture {
        fn new(script: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            let shell = if Path::new("/bin/sh").is_file() {
                PathBuf::from("/bin/sh")
            } else {
                env::split_paths(&env::var_os("PATH").unwrap_or_default())
                    .filter(|dir| dir.is_absolute())
                    .map(|dir| dir.join("sh"))
                    .find(|path| path.is_file())
                    .expect("the test fixture needs a POSIX shell")
            };
            // Only the fake executable is a shell script. The adapter launches it directly.
            let executable = root.join("fake tesseract");
            fs::write(&executable, format!("#!{}\n{script}\n", shell.display())).unwrap();
            fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
            let tessdata = root.join("tess data [local]");
            fs::create_dir(&tessdata).unwrap();
            Self {
                dir,
                shell,
                executable,
                tessdata,
            }
        }

        async fn run(&self, input: &[u8]) -> Result<String, OcrError> {
            tokio::time::timeout(
                Duration::from_secs(10),
                recognize(&self.executable, &self.tessdata, input),
            )
            .await
            .expect("OCR exceeded the test watchdog")
        }

        fn assert_reaped(&self) {
            let pid = fs::read_to_string(self.dir.path().join("pid")).unwrap();
            let status = Command::new(&self.shell)
                .args(["-c", "kill -0 \"$1\"", "sh", pid.trim()])
                .stderr(Stdio::null())
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(1), "child still exists after return");
        }
    }

    #[tokio::test]
    async fn passes_literal_arguments_minimal_environment_and_stdin_then_returns_exact_text() {
        let _guard = FIXTURE_LOCK.lock().await;
        let child = Fixture::new(
            r#"
[ "$#" -eq 6 ] && [ "$1" = stdin ] && [ "$2" = stdout ] &&
[ "$3" = --tessdata-dir ] && [ "$4" = "${0%/*}/tess data [local]" ] &&
[ "$5" = -l ] && [ "$6" = eng ] && [ "$OMP_THREAD_LIMIT" = 1 ] &&
[ -z "${HOME+x}${TESSDATA_PREFIX+x}" ] || exit 1
IFS= read -r line && [ "$line" = 'synthetic input' ] || exit 1
if IFS= read -r extra || [ -n "$extra" ]; then exit 1; fi
printf 'diagnostic\n' >&2
printf 'Cask \303\251\n'
"#,
        );
        // The adapter transports bytes; PNG encoding/validation belongs to its caller.
        assert_eq!(
            child.run(b"synthetic input\n").await.ok().as_deref(),
            Some("Cask é\n")
        );
    }

    #[tokio::test]
    async fn distinguishes_failed_spawn_exit_and_invalid_output() {
        let _guard = FIXTURE_LOCK.lock().await;
        let child = Fixture::new("printf 'discard me'; printf 'private diagnostic' >&2; exit 7");
        assert!(matches!(child.run(b"").await, Err(OcrError::Failed)));
        assert!(matches!(
            recognize(
                &child.executable.with_extension("missing"),
                &child.tessdata,
                b""
            )
            .await,
            Err(OcrError::Unavailable)
        ));
        let child = Fixture::new(r"printf '\377'");
        assert!(matches!(child.run(b"").await, Err(OcrError::Output)));
    }

    #[tokio::test]
    async fn enforces_the_output_cap_while_stdin_is_blocked_and_reaps_the_child() {
        let _guard = FIXTURE_LOCK.lock().await;
        let exact = Fixture::new(&format!("printf '%{}s' ''", MAX_OCR_BYTES));
        assert_eq!(
            exact.run(b"").await.ok().map(|text| text.len()),
            Some(MAX_OCR_BYTES)
        );

        let child = Fixture::new(&format!(
            "printf '%s\\n' \"$$\" > \"${{0%/*}}/pid\"\nprintf '%{}s' ''\nkill -s STOP \"$$\"",
            MAX_OCR_BYTES + 1
        ));
        // The fake executable never reads stdin, so serial write-then-read would time out.
        let result = child.run(&vec![0; 2 * 1024 * 1024]).await;
        child.assert_reaped();
        assert!(matches!(result, Err(OcrError::Output)));
    }

    #[tokio::test]
    async fn times_out_and_reaps_a_stalled_child() {
        let _guard = FIXTURE_LOCK.lock().await;
        let child = Fixture::new(
            r#"
printf '%s\n' "$$" > "${0%/*}/pid"
exec 1>&-
kill -s STOP "$$"
"#,
        );
        let result = child.run(b"").await;
        child.assert_reaped();
        assert!(matches!(result, Err(OcrError::Timeout)));
    }
}
