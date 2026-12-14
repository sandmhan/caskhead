//! Stage a complete CSV before publishing it to an owner-selected local path.
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    pin::Pin,
    process::ExitCode,
    task::{Context, Poll, ready},
};

use sqlx::SqlitePool;
use tokio::io::{AsyncWrite, BufWriter};

use crate::{
    application::{CsvError, CsvMode, export_csv},
    domain::CollectionQuery,
    storage,
};

const LIMIT: usize = 64 * 1024 * 1024;

/// Export spreadsheet-safe CSV to a new file in a stable, owner-controlled
/// folder outside the live data directory. Diagnostic messages omit paths and
/// collection text. As with CLI backup, directory sync can fail after a complete
/// file has been published; it never publishes incomplete CSV.
pub async fn export_collection_csv(
    dir: &Path,
    output: &Path,
    tag: Option<String>,
    include_archived: bool,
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
    // The server opener may create or upgrade a collection.
    let pool = match storage::open_current_read_only(dir).await {
        Ok(pool) => pool,
        Err(_) => {
            eprintln!(
                "caskhead: export requires an existing, valid current database; check --data-dir, permissions and the app version"
            );
            return ExitCode::FAILURE;
        }
    };
    let result = stage_and_publish(&pool, &query, output).await;
    pool.close().await;
    match result {
        Ok(()) => {
            println!("Spreadsheet-safe CSV created; keep the unencrypted file private.");
            ExitCode::SUCCESS
        }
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
    // The read-only opener already canonicalized the database's parent.
    // Checking the resolved destination parent catches aliases into live data.
    if parent.starts_with(live) {
        return Err(invalid());
    }
    let target = parent.join(name);
    match fs::symlink_metadata(&target) {
        // Reject even a dangling symlink. Publication checks again atomically.
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok((parent, target)),
        Err(error) => Err(error),
    }
}

async fn stage_and_publish(
    pool: &SqlitePool,
    query: &CollectionQuery,
    output: &Path,
) -> Result<(), CsvError> {
    let options = pool.connect_options();
    let live = options
        .get_filename()
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let (parent, target) = destination(output, live)?;
    // NamedTempFile creates with owner-only permissions. Stage beside the
    // destination (not in TMPDIR), and never re-open the temporary path.
    let temp = tempfile::NamedTempFile::new_in(&parent)?;
    let mut stage = Stage {
        file: BufWriter::new(tokio::fs::File::from_std(temp.as_file().try_clone()?)),
        written: 0,
    };
    export_csv(pool, query, CsvMode::SpreadsheetSafe, &mut stage).await?;
    // export_csv flushes the writer; sync the data before making the name visible.
    stage.file.into_inner().sync_all().await?;
    tokio::task::spawn_blocking(move || {
        temp.persist_noclobber(target)
            .map_err(|error| error.error)?;
        File::open(parent)?.sync_all()
    })
    .await
    .map_err(io::Error::from)??;
    Ok(())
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
