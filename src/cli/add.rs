//! Arguments and draft validation for local `collection add`.

use crate::domain::{Acquisition, BottleContents, BottleStatus, Price, ReleaseDetails, ReleaseId};

/// Add one full, sealed bottle to an existing, current collection.
#[derive(Clone, clap::Args)]
#[command(group(clap::ArgGroup::new("release_target").required(true).args(["name", "release_id"])))]
pub struct Add {
    /// Create a new release with this name, without matching existing releases by name.
    #[arg(long, value_name = "NAME")]
    name: Option<String>,
    /// Optional brand of the new release. Requires --name.
    #[arg(
        long,
        value_name = "BRAND",
        requires = "name",
        conflicts_with = "release_id"
    )]
    brand: Option<String>,
    /// Use an active release by lowercase hyphenated UUID. Requires --release-revision.
    #[arg(long, value_name = "UUID", requires = "release_revision")]
    release_id: Option<String>,
    /// Exact positive revision of the release you reviewed. Requires --release-id.
    #[arg(
        long,
        value_name = "N",
        requires = "release_id",
        conflicts_with = "name",
        allow_negative_numbers = true
    )]
    release_revision: Option<String>,
    /// Positive capacity in whole milliliters. The new bottle starts full.
    #[arg(long, value_name = "N", allow_negative_numbers = true)]
    capacity_ml: String,
    /// Optional bottle storage location.
    #[arg(long, value_name = "TEXT")]
    location: Option<String>,
    /// Optional calendar date of purchase.
    #[arg(long, value_name = "YYYY-MM-DD")]
    purchase_date: Option<String>,
    /// Nonnegative cost in minor units. Requires --currency.
    #[arg(
        long,
        value_name = "N",
        requires = "currency",
        allow_negative_numbers = true
    )]
    cost_minor: Option<String>,
    /// Uppercase ISO 4217 currency with minor units. Requires --cost-minor.
    #[arg(long, value_name = "CODE", requires = "cost_minor")]
    currency: Option<String>,
    /// Confirm adding one bottle.
    #[arg(long, required = true)]
    yes: bool,
    /// Print a JSON success report instead of text.
    #[arg(long)]
    json: bool,
}

/// The release to use for the new bottle.
pub enum Target {
    /// Create a new release atomically with the bottle.
    New(ReleaseDetails),
    /// Use the given existing release only if it is active at the reviewed revision.
    Existing(ReleaseId, i64),
}

impl Add {
    /// Validate the confirmed draft before opening storage. Returns the release
    /// target, full sealed contents, acquisition and JSON report preference.
    /// Errors describe the invalid option without including any supplied value.
    pub fn into_draft(self) -> Result<(Target, BottleContents, Acquisition, bool), &'static str> {
        // Recheck the effective combination after a possible Clap argument update.
        if !self.yes {
            return Err("collection add requires --yes");
        }
        let target = match (
            self.name,
            self.brand,
            self.release_id,
            self.release_revision,
        ) {
            (Some(name), brand, None, None) => {
                let details = ReleaseDetails {
                    name,
                    brand,
                    ..Default::default()
                };
                details.validate().map_err(|field| match field {
                    "name" => "invalid --name",
                    "brand" => "invalid --brand",
                    _ => "invalid release details",
                })?;
                Target::New(details)
            }
            (None, None, Some(id), Some(revision)) => {
                let id =
                    release_uuid(&id).ok_or("--release-id must be a lowercase hyphenated UUID")?;
                let revision = decimal::<i64>(&revision)
                    .filter(|&n| n > 0)
                    .ok_or("--release-revision must be a positive 64-bit integer")?;
                Target::Existing(id, revision)
            }
            _ => return Err("choose --name [--brand] or --release-id with --release-revision"),
        };

        // Parse numeric tokens here, not in Clap, so validation cannot echo them.
        const CAPACITY_ERROR: &str =
            "--capacity-ml must be a positive whole number within the 32-bit unsigned range";
        let capacity = decimal(&self.capacity_ml).ok_or(CAPACITY_ERROR)?;
        let contents = BottleContents::new(capacity, capacity, BottleStatus::Sealed)
            .map_err(|_| CAPACITY_ERROR)?;
        let cost = match (self.cost_minor, self.currency) {
            (None, None) => None,
            (Some(amount), Some(currency)) => Some(Price {
                minor: decimal(&amount)
                    .ok_or("--cost-minor must be a nonnegative 64-bit integer")?,
                currency,
            }),
            _ => return Err("--cost-minor and --currency must be supplied together"),
        };
        let acquisition = Acquisition {
            purchase_date: self.purchase_date,
            cost,
            location: self.location,
        };
        acquisition.validate().map_err(|field| match field {
            "purchase_date" => "--purchase-date must be a valid YYYY-MM-DD date",
            "currency" => "--currency must be a supported uppercase ISO 4217 code",
            "location" => "invalid --location",
            _ => "invalid acquisition details",
        })?;
        Ok((target, contents, acquisition, self.json))
    }
}

