//! F03/F15: cross the desktop and CLI boundaries with two purchases of one release.
use super::{
    Server, csrf_value, drill_purchases, inventory_drill, json_cli_transfer, json_owner_edits,
};
use caskhead::{
    application::bottle_metadata,
    domain::{BottleId, BottleMetadata, FieldValue},
    storage,
};
use serde_json::{Value, json};

#[tokio::test]
async fn owner_metadata_survives_independent_cli_json_transfer() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let (first, second) = drill_purchases::enter(&server, &cookie).await;
    json_owner_edits::apply(&server, &cookie, &first).await;
    let source = inventory_drill::stop(server, pool).await;
    let destination = json_cli_transfer::transfer(source).await;

    // Reading the transferred metadata must not require a migration or repair.
    let pool = storage::open_current_read_only(destination.path())
        .await
        .unwrap();
    let server = Server::with_pool(destination, pool.clone()).await;
    server.send("GET /owner/collection", &cookie, "", 401).await;
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(page.matches(" data-bottle=\"").count(), 2);
    let csrf = csrf_value(&page);
    for (id, revision, expected) in [
        (
            &first,
            3,
            json!({"tags":["gift", "oak"], "fields":[
                ["Batch", "text", "雪\r\n001"],
                ["Offset", "integer", "-9223372036854775808"],
                ["Signed", "flag", "false"]
            ]}),
        ),
        (&second, 1, json!({"tags":[], "fields":[]})),
    ] {
        assert!(page.contains(&format!(
            r#" data-metadata="{id}" data-revision="{revision}""#
        )));
        let headers = format!(
            "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {id}\r\nX-Caskhead-Revision: {revision}\r\n"
        );
        let reply = server.send("GET /owner/metadata", &headers, "", 200).await;
        let actual: Value = serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(actual, expected);
    }

    // The superseded tag must remain in history but must not match current filters.
    let id = BottleId(u128::from_str_radix(&first, 16).unwrap().to_be_bytes());
    assert_eq!(
        bottle_metadata(&pool, id, 1).await.unwrap(),
        BottleMetadata::default()
    );
    let old = BottleMetadata::new(
        vec!["old".into()],
        vec![("Batch".into(), FieldValue::Text("001".into()))],
    )
    .unwrap();
    assert_eq!(bottle_metadata(&pool, id, 2).await.unwrap(), old);
    for (tag, count) in [("Gift", 1), ("Old", 0)] {
        let filter = json!({"csrf":csrf,"search":"","kind":"","location":"Shelf A",
            "tag":tag,"status":"sealed","sort":"name","archived":false});
        server
            .filters(
                &format!("{}{cookie}", server.origin()),
                &filter.to_string(),
                303,
            )
            .await;
        let results = server.send("GET /owner/collection", &cookie, "", 200).await;
        assert_eq!(results.matches(" data-bottle=\"").count(), count);
        assert_eq!(
            results
                .matches(&format!(r#" data-bottle="{first}" data-revision="3""#))
                .count(),
            count
        );
    }
    inventory_drill::stop(server, pool).await.close().unwrap();
}
