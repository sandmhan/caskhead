use super::{Acquisition, Price, ReleaseId, acquisition::valid_date, valid_text, wishlist_links};

/// The catalog release or free-text name a wish refers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WishTarget {
    /// A catalog release ID; in-memory validation does not resolve it.
    Release(ReleaseId),
    /// A nonblank, NUL-free name of at most 512 UTF-8 bytes.
    DraftName(String),
}

/// Owner-assigned wishlist priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WishPriority {
    /// Low priority.
    Low,
    /// Normal priority.
    Normal,
    /// High priority.
    High,
}

/// In-memory wishlist input. Unknown details are absent, not placeholders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WishlistDraft {
    /// Exactly one release ID or draft name.
    pub target: WishTarget,
    /// Owner-assigned priority.
    pub priority: WishPriority,
    /// Target amount in nonnegative minor units with an accepted ISO 4217 code.
    pub target_price: Option<Price>,
    /// Rarity description, at most 512 UTF-8 bytes.
    pub rarity: Option<String>,
    /// Gregorian calendar day in YYYY-MM-DD form, independent of time zone.
    pub date: Option<String>,
    /// Private notes, at most 16 KiB of UTF-8.
    pub notes: Option<String>,
    /// Up to 16 inert HTTP(S) references of at most 2048 UTF-8 bytes each.
    /// Their text is checked, not fetched or certified safe to open.
    pub links: Vec<String>,
}

impl WishlistDraft {
    /// Check a draft without changing it, saving it or resolving its release ID.
    /// Supplied text must be nonblank and NUL-free. Errors contain only a field
    /// name: `target`, `rarity`, `notes`, `date`, `target_price`, or `links`.
    ///
    /// ```
    /// use caskhead::domain::{WishPriority, WishTarget, WishlistDraft};
    /// let draft = WishlistDraft {
    ///     target: WishTarget::DraftName("Sample rye".into()),
    ///     priority: WishPriority::Normal,
    ///     target_price: None,
    ///     rarity: None,
    ///     date: Some("2024-02-29".into()),
    ///     notes: None,
    ///     links: Vec::new(),
    /// };
    /// assert_eq!(draft.validate(), Ok(()));
    /// ```
    pub fn validate(&self) -> Result<(), &'static str> {
        if matches!(&self.target, WishTarget::DraftName(name) if !valid_text(name, 512)) {
            return Err("target");
        }
        for (field, text, max_bytes) in [
            ("rarity", self.rarity.as_deref(), 512),
            ("notes", self.notes.as_deref(), 16 * 1024),
        ] {
            if text.is_some_and(|text| !valid_text(text, max_bytes)) {
                return Err(field);
            }
        }
        if self.date.as_deref().is_some_and(|date| !valid_date(date)) {
            return Err("date");
        }
        if self.target_price.as_ref().is_some_and(|price| {
            // Bound the clone before passing an owned price to Acquisition.
            price.currency.len() != 3
                || Acquisition {
                    cost: Some(price.clone()),
                    ..Default::default()
                }
                .validate()
                .is_err()
        }) {
            return Err("target_price");
        }
        wishlist_links::validate(&self.links)
    }
}

#[cfg(test)]
mod tests {
    use super::{Price, ReleaseId, WishPriority, WishTarget, WishlistDraft};

    fn draft() -> WishlistDraft {
        WishlistDraft {
            target: WishTarget::Release(ReleaseId([1; 16])),
            priority: WishPriority::Normal,
            target_price: None,
            rarity: None,
            date: None,
            notes: None,
            links: Vec::new(),
        }
    }

    #[test]
    fn accepts_either_target_and_every_priority_without_optional_details() {
        let mut entry = draft();
        for target in [
            WishTarget::Release(ReleaseId([1; 16])),
            WishTarget::DraftName("Sample rye".into()),
        ] {
            entry.target = target;
            for priority in [WishPriority::Low, WishPriority::Normal, WishPriority::High] {
                entry.priority = priority;
                assert_eq!(entry.validate(), Ok(()));
            }
        }
    }

    #[test]
    fn validates_draft_name_rarity_and_notes_by_utf8_byte_length() {
        let mut entry = WishlistDraft {
            target: WishTarget::DraftName("é".repeat(256)),
            rarity: Some("é".repeat(256)),
            notes: Some("é".repeat(8192)),
            ..draft()
        };
        assert_eq!(entry.validate(), Ok(()));

        for invalid in ["\t\u{2003}".into(), "a\0b".into(), "é".repeat(256) + "x"] {
            entry.target = WishTarget::DraftName(invalid.clone());
            assert_eq!(entry.validate(), Err("target"));
            entry.target = WishTarget::DraftName("Sample rye".into());

            entry.rarity = Some(invalid);
            assert_eq!(entry.validate(), Err("rarity"));
            entry.rarity = None;
        }

        for invalid in ["\n".into(), "a\0b".into(), "é".repeat(8192) + "x"] {
            entry.notes = Some(invalid);
            assert_eq!(entry.validate(), Err("notes"));
        }
    }

    #[test]
    fn validates_optional_gregorian_date() {
        let mut entry = draft();
        for date in ["0001-01-01", "2000-02-29", "9999-12-31"] {
            entry.date = Some(date.into());
            assert_eq!(entry.validate(), Ok(()));
        }
        for date in ["", "0000-01-01", "1900-02-29", "2024-04-31", "2024-2-29"] {
            entry.date = Some(date.into());
            assert_eq!(entry.validate(), Err("date"));
        }
    }

    #[test]
    fn validates_target_price_as_nonnegative_minor_units_with_a_currency() {
        let mut entry = draft();
        for (minor, currency) in [(0, "JPY"), (i64::MAX, "USD")] {
            entry.target_price = Some(Price {
                minor,
                currency: currency.into(),
            });
            assert_eq!(entry.validate(), Ok(()));
        }
        for (minor, currency) in [(-1, "USD"), (1, "usd"), (1, "XXX"), (1, " USD")] {
            entry.target_price = Some(Price {
                minor,
                currency: currency.into(),
            });
            assert_eq!(entry.validate(), Err("target_price"));
        }
    }

    #[test]
    fn invalid_manual_link_reports_only_the_links_field() {
        let mut entry = WishlistDraft {
            links: vec!["https://example.org/bottle".into()],
            ..draft()
        };
        assert_eq!(entry.validate(), Ok(()));

        entry.links.push("not a URL".into());
        assert_eq!(entry.validate(), Err("links"));
    }
}
