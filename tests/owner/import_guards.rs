//! Loopback-only rejections for the native owner's raw CSV upload routes.
use super::{Server, csrf_value, wait_for_continue};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

const PREVIEW: &str = "/owner/import/preview";
const COMMIT: &str = "/owner/import/commit";
const CSV_TYPE: &str = "Content-Type: text/csv\r\n";
const CONFIRMATION: [&str; 3] = [
    "X-Caskhead-Confirm: import\r\n",
    "X-Caskhead-Duplicates: reject\r\n",
    "X-Caskhead-Preview: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\r\n",
];
const COLUMNS_BEFORE_NOTES: &str = "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags";

#[tokio::test]
async fn csv_upload_requires_owner_origin_and_csrf_before_body() {
    let server = Server::start().await;
    let (cookie, csrf) = owner_session(&server).await;
    let wrong_csrf = format!("X-Caskhead-Csrf: {}\r\n", other_secret(&csrf));
    let csrf = format!("X-Caskhead-Csrf: {csrf}\r\n");
    let (name, session) = cookie.trim_end().split_once('=').unwrap();
    let wrong_cookie = format!("{name}={}\r\n", other_secret(session));
    let origin = server.origin();
    let commit = CONFIRMATION.concat();
    for (path, decision) in [(PREVIEW, ""), (COMMIT, commit.as_str())] {
        for (case, status, headers) in [
            ("no cookie", 401, format!("{origin}{csrf}")),
            ("wrong cookie", 401, format!("{origin}{wrong_cookie}{csrf}")),
            (
                "duplicate cookie",
                401,
                format!("{origin}{cookie}{cookie}{csrf}"),
            ),
            ("no Origin", 403, format!("{cookie}{csrf}")),
            (
                "wrong Origin",
                403,
                format!("Origin: http://untrusted.invalid\r\n{cookie}{csrf}"),
            ),
            (
                "duplicate Origin",
                403,
                format!("{origin}{origin}{cookie}{csrf}"),
            ),
            ("no CSRF", 403, format!("{origin}{cookie}")),
            ("wrong CSRF", 403, format!("{origin}{cookie}{wrong_csrf}")),
            (
                "duplicate CSRF",
                403,
                format!("{origin}{cookie}{csrf}{csrf}"),
            ),
        ] {
            let headers = format!("{headers}{CSV_TYPE}{decision}");
            reject_before_body(&server, path, &headers, 1, status, case).await;
        }
    }
}

#[tokio::test]
async fn csv_upload_enforces_target_and_confirmation_header_shape() {
    let server = Server::start().await;
    let (cookie, csrf) = owner_session(&server).await;
    let headers = format!(
        "{}{cookie}X-Caskhead-Csrf: {csrf}\r\n{CSV_TYPE}",
        server.origin()
    );
    let commit = CONFIRMATION.concat();
    for (path, decision) in [(PREVIEW, ""), (COMMIT, commit.as_str())] {
        reject_before_body(
            &server,
            &format!("{path}?file=sample.csv"),
            &format!("{headers}{decision}"),
            1,
            400,
            "unexpected query",
        )
        .await;
        reject_before_body(
            &server,
            path,
            &format!("{headers}{decision}Host: {}\r\n", server.addr),
            1,
            400,
            "duplicate Host",
        )
        .await;
    }
    for (index, field) in CONFIRMATION.into_iter().enumerate() {
        let name = field.split_once(':').unwrap().0;
        reject_before_body(&server, PREVIEW, &format!("{headers}{field}"), 1, 400, name).await;
        let mut missing = CONFIRMATION;
        missing[index] = "";
        reject_before_body(
            &server,
            COMMIT,
            &format!("{headers}{}", missing.concat()),
            1,
            400,
            &format!("missing {name}"),
        )
        .await;
        reject_before_body(
            &server,
            COMMIT,
            &format!("{headers}{commit}{field}"),
            1,
            400,
            &format!("duplicate {name}"),
        )
        .await;
    }
    for (index, invalid) in [
        "X-Caskhead-Confirm: yes\r\n",
        "X-Caskhead-Duplicates: overwrite\r\n",
    ]
    .into_iter()
    .enumerate()
    {
        let mut fields = CONFIRMATION;
        fields[index] = invalid;
        reject_before_body(
            &server,
            COMMIT,
            &format!("{headers}{}", fields.concat()),
            1,
            422,
            "unrecognized confirmation or policy",
        )
        .await;
    }
}

