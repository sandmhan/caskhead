use caskhead::domain::{BottleId, Rating, TastingDraft};

const BOTTLE: BottleId = BottleId([1; 16]);

fn draft() -> TastingDraft {
    TastingDraft {
        date: "2024-02-29".into(),
        nose: Some("Citrus".into()),
        ..Default::default()
    }
}

#[test]
fn separate_notes_on_one_day_keep_zero_distinct_from_unrated() {
    let first = draft().for_bottle(BOTTLE).unwrap();
    let second = TastingDraft {
        rating: Some("0.0".parse().unwrap()),
        tags: vec![" Vanilla ".into(), "oak".into(), "OAK".into()],
        palate: Some("Honey".into()),
        finish: Some("Dry".into()),
        notes: Some("Retaste\nwith water".into()),
        ..draft()
    }
    .for_bottle(BOTTLE)
    .unwrap();
    assert_eq!(first.bottle_id(), BOTTLE);
    assert_eq!(second.bottle_id(), BOTTLE);
    assert_eq!(first.details().date, second.details().date);
    assert_eq!(first.details().rating, None);
    assert!(first.details().tags.is_empty());
    let details = second.details();
    assert_eq!(details.rating.map(Rating::tenths), Some(0));
    assert_eq!(details.tags, ["oak", "vanilla"]);
    assert_eq!(details.nose.as_deref(), Some("Citrus"));
    assert_eq!(details.palate.as_deref(), Some("Honey"));
    assert_eq!(details.finish.as_deref(), Some("Dry"));
    assert_eq!(details.notes.as_deref(), Some("Retaste\nwith water"));
}

#[test]
fn rejects_impossible_dates_and_invalid_content_by_field() {
    for date in ["", "0000-01-01", "1900-02-29", "2025-04-31", "2025-1-01"] {
        let entry = TastingDraft {
            date: date.into(),
            ..draft()
        };
        assert_eq!(entry.for_bottle(BOTTLE).unwrap_err(), "date");
    }
    for (field, entry) in [
        (
            "nose",
            TastingDraft {
                nose: Some(" ".into()),
                ..draft()
            },
        ),
        (
            "palate",
            TastingDraft {
                palate: Some("a\0b".into()),
                ..draft()
            },
        ),
        (
            "finish",
            TastingDraft {
                finish: Some("é".repeat(8193)),
                ..draft()
            },
        ),
        (
            "notes",
            TastingDraft {
                notes: Some("\t".into()),
                ..draft()
            },
        ),
        (
            "tags",
            TastingDraft {
                tags: vec!["oak".into(); 33],
                ..draft()
            },
        ),
        (
            "tags",
            TastingDraft {
                tags: vec!["é".repeat(33)],
                ..draft()
            },
        ),
    ] {
        assert_eq!(entry.for_bottle(BOTTLE).unwrap_err(), field);
    }
    let entry = TastingDraft {
        tags: vec!["é".repeat(32); 32],
        notes: Some("é".repeat(8192)),
        ..draft()
    };
    assert_eq!(entry.for_bottle(BOTTLE).unwrap().details().tags.len(), 1);
}
