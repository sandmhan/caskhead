use super::*;
use crate::web::owner::{Access, Session};
use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::symlink, sync::Mutex, task::Poll, time::Instant};

fn fixture() -> Value {
    json!({
        "format":"spirits-registry/v1", "version":"2026.12.1",
        "sources":[{"id":"example","title":"Synthetic examples","url":"https://example.org/catalog",
            "license":"CC0-1.0","changes":"Fictional data for testing"}],
        "entries":[{"id":"example:amber-7","source":"example","family":"example:amber",
            "name":"Example Amber Batch 7","brand":"Example","kind":"Bourbon","distillery":"Sample House",
            "age_years":8,"abv_bp":4500,"batch":"7","year":2024,"mash_bill":null,"cask":null,
            "package_ml":750,"gtin14":"00000000000116","template":false}]
    })
}

fn parse(value: &Value) -> Option<Snapshot> {
    Snapshot::parse(&serde_json::to_vec(value).unwrap())
}

#[test]
fn comparison_keeps_batch_digits_and_marks_contradictory_years() {
    let snapshot = parse(&fixture()).unwrap();
    let entry = &snapshot.entries[0].record;
    for (name, batch, year, possible, conflict) in [
        ("Example   Amber", "7", 2024, true, false),
        ("Example Amber", "007", 2024, false, false),
        ("Example Amber", "Batch 7", 2023, false, true),
        ("EXAMPLE Amber Batch 7", "007", 2024, false, true),
        ("Unrelated", "7", 2024, false, false),
    ] {
        let label = crate::storage::catalog::ComparisonLabel {
            name: name.into(),
            batch: Some(batch.into()),
            year: Some(year),
            wish: false,
        };
        let evidence = compare_page(&[entry], vec![label]);
        assert_eq!(
            (evidence[0].shelf, evidence[0].conflict),
            (possible, conflict)
        );
    }
}

#[test]
fn comparison_recognizes_punctuated_editor_prefills_without_guessing_batches() {
    let mut value = fixture();
    value["entries"][0]["name"] = json!("Example Amber");
    for (batch, suffix, matched) in [
        ("Batch-7", "Batch-7", true),
        ("BATCH#007", "Batch#007", true),
        ("Batch: 7", "Batch: 7", true),
        ("Batch–7", "Batch–7", true),
        ("Batch-007", "Batch-7", false),
        ("Batch Batch-7", "Batch-7", false),
        ("Batch Batch-7", "Batch Batch-7", true),
        ("Batch-7", "Batch 7", false),
        ("7", "Batch-7", false),
        ("Batch_7", "Batch_7", false),
        ("Batch7", "Batch7", false),
        ("Batch_7", "Batch Batch_7", true),
    ] {
        value["entries"][0]["batch"] = json!(batch);
        let snapshot = parse(&value).unwrap();
        let entry = &snapshot.entries[0].record;
        let label = |wish, year| crate::storage::catalog::ComparisonLabel {
            name: format!("Example Amber · {suffix}"),
            batch: None,
            year,
            wish,
        };
        let evidence = compare_page(&[entry], vec![label(false, None), label(true, None)]);
        assert_eq!((evidence[0].shelf, evidence[0].wish), (matched, matched));
        let conflict = compare_page(&[entry], vec![label(false, Some(2023))]);
        assert_eq!((conflict[0].shelf, conflict[0].conflict), (false, matched));
    }
}

#[test]
fn accepts_missing_optionals_and_bounds() {
    let mut v = fixture();
    v["entries"][0] =
        json!({"id":"example:a","source":"example","family":"example:f","name":"Fictional"});
    let snapshot = parse(&v).unwrap();
    let entry = &snapshot.entries[0].record;
    assert_eq!(entry.name, "Fictional");
    assert!(entry.gtin14.is_none() && !entry.template);
    for (age, strength, year, capacity) in [(0, 0, 1000, 1), (255, 10000, 9999, 100000)] {
        v["entries"][0]["age_years"] = json!(age);
        v["entries"][0]["abv_bp"] = json!(strength);
        v["entries"][0]["year"] = json!(year);
        v["entries"][0]["package_ml"] = json!(capacity);
        v["entries"][0]["name"] = json!("é".repeat(256));
        assert!(parse(&v).is_some());
    }
}

