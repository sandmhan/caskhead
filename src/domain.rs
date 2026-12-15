mod acquisition;
mod blind_sheet;
pub mod catalog_matches;
/// Private collectible set IDs and read snapshots.
pub mod collectible_set;
mod collection;
pub(crate) mod flight_draw;
mod gtin;
pub mod infinity;
/// Tentative, source-linked candidates from optional offline label text.
pub mod label_suggestions;
mod metadata;
pub(crate) mod pairing_limits;
pub(crate) mod pairing_policy;
mod rating;
mod tasting;
mod wishlist;
mod wishlist_links;
pub(crate) use acquisition::valid_date;
pub use acquisition::{Acquisition, Price};
pub use blind_sheet::BlindSheet;
pub use collection::{CollectionItem, CollectionPage, CollectionQuery, CollectionSort};
pub use gtin::{Barcode, BarcodeError, Symbology};
pub use metadata::{BottleMetadata, FieldValue};
pub use rating::{Rating, RatingError};
pub use tasting::{TastingDraft, TastingNote};
pub use wishlist::{WishPriority, WishTarget, WishlistDraft};

pub(crate) const FLIGHT_SLOTS: std::ops::RangeInclusive<usize> = 2..=24;

/// Stable UUID of a host's private flight, in network byte order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct FlightId(pub [u8; 16]);

/// Stable catalog UUID in network byte order, distinct from a bottle ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseId(pub [u8; 16]);

/// Shared product metadata. A default draft needs at least a name before saving.
/// Omit unknown values rather than entering empty strings or zero placeholders.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseDetails {
    /// Required display name.
    pub name: String,
    /// Existing distillery UUID, when known.
    pub distillery_id: Option<[u8; 16]>,
    /// Brand shown on the label.
    pub brand: Option<String>,
    /// Whiskey type or category.
    pub kind: Option<String>,
    /// Stated age in whole years.
    pub age_years: Option<u16>,
    /// Alcohol by volume in hundredths of a percent.
    pub abv_bp: Option<u16>,
    /// Batch identifier, including any leading zeros.
    pub batch: Option<String>,
    /// Calendar year, 1–9999.
    pub release_year: Option<u16>,
    /// Grain composition as entered.
    pub mash_bill: Option<String>,
    /// Cask description.
    pub cask: Option<String>,
    /// Private catalog notes.
    pub notes: Option<String>,
}

pub(crate) fn valid_text(value: &str, max_bytes: usize) -> bool {
    value.len() <= max_bytes && !value.trim().is_empty() && !value.contains('\0')
}

impl ReleaseDetails {
    /// Check the draft before storage. Text limits are UTF-8 bytes: 512 per
    /// label field and 16 KiB for notes. Returns the offending field name.
    pub fn validate(&self) -> Result<(), &'static str> {
        for (field, value) in [
            ("name", Some(&self.name)),
            ("brand", self.brand.as_ref()),
            ("type", self.kind.as_ref()),
            ("batch", self.batch.as_ref()),
            ("mash_bill", self.mash_bill.as_ref()),
            ("cask", self.cask.as_ref()),
        ] {
            if value.is_some_and(|v| !valid_text(v, 512)) {
                return Err(field);
            }
        }
        if self.notes.as_ref().is_some_and(|v| !valid_text(v, 16384)) {
            return Err("notes");
        }
        if self.abv_bp.is_some_and(|v| v > 10000) {
            return Err("abv_bp");
        }
        if self.release_year.is_some_and(|v| !(1..=9999).contains(&v)) {
            return Err("release_year");
        }
        Ok(())
    }
}

/// Current catalog state, including archived products still referenced by bottles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Stable identifier.
    pub id: ReleaseId,
    /// Shared metadata, not bottle-specific purchase or contents information.
    pub details: ReleaseDetails,
    /// Supply this version when editing, archiving or restoring.
    pub revision: i64,
    /// Archived entries must be restored before editing.
    pub archived: bool,
}

/// Stable UUID of a physical bottle, in network byte order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BottleId(pub [u8; 16]);

/// Stable UUID of one tasting note, independent of the bottle and date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TastingId(pub [u8; 16]);

/// Stable UUID of one private wishlist entry, independent of its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WishId(pub [u8; 16]);

/// Snapshot of a physical bottle. A duplicate has its own ID and revisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bottle {
    /// Individual identifier, independent of the shared product.
    pub id: BottleId,
    /// Shared catalog entry.
    pub release_id: ReleaseId,
    /// Capacity, current volume and physical state.
    pub contents: BottleContents,
    /// Price, date and location specific to this bottle.
    pub acquisition: Acquisition,
    /// Pass this version back on changes or duplication.
    pub revision: i64,
    /// Only restore is allowed on archived bottles.
    pub archived: bool,
}

/// Physical state of a bottle, independent of whether it is archived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BottleStatus {
    /// Unopened and full.
    Sealed,
    /// Opened, with at least one milliliter left.
    Opened,
    /// Empty.
    Finished,
}

/// Why a contents change was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ContentsError {
    /// The capacity must be positive, even for an empty bottle.
    #[error("capacity must be at least 1 mL")]
    ZeroCapacity,
    /// The volume must agree with both capacity and physical state.
    #[error("remaining volume is inconsistent with bottle capacity or status")]
    InvalidRemaining,
    /// Only a sealed bottle may be opened.
    #[error("bottle is not sealed")]
    NotSealed,
    /// Only an opened bottle may be poured from.
    #[error("bottle is not open")]
    NotOpened,
    /// A pour must be positive and cannot exceed the remaining volume.
    #[error("pour must be between 1 mL and the remaining volume")]
    InvalidPour,
}

