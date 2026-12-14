//! Exact, perfectly mixed infinity-bottle contents reconstructed from a ledger.
//!
//! Replay uses recorded inputs, not current source-bottle metadata. Source
//! inventory changes and durable ledger writes belong in one caller transaction.
//!
//! ```
//! use caskhead::domain::infinity::{InfinityBottle, LedgerEntry::*};
//! let blend = InfinityBottle::replay(200, [
//!     Add { source: "A", volume_ml: 100, abv_bp: 4000 },
//!     Add { source: "B", volume_ml: 100, abv_bp: 6000 },
//!     Withdraw { volume_ml: 50 },
//! ])?;
//! assert_eq!(blend.remaining_ml(), 150);
//! let strength = blend.abv_bp().unwrap();
//! assert_eq!((strength.numerator(), strength.denominator()), (5000, 1));
//! # Ok::<(), caskhead::domain::infinity::InfinityError>(())
//! ```

use std::fmt;

/// Maximum contributions between complete drains. Bounds both composition
/// storage and temporary space for a proportional withdrawal.
pub const MAX_COMPONENTS: usize = 4096;

/// One ledger entry. `S` is the caller's immutable source snapshot, not a lookup
/// into live inventory. Apply entries in their persisted order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerEntry<S> {
    /// Add a source with a known ABV.
    Add {
        /// Source data captured when the addition was made.
        source: S,
        /// Positive whole milliliters added.
        volume_ml: u32,
        /// Alcohol by volume in basis points, 0–10,000.
        abv_bp: u16,
    },
    /// Withdraw a measured amount of the perfectly mixed contents.
    Withdraw {
        /// Positive whole milliliters withdrawn.
        volume_ml: u32,
    },
}

/// Why a container or ledger operation was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfinityError {
    /// A container must have positive capacity.
    ZeroCapacity,
    /// An addition or withdrawal must have positive volume.
    ZeroVolume,
    /// The added source's ABV must be in 0–10,000 basis points.
    InvalidAbv,
    /// The resulting volume would exceed container capacity.
    CapacityExceeded,
    /// Too many distinct additions remain in the blend.
    CompositionFull,
    /// The withdrawal would exceed the current volume.
    Overdraw,
    /// An integer total or exact rational intermediate exceeded its representation.
    Overflow,
}

impl fmt::Display for InfinityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroCapacity => "capacity must be at least 1 mL",
            Self::ZeroVolume => "addition or withdrawal must be at least 1 mL",
            Self::InvalidAbv => "added ABV must be between 0 and 10000 basis points",
            Self::CapacityExceeded => "addition would exceed capacity",
            Self::CompositionFull => "blend has reached its contribution limit",
            Self::Overdraw => "withdrawal would exceed the remaining volume",
            Self::Overflow => "exact infinity-bottle arithmetic overflowed",
        })
    }
}

impl std::error::Error for InfinityError {}

/// An exact nonnegative fraction in lowest terms, with a positive denominator.
/// The caller may round for display, but not for later ledger calculations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ratio {
    numerator: u128,
    denominator: u128,
}

impl Ratio {
    /// Numerator of the reduced fraction.
    pub fn numerator(self) -> u128 {
        self.numerator
    }

    /// Denominator of the reduced fraction.
    pub fn denominator(self) -> u128 {
        self.denominator
    }

    fn integer(numerator: u128) -> Self {
        Self {
            numerator,
            denominator: 1,
        }
    }

    fn checked_add_integer(self, value: u128) -> Result<Self, InfinityError> {
        // Adding a multiple of the denominator preserves lowest terms.
        let numerator = value
            .checked_mul(self.denominator)
            .and_then(|scaled| self.numerator.checked_add(scaled))
            .ok_or(InfinityError::Overflow)?;
        Ok(Self { numerator, ..self })
    }

    fn checked_scale(self, numerator: u32, denominator: u32) -> Result<Self, InfinityError> {
        let (numerator, denominator) = (u128::from(numerator), u128::from(denominator));
        let common = gcd(numerator, denominator);
        let (numerator, denominator) = (numerator / common, denominator / common);
        // Cross-cancel before multiplying to avoid overflow on reducible factors.
        let left = gcd(self.numerator, denominator);
        let right = gcd(self.denominator, numerator);
        Ok(Self {
            numerator: (self.numerator / left)
                .checked_mul(numerator / right)
                .ok_or(InfinityError::Overflow)?,
            denominator: (self.denominator / right)
                .checked_mul(denominator / left)
                .ok_or(InfinityError::Overflow)?,
        })
    }
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// The part of one addition still in the container. Two additions can have the
/// same source without sharing an ABV snapshot or a composition row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component<S> {
    source: S,
    abv_bp: u16,
    remaining_ml: Ratio,
}