#[test]
fn malformed_records_never_yield_a_partial_snapshot() {
    for (field, invalid) in [
        ("id", json!("not-namespaced")),
        ("id", json!("example:")),
        ("id", json!("example:a b")),
        ("source", json!("unknown")),
        ("family", json!("other:amber")),
        ("family", json!("example:")),
        ("name", json!(" \t")),
        ("name", json!("é".repeat(257))),
        ("name", json!(null)),
        ("brand", json!("bad\u{85}control")),
        ("batch", json!("\u{00a0}")),
        ("age_years", json!(-1)),
        ("age_years", json!(256)),
        ("abv_bp", json!(10001)),
        ("abv_bp", json!(4000.0)),
        ("year", json!(999)),
        ("year", json!(10000)),
        ("package_ml", json!(0)),
        ("package_ml", json!(100001)),
        ("package_ml", json!("750")),
        ("gtin14", json!("00000000000117")),
        ("gtin14", json!("00000116")),
        ("gtin14", json!("0000000000011x")),
        ("gtin14", json!(116)),
        ("template", json!("false")),
        ("notes", json!("not part of v1")),
    ] {
        let mut v = fixture();
        let mut bad = v["entries"][0].clone();
        bad["id"] = json!("example:second");
        bad[field] = invalid;
        v["entries"].as_array_mut().unwrap().push(bad);
        assert!(parse(&v).is_none(), "accepted invalid {field}");
    }
    for (field, invalid) in [
        ("id", json!("é")),
        ("id", json!("a".repeat(129))),
        ("title", json!("")),
        ("license", json!(null)),
        ("changes", json!("a".repeat(2049))),
        ("url", json!("http://example.org/catalog")),
        ("url", json!("https:///catalog")),
        ("url", json!("https://user@example.org/catalog")),
        ("url", json!("https://example.org:/catalog")),
        ("url", json!("https://éxample.org/catalog")),
        ("url", json!("https://example.org:99999/catalog")),
        ("url", json!("https://example.org:no-port/catalog")),
        ("url", json!("https://example.org/has spaces")),
        (
            "url",
            json!(format!("https://example.org/{}", "a".repeat(2048))),
        ),
        ("notes", json!("not part of v1")),
    ] {
        let mut v = fixture();
        v["sources"][0][field] = invalid;
        assert!(parse(&v).is_none(), "accepted invalid {field}");
    }
    for (field, invalid) in [
        ("format", json!("spirits-registry/v2")),
        ("version", json!("")),
        ("version", json!("with space")),
        ("version", json!("v".repeat(129))),
        ("entries", json!([])),
        ("sources", json!([])),
        ("extra", json!(0)),
        (
            "sources",
            json!([[
                "example",
                "Title",
                "https://example.org",
                "CC0-1.0",
                "Synthetic"
            ]]),
        ),
    ] {
        let mut v = fixture();
        v[field] = invalid;
        assert!(parse(&v).is_none(), "accepted invalid {field}");
    }
    for field in ["entries", "sources"] {
        let mut v = fixture();
        let value = v[field][0].clone();
        v[field].as_array_mut().unwrap().push(value);
        assert!(parse(&v).is_none(), "accepted duplicate {field} IDs");
    }
    let wire = fixture().to_string();
    for bad in [
        wire.replace(
            r#""version":"2026.12.1""#,
            r#""version":"first","version":"last""#,
        ),
        wire.replace(r#""brand":"Example""#, r#""brand":null,"brand":"Example""#),
        wire.replace(r#""mash_bill":null"#, r#""mash_bill":"\ud800""#),
        wire.replace(
            r#""title":"Synthetic examples""#,
            r#""title":"a","title":"b""#,
        ),
        format!("{wire}{{}}"),
    ] {
        assert!(Snapshot::parse(bad.as_bytes()).is_none());
    }
    assert!(Snapshot::parse(&[0xff]).is_none());
}

#[test]
fn limits_the_number_of_records_and_preserves_the_last_page() {
    let mut v = fixture();
    let mut sources = v["sources"].as_array().unwrap().clone();
    let mut entries = v["entries"].as_array().unwrap().clone();
    for n in 1..=16 {
        let mut source = sources[0].clone();
        source["id"] = json!(format!("s{n}"));
        sources.push(source);
    }
    for n in 1..=40_000 {
        entries.push(json!({"id":format!("example:e{n}"), "source":"example", "family":"example:amber", "name":"Fictional"}));
    }
    v["entries"] = json!(&entries);
    assert!(parse(&v).is_none());
    entries.pop();
    v["entries"] = json!(&entries);
    v["sources"] = json!(&sources);
    assert!(parse(&v).is_none());
    sources.pop();
    v["sources"] = json!(sources);
    let snapshot = parse(&v).unwrap();
    let page = snapshot.search(&Query {
        q: String::new(),
        page: 4000,
        year: None,
        package_ml: None,
    });
    assert_eq!(page.total, 40_000);
    assert_eq!(page.entries.len(), 10);
    assert_eq!(page.entries[9].id, "example:e39999");
}

#[test]
fn file_loader_refuses_symlinks_nonfiles_and_sparse_oversize() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("catalog.json");
    let link = dir.path().join("link.json");
    fs::write(&file, fixture().to_string()).unwrap();
    assert!(Snapshot::load(&file).is_some());
    symlink(&file, &link).unwrap();
    for path in [&link, dir.path(), Path::new("/dev/null")] {
        assert!(Snapshot::load(path).is_none());
    }
    fs::remove_file(&file).unwrap();
    assert!(Snapshot::load(&link).is_none());
    assert!(Snapshot::load(&file).is_none());
    File::create(&file)
        .unwrap()
        .set_len(32 * 1024 * 1024 + 1)
        .unwrap();
    assert!(Snapshot::load(&file).is_none());
}

#[test]
fn exact_code_handles_ambiguous_formats_without_choosing_a_registry_row() {
    let mut v = fixture();
    let mut upce = v["entries"][0].clone();
    upce["id"] = json!("example:expanded-upce");
    upce["gtin14"] = json!("00000100000016");
    v["entries"].as_array_mut().unwrap().push(upce);
    let snapshot = parse(&v).unwrap();
    for (q, total) in [
        ("00000116", 2),
        ("00000000000116", 1),
        ("000000000116", 1),
        ("0000000000116", 1),
        ("00000117", 0),
    ] {
        let page = snapshot.search(&Query {
            q: q.into(),
            page: 1,
            year: None,
            package_ml: None,
        });
        assert_eq!(page.total, total, "{q}");
    }
}

#[test]
fn filters_intersect_text_and_barcode_without_matching_missing_metadata() {
    let mut v = fixture();
    let base = v["entries"][0].clone();
    for (id, year, size) in [
        ("example:second", Some(2024), Some(750)),
        ("example:unknown-year", None, Some(750)),
        ("example:unknown-size", Some(2024), None),
        ("example:other", Some(2023), Some(700)),
    ] {
        let mut row = base.clone();
        row["id"] = json!(id);
        row["year"] = json!(year);
        row["package_ml"] = json!(size);
        v["entries"].as_array_mut().unwrap().push(row);
    }
    let snapshot = parse(&v).unwrap();
    for q in ["", "AMBER bourbon", "000000000116"] {
        let mut query = Query {
            q: q.into(),
            page: 1,
            year: None,
            package_ml: None,
        };
        assert_eq!(snapshot.search(&query).total, 5);
        query.year = Some(2024);
        assert_eq!(snapshot.search(&query).total, 3);
        query.package_ml = Some(750);
        let page = snapshot.search(&query);
        assert_eq!(page.total, 2);
        assert_eq!(page.entries[0].id, "example:amber-7");
        assert_eq!(page.entries[1].id, "example:second");
        query.year = None;
        assert_eq!(snapshot.search(&query).total, 3);
        query.year = Some(2023);
        assert_eq!(snapshot.search(&query).total, 0);
    }
}

#[tokio::test]
async fn no_configuration_or_failed_load_stays_unavailable() {
    assert!(Service::start(None).snapshot().await.is_none());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("catalog.json");
    fs::write(&file, b"not JSON").unwrap();
    let unavailable = Service::start(Some(file.clone().into_os_string()));
    assert!(unavailable.snapshot().await.is_none());
    fs::write(&file, fixture().to_string()).unwrap();
    assert!(unavailable.snapshot().await.is_none());
    assert!(
        Service::start(Some(file.into_os_string()))
            .snapshot()
            .await
            .is_some()
    );
}

#[tokio::test]
async fn rechecks_session_after_an_authorized_search_waits_for_the_worker() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("catalog.json");
    fs::write(&file, fixture().to_string()).unwrap();
    let service = Service::start(Some(file.into_os_string()));
    assert!(service.snapshot().await.is_some());
    let slot = service.work.acquire().await.unwrap();
    let now = Instant::now();
    let state = Arc::new(Mutex::new(Access::Active(Session {
        session: "owner-session".into(),
        csrf: "csrf-proof".into(),
        start: now,
        last: now,
        filters: Default::default(),
        filter_version: 0,
        preview: None,
    })));
    let request = Request::post(PATH)
        .header(header::COOKIE, "caskhead_owner=owner-session")
        .header("x-caskhead-csrf", "csrf-proof")
        .header("x-caskhead-compare", "1")
        .body(Body::from(r#"{"q":"amber","page":1}"#))
        .unwrap();
    let mut pending = Box::pin(lookup(
        State(state.clone()),
        Extension(service.clone()),
        Extension(sqlx::SqlitePool::connect_lazy("sqlite::memory:").unwrap()),
        request,
    ));
    std::future::poll_fn(|cx| {
        assert!(pending.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    *state.lock().unwrap() = Access::Closed;
    drop(slot);
    assert!(matches!(pending.await, Err(StatusCode::UNAUTHORIZED)));
}
