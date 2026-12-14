//! Validated tasting ratings.

use std::{fmt, str::FromStr};

/// A rating from 0 to 10 inclusive, represented exactly in tenths.
///
/// Parsing accepts ASCII digits with an optional decimal point followed by
/// exactly one digit. Leading zeros are allowed; signs and whitespace are not.
/// Display always includes one decimal digit: `"7"` displays as `"7.0"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rating(u8);

/// Why a rating could not be constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RatingError {
    /// The value is outside the inclusive rating range.
    OutOfRange,
    /// The input is not an unsigned ASCII decimal.
    InvalidDecimal,
    /// The input has more than one fractional digit, even if trailing digits are zero.
    TooPrecise,
}

impl Rating {
    /// Validate an integer in stored units, 0 through 100 inclusive.
    /// For example, 75 tenths is a rating of 7.5.
    pub fn from_tenths(tenths: i64) -> Result<Self, RatingError> {
        match u8::try_from(tenths) {
            Ok(tenths @ 0..=100) => Ok(Self(tenths)),
            _ => Err(RatingError::OutOfRange),
        }
    }

    /// Return the exact integer value in tenths.
    pub fn tenths(self) -> u8 {
        self.0
    }
}

impl FromStr for Rating {
    type Err = RatingError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let (whole, fraction) = match input.split_once('.') {
            Some((whole, fraction)) => (whole, Some(fraction.as_bytes())),
            None => (input, None),
        };
        if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
            return Err(RatingError::InvalidDecimal);
        }
        let fraction = match fraction {
            None => 0,
            Some([digit @ b'0'..=b'9']) => digit - b'0',
            Some(digits) if digits.len() > 1 && digits.iter().all(u8::is_ascii_digit) => {
                return Err(RatingError::TooPrecise);
            }
            Some(_) => return Err(RatingError::InvalidDecimal),
        };
        let whole = whole.parse::<u8>().map_err(|_| RatingError::OutOfRange)?;
        Self::from_tenths(i64::from(whole) * 10 + i64::from(fraction))
    }
}

impl fmt::Display for Rating {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.0 / 10, self.0 % 10)
    }
}

impl fmt::Display for RatingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfRange => "rating must be between 0 and 10",
            Self::InvalidDecimal => "rating must be an unsigned decimal",
            Self::TooPrecise => "rating must have at most one fractional digit",
        })
    }
}

impl std::error::Error for RatingError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_stored_tenths_without_narrowing_invalid_values() {
        for value in [0, 1, 75, 99, 100] {
            assert_eq!(
                i64::from(Rating::from_tenths(value).unwrap().tenths()),
                value
            );
        }
        for value in [i64::MIN, -256, -1, 101, 255, 256, i64::MAX] {
            assert_eq!(Rating::from_tenths(value), Err(RatingError::OutOfRange));
        }
    }

    #[test]
    fn parses_and_displays_exact_decimal_ratings() {
        for (input, tenths, display) in [
            ("0", 0, "0.0"),
            ("0.1", 1, "0.1"),
            ("7", 70, "7.0"),
            ("07.5", 75, "7.5"),
            ("9.9", 99, "9.9"),
            ("10", 100, "10.0"),
            ("10.0", 100, "10.0"),
        ] {
            let rating: Rating = input.parse().unwrap();
            assert_eq!(rating.tenths(), tenths, "{input:?}");
            assert_eq!(rating.to_string(), display, "{input:?}");
        }
    }

    #[test]
    fn rejects_malformed_decimals() {
        for input in [
            "", " ", " 7.5", "7.5\n", ".5", "7.", "7.1.2", "7,5", "+7", "-0.1", "7e0", "0x7",
            "7_0", "7.\0", "７.５", "NaN",
        ] {
            assert_eq!(
                input.parse::<Rating>(),
                Err(RatingError::InvalidDecimal),
                "{input:?}"
            );
        }
    }

    #[test]
    fn rejects_overprecision_without_rounding() {
        for input in ["0.00", "7.50", "9.99", "10.00"] {
            assert_eq!(
                input.parse::<Rating>(),
                Err(RatingError::TooPrecise),
                "{input:?}"
            );
        }
    }

    #[test]
    fn rejects_out_of_range_decimals() {
        for input in ["10.1", "11", "25.6", "256", "9999999999999999999999.0"] {
            assert_eq!(
                input.parse::<Rating>(),
                Err(RatingError::OutOfRange),
                "{input:?}"
            );
        }
    }

    #[test]
    fn all_101_stored_values_round_trip_through_decimal_text() {
        for tenths in 0..=100 {
            let rating = Rating::from_tenths(tenths).unwrap();
            let reparsed = rating.to_string().parse::<Rating>().unwrap();
            assert_eq!(i64::from(reparsed.tenths()), tenths);
        }
    }
}