#[tokio::test]
async fn csv_upload_rejects_media_and_declared_overflow_before_body() {
    let server = Server::start().await;
    let (cookie, csrf) = owner_session(&server).await;
    let auth = format!("{}{cookie}X-Caskhead-Csrf: {csrf}\r\n", server.origin());
    let commit = CONFIRMATION.concat();
    for (path, decision) in [(PREVIEW, ""), (COMMIT, commit.as_str())] {
        for (case, media) in [
            ("no Content-Type", ""),
            (
                "multipart",
                "Content-Type: multipart/form-data; boundary=fixture\r\n",
            ),
            (
                "type parameter",
                "Content-Type: text/csv; charset=utf-8\r\n",
            ),
            (
                "duplicate Content-Type",
                concat!("Content-Type: text/csv\r\n", "Content-Type: text/csv\r\n"),
            ),
            (
                "encoded upload",
                "Content-Type: text/csv\r\nContent-Encoding: gzip\r\n",
            ),
            (
                "identity encoding header",
                "Content-Type: text/csv\r\nContent-Encoding: identity\r\n",
            ),
        ] {
            let headers = format!("{auth}{decision}{media}");
            reject_before_body(&server, path, &headers, 1, 415, case).await;
        }
        reject_before_body(
            &server,
            path,
            &format!("{auth}{decision}{CSV_TYPE}"),
            64 * 1024 * 1024 + 1,
            413,
            "declared 64 MiB + 1 byte",
        )
        .await;
    }
}

#[tokio::test]
async fn csv_upload_rejects_missing_or_duplicate_csv_columns() {
    let server = Server::start().await;
    let (cookie, csrf) = owner_session(&server).await;
    let auth = format!("{}{cookie}X-Caskhead-Csrf: {csrf}\r\n", server.origin());
    // The duplicate keeps exactly 20 columns, and neither fixture has a
    // data row that could cause rejection for a different reason.
    for suffix in ["", ",tags"] {
        let csv = format!("{COLUMNS_BEFORE_NOTES}{suffix}\r\n");
        server
            .request("POST /owner/import/preview", &auth, "text/csv", csv, 422)
            .await;
    }
}

#[tokio::test]
async fn csv_upload_holds_shared_slot_and_rechecks_logout_after_body() {
    let server = Server::start().await;
    let (cookie, csrf) = owner_session(&server).await;
    let access = format!("{}{cookie}", server.origin());
    let headers = format!("{access}X-Caskhead-Csrf: {csrf}\r\n{CSV_TYPE}");
    let csv = format!("{COLUMNS_BEFORE_NOTES},notes\r\n");
    let mut upload = begin_upload(&server, PREVIEW, &headers, csv.len()).await;
    // Hyper sends 100 after the handler starts polling the body. Keep the
    // admitted upload unfinished while testing both other transfer kinds.
    wait_for_continue(&mut upload).await;
    reject_before_body(
        &server,
        COMMIT,
        &format!("{headers}{}", CONFIRMATION.concat()),
        csv.len(),
        429,
        "competing commit upload",
    )
    .await;
    server
        .send(
            "GET /owner/export.csv",
            &format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: 0\r\n"),
            "",
            429,
        )
        .await;
    server
        .send(
            "POST /owner/backup.zip",
            &access,
            &format!("csrf={csrf}&confirm=full"),
            429,
        )
        .await;
    server
        .send("POST /owner/logout", &access, &format!("csrf={csrf}"), 303)
        .await;
    upload.write_all(csv.as_bytes()).await.unwrap();
    assert_rejected(upload, PREVIEW, 401, "logout during upload").await;
}

async fn owner_session(server: &Server) -> (String, String) {
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    (cookie, csrf_value(&page).to_owned())
}

fn other_secret(secret: &str) -> String {
    let first = if secret.starts_with('0') { '1' } else { '0' };
    format!("{first}{}", &secret[1..])
}

async fn reject_before_body(
    server: &Server,
    path: &str,
    headers: &str,
    length: usize,
    status: u16,
    case: &str,
) {
    let conn = begin_upload(server, path, headers, length).await;
    assert_rejected(conn, path, status, case).await;
}

async fn begin_upload(server: &Server, path: &str, headers: &str, length: usize) -> TcpStream {
    let mut conn = TcpStream::connect(server.addr).await.unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {}\r\n{headers}Content-Length: {length}\r\nExpect: 100-continue\r\nConnection: close\r\n\r\n",
        server.addr,
    );
    conn.write_all(request.as_bytes()).await.unwrap();
    conn
}

async fn assert_rejected(mut conn: TcpStream, path: &str, expected: u16, case: &str) {
    let mut response = String::new();
    timeout(Duration::from_secs(5), conn.read_to_string(&mut response))
        .await
        .unwrap_or_else(|_| panic!("{path}: {case}: response timed out"))
        .unwrap();
    assert!(
        response.starts_with(&format!("HTTP/1.1 {expected} ")),
        "{path}: {case}: expected {expected}, got {:?}",
        response
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1)),
    );
    assert!(response.contains("\r\ncache-control: no-store\r\n"));
}
