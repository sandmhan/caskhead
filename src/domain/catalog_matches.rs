//! Offline lookup against caller-supplied catalog mappings.

use super::{Barcode, ReleaseId};
use std::num::NonZeroU32;

/// A release and positive package volume that can prefill a bottle draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogChoice {
    /// Stable identity of the matching release.
    pub release_id: ReleaseId,
    /// Package capacity in whole milliliters, never zero.
    pub package_ml: NonZeroU32,
}

/// A validated catalog barcode associated with one release and package volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogMapping {
    /// The catalog barcode, in any supported representation of its GTIN.
    pub barcode: Barcode,
    /// The release and package volume associated with the barcode.
    pub choice: CatalogChoice,
}

/// Distinct choices for a scanned barcode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogMatches {
    /// No matching mapping; offer manual entry.
    Unknown,
    /// One distinct release and volume; prefill the draft.
    Single(CatalogChoice),
    /// Two or more distinct choices; ask the user to select one.
    Ambiguous(Vec<CatalogChoice>),
}

/// The match result together with the barcode actually scanned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogLookup<'a> {
    /// The original digits and symbology, available for manual fallback.
    pub scanned: &'a Barcode,
    /// The distinct matching release and volume choices.
    pub matches: CatalogMatches,
}

/// Match by normalized GTIN-14, retaining the original scan for manual entry.
/// Equivalent mappings for the same release and volume count only once. Choices
/// are sorted by release ID bytes, then by ascending package volume, regardless
/// of mapping order. This lookup does not select among choices or save anything.
///
/// ```
/// use caskhead::domain::{Barcode, ReleaseId, Symbology};
/// use caskhead::domain::catalog_matches::{CatalogChoice, CatalogMapping, CatalogMatches, match_catalog};
/// use std::num::NonZeroU32;
///
/// let scanned = Barcode::new(Symbology::UpcE, "01234505").unwrap();
/// let choice = CatalogChoice {
///     release_id: ReleaseId([1; 16]),
///     package_ml: NonZeroU32::new(750).unwrap(),
/// };
/// let mappings = [CatalogMapping {
///     barcode: Barcode::new(Symbology::UpcA, "012000003455").unwrap(),
///     choice,
/// }];
/// let result = match_catalog(&scanned, &mappings);
/// assert_eq!(result.matches, CatalogMatches::Single(choice));
/// assert_eq!(result.scanned.original(), "01234505");
/// ```
pub fn match_catalog<'a>(scanned: &'a Barcode, mappings: &[CatalogMapping]) -> CatalogLookup<'a> {
    let key = scanned.gtin14();
    let mut choices: Vec<_> = mappings
        .iter()
        .filter(|mapping| mapping.barcode.gtin14() == key)
        .map(|mapping| mapping.choice)
        .collect();
    choices.sort_unstable_by_key(|choice| (choice.release_id.0, choice.package_ml));
    choices.dedup();

    let matches = match choices.as_slice() {
        [] => CatalogMatches::Unknown,
        [choice] => CatalogMatches::Single(*choice),
        _ => CatalogMatches::Ambiguous(choices),
    };
    CatalogLookup { scanned, matches }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Symbology;

    fn barcode(symbology: Symbology, digits: &str) -> Barcode {
        Barcode::new(symbology, digits).unwrap()
    }

    fn choice(release: u8, package_ml: u32) -> CatalogChoice {
        CatalogChoice {
            release_id: ReleaseId([release; 16]),
            package_ml: NonZeroU32::new(package_ml).unwrap(),
        }
    }

    fn mapping(barcode: Barcode, choice: CatalogChoice) -> CatalogMapping {
        CatalogMapping { barcode, choice }
    }

    #[test]
    fn empty_catalog_returns_unknown_with_the_original_scan() {
        let scanned = barcode(Symbology::UpcE, "01234505");
        let result = match_catalog(&scanned, &[]);

        assert_eq!(result.matches, CatalogMatches::Unknown);
        assert_eq!(result.scanned.original(), "01234505");
        assert_eq!(result.scanned.symbology(), Symbology::UpcE);
    }

    #[test]
    fn identical_digits_with_different_gtins_do_not_match() {
        // Valid as either format, but the keys differ after UPC-E expansion.
        let scanned = barcode(Symbology::Ean8, "00000116");
        let mappings = [mapping(
            barcode(Symbology::UpcE, "00000116"),
            choice(1, 750),
        )];
        let result = match_catalog(&scanned, &mappings);

        assert_eq!(result.matches, CatalogMatches::Unknown);
        assert_eq!(result.scanned.original(), "00000116");
        assert_eq!(result.scanned.symbology(), Symbology::Ean8);
    }

    #[test]
    fn equivalent_gtin_forms_yield_one_choice_without_replacing_the_scan() {
        let scanned = barcode(Symbology::UpcE, "01234505");
        let known = choice(1, 750);
        let mappings = [
            mapping(barcode(Symbology::UpcA, "012000003455"), known),
            mapping(barcode(Symbology::Ean13, "0012000003455"), known),
            mapping(barcode(Symbology::Ean8, "01234565"), choice(2, 700)),
        ];
        let result = match_catalog(&scanned, &mappings);

        assert_eq!(result.matches, CatalogMatches::Single(known));
        assert_eq!(result.scanned, &scanned);
    }

    #[test]
    fn two_volumes_for_one_release_are_ambiguous() {
        let scanned = barcode(Symbology::UpcA, "012000003455");
        let smaller = choice(1, 700);
        let larger = choice(1, 750);
        let mappings = [
            mapping(barcode(Symbology::UpcE, "01234505"), larger),
            mapping(barcode(Symbology::Ean13, "0012000003455"), smaller),
            mapping(scanned.clone(), larger),
        ];

        assert_eq!(
            match_catalog(&scanned, &mappings).matches,
            CatalogMatches::Ambiguous(vec![smaller, larger]),
        );
    }

    #[test]
    fn ambiguous_choices_are_sorted_by_release_then_volume_regardless_of_input_order() {
        let scanned = barcode(Symbology::Ean13, "0012000003455");
        let first = choice(1, 700);
        let second = choice(1, 750);
        let third = choice(2, 700);
        let mut mappings = [
            mapping(barcode(Symbology::UpcA, "012000003455"), third),
            mapping(barcode(Symbology::UpcE, "01234505"), second),
            mapping(scanned.clone(), first),
        ];
        let expected = CatalogMatches::Ambiguous(vec![first, second, third]);

        assert_eq!(match_catalog(&scanned, &mappings).matches, expected);
        mappings.reverse();
        assert_eq!(match_catalog(&scanned, &mappings).matches, expected);
    }
}
