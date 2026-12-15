//! Stage a complete export before publishing it to an owner-selected local path.
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    pin::Pin,
    process::ExitCode,
    task::{Context, Poll, ready},
};

use sqlx::SqlitePool;
use tokio::io::{AsyncWrite, AsyncWriteExt, BufWriter};

use crate::{
    application::{CsvError, CsvMode, JsonExportError, export_csv, export_json},
    domain::CollectionQuery,
    storage,
};

const LIMIT: usize = 64 * 1024 * 1024;

/// Export spreadsheet-safe CSV to a new file in a stable, owner-controlled
/// folder outside the live data directory. Diagnostic messages omit paths and
/// collection text. As with CLI backup, directory sync can fail after a complete
/// file has been published; it never publishes incomplete CSV. `report_json`
/// changes only the success confirmation on stdout to `{"exported":true}`.
pub async fn export_collection_csv(
    dir: &Path,
    output: &Path,
    tag: Option<String>,
    include_archived: bool,
    report_json: bool,
) -> ExitCode {
    let query = CollectionQuery {
        tag,
        include_archived,
        ..Default::default()
    };
    if query.validate().is_err() {
        eprintln!("caskhead: invalid export tag; use non-empty text up to 64 UTF-8 bytes");
        return ExitCode::from(2);
    }
    let pool = match open_export_source(dir).await {
        Ok(pool) => pool,
        Err(code) => return code,
    };
    let result = stage_and_publish_csv(&pool, &query, output).await;
    pool.close().await;
    match result {
        Ok(()) => announce_success(
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
            "Spreadsheet-safe CSV created; keep the unencrypted file private.",
            report_json,
        ),
        Err(CsvError::Output(error)) if error.kind() == io::ErrorKind::FileTooLarge => {
            eprintln!(
                "caskhead: CSV exceeds the output size limit (64 MiB maximum); narrow the export and retry"
            );
            ExitCode::FAILURE
        }
        Err(_) => {
            eprintln!(
                "caskhead: export failed; check the collection and use a new file in a writable folder outside the data directory"
            );
            ExitCode::FAILURE
        }
    }
}

/// Export versioned logical JSON from an existing, current collection to a new
/// private, unencrypted file (64 MiB maximum) in a stable, owner-controlled
/// folder outside the live data directory. Photo files are not included; this is
/// not a full backup. A directory sync or confirmation failure can leave a
/// complete file despite a nonzero exit code. `report_json` changes only the
/// success confirmation on stdout to `{"exported":true}`.
pub async fn export_collection_json(dir: &Path, output: &Path, report_json: bool) -> ExitCode {
    let pool = match open_export_source(dir).await {
        Ok(pool) => pool,
        Err(code) => return code,
    };
    let result = stage_and_publish_json(&pool, output).await;
    pool.close().await;
    match result {
        Ok(()) => announce_success(
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
            "JSON export created; keep the unencrypted file private.",
            report_json,
        ),
        Err(error) => {
            let message = match error {
                JsonExportError::Storage => "unable to read collection for JSON export",
                JsonExportError::Output => {
                    "could not write JSON export; use a new file in a writable folder outside the data directory (64 MiB maximum)"
                }
            };
            eprintln!("caskhead: {message}");
            ExitCode::FAILURE
        }
    }
}

async fn open_export_source(dir: &Path) -> Result<SqlitePool, ExitCode> {
    // The server opener may create or upgrade a collection.
    let Ok(pool) = storage::open_current_read_only(dir).await else {
        eprintln!(
            "caskhead: export requires an existing, valid current database; check --data-dir, permissions and the app version"
        );
        return Err(ExitCode::FAILURE);
    };
    Ok(pool)
}

fn announce_success(
    stdout: &mut impl Write,
    stderr: &mut impl Write,
    message: &str,
    report_json: bool,
) -> ExitCode {
    let message = if report_json {
        r#"{"exported":true}"#
    } else {
        message
    };
    if writeln!(stdout, "{message}")
        .and_then(|()| stdout.flush())
        .is_err()
    {
        let _ = writeln!(
            stderr,
            "caskhead: export created but the confirmation could not be written; keep the unencrypted file private"
        );
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn destination(output: &Path, live: &Path) -> io::Result<(PathBuf, PathBuf)> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    // Like backup, reject directory syntax before Path::file_name strips it.
    let raw = output.as_os_str().as_encoded_bytes();
    if raw.ends_with(b"/") || raw.ends_with(b"/.") {
        return Err(invalid());
    }
    let name = output.file_name().ok_or_else(invalid)?;
    let parent = output.parent().ok_or_else(invalid)?;
    let parent = fs::canonicalize(if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    })?;
    storage::check_output_parent(&parent, live)?;
    let target = parent.join(name);
    match fs::symlink_metadata(&target) {
        // Reject even a dangling symlink. Publication checks again atomically.
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok((parent, target)),
        Err(error) => Err(error),
    }
}

