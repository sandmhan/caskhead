//! F03 and N03 (#7): signing out takes precedence over PNG validation.
use super::{Server, begin_upload, csrf_value, upload_response, wait_for_continue};
use tokio::io::AsyncWriteExt;

#[tokio::test]
async fn photo_upload_logout_takes_precedence_over_invalid_png() {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
         VALUES(zeroblob(16),zeroblob(16),700,700,'sealed');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let access = format!("{}{cookie}", server.origin());
    let headers = format!(
        "{access}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {:032x}\r\nX-Caskhead-Revision: 1\r\n",
        0
    );
    // Valid HTTP framing; the PNG has a signature but no chunks.
    let malformed = b"\x89PNG\r\n\x1a\n";
    let length = format!("Content-Length: {}", malformed.len());
    let mut current = begin_upload(&server, &headers, &length).await;
    wait_for_continue(&mut current).await;
    current.write_all(malformed).await.unwrap();
    upload_response(current, 422).await;

    let mut pending = begin_upload(&server, &headers, &length).await;
    // Wait for admission, then hold the body until sign-out has completed.
    wait_for_continue(&mut pending).await;
    server
        .send("POST /owner/logout", &access, &format!("csrf={csrf}"), 303)
        .await;
    pending.write_all(malformed).await.unwrap();
    upload_response(pending, 401).await;

    let state: (i64, i64, i64) = sqlx::query_as(
        "SELECT revision, (SELECT count(*) FROM bottle_history), (SELECT count(*) FROM photo)
         FROM bottle WHERE id = zeroblob(16)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(state, (1, 0, 0), "the rejected uploads must not write");
    match std::fs::read_dir(server.dir.path().join("photos")) {
        Ok(mut files) => assert!(files.next().is_none(), "no photo files may remain"),
        Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::NotFound),
    }
    pool.close().await;
}
