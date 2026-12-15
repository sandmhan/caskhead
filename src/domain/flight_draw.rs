//! Selection of physical bottles for the host's private flight draw.

use super::{BottleId, FLIGHT_SLOTS};
use std::collections::BTreeSet;

const MAX_ATTEMPTS_PER_INDEX: usize = 64;

/// Failure category only; never includes bottle identities or partial picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawError {
    InvalidCount,
    NotEnough,
    Duplicate,
    /// The source failed or the rejection budget was exhausted.
    Entropy,
}

/// Uniformly draw an ordered sample of 2–24 distinct physical bottles.
/// The caller supplies eligible IDs and independent, uniformly distributed
/// words (`None` on source failure). Validation consumes no words. Even a
/// full draw is shuffled, and an entropy error discards every pick.
pub(crate) fn draw(
    mut candidates: Vec<BottleId>,
    count: usize,
    mut random: impl FnMut() -> Option<u64>,
) -> Result<Vec<BottleId>, DrawError> {
    if !FLIGHT_SLOTS.contains(&count) {
        return Err(DrawError::InvalidCount);
    }
    if candidates.len() < count {
        return Err(DrawError::NotEnough);
    }
    let mut distinct = BTreeSet::new();
    if !candidates.iter().all(|id| distinct.insert(id.0)) {
        return Err(DrawError::Duplicate);
    }

    // Partial Fisher–Yates: choose from the unselected tail for each slot.
    for slot in 0..count {
        let remaining = candidates.len() - slot;
        if remaining == 1 {
            break; // The only remaining bottle needs no entropy.
        }
        let offset = uniform_index(remaining, &mut random)?;
        candidates.swap(slot, slot + offset);
    }
    candidates.truncate(count);
    Ok(candidates)
}

fn uniform_index(
    bound: usize,
    random: &mut impl FnMut() -> Option<u64>,
) -> Result<usize, DrawError> {
    let bound = bound as u64;
    // 2^64 mod bound, without representing 2^64. Dropping this many low
    // words leaves a multiple of bound, so each remainder is equally likely.
    let threshold = bound.wrapping_neg() % bound;
    for _ in 0..MAX_ATTEMPTS_PER_INDEX {
        let word = random().ok_or(DrawError::Entropy)?;
        if word >= threshold {
            return Ok((word % bound) as usize);
        }
    }
    Err(DrawError::Entropy)
}

#[cfg(test)]
mod tests {
    use super::{BottleId, DrawError, MAX_ATTEMPTS_PER_INDEX, draw};
    use std::collections::BTreeSet;

    fn ids(count: u8) -> Vec<BottleId> {
        (0..count).map(|id| BottleId([id; 16])).collect()
    }

    fn unexpected_entropy_request() -> Option<u64> {
        panic!("invalid input must not request entropy")
    }

    #[test]
    fn rejects_counts_outside_the_inclusive_limits() {
        for count in [0, 1, 25, usize::MAX] {
            assert_eq!(
                draw(ids(25), count, unexpected_entropy_request),
                Err(DrawError::InvalidCount)
            );
        }
    }

    #[test]
    fn rejects_insufficient_pools_and_duplicates_before_drawing() {
        assert_eq!(
            draw(ids(1), 2, unexpected_entropy_request),
            Err(DrawError::NotEnough)
        );

        let mut candidates = ids(4);
        candidates.push(candidates[3]);
        assert_eq!(
            draw(candidates, 2, unexpected_entropy_request),
            Err(DrawError::Duplicate)
        );
    }

    #[test]
    fn draws_distinct_physical_bottles_at_the_maximum_count() {
        let candidates = ids(30);
        let selected = draw(candidates.clone(), 24, || Some(u64::MAX)).unwrap();
        assert_eq!(selected.len(), 24);
        assert!(selected.iter().all(|id| candidates.contains(id)));
        let distinct: BTreeSet<_> = selected.iter().map(|id| id.0).collect();
        assert_eq!(distinct.len(), 24);
    }

    #[test]
    fn a_full_draw_can_produce_every_order_without_sampling_the_last_slot() {
        let candidates = ids(3);
        let mut orders = BTreeSet::new();
        // The retained words map once to each index in ranges of three and two.
        for first in [1, 2, 3] {
            for second in [0, 1] {
                let mut words = [first, second].into_iter();
                let selected = draw(candidates.clone(), 3, || {
                    Some(words.next().expect("the final slot needs no entropy"))
                })
                .unwrap();
                assert_eq!(words.len(), 0);
                assert!(orders.insert(selected.iter().map(|id| id.0).collect::<Vec<_>>()));
                let mut selected = selected;
                selected.sort_unstable_by_key(|id| id.0);
                assert_eq!(selected, candidates);
            }
        }
        assert_eq!(orders.len(), 6);
    }

    #[test]
    fn rejected_words_retry_with_a_fresh_budget_for_each_index() {
        let candidates = ids(6);
        // In ranges of six and five, the first accepted words are 4 and 1.
        let words_for_index = |threshold| {
            std::iter::repeat_n(threshold - 1, MAX_ATTEMPTS_PER_INDEX - 1).chain([threshold])
        };
        let mut words = words_for_index(4).chain(words_for_index(1));
        assert_eq!(
            draw(candidates.clone(), 2, || words.next()),
            Ok(vec![candidates[4], candidates[2]])
        );
        assert_eq!(words.next(), None);
    }

    #[test]
    fn stops_at_the_rejection_limit_without_returning_the_first_pick() {
        let mut words = [4]
            .into_iter()
            .chain(std::iter::repeat_n(0, MAX_ATTEMPTS_PER_INDEX))
            .chain([u64::MAX]);
        assert_eq!(draw(ids(6), 2, || words.next()), Err(DrawError::Entropy));
        assert_eq!(words.next(), Some(u64::MAX));
    }

    #[test]
    fn missing_entropy_after_a_pick_aborts_without_retrying_or_returning_it() {
        let mut words = [Some(3), None, Some(2)].into_iter();
        assert_eq!(
            draw(ids(4), 2, || words.next().expect("beyond entropy failure")),
            Err(DrawError::Entropy)
        );
        assert_eq!(words.next(), Some(Some(2)));
    }
}
