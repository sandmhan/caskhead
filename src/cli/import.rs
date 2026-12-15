//! Local CSV preview and explicit confirmation against an existing collection.

use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use super::{ImportDuplicates, import_output, preview_input, preview_report};
use crate::{
    application::{
        CsvDuplicatePolicy, CsvImportError, CsvPreviewError, import_current_csv, preview_csv,
    },
    storage,
};

async fn read_csv(file: PathBuf) -> Result<Vec<u8>, ExitCode> {
    match tokio::task::spawn_blocking(move || preview_input::read(&file)).await {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(error)) if error.kind() == io::ErrorKind::FileTooLarge => {
            eprintln!("caskhead: CSV input exceeds 64 MiB");
            Err(ExitCode::from(2))
        }
        _ => {
            eprintln!(
                "caskhead: could not read a regular CSV file; check the path and permissions"
            );
            Err(ExitCode::FAILURE)
        }
    }
}

/// Apply the supplied file only after explicit confirmation and policy selection.
/// Revalidate these bytes, never relying on a previous preview or reopening the file.
pub async fn confirm_import_csv(
    dir: &Path,
    file: PathBuf,
    duplicates: ImportDuplicates,
    json: bool,
) -> ExitCode {
    let input = match read_csv(file).await {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    let policy = match duplicates {
        ImportDuplicates::Reject => CsvDuplicatePolicy::Reject,
        ImportDuplicates::Skip => CsvDuplicatePolicy::Skip,
    };
    let Ok(pool) = storage::open_current_writer(dir).await else {
        eprintln!(
            "caskhead: import requires an existing, valid current database; check --data-dir, permissions and the app version"
        );
        return ExitCode::FAILURE;
    };
    let result = import_current_csv(&pool, &input, policy).await;
    pool.close().await;
    match result {
        Ok(counts) => {
            if import_output::write_success(
                &mut io::stdout().lock(),
                counts.inserted,
                counts.skipped,
                json,
            )
            .is_err()
            {
                eprintln!(
                    "caskhead: CSV import committed but the report could not be written; check the collection before retrying"
                );
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(CsvImportError::Preview(error @ CsvPreviewError::InvalidCsv { .. })) => {
            eprintln!("caskhead: {error}");
            ExitCode::from(2)
        }
        Err(CsvImportError::Rejected(_)) => {
            eprintln!(
                "caskhead: CSV import rejected; use --preview to check the file and conflicts"
            );
            ExitCode::from(2)
        }
        Err(CsvImportError::Storage | CsvImportError::Preview(CsvPreviewError::Storage)) => {
            eprintln!(
                "caskhead: unable to confirm CSV import; check the collection before retrying"
            );
            ExitCode::FAILURE
        }
    }
}

/// Check the local CSV against an existing collection, writing only a redacted
/// report to stdout or a fixed error to stderr. Never attempt an import.
pub async fn preview_import_csv(dir: &Path, file: PathBuf, json: bool) -> ExitCode {
    let input = match read_csv(file).await {
        Ok(bytes) => bytes,
        Err(code) => return code,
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
