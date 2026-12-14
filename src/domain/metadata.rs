use super::valid_text;
use std::collections::{BTreeMap, BTreeSet};

/// A custom field has one explicit type. Text such as `001` stays text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    /// Nonblank, NUL-free text of up to 1024 UTF-8 bytes.
    Text(String),
    /// Signed whole number, not a floating point quantity.
    Integer(i64),
    /// Explicit yes/no; false is different from omitting a field.
    Flag(bool),
}

/// A complete set of tags and fields for one bottle. Default clears both.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BottleMetadata {
    tags: BTreeSet<String>,
    fields: BTreeMap<String, FieldValue>,
}

pub(super) fn normalize_tags(tags: &[String]) -> Result<BTreeSet<String>, &'static str> {
    if tags.len() > 32 || tags.iter().any(|t| !valid_text(t, 64)) {
        return Err("tags");
    }
    Ok(tags.iter().map(|t| t.trim().to_ascii_lowercase()).collect())
}

impl BottleMetadata {
    /// Accept up to 32 tags and 32 fields. Names must be nonblank, NUL-free
    /// and at most 64 UTF-8 bytes before trimming. Tag duplicates collapse
    /// after ASCII lowercasing; field names are case sensitive and must be unique.
    ///
    /// ```
    /// use caskhead::domain::{BottleMetadata, FieldValue};
    /// let data = BottleMetadata::new(vec!["Gift".into()],
    ///     vec![("Signed".into(), FieldValue::Flag(true))])?;
    /// assert_eq!(data.tags().next(), Some("gift"));
    /// # Ok::<(), &'static str>(())
    /// ```
    pub fn new(tags: Vec<String>, fields: Vec<(String, FieldValue)>) -> Result<Self, &'static str> {
        let tags = normalize_tags(&tags)?;
        if fields.len() > 32 {
            return Err("fields");
        }
        let mut unique = BTreeMap::new();
        for (name, value) in fields {
            if !valid_text(&name, 64)
                || matches!(&value, FieldValue::Text(text) if !valid_text(text, 1024))
                || unique.insert(name.trim().to_owned(), value).is_some()
            {
                return Err("fields");
            }
        }
        Ok(Self {
            tags,
            fields: unique,
        })
    }

    /// Normalized tags in deterministic order.
    pub fn tags(&self) -> impl Iterator<Item = &str> {
        self.tags.iter().map(String::as_str)
    }

    /// Custom fields ordered by their trimmed names.
    pub fn fields(&self) -> &BTreeMap<String, FieldValue> {
        &self.fields
    }
}
