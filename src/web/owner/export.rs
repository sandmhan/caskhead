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
    let (file, length, guard) = tokio::spawn(async move {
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
    .map_err(|_| INTERNAL)??;
    super::recheck(&state, &headers)?;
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
    let selection = |complete| {
        let mut access = state.lock().map_err(|_| INTERNAL)?;
        let now = Instant::now();
        let owner = authenticate(&mut access, &headers, now)?;
        let csrf = field("x-caskhead-csrf").map_err(|_| StatusCode::FORBIDDEN)?;
        if !constant_time_eq(csrf.as_bytes(), owner.csrf.as_bytes()) {
            return Err(StatusCode::FORBIDDEN);
        }
        if field("x-caskhead-filters")? != owner.filter_version.to_string() {
            return Err(StatusCode::CONFLICT);
        }
        if complete {
            owner.last = now;
        }
        Ok(owner.filters.clone())
    };
    let query = selection(false)?;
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
    selection(true)?;
    let body = Body::from_stream(Download { file, _slot: guard });
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CONTENT_DISPOSITION, attachment),
        ],
        [
            (header::CONTENT_LENGTH, stage.length.to_string()),
            (
                HeaderName::from_static("x-caskhead-csv-records"),
                records.to_string(),
            ),
        ],
        body,
    )
        .into_response())
}