impl<S> Component<S> {
    /// Source snapshot from the original addition.
    pub fn source(&self) -> &S {
        &self.source
    }

    /// ABV in basis points as recorded for this addition.
    pub fn abv_bp(&self) -> u16 {
        self.abv_bp
    }

    /// Exact remaining contribution in milliliters.
    pub fn remaining_ml(&self) -> Ratio {
        self.remaining_ml
    }
}

/// Derived totals and composition. The durable ledger is the source of truth;
/// this state never consults source inventory and does not store the ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfinityBottle<S> {
    capacity_ml: u32,
    remaining_ml: u32,
    abv_bp: Option<Ratio>,
    composition: Vec<Component<S>>,
}

impl<S> InfinityBottle<S> {
    /// Create an empty container with a positive whole-milliliter capacity.
    pub fn new(capacity_ml: u32) -> Result<Self, InfinityError> {
        if capacity_ml == 0 {
            return Err(InfinityError::ZeroCapacity);
        }
        Ok(Self {
            capacity_ml,
            remaining_ml: 0,
            abv_bp: None,
            composition: Vec::new(),
        })
    }

    /// Rebuild an empty container by applying entries in order. Returns the
    /// first error rather than accepting or returning a partially replayed state.
    pub fn replay(
        capacity_ml: u32,
        ledger: impl IntoIterator<Item = LedgerEntry<S>>,
    ) -> Result<Self, InfinityError> {
        let mut bottle = Self::new(capacity_ml)?;
        for entry in ledger {
            bottle.apply(entry)?;
        }
        Ok(bottle)
    }

    /// Container capacity in whole milliliters.
    pub fn capacity_ml(&self) -> u32 {
        self.capacity_ml
    }

    /// Total current contents in whole milliliters.
    pub fn remaining_ml(&self) -> u32 {
        self.remaining_ml
    }

    /// Exact, volume-weighted ABV in basis points, or `None` for an empty container.
    pub fn abv_bp(&self) -> Option<Ratio> {
        self.abv_bp
    }

    /// Exact remaining contributions in addition order, excluding drained contents.
    pub fn composition(&self) -> &[Component<S>] {
        &self.composition
    }

    /// Apply one entry. Any error leaves all derived state unchanged.
    pub fn apply(&mut self, entry: LedgerEntry<S>) -> Result<(), InfinityError> {
        match entry {
            LedgerEntry::Add {
                source,
                volume_ml,
                abv_bp,
            } => self.add(source, volume_ml, abv_bp),
            LedgerEntry::Withdraw { volume_ml } => self.withdraw(volume_ml),
        }
    }

    fn add(&mut self, source: S, volume_ml: u32, abv_bp: u16) -> Result<(), InfinityError> {
        if volume_ml == 0 {
            return Err(InfinityError::ZeroVolume);
        }
        if abv_bp > 10_000 {
            return Err(InfinityError::InvalidAbv);
        }
        let total = self
            .remaining_ml
            .checked_add(volume_ml)
            .ok_or(InfinityError::Overflow)?;
        if total > self.capacity_ml {
            return Err(InfinityError::CapacityExceeded);
        }

        if self.composition.len() >= MAX_COMPONENTS {
            return Err(InfinityError::CompositionFull);
        }
        let source_abv = Ratio::integer(u128::from(abv_bp));
        let blended_abv = match self.abv_bp {
            Some(current) if current != source_abv => current
                .checked_scale(self.remaining_ml, 1)?
                // Widening the input product suffices because both operands are bounded.
                .checked_add_integer(u128::from(volume_ml) * u128::from(abv_bp))?
                .checked_scale(1, total)?,
            _ => source_abv,
        };
        self.composition.push(Component {
            source,
            abv_bp,
            remaining_ml: Ratio::integer(u128::from(volume_ml)),
        });
        self.remaining_ml = total;
        self.abv_bp = Some(blended_abv);
        Ok(())
    }

