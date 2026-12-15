//! Participant-safe blind scoring, independent of host assignments.

use super::{FLIGHT_SLOTS, Rating};
use serde::ser::{Serialize, SerializeSeq, SerializeStruct, Serializer};

/// A bounded list of anonymous scores. Slot numbers are one-based ordinals.
///
/// This type cannot contain bottle identities, selection filters, ordering hints,
/// or freeform text. Hosts must keep their assignments separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlindSheet {
    scores: Vec<Option<Rating>>,
}

impl BlindSheet {
    /// Create a sheet with 2 through 24 initially unscored slots.
    pub fn new(count: usize) -> Option<Self> {
        FLIGHT_SLOTS.contains(&count).then(|| Self {
            scores: vec![None; count],
        })
    }

    /// Set or clear a one-based slot; invalid slots leave the sheet unchanged.
    pub fn set_score(&mut self, slot: usize, score: Option<Rating>) -> bool {
        let Some(index) = slot.checked_sub(1) else {
            return false;
        };
        let Some(current) = self.scores.get_mut(index) else {
            return false;
        };
        *current = score;
        true
    }

    /// Scores in slot order; `None` is distinct from a zero rating.
    pub fn scores(&self) -> &[Option<Rating>] {
        &self.scores
    }
}

impl Serialize for BlindSheet {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        struct Slot {
            ordinal: usize,
            rating: Option<Rating>,
        }

        impl Serialize for Slot {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut state = serializer.serialize_struct("Slot", 2)?;
                state.serialize_field("slot", &self.ordinal)?;
                state.serialize_field("rating_tenths", &self.rating.map(Rating::tenths))?;
                state.end()
            }
        }

        let mut seq = serializer.serialize_seq(Some(self.scores.len()))?;
        for (index, rating) in self.scores.iter().copied().enumerate() {
            seq.serialize_element(&Slot {
                ordinal: index + 1,
                rating,
            })?;
        }
        seq.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_only_bounded_sheet_sizes() {
        for count in 0..=25 {
            assert_eq!(BlindSheet::new(count).is_some(), (2..=24).contains(&count));
        }
        assert!(BlindSheet::new(usize::MAX).is_none());
        assert_eq!(BlindSheet::new(24).unwrap().scores(), &[None; 24]);
    }

    #[test]
    fn scores_use_one_based_slots_and_reject_invalid_slots_without_mutation() {
        let mut sheet = BlindSheet::new(2).unwrap();
        let zero = Rating::from_tenths(0).unwrap();
        let high = Rating::from_tenths(100).unwrap();
        assert!(sheet.set_score(1, Some(zero)));
        assert!(sheet.set_score(2, Some(high)));
        for slot in [0, 3, usize::MAX] {
            assert!(!sheet.set_score(slot, None));
            assert_eq!(sheet.scores(), &[Some(zero), Some(high)]);
        }
        assert!(sheet.set_score(1, None));
        assert_eq!(sheet.scores(), &[None, Some(high)]);
    }

    #[test]
    fn serialization_is_only_slot_and_rating_tenths_with_zero_distinct_from_missing() {
        let mut sheet = BlindSheet::new(3).unwrap();
        assert!(sheet.set_score(1, Some(Rating::from_tenths(0).unwrap())));
        assert!(sheet.set_score(3, Some(Rating::from_tenths(75).unwrap())));
        assert_eq!(
            serde_json::to_value(&sheet).unwrap(),
            json!([
                {"slot": 1, "rating_tenths": 0},
                {"slot": 2, "rating_tenths": null},
                {"slot": 3, "rating_tenths": 75}
            ])
        );
    }
}
