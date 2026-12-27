//! Bounded raw CSV uploads. Only the current owner session can hold a grant;
//! the file itself is neither saved nor retained between requests.
use super::{Reply, Shared, authenticate, authorize_read, export::Slot, recheck, secret, unique};
use crate::application::{
    CsvDuplicatePolicy, CsvImportError, CsvPreviewError, CsvPreviewIssueKind, MAX_CSV_INPUT_BYTES,
    parse_upload,
};
use axum::{
    Extension,
    body::Body,
    extract::State,
    http::{HeaderMap, HeaderName, StatusCode, Uri, header},
    response::{Html, IntoResponse},
};
use constant_time_eq::constant_time_eq;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::time::{Duration, Instant};
use tokio_stream::StreamExt;

pub(super) const PREVIEW: &str = "/owner/import/preview";
pub(super) const COMMIT: &str = "/owner/import/commit";
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const CONFLICT: StatusCode = StatusCode::CONFLICT;
const TOKEN: &str = "x-caskhead-preview";
const CONFIRM: &str = "x-caskhead-confirm";
const POLICY: &str = "x-caskhead-duplicates";

pub(super) struct Grant {
    token: String,
    hash: [u8; 32],
    created: Instant,
}

impl Grant {
    fn matches(&self, token: &str, hash: &[u8; 32], now: Instant) -> bool {
        now.duration_since(self.created) < Duration::from_secs(300)
            && constant_time_eq(token.as_bytes(), self.token.as_bytes())
            && constant_time_eq(hash, &self.hash)
    }
}

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("import.js"),
    )
}

pub(super) async fn page(State(state): State<Shared>, headers: HeaderMap) -> Reply {
    let (csrf, desktop) = super::entry::page_session(&state, &headers)?;
    let html = include_str!("import.html")
        .replace("{{csrf}}", &csrf)
        .replace("{draft_links_mode}", super::draft_links_mode(desktop))
        .replace("{draft_links}", super::DRAFT_LINKS_TEMPLATE);
    let html = if crate::web::candidate() {
        html.replace("</head>", &format!("{}</head>", super::APPEARANCE))
            .replace(
                "</nav>",
                r#"<a href="/owner/ui/transfers">Transfers</a></nav>"#,
            )
    } else {
        html
    };
    Ok(Html(super::entry::editor_links(html, desktop)).into_response())
}

fn decision<'a>(
    uri: &Uri,
    headers: &'a HeaderMap,
) -> Result<Option<(&'a str, CsvDuplicatePolicy)>, StatusCode> {
    if uri.path() == PREVIEW {
        if [CONFIRM, POLICY, TOKEN]
            .iter()
            .any(|key| headers.contains_key(*key))
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        return Ok(None);
    }
    let field = |key| unique(headers, HeaderName::from_static(key)).ok_or(StatusCode::BAD_REQUEST);
    if field(CONFIRM)? != "import" {
        return Err(INVALID);
    }
    let policy = match field(POLICY)? {
        "reject" => CsvDuplicatePolicy::Reject,
        "skip" => CsvDuplicatePolicy::Skip,
        _ => return Err(INVALID),
    };
    Ok(Some((field(TOKEN)?, policy)))
}

fn preview_error(error: CsvPreviewError) -> StatusCode {
    match error {
        CsvPreviewError::InvalidCsv { .. } => INVALID,
        CsvPreviewError::Storage => INTERNAL,
    }
}

pub(super) async fn upload(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Extension(slot): Extension<Slot>,
    uri: Uri,
    headers: HeaderMap,
    body: Body,
) -> Reply {
    authorize_read(&state, &headers)?;
    let decision = decision(&uri, &headers)?;
    if headers.contains_key(header::CONTENT_ENCODING) {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    if headers.contains_key(header::CONTENT_LENGTH) {
        let length = unique(&headers, header::CONTENT_LENGTH)
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or(StatusCode::BAD_REQUEST)?;
        if length > MAX_CSV_INPUT_BYTES as u64 {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
    }
    // Reserve before polling. If cancelled during parsing, keep the slot with
    // the blocking task; never detach the subsequent database operation.
    let guard = slot
        .try_lock_owned()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let mut bytes = Vec::new();
    let mut chunks = body.into_data_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|_| StatusCode::BAD_REQUEST)?;
        if chunk.len() > MAX_CSV_INPUT_BYTES - bytes.len() {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        bytes.extend_from_slice(&chunk);
    }
    recheck(&state, &headers)?;
    let (_guard, hash, parsed) = tokio::task::spawn_blocking(move || {
        let hash: [u8; 32] = Sha256::digest(&bytes).into();
        (guard, hash, parse_upload(&bytes))
    })
    .await
    .map_err(|_| INTERNAL)?;
    {
        let mut access = state.lock().map_err(|_| INTERNAL)?;
        let now = Instant::now();
        let owner = authenticate(&mut access, &headers, now)?;
        if let Some((token, _)) = decision
            && !owner
                .preview
                .as_ref()
                .is_some_and(|grant| grant.matches(token, &hash, now))
        {
            return Err(CONFLICT);
        }
        // Either consume this one-time confirmation or supersede any previous preview.
        owner.preview = None;
    }
    let parsed = parsed.map_err(preview_error)?;
    if let Some((_, policy)) = decision {
        let pending = parsed.stage(&pool, policy).await.map_err(|err| match err {
            CsvImportError::Rejected(_) => CONFLICT,
            CsvImportError::Preview(err) => preview_error(err),
            CsvImportError::Storage => INTERNAL,
        })?;
        // Acquiring the writer and applying a large batch can outlive the session.
        recheck(&state, &headers)?;
        let counts = pending.commit().await.map_err(|_| INTERNAL)?;
        recheck(&state, &headers)?;
        return Ok((
            [(header::CONTENT_TYPE, "application/json")],
            json!({"inserted": counts.inserted, "skipped": counts.skipped}).to_string(),
        )
            .into_response());
    }
    let report = parsed.preview(&pool).await;
    recheck(&state, &headers)?;
    let report = report.map_err(preview_error)?;
    let eligible = report.data_records > 0
        && report
            .issues
            .iter()
            .all(|issue| issue.kind == CsvPreviewIssueKind::ExistingBottle);
    let mut output = serde_json::to_value(report).map_err(|_| INTERNAL)?;
    let mut access = state.lock().map_err(|_| INTERNAL)?;
    let now = Instant::now();
    let owner = authenticate(&mut access, &headers, now)?;
    output["token"] = if eligible {
        let token = secret().map_err(|_| INTERNAL)?;
        owner.preview = Some(Grant {
            token: token.clone(),
            hash,
            created: now,
        });
        json!(token)
    } else {
        serde_json::Value::Null
    };
    drop(access);
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        output.to_string(),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_requires_exact_token_bytes_and_expires_at_five_minutes() {
        let created = Instant::now();
        let grant = Grant {
            token: "a".repeat(64),
            hash: [7; 32],
            created,
        };
        assert!(grant.matches(&grant.token, &[7; 32], created + Duration::from_secs(299)));
        assert!(!grant.matches(&grant.token, &[7; 32], created + Duration::from_secs(300)));
        assert!(!grant.matches(&grant.token, &[8; 32], created));
        assert!(!grant.matches(&"b".repeat(64), &[7; 32], created));
    }
}