    fn withdraw(&mut self, volume_ml: u32) -> Result<(), InfinityError> {
        if volume_ml == 0 {
            return Err(InfinityError::ZeroVolume);
        }
        let remaining = self
            .remaining_ml
            .checked_sub(volume_ml)
            .ok_or(InfinityError::Overdraw)?;
        if remaining == 0 {
            self.composition.clear();
            self.abv_bp = None;
        } else {
            // All components lose the same proportion, so ABV is unchanged.
            // Stage the volumes so overflow in any component rejects the entire pour.
            let volumes = self
                .composition
                .iter()
                .map(|component| {
                    component
                        .remaining_ml
                        .checked_scale(remaining, self.remaining_ml)
                })
                .collect::<Result<Vec<_>, _>>()?;
            for (component, volume) in self.composition.iter_mut().zip(volumes) {
                component.remaining_ml = volume;
            }
        }
        self.remaining_ml = remaining;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{InfinityBottle, InfinityError, LedgerEntry, Ratio};
    use LedgerEntry::{Add, Withdraw};

    fn fraction(ratio: Ratio) -> (u128, u128) {
        (ratio.numerator(), ratio.denominator())
    }

    #[test]
    fn specification_example_preserves_abv_and_equal_shares() {
        let mut bottle = InfinityBottle::new(200).unwrap();
        bottle
            .apply(Add {
                source: "A",
                volume_ml: 100,
                abv_bp: 4000,
            })
            .unwrap();
        bottle
            .apply(Add {
                source: "B",
                volume_ml: 100,
                abv_bp: 6000,
            })
            .unwrap();
        assert_eq!(bottle.capacity_ml(), 200);
        assert_eq!(bottle.remaining_ml(), 200);
        assert_eq!(bottle.abv_bp().map(fraction), Some((5000, 1)));

        bottle.apply(Withdraw { volume_ml: 50 }).unwrap();
        assert_eq!(bottle.remaining_ml(), 150);
        assert_eq!(bottle.abv_bp().map(fraction), Some((5000, 1)));
        let components: Vec<_> = bottle
            .composition()
            .iter()
            .map(|c| (*c.source(), fraction(c.remaining_ml())))
            .collect();
        assert_eq!(components, [("A", (75, 1)), ("B", (75, 1))]);
    }

    #[test]
    fn ordered_replay_reproduces_fractional_abv_and_composition() {
        let ledger = [
            Add {
                source: "A",
                volume_ml: 1,
                abv_bp: 4000,
            },
            Add {
                source: "B",
                volume_ml: 2,
                abv_bp: 6000,
            },
            Withdraw { volume_ml: 1 },
            Add {
                source: "A",
                volume_ml: 1,
                abv_bp: 5000,
            },
            Withdraw { volume_ml: 2 },
        ];
        let mut live = InfinityBottle::new(3).unwrap();
        for entry in ledger.iter().take(3) {
            live.apply(entry.clone()).unwrap();
        }
        assert_eq!(live.abv_bp().map(fraction), Some((16000, 3)));
        for entry in ledger.iter().skip(3) {
            live.apply(entry.clone()).unwrap();
        }
        let replayed = InfinityBottle::replay(3, ledger).unwrap();
        assert_eq!(replayed, live);
        assert_eq!(replayed.remaining_ml(), 1);
        assert_eq!(replayed.abv_bp().map(fraction), Some((47000, 9)));
        let components: Vec<_> = replayed
            .composition()
            .iter()
            .map(|c| (*c.source(), c.abv_bp(), fraction(c.remaining_ml())))
            .collect();
        assert_eq!(
            components,
            [
                ("A", 4000, (2, 9)),
                ("B", 6000, (4, 9)),
                ("A", 5000, (1, 3))
            ]
        );

        assert_eq!(
            InfinityBottle::replay(
                3,
                [
                    Withdraw { volume_ml: 1 },
                    Add {
                        source: "A",
                        volume_ml: 1,
                        abv_bp: 4000,
                    }
                ]
            ),
            Err(InfinityError::Overdraw)
        );
    }

    #[test]
    fn emptying_clears_composition_and_distinguishes_unknown_from_zero_abv() {
        let mut bottle = InfinityBottle::new(3).unwrap();
        assert_eq!(bottle.abv_bp(), None);
        bottle
            .apply(Add {
                source: "first",
                volume_ml: 3,
                abv_bp: 10000,
            })
            .unwrap();
        assert_eq!(bottle.abv_bp().map(fraction), Some((10000, 1)));
        bottle.apply(Withdraw { volume_ml: 3 }).unwrap();
        assert_eq!(bottle.remaining_ml(), 0);
        assert_eq!(bottle.abv_bp(), None);
        assert!(bottle.composition().is_empty());
        bottle
            .apply(Add {
                source: "second",
                volume_ml: 1,
                abv_bp: 0,
            })
            .unwrap();
        assert_eq!(bottle.abv_bp().map(fraction), Some((0, 1)));
        assert_eq!(bottle.composition().len(), 1);
        assert_eq!(*bottle.composition()[0].source(), "second");
    }

    #[test]
    fn rejects_bounds_violations_without_mutating_contents() {
        use InfinityError::*;

        assert_eq!(InfinityBottle::<()>::new(0), Err(ZeroCapacity));
        let mut bottle = InfinityBottle::replay(
            3,
            [Add {
                source: (),
                volume_ml: 2,
                abv_bp: 4000,
            }],
        )
        .unwrap();
        let before = bottle.clone();
        for (entry, expected) in [
            (
                Add {
                    source: (),
                    volume_ml: 0,
                    abv_bp: 4000,
                },
                ZeroVolume,
            ),
            (
                Add {
                    source: (),
                    volume_ml: 1,
                    abv_bp: 10001,
                },
                InvalidAbv,
            ),
            (
                Add {
                    source: (),
                    volume_ml: 2,
                    abv_bp: 4000,
                },
                CapacityExceeded,
            ),
            (Withdraw { volume_ml: 0 }, ZeroVolume),
            (Withdraw { volume_ml: 3 }, Overdraw),
        ] {
            assert_eq!(bottle.apply(entry), Err(expected));
            assert_eq!(bottle, before);
        }
    }

    #[test]
    fn bounds_active_composition_and_reuses_space_after_draining() {
        let add = Add {
            source: (),
            volume_ml: 1,
            abv_bp: 4000,
        };
        let mut bottle =
            InfinityBottle::replay(5000, std::iter::repeat_n(add.clone(), 4096)).unwrap();
        let before = bottle.clone();
        assert_eq!(
            bottle.apply(add.clone()),
            Err(InfinityError::CompositionFull)
        );
        assert_eq!(bottle, before);
        bottle.apply(Withdraw { volume_ml: 4096 }).unwrap();
        bottle.apply(add).unwrap();
        assert_eq!(bottle.composition().len(), 1);
    }

    #[test]
    fn guards_integer_volume_overflow_at_max_capacity() {
        let mut bottle = InfinityBottle::replay(
            u32::MAX,
            [Add {
                source: (),
                volume_ml: u32::MAX,
                abv_bp: 10000,
            }],
        )
        .unwrap();
        assert_eq!(bottle.remaining_ml(), u32::MAX);
        assert_eq!(bottle.abv_bp().map(fraction), Some((10000, 1)));
        let before = bottle.clone();
        assert_eq!(
            bottle.apply(Add {
                source: (),
                volume_ml: 1,
                abv_bp: 0
            }),
            Err(InfinityError::Overflow)
        );
        assert_eq!(bottle, before);
        bottle
            .apply(Withdraw {
                volume_ml: u32::MAX - 1,
            })
            .unwrap();
        assert_eq!(fraction(bottle.composition()[0].remaining_ml()), (1, 1));
    }

    #[test]
    fn component_overflow_rejects_the_whole_withdrawal() {
        let addition = |volume_ml| Add {
            source: (),
            volume_ml,
            abv_bp: 5000,
        };
        let mut bottle =
            InfinityBottle::replay(4, [addition(2), addition(1), addition(1)]).unwrap();
        for _ in 0..127 {
            bottle.apply(Withdraw { volume_ml: 2 }).unwrap();
            bottle.apply(addition(2)).unwrap();
        }
        // The first component can be halved again, but the second cannot.
        assert_eq!(
            fraction(bottle.composition()[0].remaining_ml()),
            (1, 1 << 126)
        );
        assert_eq!(
            fraction(bottle.composition()[1].remaining_ml()),
            (1, 1 << 127)
        );
        let before = bottle.clone();
        assert_eq!(
            bottle.apply(Withdraw { volume_ml: 2 }),
            Err(InfinityError::Overflow)
        );
        assert_eq!(bottle, before);
        bottle.apply(Withdraw { volume_ml: 4 }).unwrap();
        assert!(bottle.composition().is_empty());
    }

    #[test]
    fn abv_overflow_rejects_the_whole_addition() {
        let addition = |abv_bp| Add {
            source: (),
            volume_ml: 1,
            abv_bp,
        };
        let mut bottle = InfinityBottle::replay(2, [addition(0), addition(1)]).unwrap();
        for _ in 0..126 {
            bottle.apply(Withdraw { volume_ml: 1 }).unwrap();
            bottle.apply(addition(1)).unwrap();
        }
        assert_eq!(
            bottle.abv_bp().map(fraction),
            Some(((1 << 127) - 1, 1 << 127))
        );
        bottle.apply(Withdraw { volume_ml: 1 }).unwrap();
        let before = bottle.clone();
        assert_eq!(bottle.apply(addition(1)), Err(InfinityError::Overflow));
        assert_eq!(bottle, before);
    }
}
