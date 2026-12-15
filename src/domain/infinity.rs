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
//! assert_eq!(strength.numerator_decimal(), "5000");
//! assert_eq!(strength.denominator_decimal(), "1");
//! let first = blend.composition().next().unwrap();
//! assert_eq!(*first.source(), "A");
//! assert_eq!(first.remaining_ml().numerator_decimal(), "75");
//! # Ok::<(), caskhead::domain::infinity::InfinityError>(())
//! ```

use super::BottleId;
use std::fmt;

/// Stable UUID of a private infinity bottle, distinct from a physical source bottle ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InfinityId(pub [u8; 16]);

/// Source identity and label captured at addition time. The ledger entry separately records ABV.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Individual physical bottle debited for the addition.
    pub bottle: BottleId,
    /// Exact release name at the reviewed revision, not a live lookup.
    pub name: String,
}

/// Maximum contributions between complete drains. Bounds composition storage
/// and the size of exact fractions.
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
    /// The integer volume total exceeded its representation.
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
            Self::Overflow => "infinity-bottle volume total overflowed",
        })
    }
}

impl std::error::Error for InfinityError {}

/// An exact nonnegative fraction in lowest terms, with a positive denominator.
/// The caller may round for display, but not for later ledger calculations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ratio {
    numerator: Natural,
    denominator: Natural,
}

impl Ratio {
    /// Exact numerator of the reduced fraction, in base ten.
    pub fn numerator_decimal(&self) -> String {
        self.numerator.to_string()
    }

    /// Exact denominator of the reduced fraction, in base ten.
    pub fn denominator_decimal(&self) -> String {
        self.denominator.to_string()
    }

    fn integer(numerator: u32) -> Self {
        Self {
            numerator: Natural::from(numerator),
            denominator: Natural::from(1),
        }
    }

    fn add_integer(&mut self, value: u64) {
        // Adding a multiple of the denominator preserves lowest terms.
        self.numerator.add_scaled(&self.denominator, value);
    }

