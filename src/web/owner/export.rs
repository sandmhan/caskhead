//! Finish the SQLite snapshot before sending headers or waiting on a browser.
use super::{Reply, Shared, authenticate, unique};
use crate::application::{CsvError, CsvMode, export_csv_counted};
use axum::{
    Extension,
    body::Body,
    extract::State,
    http::{HeaderMap, HeaderName, StatusCode, header},
    response::IntoResponse,
};
use constant_time_eq::constant_time_eq;
use sqlx::SqlitePool;
use std::{
    io,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, ready},
    time::Instant,
};
use tokio::{
    fs::File,
    io::{AsyncRead, AsyncSeekExt, AsyncWrite, BufWriter, ReadBuf},
    sync::{Mutex, OwnedMutexGuard},
};
use tokio_stream::Stream;

pub(super) type Slot = Arc<Mutex<()>>;
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const LIMIT: usize = 64 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;

struct Stage {
    file: BufWriter<File>,
    length: usize,
}

impl AsyncWrite for Stage {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if bytes.len() > LIMIT - self.length {
            return Poll::Ready(Err(io::ErrorKind::FileTooLarge.into()));
        }
        let written = ready!(Pin::new(&mut self.file).poll_write(cx, bytes))?;
        self.length += written;
        Poll::Ready(Ok(written))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.file).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.file).poll_shutdown(cx)
    }
}

#[cfg(test)]
#[tokio::test]
async fn csv_limit_rejects_the_whole_overflowing_record() {
    use tokio::io::AsyncWriteExt;
    let mut stage = Stage {
        file: BufWriter::new(File::from_std(tempfile::tempfile().unwrap())),
        length: LIMIT - 5,
    };
    stage.write_all(b"x\r\n").await.unwrap();
    let error = stage.write_all(b"y\r\n").await.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
    assert_eq!(stage.length, LIMIT - 2);
    assert_eq!(stage.file.buffer(), b"x\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::owner::{Access, COOKIE, Session};
    use std::time::Duration;

    fn active_owner() -> (Shared, HeaderMap, Instant) {
        let last = Instant::now() - Duration::from_secs(60);
        let session = "test-session";
        let state = Arc::new(std::sync::Mutex::new(Access::Active(Session {
            session: session.into(),
            csrf: "test-csrf".into(),
            start: last,
            last,
            filters: Default::default(),
            filter_version: 1,
            preview: None,
        })));
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            format!("{COOKIE}={session}").parse().unwrap(),
        );
        (state, headers, last)
    }

    #[test]
    fn staging_error_rechecks_logout_before_csv_filter_version() {
        let (state, headers, _) = active_owner();
        *state.lock().unwrap() = Access::Closed;
        for error in [INTERNAL, StatusCode::PAYLOAD_TOO_LARGE] {
            for version in [None, Some(0)] {
                assert_eq!(
                    finish_staging::<()>(&state, &headers, version, Err(error)),
                    Err(StatusCode::UNAUTHORIZED)
                );
            }
        }
    }

    #[test]
    fn staging_error_checks_filter_version_only_for_csv_and_does_not_refresh() {
        // Reset can leave the selection equal to the original while advancing its version.
        let (state, headers, last) = active_owner();
        for error in [INTERNAL, StatusCode::PAYLOAD_TOO_LARGE] {
            for (version, expected) in [
                (Some(0), StatusCode::CONFLICT),
                (Some(1), error),
                (None, error),
            ] {
                assert_eq!(
                    finish_staging::<()>(&state, &headers, version, Err(error)),
                    Err(expected)
                );
            }
        }
        let mut access = state.lock().unwrap();
        let owner = authenticate(&mut access, &headers, Instant::now()).unwrap();
        assert_eq!(owner.last, last);
    }

    #[tokio::test]
    async fn backup_download_rechecks_logout_after_failed_staging() {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        // The copied schema no longer matches the supported migrations.
        sqlx::query("ALTER TABLE bottle_tag RENAME TO private_zip_tags")
            .execute(&pool)
            .await
            .unwrap();
        let slot = Slot::default();

        for (logout, expected) in [(false, INTERNAL), (true, StatusCode::UNAUTHORIZED)] {
            let (state, headers, _) = active_owner();
            let mut pending = Box::pin(backup(
                State(state.clone()),
                Extension(pool.clone()),
                Extension(slot.clone()),
                headers,
                "csrf=test-csrf&confirm=full".into(),
            ));
            // On this single-thread runtime, staging has been spawned but has not run.
            std::future::poll_fn(|cx| {
                assert!(pending.as_mut().poll(cx).is_pending());
                assert!(slot.try_lock().is_err());
                Poll::Ready(())
            })
            .await;
            if logout {
                *state.lock().unwrap() = Access::Closed;
            }
            assert!(matches!(pending.await, Err(status) if status == expected));
            assert!(slot.try_lock().is_ok());
        }
        pool.close().await;
    }

    #[test]
    fn successful_staging_still_refreshes_the_session() {
        for version in [None, Some(1)] {
            let (state, headers, last) = active_owner();
            assert_eq!(finish_staging(&state, &headers, version, Ok(42)), Ok(42));
            let mut access = state.lock().unwrap();
            let owner = authenticate(&mut access, &headers, Instant::now()).unwrap();
            assert!(owner.last > last);
        }
    }
}

struct Download {
    file: File,
    _slot: OwnedMutexGuard<()>,
}

