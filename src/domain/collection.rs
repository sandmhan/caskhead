use super::{Bottle, BottleId, BottleStatus, valid_text};

/// Collection sort keys. Equal values always sort by ascending bottle UUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionSort {
    /// Release name, ascending (ASCII case-insensitive).
    Name,
    /// Most recent purchase date first, unknown dates last.
    PurchaseNewest,
    /// Least remaining liquid first, including empty bottles.
    RemainingLeast,
}

/// Owner collection filters, combined with AND. Reset to `default()` to clear
/// filters and return to the first page of unarchived bottles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionQuery {
    /// Literal substring of the release name or brand. Empty disables search.
    pub search: String,
    /// Exact whiskey type, when specified.
    pub kind: Option<String>,
    /// Exact storage location, when specified.
    pub location: Option<String>,
    /// Entire current tag, trimmed and ASCII case-insensitive (64 UTF-8 bytes).
    pub tag: Option<String>,
    /// Exact purchase ID, independent of the release label and archive flag.
    pub bottle_id: Option<BottleId>,
    /// Physical state, independent of archive status.
    pub status: Option<BottleStatus>,
    /// Include archived bottles. Retired releases never hide owned bottles.
    pub include_archived: bool,
    /// Order results before pagination.
    pub sort: CollectionSort,
    /// One-based page number.
    pub page: u32,
    /// Number of results per page, 1–100.
    pub page_size: u16,
}

impl Default for CollectionQuery {
    fn default() -> Self {
        Self {
            search: String::new(),
            kind: None,
            location: None,
            tag: None,
            bottle_id: None,
            status: None,
            include_archived: false,
            sort: CollectionSort::Name,
            page: 1,
            page_size: 25,
        }
    }
}

impl CollectionQuery {
    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.page == 0 {
            return Err("page");
        }
        if !(1..=100).contains(&self.page_size) {
            return Err("page_size");
        }
        self.validate_filters()
    }

    pub(crate) fn validate_filters(&self) -> Result<(), &'static str> {
        if self.tag.as_ref().is_some_and(|s| !valid_text(s, 64)) {
            return Err("tag");
        }
        if !self.search.is_empty() && !valid_text(&self.search, 512) {
            return Err("search");
        }
        for (field, value) in [("type", &self.kind), ("location", &self.location)] {
            if value.as_ref().is_some_and(|s| !valid_text(s, 512)) {
                return Err(field);
            }
        }
        Ok(())
    }
}

/// Owner-only list entry. Does not carry catalog notes or bottle history.
#[derive(Debug, PartialEq, Eq)]
pub struct CollectionItem {
    /// Current bottle state, including private acquisition details.
    pub bottle: Bottle,
    /// Catalog revision in the same snapshot as the displayed name and brand.
    pub release_revision: i64,
    /// Retired releases remain visible but cannot accept new purchases.
    pub release_archived: bool,
    /// A photo is recorded; bytes still require a separate authorized, verified read.
    pub has_photo: bool,
    /// Shared release name.
    pub name: String,
    /// Label brand, if known.
    pub brand: Option<String>,
    /// Whiskey type, if known.
    pub kind: Option<String>,
    /// Alcohol by volume in hundredths of a percent, if known.
    pub abv_bp: Option<u16>,
}

/// One bounded page from a single read snapshot.
#[derive(Debug, PartialEq, Eq)]
pub struct CollectionPage {
    /// Ordered results, possibly empty.
    pub items: Vec<CollectionItem>,
    /// At least one more result matched at query time.
    pub has_more: bool,
}
