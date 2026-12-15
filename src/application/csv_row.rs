use crate::domain::{
    Acquisition, Bottle, BottleContents, BottleId, BottleMetadata, BottleStatus, ContentsError,
    Price, ReleaseDetails, ReleaseId, valid_text,
};

/// Validated purchase and release. CSV has no origin ID or revision history.
#[derive(Debug)]
pub(super) struct Row {
    pub(super) bottle: Bottle,
    pub(super) metadata: BottleMetadata,
    pub(super) release: ReleaseDetails,
    pub(super) origin: [Option<String>; 3],
}

pub(super) fn uuid(value: &str) -> Option<[u8; 16]> {
    const HYPHENS: [usize; 4] = [8, 13, 18, 23];
    let bytes = value.as_bytes();
    if bytes.len() != 36 || HYPHENS.iter().any(|&i| bytes[i] != b'-') {
        return None;
    }
    let mut result = [0; 16];
    let hex = bytes
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(i, byte)| (!HYPHENS.contains(&i)).then_some(byte));
    for (nibble, byte) in hex.enumerate() {
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => return None,
        };
        result[nibble / 2] |= digit << if nibble.is_multiple_of(2) { 4 } else { 0 };
    }
    Some(result)
}

fn number<T: std::str::FromStr>(value: &str) -> Option<T> {
    (!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

fn abv(value: &str) -> Option<u16> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|b| b.is_ascii_digit())
        || (value.contains('.') && fraction.is_empty())
    {
        return None;
    }
    let whole: u16 = number(whole)?;
    let fraction = match fraction.len() {
        0 => 0,
        1 => number::<u16>(fraction)? * 10,
        _ => number(fraction)?,
    };
    whole
        .checked_mul(100)?
        .checked_add(fraction)
        .filter(|&v| v <= 10000)
}

/// Parse a row in the canonical raw export column order; errors never contain input.
pub(super) fn parse(cells: &[String; 20]) -> Result<Row, &'static str> {
    let optional = |i: usize| (!cells[i].is_empty()).then(|| cells[i].clone());
    let bottle_id = BottleId(uuid(&cells[0]).ok_or("bottle_id")?);
    let release_id = ReleaseId(uuid(&cells[1]).ok_or("release_id")?);
    let distillery = optional(5);
    let country = optional(6);
    let region = optional(7);
    for (field, value, max) in [
        ("distillery", &distillery, 16384),
        ("country", &country, usize::MAX),
        ("region", &region, usize::MAX),
    ] {
        if value.as_deref().is_some_and(|s| !valid_text(s, max)) {
            return Err(field);
        }
    }
    if distillery.is_none() {
        if country.is_some() {
            return Err("country");
        }
        if region.is_some() {
            return Err("region");
        }
    }
    let release = ReleaseDetails {
        name: cells[3].clone(),
        brand: optional(2),
        kind: optional(4),
        age_years: if cells[8].is_empty() {
            None
        } else {
            Some(number(&cells[8]).ok_or("age_years")?)
        },
        abv_bp: if cells[9].is_empty() {
            None
        } else {
            Some(abv(&cells[9]).ok_or("abv_percent")?)
        },
        batch: optional(10),
        notes: optional(19),
        ..Default::default()
    };
    release.validate().map_err(|field| {
        if field == "abv_bp" {
            "abv_percent"
        } else {
            field
        }
    })?;
    let (contents, acquisition, metadata) = parse_bottle(cells)?;
    Ok(Row {
        bottle: Bottle {
            id: bottle_id,
            release_id,
            contents,
            acquisition,
            revision: 1,
            archived: false,
        },
        metadata,
        release,
        origin: [distillery, country, region],
    })
}