fn decimal<T: std::str::FromStr>(value: &str) -> Option<T> {
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn release_uuid(value: &str) -> Option<ReleaseId> {
    const HYPHENS: [usize; 4] = [8, 13, 18, 23];
    let bytes = value.as_bytes();
    if bytes.len() != 36 || HYPHENS.iter().any(|&i| bytes[i] != b'-') {
        return None;
    }
    let mut id = [0; 16];
    let digits = bytes
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(i, byte)| (!HYPHENS.contains(&i)).then_some(byte));
    for (i, byte) in digits.enumerate() {
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => return None,
        };
        id[i / 2] |= digit << if i.is_multiple_of(2) { 4 } else { 0 };
    }
    Some(ReleaseId(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::{Parser, Subcommand, error::ErrorKind};

    const RELEASE: &str = "01234567-89ab-4def-8123-456789abcdef";
    const NEW: &[&str] = &["--name", "Example rye", "--capacity-ml", "700", "--yes"];

    #[derive(Parser)]
    struct Harness {
        #[command(subcommand)]
        command: Root,
    }

    #[derive(Subcommand)]
    enum Root {
        #[command(subcommand)]
        Collection(Collection),
    }

    #[derive(Subcommand)]
    enum Collection {
        Add(Add),
    }

    fn parse(flags: &[&str]) -> Result<Add, clap::Error> {
        let Harness {
            command: Root::Collection(Collection::Add(add)),
        } = Harness::try_parse_from(
            ["caskhead", "collection", "add"]
                .into_iter()
                .chain(flags.iter().copied()),
        )?;
        Ok(add)
    }

    #[test]
    fn new_release_and_acquisition_produce_a_full_sealed_draft() {
        let args = [
            NEW,
            &[
                "--brand",
                "Example brand",
                "--location",
                "Top shelf",
                "--purchase-date",
                "2024-02-29",
                "--cost-minor",
                "0",
                "--currency",
                "JPY",
                "--json",
            ],
        ]
        .concat();
        let (target, contents, acquisition, json) = parse(&args).unwrap().into_draft().unwrap();
        let Target::New(details) = target else {
            panic!("expected a new release");
        };
        assert_eq!(
            details,
            ReleaseDetails {
                name: "Example rye".into(),
                brand: Some("Example brand".into()),
                ..Default::default()
            }
        );
        assert_eq!(
            (
                contents.capacity_ml(),
                contents.remaining_ml(),
                contents.status()
            ),
            (700, 700, BottleStatus::Sealed)
        );
        assert_eq!(
            acquisition,
            Acquisition {
                location: Some("Top shelf".into()),
                purchase_date: Some("2024-02-29".into()),
                cost: Some(Price {
                    minor: 0,
                    currency: "JPY".into()
                }),
            }
        );
        assert!(json);
    }

    #[test]
    fn existing_release_retains_exact_uuid_and_reviewed_revision() {
        let (target, contents, acquisition, json) = parse(&[
            "--release-id",
            RELEASE,
            "--release-revision",
            "9007199254740993",
            "--capacity-ml",
            "1",
            "--yes",
        ])
        .unwrap()
        .into_draft()
        .unwrap();
        let Target::Existing(ReleaseId(id), revision) = target else {
            panic!("expected an existing release");
        };
        assert_eq!(
            id,
            [
                0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0x4d, 0xef, 0x81, 0x23, 0x45, 0x67, 0x89, 0xab,
                0xcd, 0xef
            ]
        );
        assert_eq!(revision, 9_007_199_254_740_993);
        assert_eq!(
            (
                contents.capacity_ml(),
                contents.remaining_ml(),
                contents.status()
            ),
            (1, 1, BottleStatus::Sealed)
        );
        assert_eq!(acquisition, Acquisition::default());
        assert!(!json);
    }

    #[test]
    fn parser_rejects_unconfirmed_incomplete_mixed_or_duplicate_flags() {
        for flags in [
            &["--name=Example rye", "--capacity-ml=700"][..],
            &["--name=Example rye", "--capacity-ml=700", "--yes=false"],
            &["--name=Example rye", "--yes"],
            &["--capacity-ml=700", "--yes"],
            &["--brand=Example brand", "--capacity-ml=700", "--yes"],
            &["--release-id", RELEASE, "--capacity-ml=700", "--yes"],
            &["--release-revision=1", "--capacity-ml=700", "--yes"],
            &[
                "--release-id",
                RELEASE,
                "--release-revision=1",
                "--brand=Example brand",
                "--capacity-ml=700",
                "--yes",
            ],
        ] {
            assert!(parse(flags).is_err(), "accepted {flags:?}");
        }
        for flags in [
            &["--release-id", RELEASE, "--release-revision=1"][..],
            &["--release-revision=1"],
            &["--cost-minor", "0"],
            &["--currency", "JPY"],
            &["--yes"],
            &["--name", "Another rye"],
        ] {
            assert!(parse(&[NEW, flags].concat()).is_err(), "accepted {flags:?}");
        }
    }

    #[test]
    fn existing_release_rejects_noncanonical_uuids_and_invalid_revisions() {
        let draft_error = |id, revision| {
            parse(&[
                "--release-id",
                id,
                "--release-revision",
                revision,
                "--capacity-ml",
                "700",
                "--yes",
            ])
            .unwrap()
            .into_draft()
            .err()
            .expect("expected draft validation to reject the value")
        };
        for id in [
            "01234567-89AB-4def-8123-456789abcdef",
            "0123456789ab4def8123456789abcdef",
            "{01234567-89ab-4def-8123-456789abcdef}",
            "01234567-89ab-4def-8123-456789abcdeg",
            "012345678-9ab-4def-8123-456789abcdef",
            "01234567-89ab-4def-8123-456789abcdé",
        ] {
            let error = draft_error(id, "1");
            assert!(error.contains("--release-id") && !error.contains(id));
        }
        for revision in ["0", "-1", "1.5", "9223372036854775808", "Private revision"] {
            let error = draft_error(RELEASE, revision);
            assert!(error.contains("--release-revision") && !error.contains("Private revision"));
        }
    }

    #[test]
    fn invalid_capacity_release_and_purchase_values_get_field_only_diagnostics() {
        let oversized = "é".repeat(257);
        for (flag, value, companion) in [
            ("--capacity-ml", "0", &[][..]),
            ("--capacity-ml", "-1", &[][..]),
            ("--capacity-ml", "4294967296", &[][..]),
            ("--capacity-ml", "Private test value", &[][..]),
            ("--name", " ", &[][..]),
            ("--brand", "", &[][..]),
            ("--location", "\t", &[][..]),
            ("--name", oversized.as_str(), &[][..]),
            ("--brand", oversized.as_str(), &[][..]),
            ("--location", oversized.as_str(), &[][..]),
            ("--purchase-date", "1900-02-29", &[][..]),
            ("--purchase-date", "2024-2-09", &[][..]),
            ("--cost-minor", "-1", &["--currency", "USD"][..]),
            (
                "--cost-minor",
                "9223372036854775808",
                &["--currency", "USD"][..],
            ),
            (
                "--currency",
                "Private test value",
                &["--cost-minor", "0"][..],
            ),
        ] {
            let mut flags = NEW.to_vec();
            if let Some(index) = flags.iter().position(|&v| v == flag) {
                flags[index + 1] = value;
            } else {
                flags.extend([flag, value]);
            }
            flags.extend_from_slice(companion);
            let error = parse(&flags)
                .unwrap()
                .into_draft()
                .err()
                .expect("expected an invalid draft");
            assert!(
                error.contains(flag)
                    && !error.contains("Private test value")
                    && !error.contains(&oversized),
                "wrong diagnostic for {flag}: {error}"
            );
        }
    }

    #[test]
    fn help_explains_confirmation_and_reviewed_release_selection() {
        let error = parse(&["--help"]).err().expect("expected help");
        assert_eq!(error.kind(), ErrorKind::DisplayHelp);
        let help = error.to_string();
        for text in [
            "--name <NAME>",
            "--brand <BRAND>",
            "--release-id <UUID>",
            "--release-revision <N>",
            "--yes",
            "--json",
            "reviewed",
        ] {
            assert!(help.contains(text), "missing {text:?}");
        }
    }
}
