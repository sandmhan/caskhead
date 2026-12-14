//! Phone-only confirmed entry of a new release and its first sealed bottle.
use super::lan_address::LanAddress;
use crate::{
    application::{InventoryError, create_release_with_bottle, phone_credentials::PhoneSessions},
    domain::{Acquisition, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId},
};
use axum::http::{HeaderMap, StatusCode};
use serde::Deserialize;
use sqlx::SqlitePool;
use std::sync::Arc;
use tokio::sync::Mutex;

pub(super) const MAX_BODY: usize = 12 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    draft: String,
    confirm: bool,
    name: String,
    brand: String,
    capacity_ml: u32,
    location: String,
}

fn uuid(hex: &str) -> Option<[u8; 16]> {
    if hex.len() != 32
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let mut id = [0; 16];
    for (i, byte) in id.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    (id[6] >> 4 == 4 && id[8] >> 6 == 2).then_some(id)
}

/// Caller must enforce the route, request framing, media type and response policy.
pub(super) async fn save(
    address: &LanAddress,
    sessions: &Arc<Mutex<PhoneSessions>>,
    pool: &SqlitePool,
    headers: &HeaderMap,
    body: &[u8],
) -> StatusCode {
    if body.len() > MAX_BODY {
        return StatusCode::PAYLOAD_TOO_LARGE;
    }
    if !body.trim_ascii_start().starts_with(b"{") {
        return StatusCode::BAD_REQUEST;
    }
    let Ok(entry) = serde_json::from_slice::<Entry>(body) else {
        return StatusCode::BAD_REQUEST;
    };
    if !entry.confirm
        || entry.name.contains(['\r', '\n'])
        || entry.brand.contains(['\r', '\n'])
        || entry.location.contains(['\r', '\n'])
    {
        return StatusCode::UNPROCESSABLE_ENTITY;
    }
    let Some((release, bottle)) = entry.draft.split_at_checked(32) else {
        return StatusCode::UNPROCESSABLE_ENTITY;
    };
    let (Some(release), Some(bottle)) = (uuid(release), uuid(bottle)) else {
        return StatusCode::UNPROCESSABLE_ENTITY;
    };
    let Ok(contents) =
        BottleContents::new(entry.capacity_ml, entry.capacity_ml, BottleStatus::Sealed)
    else {
        return StatusCode::UNPROCESSABLE_ENTITY;
    };
    let details = ReleaseDetails {
        name: entry.name,
        brand: (!entry.brand.is_empty()).then_some(entry.brand),
        ..Default::default()
    };
    let acquisition = Acquisition {
        location: (!entry.location.is_empty()).then_some(entry.location),
        ..Default::default()
    };
    if details.validate().is_err() || acquisition.validate().is_err() {
        return StatusCode::UNPROCESSABLE_ENTITY;
    }
    // Revocation and replacement pairing must wait until this write completes.
    let mut sessions = Arc::clone(sessions).lock_owned().await;
    if !address.authorize_entry_write(headers, &mut sessions) {
        return StatusCode::FORBIDDEN;
    }
    // Once admitted, a request timeout or disconnect must not release the
    // guard while SQLite's worker can still commit. Dropping the join handle
    // detaches this single writer; no other save can enter until it finishes.
    let pool = pool.clone();
    let write = tokio::spawn(async move {
        let _guard = sessions;
        create_release_with_bottle(
            &pool,
            ReleaseId(release),
            &details,
            BottleId(bottle),
            contents,
            acquisition,
        )
        .await
    });
    let Ok(result) = write.await else {
        return StatusCode::INTERNAL_SERVER_ERROR;
    };
    match result {
        Ok(_) => StatusCode::CREATED,
        Err(InventoryError::Conflict | InventoryError::Archived) => StatusCode::CONFLICT,
        Err(InventoryError::Missing) => StatusCode::NOT_FOUND,
        Err(InventoryError::Invalid(_) | InventoryError::Contents(_)) => {
            StatusCode::UNPROCESSABLE_ENTITY
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::header;

    const BODY: &[u8] = br#"{"draft":"0000000000004000800000000000000100000000000040008000000000000002","confirm":true,"name":"Synthetic rye","brand":"Example","capacity_ml":700,"location":"Shelf"}"#;

    async fn fixture() -> (
        tempfile::TempDir,
        SqlitePool,
        LanAddress,
        Arc<Mutex<PhoneSessions>>,
        HeaderMap,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        let address = LanAddress::parse("192.168.1.2", 8080).unwrap();
        let mut sessions = PhoneSessions::default();
        let pin = sessions.challenge().unwrap();
        let creds = sessions
            .redeem("192.168.1.3".parse().unwrap(), pin.digits())
            .unwrap();
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, address.host().parse().unwrap());
        headers.insert(header::ORIGIN, address.origin().parse().unwrap());
        headers.insert(
            header::COOKIE,
            format!("caskhead_phone={}", hex(creds.token()))
                .parse()
                .unwrap(),
        );
        headers.insert("x-caskhead-csrf", hex(creds.csrf()).parse().unwrap());
        (dir, pool, address, Arc::new(Mutex::new(sessions)), headers)
    }

    async fn counts(pool: &SqlitePool) -> (i64, i64) {
        let releases = sqlx::query_scalar("SELECT count(*) FROM release")
            .fetch_one(pool)
            .await
            .unwrap();
        let bottles = sqlx::query_scalar("SELECT count(*) FROM bottle")
            .fetch_one(pool)
            .await
            .unwrap();
        (releases, bottles)
    }

    #[tokio::test]
    async fn creates_once_and_replay_does_not_add_rows() {
        let (_dir, pool, address, sessions, headers) = fixture().await;
        assert_eq!(
            save(&address, &sessions, &pool, &headers, BODY).await,
            StatusCode::CREATED
        );
        assert_eq!(counts(&pool).await, (1, 1));
        assert_eq!(
            save(&address, &sessions, &pool, &headers, BODY).await,
            StatusCode::CONFLICT
        );
        assert_eq!(counts(&pool).await, (1, 1));
        let row: (i64, i64, String) =
            sqlx::query_as("SELECT capacity_ml, remaining_ml, status FROM bottle")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(row, (700, 700, "sealed".into()));
    }

    #[tokio::test]
    async fn cancelling_during_commit_keeps_revocation_behind_the_write() {
        use std::time::Duration;
        use tokio::time::timeout;

        let (_dir, reader, address, sessions, headers) = fixture().await;
        // A dedicated writer makes the hook deterministic. Read committed state
        // from a separate connection, not one waiting on the blocked worker.
        let writer = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with((*reader.connect_options()).clone())
            .await
            .unwrap();
        let (arrived, committing) = tokio::sync::oneshot::channel();
        let (resume, paused) = std::sync::mpsc::channel();
        let mut arrived = Some(arrived);
        let mut connection = writer.acquire().await.unwrap();
        connection
            .lock_handle()
            .await
            .unwrap()
            .set_commit_hook(move || {
                let Some(notify) = arrived.take() else {
                    return true;
                };
                let _ = notify.send(());
                paused.recv_timeout(Duration::from_secs(10)).is_ok()
            });
        drop(connection);

        // Drop the request future just as SQLite is committing.
        tokio::select! {
            status = save(&address, &sessions, &writer, &headers, BODY) => panic!("early response: {status}"),
            reached = timeout(Duration::from_secs(5), committing) => reached.unwrap().unwrap(),
        }
        assert_eq!(counts(&reader).await, (0, 0));
        let revoke = async { sessions.lock().await.revoke() };
        tokio::pin!(revoke);
        tokio::select! {
            biased;
            () = &mut revoke => panic!("revoked before SQLite finished committing"),
            () = std::future::ready(()) => (),
        }
        resume.send(()).unwrap();
        timeout(Duration::from_secs(5), revoke).await.unwrap();
        assert_eq!(counts(&reader).await, (1, 1));
        assert_eq!(
            save(&address, &sessions, &writer, &headers, BODY).await,
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn reopening_preserves_the_purchase_but_not_phone_access() {
        let (dir, pool, address, sessions, headers) = fixture().await;
        assert_eq!(
            save(&address, &sessions, &pool, &headers, BODY).await,
            StatusCode::CREATED
        );
        drop(sessions);
        pool.close().await;

        let pool = crate::storage::open(dir.path()).await.unwrap();
        let restarted = Arc::new(Mutex::new(PhoneSessions::default()));
        let mut fresh: serde_json::Value = serde_json::from_slice(BODY).unwrap();
        fresh["draft"] = "0000000000004000800000000000000300000000000040008000000000000004".into();
        let fresh = serde_json::to_vec(&fresh).unwrap();
        assert_eq!(
            save(&address, &restarted, &pool, &headers, &fresh).await,
            StatusCode::FORBIDDEN
        );
        assert_eq!(counts(&pool).await, (1, 1));
        pool.close().await;
    }

    #[tokio::test]
    async fn denied_and_revoked_writes_create_nothing() {
        let (_dir, pool, address, sessions, headers) = fixture().await;
        for name in [
            header::HOST,
            header::ORIGIN,
            header::COOKIE,
            header::HeaderName::from_static("x-caskhead-csrf"),
        ] {
            let mut bad = headers.clone();
            bad.remove(name);
            assert_eq!(
                save(&address, &sessions, &pool, &bad, BODY).await,
                StatusCode::FORBIDDEN
            );
        }
        sessions.lock().await.revoke();
        assert_eq!(
            save(&address, &sessions, &pool, &headers, BODY).await,
            StatusCode::FORBIDDEN
        );
        assert_eq!(counts(&pool).await, (0, 0));
    }

    #[tokio::test]
    async fn rejects_bad_shapes_and_values_without_writes() {
        let (_dir, pool, address, sessions, headers) = fixture().await;
        let body = std::str::from_utf8(BODY).unwrap();
        let bad = [
            body.replace("\"confirm\":true", "\"confirm\":false"),
            body.replace("\"confirm\":true", "\"confirm\":true,\"confirm\":true"),
            body.replace("\"confirm\":true", "\"confirm\":true,\"other\":1"),
            body.replace("\"name\":\"Synthetic rye\"", "\"name\":\"\""),
            body.replace("\"capacity_ml\":700", "\"capacity_ml\":0"),
            body.replace(
                "00000000000040008000000000000001",
                "0000000000004000800000000000000A",
            ),
            body.replace(
                "00000000000040008000000000000001",
                "00000000000010008000000000000001",
            ),
            body.replace("\"Shelf\"", "\"a\\nb\""),
            "[]".into(),
        ];
        for body in bad {
            assert!(
                !save(&address, &sessions, &pool, &headers, body.as_bytes())
                    .await
                    .is_success()
            );
        }
        assert_eq!(
            save(
                &address,
                &sessions,
                &pool,
                &headers,
                &vec![b' '; 12 * 1024 + 1]
            )
            .await,
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(counts(&pool).await, (0, 0));
    }
}
