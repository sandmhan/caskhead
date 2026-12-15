//! Read and report a CSV preview without initializing or changing the collection.

use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use super::{preview_input, preview_report};
use crate::{
    application::{CsvPreviewError, preview_csv},
    storage,
};

/// Check the local CSV against an existing collection, writing only a redacted
/// report to stdout or a fixed error to stderr. Never attempt an import.
pub async fn preview_import_csv(dir: &Path, file: PathBuf, json: bool) -> ExitCode {
    let input = match tokio::task::spawn_blocking(move || preview_input::read(&file)).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) if error.kind() == io::ErrorKind::FileTooLarge => {
            eprintln!("caskhead: CSV input exceeds 64 MiB");
            return ExitCode::from(2);
        }
        _ => {
            eprintln!(
                "caskhead: could not read a regular CSV file; check the path and permissions"
            );
            return ExitCode::FAILURE;
        }
    };
    let pool = match storage::open_current_read_only(dir).await {
        Ok(pool) => pool,
        Err(_) => {
            eprintln!(
                "caskhead: CSV preview requires an existing, valid current database; check --data-dir, permissions and the app version"
            );
            return ExitCode::FAILURE;
        }
    };
    let result = preview_csv(&pool, &input).await;
    pool.close().await;
    match result {
        Ok(report) => {
            let output = preview_report::render(&report, json);
            let mut stdout = io::stdout().lock();
            if writeln!(stdout, "{output}")
                .and_then(|()| stdout.flush())
                .is_err()
            {
                eprintln!("caskhead: could not write the CSV preview report");
                return ExitCode::FAILURE;
            }
            if report.issues.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            }
        }
        Err(error @ CsvPreviewError::InvalidCsv { .. }) => {
            eprintln!("caskhead: {error}");
            ExitCode::from(2)
        }
        Err(CsvPreviewError::Storage) => {
            eprintln!("caskhead: unable to read collection for CSV preview");
            ExitCode::FAILURE
        }
    }
}