    fn scale(&mut self, numerator: u32, denominator: u32) {
        debug_assert!(numerator > 0 && denominator > 0);
        if numerator == denominator {
            return;
        }
        let common = gcd(numerator, denominator);
        let (numerator, denominator) = (numerator / common, denominator / common);
        // Cancel both cross factors so the resulting ratio stays reduced.
        let left = gcd(self.numerator.remainder(denominator), denominator);
        let right = gcd(self.denominator.remainder(numerator), numerator);
        self.numerator.divide_exact(left);
        self.denominator.divide_exact(right);
        self.numerator.multiply(numerator / right);
        self.denominator.multiply(denominator / left);
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

// Little-endian base-10^9 digits, with no leading zero digits except for zero.
// Only arithmetic by native-sized factors is needed. Each refill introduces at
// most one u32 factor into a reduced denominator; pours do not compound it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Natural(Vec<u32>);

impl Natural {
    const BASE: u32 = 1_000_000_000;

    fn from(value: u32) -> Self {
        if value < Self::BASE {
            Self(vec![value])
        } else {
            Self(vec![value % Self::BASE, value / Self::BASE])
        }
    }

    fn add_scaled(&mut self, other: &Self, factor: u64) {
        if factor == 0 {
            return;
        }
        let base = u128::from(Self::BASE);
        let mut carry = 0;
        self.0.resize(self.0.len().max(other.0.len()), 0);
        for (index, digit) in self.0.iter_mut().enumerate() {
            let addend = other.0.get(index).copied().unwrap_or(0);
            let total = u128::from(*digit) + u128::from(addend) * u128::from(factor) + carry;
            *digit = (total % base) as u32;
            carry = total / base;
        }
        while carry != 0 {
            self.0.push((carry % base) as u32);
            carry /= base;
        }
    }

    fn multiply(&mut self, factor: u32) {
        if factor == 1 {
            return;
        }
        let base = u64::from(Self::BASE);
        let mut carry = 0;
        for digit in &mut self.0 {
            let total = u64::from(*digit) * u64::from(factor) + carry;
            *digit = (total % base) as u32;
            carry = total / base;
        }
        while carry != 0 {
            self.0.push((carry % base) as u32);
            carry /= base;
        }
    }

    fn remainder(&self, divisor: u32) -> u32 {
        if divisor == 1 {
            return 0;
        }
        let base = u64::from(Self::BASE);
        let divisor = u64::from(divisor);
        self.0.iter().rev().fold(0, |carry, &digit| {
            (carry * base + u64::from(digit)) % divisor
        }) as u32
    }

    fn divide_exact(&mut self, divisor: u32) {
        if divisor == 1 {
            return;
        }
        let base = u64::from(Self::BASE);
        let divisor = u64::from(divisor);
        let mut carry = 0;
        for digit in self.0.iter_mut().rev() {
            let total = carry * base + u64::from(*digit);
            *digit = (total / divisor) as u32;
            carry = total % divisor;
        }
        debug_assert_eq!(carry, 0);
        while self.0.len() > 1 && self.0.last() == Some(&0) {
            self.0.pop();
        }
    }
}

impl fmt::Display for Natural {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut digits = self.0.iter().rev();
        if let Some(first) = digits.next() {
            write!(f, "{first}")?;
        }
        for digit in digits {
            write!(f, "{digit:09}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Addition<S> {
    source: S,
    abv_bp: u16,
    volume_ml: u32,
    total_ml: u32,
}

/// The part of one addition still in the container. Two additions can have the
/// same source without sharing an ABV snapshot or a composition row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component<'a, S> {
    addition: &'a Addition<S>,
    remaining_ml: Ratio,
}

impl<'a, S> Component<'a, S> {
    /// Source snapshot from the original addition.
    pub fn source(&self) -> &'a S {
        &self.addition.source
    }

    /// ABV in basis points as recorded for this addition.
    pub fn abv_bp(&self) -> u16 {
        self.addition.abv_bp
    }

    /// Exact remaining contribution in milliliters.
    pub fn remaining_ml(&self) -> &Ratio {
        &self.remaining_ml
    }
}

/// Derived totals and composition. The durable ledger is the source of truth;
/// this state never consults source inventory and does not store the ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfinityBottle<S> {
    capacity_ml: u32,
    remaining_ml: u32,
    abv_bp: Option<Ratio>,
    additions: Vec<Addition<S>>,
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
            additions: Vec::new(),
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
    pub fn abv_bp(&self) -> Option<&Ratio> {
        self.abv_bp.as_ref()
    }

    /// Exact remaining contributions in addition order, excluding drained contents.
    /// Amounts are calculated as needed instead of storing a wide ratio per addition.
    pub fn composition(&self) -> impl ExactSizeIterator<Item = Component<'_, S>> + '_ {
        let mut prefix = None;
        self.additions.iter().map(move |addition| {
            let prefix = prefix.get_or_insert_with(|| {
                // Pours preserve each share. Start with today's volume and
                // remove the share of every addition except the first.
                let mut volume = Ratio::integer(self.remaining_ml);
                for later in self.additions.iter().skip(1).rev() {
                    volume.scale(later.total_ml - later.volume_ml, later.total_ml);
                }
                volume
            });
            let prior_ml = addition.total_ml - addition.volume_ml;
            let mut remaining_ml = prefix.clone();
            if prior_ml != 0 {
                // The previous contributions and this one survived the same
                // later events, so their proportions at this addition still hold.
                remaining_ml.scale(addition.volume_ml, prior_ml);
                prefix.scale(addition.total_ml, prior_ml);
            }
            Component {
                addition,
                remaining_ml,
            }
        })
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

        if self.additions.len() >= MAX_COMPONENTS {
            return Err(InfinityError::CompositionFull);
        }
        let source_abv = Ratio::integer(u32::from(abv_bp));
        match self.abv_bp.as_mut() {
            Some(current) if *current != source_abv => {
                current.scale(self.remaining_ml, 1);
                current.add_integer(u64::from(volume_ml) * u64::from(abv_bp));
                current.scale(1, total);
            }
            Some(_) => {}
            None => self.abv_bp = Some(source_abv),
        }
        self.additions.push(Addition {
            source,
            abv_bp,
            volume_ml,
            total_ml: total,
        });
        self.remaining_ml = total;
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
            self.additions.clear();
            self.abv_bp = None;
        }
        // A partial pour changes total volume without changing shares or ABV.
        self.remaining_ml = remaining;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{InfinityBottle, InfinityError, LedgerEntry, Ratio};
    use LedgerEntry::{Add, Withdraw};

    fn fraction(ratio: &Ratio) -> (u128, u128) {
        (
            ratio.numerator_decimal().parse().unwrap(),
            ratio.denominator_decimal().parse().unwrap(),
        )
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
        assert!(bottle.composition().next().is_none());
        bottle
            .apply(Add {
                source: "second",
                volume_ml: 1,
                abv_bp: 0,
            })
            .unwrap();
        assert_eq!(bottle.abv_bp().map(fraction), Some((0, 1)));
        assert_eq!(bottle.composition().len(), 1);
        assert_eq!(*bottle.composition().next().unwrap().source(), "second");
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
        let component = bottle.composition().next().unwrap();
        assert_eq!(fraction(component.remaining_ml()), (1, 1));
    }

    #[test]
    fn component_denominators_can_cross_the_u128_boundary() {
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
        {
            let mut before = bottle.composition();
            assert_eq!(
                fraction(before.next().unwrap().remaining_ml()),
                (1, 1 << 126)
            );
            assert_eq!(
                fraction(before.next().unwrap().remaining_ml()),
                (1, 1 << 127)
            );
        }
        bottle.apply(Withdraw { volume_ml: 2 }).unwrap();
        {
            let mut after = bottle.composition();
            assert_eq!(
                fraction(after.next().unwrap().remaining_ml()),
                (1, 1 << 127)
            );
            let second = after.next().unwrap();
            assert_eq!(second.remaining_ml().numerator_decimal(), "1");
            assert_eq!(
                second.remaining_ml().denominator_decimal(),
                "340282366920938463463374607431768211456"
            );
        }
        bottle.apply(Withdraw { volume_ml: 2 }).unwrap();
        assert_eq!(bottle.composition().len(), 0);
    }

    #[test]
    fn abv_denominator_can_cross_the_u128_boundary() {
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
        bottle.apply(addition(1)).unwrap();
        let strength = bottle.abv_bp().unwrap();
        assert_eq!(strength.numerator_decimal(), u128::MAX.to_string());
        assert_eq!(
            strength.denominator_decimal(),
            "340282366920938463463374607431768211456"
        );
    }

    #[test]
    fn repeated_realistic_refills_remain_replayable() {
        let mut ledger = vec![Add {
            source: "original",
            volume_ml: 750,
            abv_bp: 4000,
        }];
        for _ in 0..32 {
            ledger.extend([
                Withdraw { volume_ml: 30 },
                Add {
                    source: "top-up",
                    volume_ml: 30,
                    abv_bp: 6000,
                },
            ]);
        }
        let mut bottle = InfinityBottle::replay(750, ledger).unwrap();
        assert_eq!(bottle.remaining_ml(), 750);
        assert_eq!(bottle.composition().len(), 33);
        // Each refill preserves 24/25 of the old blend. The first addition
        // contributes 750*(24/25)^32 mL and the ABV is 6000 - 2000*(24/25)^32.
        let denominator = "4336808689942017736029811203479766845703125";
        let strength = bottle.abv_bp().unwrap().clone();
        assert_eq!(strength.denominator_decimal(), denominator);
        assert_eq!(
            strength.numerator_decimal(),
            "23671869985019043172761303604272209788360052784"
        );
        let first = bottle.composition().next().unwrap();
        assert_eq!(first.remaining_ml().denominator_decimal(), denominator);
        assert_eq!(
            first.remaining_ml().numerator_decimal(),
            "880868307987398716281586356227396732197011456"
        );
        let last = bottle.composition().last().unwrap();
        assert_eq!(fraction(last.remaining_ml()), (30, 1));

        bottle.apply(Withdraw { volume_ml: 15 }).unwrap();
        assert_eq!(bottle.abv_bp(), Some(&strength));
        let last = bottle.composition().last().unwrap();
        assert_eq!(fraction(last.remaining_ml()), (147, 5));
        bottle.apply(Withdraw { volume_ml: 735 }).unwrap();
        assert_eq!(bottle.abv_bp(), None);
        assert!(bottle.composition().next().is_none());
    }
}