fn parse_bottle(
    cells: &[String; 20],
) -> Result<(BottleContents, Acquisition, BottleMetadata), &'static str> {
    let optional = |i: usize| (!cells[i].is_empty()).then(|| cells[i].clone());
    let capacity = number(&cells[11]).ok_or("capacity_ml")?;
    let remaining = number(&cells[12]).ok_or("remaining_ml")?;
    let status = match cells[13].as_str() {
        "sealed" => BottleStatus::Sealed,
        "opened" => BottleStatus::Opened,
        "finished" => BottleStatus::Finished,
        _ => return Err("status"),
    };
    let contents =
        BottleContents::new(capacity, remaining, status).map_err(|error| match error {
            ContentsError::ZeroCapacity => "capacity_ml",
            _ => "remaining_ml",
        })?;
    let cost = match (optional(15), optional(16)) {
        (None, None) => None,
        (Some(_), None) => return Err("currency"),
        (None, Some(_)) => return Err("cost_minor"),
        (Some(minor), Some(currency)) => Some(Price {
            minor: number(&minor).ok_or("cost_minor")?,
            currency,
        }),
    };
    let acquisition = Acquisition {
        purchase_date: optional(14),
        cost,
        location: optional(17),
    };
    acquisition.validate()?;
    let tags: Vec<String> = serde_json::from_str(&cells[18]).map_err(|_| "tags")?;
    let metadata = BottleMetadata::new(tags.clone(), vec![])?;
    // The domain canonicalizes tags; reject lossy input rather than silently
    // trimming, case-folding, or dropping duplicates during raw import.
    if metadata.tags().count() != tags.len()
        || tags
            .iter()
            .any(|tag| !metadata.tags().any(|stored| stored == tag))
    {
        return Err("tags");
    }
    Ok((contents, acquisition, metadata))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> [String; 20] {
        [
            "00112233-4455-6677-8899-aabbccddeeff",
            "ffeeddcc-bbaa-9988-7766-554433221100",
            " Brand ",
            "=HYPERLINK(\"https://example.invalid\")",
            "Rye",
            "Distillery",
            "US",
            "Kentucky",
            "0",
            "40.05",
            "001",
            "750",
            "0",
            "finished",
            "2024-02-29",
            "0",
            "USD",
            "+Shelf",
            "[\"gift\",\"rare\"]",
            "@note,\nquoted",
        ]
        .map(str::to_owned)
    }

    #[test]
    fn preserves_raw_values_and_zero() {
        let parsed = parse(&row()).unwrap();
        assert_eq!(
            parsed.bottle.id.0,
            [
                0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
                0xee, 0xff
            ]
        );
        assert_eq!(
            parsed.release.name,
            "=HYPERLINK(\"https://example.invalid\")"
        );
        assert_eq!(parsed.release.brand.as_deref(), Some(" Brand "));
        assert_eq!(parsed.release.batch.as_deref(), Some("001"));
        assert_eq!(parsed.release.abv_bp, Some(4005));
        assert_eq!(parsed.release.age_years, Some(0));
        let (contents, acquisition, metadata) = parse_bottle(&row()).unwrap();
        assert_eq!(contents.remaining_ml(), 0);
        assert_eq!(acquisition.cost.unwrap().minor, 0);
        assert_eq!(acquisition.location.as_deref(), Some("+Shelf"));
        assert_eq!(parsed.release.notes.as_deref(), Some("@note,\nquoted"));
        assert_eq!(metadata.tags().collect::<Vec<_>>(), ["gift", "rare"]);
    }

    #[test]
    fn rejects_hostile_numbers_and_reports_only_column_names() {
        for (index, value, error) in [
            (0, "00112233-4455-6677-8899-AABBCCDDEEFF", "bottle_id"),
            (1, "bad-secret", "release_id"),
            (8, "-1", "age_years"),
            (8, "65536", "age_years"),
            (9, "1e2", "abv_percent"),
            (9, "40.001", "abv_percent"),
            (9, "100.01", "abv_percent"),
            (9, "NaN", "abv_percent"),
            (11, "0", "capacity_ml"),
            (12, "-1", "remaining_ml"),
            (13, "unknown", "status"),
            (14, "2023-02-29", "purchase_date"),
            (15, "-1", "cost_minor"),
            (16, "ZZZ", "currency"),
            (18, "[1]", "tags"),
            (18, "[\" Gift \" ]", "tags"),
            (18, "[\"gift\",\"gift\"]", "tags"),
            (19, "\0secret", "notes"),
        ] {
            let mut cells = row();
            cells[index] = value.into();
            assert_eq!(parse(&cells).unwrap_err(), error);
        }
    }

    #[test]
    fn validates_relationships_and_optional_unknowns() {
        let mut cells = row();
        for index in [2, 4, 5, 6, 7, 8, 9, 10, 14, 15, 16, 17, 19] {
            cells[index].clear();
        }
        cells[18] = "[]".into();
        let parsed = parse(&cells).unwrap();
        assert_eq!(parsed.release.abv_bp, None);
        assert_eq!(parse_bottle(&cells).unwrap().1.cost, None);
        assert_eq!(parsed.origin, [None, None, None]);
        cells[6] = "US".into();
        assert_eq!(parse(&cells).unwrap_err(), "country");
        cells[6].clear();
        cells[7] = "Kentucky".into();
        assert_eq!(parse(&cells).unwrap_err(), "region");
        cells[7].clear();
        cells[15] = "0".into();
        assert_eq!(parse(&cells).unwrap_err(), "currency");
        cells[15].clear();
        cells[16] = "USD".into();
        assert_eq!(parse(&cells).unwrap_err(), "cost_minor");
    }
}
