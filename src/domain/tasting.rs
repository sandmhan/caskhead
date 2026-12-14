use super::{BottleId, Rating, acquisition::valid_date, metadata::normalize_tags, valid_text};

/// Input for one tasting. Missing observations and scores are not placeholders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TastingDraft {
    /// Required Gregorian calendar day, YYYY-MM-DD.
    pub date: String,
    /// No rating is different from a rating of zero.
    pub rating: Option<Rating>,
    /// Flavor tags for this tasting only, independent of the bottle's tags.
    pub tags: Vec<String>,
    /// Aroma observations.
    pub nose: Option<String>,
    /// Flavor and mouthfeel observations.
    pub palate: Option<String>,
    /// Aftertaste observations.
    pub finish: Option<String>,
    /// Other private notes.
    pub notes: Option<String>,
}

/// Validated input tied to one physical bottle. The date is not a unique key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TastingNote {
    bottle_id: BottleId,
    details: TastingDraft,
}

impl TastingDraft {
    /// Validate a tasting without saving it or checking whether the bottle exists.
    /// Each observation must be nonblank, NUL-free and at most 16 KiB if supplied.
    /// Up to 32 tags of 64 bytes each follow the bottle tag normalization rules.
    /// Returns only the offending field name on error.
    ///
    /// ```
    /// use caskhead::domain::{BottleId, TastingDraft};
    /// let draft = TastingDraft {
    ///     date: "2026-03-18".into(),
    ///     rating: Some("7.5".parse().unwrap()),
    ///     ..Default::default()
    /// };
    /// let note = draft.for_bottle(BottleId([1; 16])).unwrap();
    /// assert_eq!(note.details().rating.unwrap().tenths(), 75);
    /// ```
    pub fn for_bottle(mut self, bottle_id: BottleId) -> Result<TastingNote, &'static str> {
        if !valid_date(&self.date) {
            return Err("date");
        }
        for (field, text) in [
            ("nose", &self.nose),
            ("palate", &self.palate),
            ("finish", &self.finish),
            ("notes", &self.notes),
        ] {
            if text.as_deref().is_some_and(|s| !valid_text(s, 16 * 1024)) {
                return Err(field);
            }
        }
        self.tags = normalize_tags(&self.tags)?.into_iter().collect();
        Ok(TastingNote {
            bottle_id,
            details: self,
        })
    }
}

impl TastingNote {
    /// Physical bottle this tasting refers to, not the shared release.
    pub fn bottle_id(&self) -> BottleId {
        self.bottle_id
    }

    /// Original observations with trimmed, ASCII-lowercased, sorted unique tags.
    pub fn details(&self) -> &TastingDraft {
        &self.details
    }
}
