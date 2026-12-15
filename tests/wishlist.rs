//! F09: wishlist validation is local, lossless and reports only field names.
use caskhead::domain::{Price, ReleaseId, WishPriority, WishTarget, WishlistDraft};

const RELEASE: ReleaseId = ReleaseId([7; 16]);

fn draft() -> WishlistDraft {
    WishlistDraft {
        target: WishTarget::Release(RELEASE),
        priority: WishPriority::Normal,
        target_price: None,
        rarity: None,
        date: None,
        notes: None,
        links: vec![],
    }
}

fn price(minor: i64, currency: &str) -> Price {
    Price {
        minor,
        currency: currency.into(),
    }
}

// Error strings are identifiers, not the rejected input or an explanation.
fn field_error(item: &WishlistDraft, field: &'static str) {
    assert_eq!(item.validate(), Err(field));
}

#[test]
fn unknown_and_zero_are_distinct_and_prices_keep_each_items_currency() {
    let unknown = draft();
    let free = WishlistDraft {
        target_price: Some(price(0, "USD")),
        ..draft()
    };
    let other = WishlistDraft {
        target_price: Some(price(12345, "EUR")),
        ..draft()
    };
    for item in [&unknown, &free, &other] {
        assert_eq!(item.validate(), Ok(()));
    }
    assert!(unknown.target_price.is_none());
    let usd = free.target_price.as_ref().unwrap();
    let eur = other.target_price.as_ref().unwrap();
    assert_eq!((usd.minor, usd.currency.as_str()), (0, "USD"));
    assert_eq!((eur.minor, eur.currency.as_str()), (12345, "EUR"));
    assert_eq!(
        WishlistDraft {
            target_price: Some(price(i64::MAX, "JPY")),
            ..draft()
        }
        .validate(),
        Ok(())
    );
}

#[test]
fn all_priorities_and_both_target_forms_validate_without_rewriting() {
    for priority in [WishPriority::Low, WishPriority::Normal, WishPriority::High] {
        let item = WishlistDraft {
            priority,
            ..draft()
        };
        assert_eq!(item.validate(), Ok(()));
        assert!(matches!(item.target, WishTarget::Release(id) if id == RELEASE));
    }
    let name = "  Café / Batch 01  ";
    let links = vec![
        "https://example.invalid/item?q=one%20two#detail".to_owned(),
        "http://example.invalid:8080/path".to_owned(),
    ];
    let item = WishlistDraft {
        target: WishTarget::DraftName(name.into()),
        rarity: Some("  Limited  ".into()),
        notes: Some("Line 1\nLine 2".into()),
        links: links.clone(),
        ..draft()
    };
    assert_eq!(item.validate(), Ok(()));
    assert!(matches!(&item.target, WishTarget::DraftName(value) if value == name));
    assert_eq!(item.rarity.as_deref(), Some("  Limited  "));
    assert_eq!(item.notes.as_deref(), Some("Line 1\nLine 2"));
    assert_eq!(item.links, links);
}

#[test]
fn dates_are_optional_real_gregorian_calendar_days() {
    assert_eq!(draft().validate(), Ok(()));
    for date in ["0001-01-01", "2000-02-29", "2024-02-29", "9999-12-31"] {
        assert_eq!(
            WishlistDraft {
                date: Some(date.into()),
                ..draft()
            }
            .validate(),
            Ok(()),
            "{date}"
        );
    }
    for date in [
        "",
        "0000-01-01",
        "1900-02-29",
        "2025-02-29",
        "2025-04-31",
        "2025-13-01",
        "2025-1-01",
        "2025-01-01T00:00:00Z",
    ] {
        field_error(
            &WishlistDraft {
                date: Some(date.into()),
                ..draft()
            },
            "date",
        );
    }
}

#[test]
fn price_rejects_negative_and_invalid_currency_codes() {
    field_error(
        &WishlistDraft {
            target_price: Some(price(-1, "USD")),
            ..draft()
        },
        "target_price",
    );
    for code in ["", "usd", "US", "USDD", "123", "ZZZ", "XXX", "USD\0"] {
        field_error(
            &WishlistDraft {
                target_price: Some(price(1, code)),
                ..draft()
            },
            "target_price",
        );
    }
}

#[test]
fn text_limits_are_bytes_and_rejections_identify_only_the_field() {
    let item = WishlistDraft {
        target: WishTarget::DraftName("é".repeat(256)),
        rarity: Some("é".repeat(256)),
        notes: Some("é".repeat(8192)),
        ..draft()
    };
    assert_eq!(item.validate(), Ok(()));
    for text in [
        "".into(),
        " \t".into(),
        "é".repeat(257),
        "private\0draft".into(),
    ] {
        field_error(
            &WishlistDraft {
                target: WishTarget::DraftName(text),
                ..draft()
            },
            "target",
        );
    }
    for text in [
        "".into(),
        " \t".into(),
        "é".repeat(257),
        "private\0rarity".into(),
    ] {
        field_error(
            &WishlistDraft {
                rarity: Some(text),
                ..draft()
            },
            "rarity",
        );
    }
    for text in [
        "".into(),
        " \t".into(),
        "é".repeat(8193),
        "private\0notes".into(),
    ] {
        field_error(
            &WishlistDraft {
                notes: Some(text),
                ..draft()
            },
            "notes",
        );
    }
}

#[test]
fn public_validation_enforces_link_count_and_utf8_byte_limits() {
    let prefix = "https://example.invalid/";
    let link = format!("{prefix}{}", "é".repeat((2048 - prefix.len()) / 2));
    assert_eq!(link.len(), 2048);
    let mut item = WishlistDraft {
        links: vec![link; 16],
        ..draft()
    };
    assert_eq!(item.validate(), Ok(()));

    item.links[0].push('x');
    field_error(&item, "links");
    item.links[0].pop();
    item.links.push(prefix.into());
    field_error(&item, "links");
}

#[test]
fn links_are_manual_http_or_https_without_credentials() {
    for url in [
        "javascript:alert(1)",
        "file:///tmp/private",
        "ftp://example.invalid/item",
        "//example.invalid/path",
        "https://",
        "https://user@example.invalid/",
        "https://user:secret@example.invalid/",
        "http://:secret@example.invalid/",
        "https://example.invalid/contains space",
        "https://example.invalid/\0private",
    ] {
        field_error(
            &WishlistDraft {
                links: vec![url.into()],
                ..draft()
            },
            "links",
        );
    }
    // One bad entry among good ones must not be ignored.
    field_error(
        &WishlistDraft {
            links: vec![
                "https://example.invalid/".into(),
                "https://user:secret@example.invalid/".into(),
            ],
            ..draft()
        },
        "links",
    );
}