/// One bottle's capacity, remaining whole milliliters and physical state.
///
/// Opening does not consume any liquid. Only a correction can reverse a
/// transition. Rejected changes leave the contents untouched.
///
/// ```
/// use caskhead::domain::{BottleContents, BottleStatus};
/// let mut bottle = BottleContents::new(50, 50, BottleStatus::Sealed)?;
/// bottle.open()?;
/// bottle.pour(20)?;
/// assert_eq!((bottle.capacity_ml(), bottle.remaining_ml()), (50, 30));
/// bottle.pour(30)?;
/// assert_eq!(bottle.status(), BottleStatus::Finished);
/// # Ok::<(), caskhead::domain::ContentsError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BottleContents {
    capacity_ml: u32,
    remaining_ml: u32,
    status: BottleStatus,
}

impl BottleContents {
    /// Validate an initial or stored state without inferring whether a full bottle is sealed.
    pub fn new(
        capacity_ml: u32,
        remaining_ml: u32,
        status: BottleStatus,
    ) -> Result<Self, ContentsError> {
        if capacity_ml == 0 {
            return Err(ContentsError::ZeroCapacity);
        }
        let valid = match status {
            BottleStatus::Sealed => remaining_ml == capacity_ml,
            BottleStatus::Opened => (1..=capacity_ml).contains(&remaining_ml),
            BottleStatus::Finished => remaining_ml == 0,
        };
        if !valid {
            return Err(ContentsError::InvalidRemaining);
        }
        Ok(Self {
            capacity_ml,
            remaining_ml,
            status,
        })
    }

    /// Original package volume in milliliters.
    pub fn capacity_ml(&self) -> u32 {
        self.capacity_ml
    }

    /// Current volume in milliliters.
    pub fn remaining_ml(&self) -> u32 {
        self.remaining_ml
    }

    /// Current physical state.
    pub fn status(&self) -> BottleStatus {
        self.status
    }

    /// Break the seal of a sealed bottle, leaving it full.
    pub fn open(&mut self) -> Result<(), ContentsError> {
        if self.status != BottleStatus::Sealed {
            return Err(ContentsError::NotSealed);
        }
        self.status = BottleStatus::Opened;
        Ok(())
    }

    /// Pour a positive amount from an opened bottle. The last pour finishes it.
    pub fn pour(&mut self, amount_ml: u32) -> Result<(), ContentsError> {
        if self.status != BottleStatus::Opened {
            return Err(ContentsError::NotOpened);
        }
        if !(1..=self.remaining_ml).contains(&amount_ml) {
            return Err(ContentsError::InvalidPour);
        }
        self.remaining_ml -= amount_ml;
        if self.remaining_ml == 0 {
            self.status = BottleStatus::Finished;
        }
        Ok(())
    }

    /// Fix an incorrectly recorded volume and status together, keeping the package size.
    pub fn correct(
        &mut self,
        remaining_ml: u32,
        status: BottleStatus,
    ) -> Result<(), ContentsError> {
        *self = Self::new(self.capacity_ml, remaining_ml, status)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{BottleContents, BottleStatus::*, ContentsError::*};

    #[test]
    fn validates_volume_for_each_status() {
        for status in [Sealed, Opened, Finished] {
            assert_eq!(BottleContents::new(0, 0, status), Err(ZeroCapacity));
            assert_eq!(BottleContents::new(750, 751, status), Err(InvalidRemaining));
        }
        for (ml, status) in [(0, Sealed), (749, Sealed), (0, Opened), (1, Finished)] {
            assert_eq!(BottleContents::new(750, ml, status), Err(InvalidRemaining));
        }
        for (ml, status) in [(750, Sealed), (750, Opened), (1, Opened), (0, Finished)] {
            assert!(BottleContents::new(750, ml, status).is_ok());
        }
    }

    #[test]
    fn opening_and_pouring_are_one_way() {
        let mut contents = BottleContents::new(750, 750, Sealed).unwrap();
        assert_eq!(contents.pour(1), Err(NotOpened));
        contents.open().unwrap();
        assert_eq!(contents, BottleContents::new(750, 750, Opened).unwrap());
        assert_eq!(contents.open(), Err(NotSealed));
        contents.pour(749).unwrap();
        for amount in [0, 2, u32::MAX] {
            assert_eq!(contents.pour(amount), Err(InvalidPour));
            assert_eq!(contents, BottleContents::new(750, 1, Opened).unwrap());
        }
        contents.pour(1).unwrap();
        assert_eq!(contents.open(), Err(NotSealed));
        assert_eq!(contents.pour(1), Err(NotOpened));
        assert_eq!(contents, BottleContents::new(750, 0, Finished).unwrap());
    }

    #[test]
    fn correction_is_explicit_and_atomic() {
        let mut contents = BottleContents::new(1, 0, Finished).unwrap();
        let before = contents;
        assert_eq!(contents.correct(2, Opened), Err(InvalidRemaining));
        assert_eq!(contents.correct(0, Sealed), Err(InvalidRemaining));
        assert_eq!(contents, before);
        contents.correct(1, Opened).unwrap();
        contents.pour(1).unwrap();
        assert_eq!(contents, before);
        contents.correct(1, Sealed).unwrap();
        assert_eq!(contents, BottleContents::new(1, 1, Sealed).unwrap());
    }
}
