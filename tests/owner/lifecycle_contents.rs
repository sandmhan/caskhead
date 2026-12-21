//! F04 (#7): correct an owner-entered purchase from sealed through finished.
use super::{Server, csrf_value};
use serde_json::json;

const COLLECTION: &str = "GET /owner/collection";
const CONTENTS: &str = "POST /owner/contents";
const JSON: &str = "application/json";

/// Exercise the second purchase after its metadata and photo edits advanced it to revision 3.
pub(super) async fn finish(server: &Server, cookie: &str, second: &str) {
    let page = server.send(COLLECTION, cookie, "", 200).await;
    assert_card(&page, second, 3, "Sealed", 750, "100%");
    let csrf = csrf_value(&page);
    let headers = format!("{}{cookie}", server.origin());
    let correction = |revision: &str, status: &str, remaining_ml: u32, confirm: bool| {
        json!({"csrf": csrf, "confirm": confirm, "bottle": second, "revision": revision,
            "capacity_ml": 750, "remaining_ml": remaining_ml, "status": status})
        .to_string()
    };

    for (draft, refused) in [
        (correction("3", "sealed", 350, true), 422),
        (correction("3", "opened", 0, true), 422),
        (correction("3", "opened", 751, true), 422),
        (correction("3", "finished", 350, true), 422),
        (correction("3", "opened", 350, false), 422),
        (correction("2", "opened", 350, true), 409),
    ] {
        server
            .request(CONTENTS, &headers, JSON, draft, refused)
            .await;
        let page = server.send(COLLECTION, cookie, "", 200).await;
        assert_card(&page, second, 3, "Sealed", 750, "100%");
    }

    let opened = server
        .request(
            CONTENTS,
            &headers,
            JSON,
            correction("3", "opened", 350, true),
            303,
        )
        .await;
    assert!(opened.contains("location: /owner/collection\r\n"));
    let page = server.send(COLLECTION, cookie, "", 200).await;
    assert_card(&page, second, 4, "Opened", 350, "47%");

    // Even a valid finished state must not overwrite the newly opened revision.
    server
        .request(
            CONTENTS,
            &headers,
            JSON,
            correction("3", "finished", 0, true),
            409,
        )
        .await;
    let page = server.send(COLLECTION, cookie, "", 200).await;
    assert_card(&page, second, 4, "Opened", 350, "47%");

    let finished = server
        .request(
            CONTENTS,
            &headers,
            JSON,
            correction("4", "finished", 0, true),
            303,
        )
        .await;
    assert!(finished.contains("location: /owner/collection\r\n"));
    let page = server.send(COLLECTION, cookie, "", 200).await;
    assert_card(&page, second, 5, "Finished", 0, "0%");
}

fn assert_card(page: &str, id: &str, revision: u32, status: &str, remaining_ml: u32, fill: &str) {
    let bottle = format!(r#"<p class="bottle-id">Bottle ID: {id}</p>"#);
    let card = page
        .split(r#"<li class="bottle-card"><div id="release-"#)
        .skip(1)
        .map(|item| item.split_once("</li>").unwrap().0)
        .find(|card| card.contains(&bottle))
        .expect("selected purchase missing from collection");
    assert!(
        card.contains(&format!(
            "<p>{status} · {remaining_ml} of 750 mL remaining ({fill})</p>"
        )),
        "expected rendered {status} state with {remaining_ml} of 750 mL remaining ({fill})"
    );
    let status = status.to_ascii_lowercase();
    assert!(
        card.contains(&format!(
            r#"data-contents="{id}" data-revision="{revision}" data-status="{status}" data-capacity="750" data-remaining="{remaining_ml}">Edit contents</button>"#
        )),
        "expected edit snapshot at revision {revision} with {status} and {remaining_ml} mL remaining"
    );
}