async fn stage_and_publish_csv(
    pool: &SqlitePool,
    query: &CollectionQuery,
    output: &Path,
) -> Result<(), CsvError> {
    let mut pending = PendingExport::create(pool, output)?;
    export_csv(pool, query, CsvMode::SpreadsheetSafe, &mut pending.stage).await?;
    pending.publish().await?;
    Ok(())
}

async fn stage_and_publish_json(pool: &SqlitePool, output: &Path) -> Result<(), JsonExportError> {
    let mut pending = PendingExport::create(pool, output)?;
    export_json(pool, &mut pending.stage).await?;
    pending.publish().await?;
    Ok(())
}

struct PendingExport {
    stage: Stage,
    temp: tempfile::NamedTempFile,
    parent: PathBuf,
    target: PathBuf,
}

impl PendingExport {
    fn create(pool: &SqlitePool, output: &Path) -> io::Result<Self> {
        let options = pool.connect_options();
        let live = options
            .get_filename()
            .parent()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let (parent, target) = destination(output, live)?;
        // NamedTempFile creates with owner-only permissions and cleans up on
        // error. Stage beside the destination and never re-open the temp path.
        let temp = tempfile::NamedTempFile::new_in(&parent)?;
        let stage = Stage {
            file: BufWriter::new(tokio::fs::File::from_std(temp.as_file().try_clone()?)),
            written: 0,
        };
        Ok(Self {
            stage,
            temp,
            parent,
            target,
        })
    }

    // Never discard buffered bytes or publish a name before the file is synced.
    async fn publish(self) -> io::Result<()> {
        let Self {
            mut stage,
            temp,
            parent,
            target,
        } = self;
        stage.flush().await?;
        stage.file.into_inner().sync_all().await?;
        tokio::task::spawn_blocking(move || {
            temp.persist_noclobber(target)
                .map_err(|error| error.error)?;
            File::open(parent)?.sync_all()
        })
        .await
        .map_err(io::Error::from)?
    }
}

struct Stage {
    file: BufWriter<tokio::fs::File>,
    written: usize,
}

impl AsyncWrite for Stage {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if bytes.len() > LIMIT - self.written {
            return Poll::Ready(Err(io::ErrorKind::FileTooLarge.into()));
        }
        let n = ready!(Pin::new(&mut self.file).poll_write(cx, bytes))?;
        self.written += n;
        Poll::Ready(Ok(n))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.file).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.file).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn json_export_requires_current_storage_and_creates_only_one_private_file() {
        use std::os::unix::fs::PermissionsExt;

        let root = tempfile::tempdir().unwrap();
        let live = root.path().join("collection");
        let output = root.path().join("collection.json");
        assert_eq!(
            export_collection_json(&live, &output, false).await,
            ExitCode::FAILURE
        );
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);

        storage::open(&live).await.unwrap().close().await;
        let database = live.join("caskhead.sqlite3");
        let database_before = fs::read(&database).unwrap();
        let unsafe_output = live.join("collection.json");
        assert_eq!(
            export_collection_json(&live, &unsafe_output, false).await,
            ExitCode::FAILURE
        );
        assert!(!unsafe_output.exists());
        assert_eq!(
            export_collection_json(&live, &output, false).await,
            ExitCode::SUCCESS
        );
        let permissions = fs::metadata(&output).unwrap().permissions().mode();
        assert_eq!(permissions & 0o077, 0);
        let bytes = fs::read(&output).unwrap();
        let envelope: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        for key in ["schema_version", "exported_at", "entities"] {
            assert!(envelope.get(key).is_some(), "missing envelope key: {key}");
        }

        assert_eq!(
            export_collection_json(&live, &output, false).await,
            ExitCode::FAILURE
        );
        assert_eq!(fs::read(&output).unwrap(), bytes);
        assert_eq!(fs::read(database).unwrap(), database_before);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
    }

    #[test]
    fn export_confirmation_is_exact_and_has_no_diagnostics_on_success() {
        for (report_json, expected) in [(false, "confirmation\n"), (true, "{\"exported\":true}\n")]
        {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let code = announce_success(&mut stdout, &mut stderr, "confirmation", report_json);
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(stdout, expected.as_bytes());
            assert!(stderr.is_empty());
        }
    }

    #[test]
    fn broken_stdout_reports_that_the_private_export_was_created() {
        use std::{io, process::ExitCode};

        struct BrokenPipe {
            on_write: bool,
        }
        impl io::Write for BrokenPipe {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if self.on_write {
                    Err(io::Error::new(io::ErrorKind::BrokenPipe, "private detail"))
                } else {
                    Ok(bytes.len())
                }
            }

            fn flush(&mut self) -> io::Result<()> {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "private detail"))
            }
        }

        for report_json in [false, true] {
            for on_write in [true, false] {
                let mut stderr = Vec::new();
                let code = announce_success(
                    &mut BrokenPipe { on_write },
                    &mut stderr,
                    "confirmation",
                    report_json,
                );
                assert_eq!(code, ExitCode::FAILURE);
                let warning = String::from_utf8(stderr).unwrap();
                assert!(warning.contains("export created"));
                assert!(warning.contains("unencrypted"));
                assert!(!warning.contains("private detail"));
            }
        }
    }
}
