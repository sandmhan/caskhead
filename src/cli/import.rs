//! Local CSV preview and confirmed CSV or JSON import into an existing collection.

use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use super::{ImportDuplicates, ImportFormat, import_output, preview_input, preview_report};
use crate::{
    application::{
        CsvDuplicatePolicy, CsvImportError, CsvPreviewError, JsonImportError, import_current_csv,
        import_json, preview_csv,
    },
    storage,
};

async fn read_input(file: PathBuf, format: ImportFormat) -> Result<Vec<u8>, ExitCode> {
    let label = match format {
        ImportFormat::Csv => "CSV",
        ImportFormat::Json => "JSON",
    };
    match tokio::task::spawn_blocking(move || preview_input::read(&file)).await {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(error)) if error.kind() == io::ErrorKind::FileTooLarge => {
            eprintln!("caskhead: {label} input exceeds 64 MiB");
            Err(ExitCode::from(2))
        }
        _ => {
            eprintln!(
                "caskhead: could not read a regular {label} file; check the path and permissions"
            );
            Err(ExitCode::FAILURE)
        }
    }
}

async fn writer(dir: &Path) -> Result<sqlx::SqlitePool, ExitCode> {
    storage::open_current_writer(dir).await.map_err(|error| {
        super::report_collection_open_error(
            &error,
            "import requires an existing, valid current database; check --data-dir, permissions and the app version",
        )
    })
}

/// Import a confirmed logical snapshot into an empty, current collection.
/// The report describes a committed transaction, never a preview.
pub async fn confirm_import_json(dir: &Path, file: PathBuf, json: bool) -> ExitCode {
    let input = match read_input(file, ImportFormat::Json).await {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    let pool = match writer(dir).await {
        Ok(pool) => pool,
        Err(code) => return code,
    };
    let result = import_json(&pool, &input).await;
    pool.close().await;
    match result {
        Ok(()) => {
            let report = if json {
                r#"{"imported":true}"#
            } else {
                "JSON collection imported."
            };
            let mut stdout = io::stdout().lock();
            if writeln!(stdout, "{report}")
                .and_then(|()| stdout.flush())
                .is_err()
            {
                eprintln!(
                    "caskhead: JSON import committed but the report could not be written; check the collection before retrying"
                );
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(error @ (JsonImportError::Invalid | JsonImportError::NotEmpty)) => {
            eprintln!("caskhead: {error}");
            ExitCode::from(2)
        }
        Err(JsonImportError::Storage) => {
            eprintln!(
                "caskhead: unable to confirm JSON import; check the collection before retrying"
            );
            ExitCode::FAILURE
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
    let input = match read_input(file, ImportFormat::Csv).await {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    let policy = match duplicates {
        ImportDuplicates::Reject => CsvDuplicatePolicy::Reject,
        ImportDuplicates::Skip => CsvDuplicatePolicy::Skip,
    };
    let pool = match writer(dir).await {
        Ok(pool) => pool,
        Err(code) => return code,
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
    let input = match read_input(file, ImportFormat::Csv).await {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    let pool = match storage::open_current_read_only(dir).await {
        Ok(pool) => pool,
        Err(error) => {
            return super::report_collection_open_error(
                &error,
                "CSV preview requires an existing, valid current database; check --data-dir, permissions and the app version",
            );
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
