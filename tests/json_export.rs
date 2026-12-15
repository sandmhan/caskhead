//! Snapshot, failure and empty-schema contract for private logical exports.
use caskhead::{
    application::{JsonExportError, export_json},
    storage,
};
use serde_json::Value;
use tokio::io::AsyncReadExt;

#[tokio::test]
async fn snapshot_is_fixed_before_the_first_byte_even_with_a_slow_sink() {
    let dir = tempfile::tempdir().unwrap();
    let writer = storage::open(dir.path()).await.unwrap();
    let reader = storage::open_current_read_only(dir.path()).await.unwrap();
    let (mut sink, mut source) = tokio::io::duplex(1);
    let export = async {
        export_json(&reader, &mut sink).await.unwrap();
        drop(sink);
    };
    let consume = async {
        let mut bytes = vec![source.read_u8().await.unwrap()];
        sqlx::query("INSERT INTO release(id, name) VALUES(zeroblob(16), 'Later')")
            .execute(&writer)
            .await
            .unwrap();
        source.read_to_end(&mut bytes).await.unwrap();
        serde_json::from_slice::<Value>(&bytes).unwrap()
    };
    let ((), document) = tokio::join!(export, consume);
    assert_eq!(document.as_object().unwrap().len(), 3);
    assert_eq!(document["schema_version"], 1);
    let timestamp = document["exported_at"].as_str().unwrap();
    assert_eq!(timestamp.len(), 20);
    assert_eq!(timestamp.as_bytes()[10], b'T');
    assert!(timestamp.ends_with('Z'));
    let entities = document["entities"].as_object().unwrap();
    assert_eq!(entities.len(), 19);
    assert!(!entities.contains_key("photo"));
    assert!(
        entities
            .values()
            .all(|rows| rows.as_array().unwrap().is_empty())
    );
    let mut fresh = Vec::new();
    export_json(&reader, &mut fresh).await.unwrap();
    let fresh: Value = serde_json::from_slice(&fresh).unwrap();
    assert_eq!(fresh["entities"]["release"][0]["name"], "Later");
}

#[tokio::test]
async fn broken_pipe_is_an_error_and_schema_drift_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let (mut sink, source) = tokio::io::duplex(1);
    drop(source);
    assert!(matches!(
        export_json(&pool, &mut sink).await,
        Err(JsonExportError::Output)
    ));
    sqlx::query("ALTER TABLE release ADD COLUMN private_extra TEXT")
        .execute(&pool)
        .await
        .unwrap();
    let mut bytes = Vec::new();
    let err = export_json(&pool, &mut bytes).await.unwrap_err();
    assert!(matches!(err, JsonExportError::Storage));
    assert!(!err.to_string().contains("private_extra"));
    assert!(bytes.is_empty());
}

#[tokio::test]
async fn invalid_references_are_rejected_before_writing_any_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let mut db = pool.acquire().await.unwrap();
    // Keep the current schema but simulate an orphan left by an external writer.
    sqlx::raw_sql(
        "PRAGMA foreign_keys = OFF;
         INSERT INTO release(id, distillery_id, name)
         VALUES (zeroblob(16), zeroblob(16), 'Synthetic orphan');
         PRAGMA foreign_keys = ON;",
    )
    .execute(&mut *db)
    .await
    .unwrap();
    drop(db);

    let mut bytes = Vec::new();
    assert!(matches!(
        export_json(&pool, &mut bytes).await,
        Err(JsonExportError::Storage)
    ));
    assert!(bytes.is_empty());
}