impl Stream for Download {
    type Item = io::Result<Vec<u8>>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let mut bytes = vec![0; CHUNK];
        let mut buffer = ReadBuf::new(&mut bytes);
        ready!(Pin::new(&mut self.file).poll_read(cx, &mut buffer))?;
        let n = buffer.filled().len();
        bytes.truncate(n);
        Poll::Ready((n != 0).then_some(Ok(bytes)))
    }
}

// Recheck even failed staging before exposing its outcome. Only a current,
// successfully staged download extends the session.
fn finish_staging<T>(
    state: &Shared,
    headers: &HeaderMap,
    filter_version: Option<u64>,
    staged: Result<T, StatusCode>,
) -> Result<T, StatusCode> {
    let mut access = state.lock().map_err(|_| INTERNAL)?;
    let now = Instant::now();
    let owner = authenticate(&mut access, headers, now)?;
    if filter_version.is_some_and(|version| version != owner.filter_version) {
        return Err(StatusCode::CONFLICT);
    }
    let download = staged?;
    owner.last = now;
    Ok(download)
}

pub(super) async fn backup_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("backup.js"),
    )
}

pub(super) async fn backup(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Extension(slot): Extension<Slot>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Reply {
    {
        let mut access = state.lock().map_err(|_| INTERNAL)?;
        let owner = authenticate(&mut access, &headers, Instant::now())?;
        let confirmed = format!("csrf={}&confirm=full", owner.csrf);
        if !constant_time_eq(&body, confirmed.as_bytes()) {
            return Err(StatusCode::FORBIDDEN);
        }
    }
    let guard = slot
        .try_lock_owned()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    // The request may time out or disconnect while blocking ZIP I/O runs.
    // Keep the slot in the task until all staging finishes, even in that case.
    let staged = tokio::spawn(async move {
        let (file, length) = crate::storage::backup_download(&pool, LIMIT as u64)
            .await
            .map_err(|err| match err {
                crate::storage::Error::BackupLimit => StatusCode::PAYLOAD_TOO_LARGE,
                _ => INTERNAL,
            })?;
        let mut file = File::from_std(file);
        file.rewind().await.map_err(|_| INTERNAL)?;
        Ok::<_, StatusCode>((file, length, guard))
    })
    .await
    .unwrap_or(Err(INTERNAL));
    let (file, length, guard) = finish_staging(&state, &headers, None, staged)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"caskhead.zip\"",
            ),
        ],
        [(header::CONTENT_LENGTH, length.to_string())],
        Body::from_stream(Download { file, _slot: guard }),
    )
        .into_response())
}

pub(super) async fn download(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Extension(slot): Extension<Slot>,
    headers: HeaderMap,
) -> Reply {
    let field =
        |name| unique(&headers, HeaderName::from_static(name)).ok_or(StatusCode::BAD_REQUEST);
    let (query, version) = {
        let mut access = state.lock().map_err(|_| INTERNAL)?;
        let owner = authenticate(&mut access, &headers, Instant::now())?;
        let csrf = field("x-caskhead-csrf").map_err(|_| StatusCode::FORBIDDEN)?;
        if !constant_time_eq(csrf.as_bytes(), owner.csrf.as_bytes()) {
            return Err(StatusCode::FORBIDDEN);
        }
        if field("x-caskhead-filters")? != owner.filter_version.to_string() {
            return Err(StatusCode::CONFLICT);
        }
        (owner.filters.clone(), owner.filter_version)
    };
    let (mode, attachment) = if headers.contains_key("x-caskhead-csv") {
        if field("x-caskhead-csv")? != "raw-confirmed" {
            return Err(StatusCode::BAD_REQUEST);
        }
        (CsvMode::Raw, "attachment; filename=\"caskhead-raw.csv\"")
    } else {
        (
            CsvMode::SpreadsheetSafe,
            "attachment; filename=\"caskhead.csv\"",
        )
    };
    let guard = slot
        .try_lock_owned()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let staged = async {
        let options = pool.connect_options();
        let dir = options.get_filename().parent().ok_or(INTERNAL)?.to_owned();
        let file = tokio::task::spawn_blocking(move || tempfile::tempfile_in(dir))
            .await
            .map_err(|_| INTERNAL)?
            .map_err(|_| INTERNAL)?;
        let mut stage = Stage {
            file: BufWriter::with_capacity(CHUNK, File::from_std(file)),
            length: 0,
        };
        let records = export_csv_counted(&pool, &query, mode, &mut stage)
            .await
            .map_err(|error| match error {
                CsvError::Output(e) if e.kind() == io::ErrorKind::FileTooLarge => {
                    StatusCode::PAYLOAD_TOO_LARGE
                }
                _ => INTERNAL,
            })?;
        let mut file = stage.file.into_inner(); // The export flushed the final record.
        file.rewind().await.map_err(|_| INTERNAL)?;
        Ok((file, stage.length, records))
    }
    .await;
    let (file, length, records) = finish_staging(&state, &headers, Some(version), staged)?;
    let body = Body::from_stream(Download { file, _slot: guard });
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CONTENT_DISPOSITION, attachment),
        ],
        [
            (header::CONTENT_LENGTH, length.to_string()),
            (
                HeaderName::from_static("x-caskhead-csv-records"),
                records.to_string(),
            ),
        ],
        body,
    )
        .into_response())
}
