//! Offline validation of explicitly identified retail codes.
//!
//! The original digits and symbology are retained separately from the GTIN-14
//! lookup key. A decoder or caller must supply the symbology; length alone
//! cannot distinguish UPC-E from EAN-8.

/// The supported retail barcode symbologies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbology {
    /// Twelve-digit UPC-A.
    UpcA,
    /// Eight-digit UPC-E including number system and check digit.
    UpcE,
    /// Eight-digit EAN-8.
    Ean8,
    /// Thirteen-digit EAN-13.
    Ean13,
}

/// Reason a retail barcode was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarcodeError {
    /// Only ASCII decimal digits are accepted.
    InvalidDigits,
    /// The length does not match the declared symbology.
    InvalidLength,
    /// UPC-E supports only number systems 0 and 1.
    InvalidUpcENumberSystem,
    /// The check digit does not match the full code.
    InvalidChecksum,
}

/// A validated retail code and its zero-padded GTIN-14 lookup key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Barcode {
    symbology: Symbology,
    original: String,
    gtin14: String,
}

impl Barcode {
    /// Validate ASCII digits, including the check digit, using the explicitly
    /// supplied symbology. UPC-E is expanded before checksum and padding.
    ///
    /// ```
    /// use caskhead::domain::{Barcode, Symbology};
    /// let compact = Barcode::new(Symbology::UpcE, "01234505").unwrap();
    /// let expanded = Barcode::new(Symbology::UpcA, "012000003455").unwrap();
    /// assert_eq!(compact.gtin14(), expanded.gtin14());
    /// assert_ne!(compact.original(), expanded.original());
    /// ```
    pub fn new(symbology: Symbology, digits: &str) -> Result<Self, BarcodeError> {
        // Bound the scan even when given an untrusted manual entry.
        if digits.len() > 13 {
            return Err(BarcodeError::InvalidLength);
        }
        if !digits.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(BarcodeError::InvalidDigits);
        }
        let expected = match symbology {
            Symbology::UpcA => 12,
            Symbology::UpcE | Symbology::Ean8 => 8,
            Symbology::Ean13 => 13,
        };
        if digits.len() != expected {
            return Err(BarcodeError::InvalidLength);
        }
        let full = if symbology == Symbology::UpcE {
            if !matches!(digits.as_bytes()[0], b'0' | b'1') {
                return Err(BarcodeError::InvalidUpcENumberSystem);
            }
            match &digits[6..7] {
                last @ ("0" | "1" | "2") => format!(
                    "{}{last}0000{}{}",
                    &digits[..3],
                    &digits[3..6],
                    &digits[7..]
                ),
                "3" => format!("{}00000{}{}", &digits[..4], &digits[4..6], &digits[7..]),
                "4" => format!("{}00000{}{}", &digits[..5], &digits[5..6], &digits[7..]),
                _ => format!("{}0000{}", &digits[..6], &digits[6..]),
            }
        } else {
            digits.to_owned()
        };
        let bytes = full.as_bytes();
        let sum: u32 = bytes[..bytes.len() - 1]
            .iter()
            .rev()
            .enumerate()
            .map(|(index, digit)| u32::from(*digit - b'0') * if index % 2 == 0 { 3 } else { 1 })
            .sum();
        if (10 - sum % 10) % 10 != u32::from(bytes[bytes.len() - 1] - b'0') {
            return Err(BarcodeError::InvalidChecksum);
        }
        Ok(Self {
            symbology,
            original: digits.to_owned(),
            gtin14: format!("{full:0>14}"),
        })
    }

    /// The caller-supplied symbology.
    pub fn symbology(&self) -> Symbology {
        self.symbology
    }

    /// Exactly the supplied digits, including leading zeros.
    pub fn original(&self) -> &str {
        &self.original
    }

    /// Fourteen-digit lookup key, including leading zeros.
    pub fn gtin14(&self) -> &str {
        &self.gtin14
    }
}

#[cfg(test)]
mod tests {
    use super::{Barcode, BarcodeError, Symbology};

    #[test]
    fn matches_existing_decoder_vectors() {
        for line in include_str!("../../fixtures/retail-codes.txt").lines() {
            let fields: Vec<_> = line.split_whitespace().collect();
            let &[format, digits, expected, _] = fields.as_slice() else {
                panic!("bad fixture")
            };
            let symbology = match format {
                "UPC_A" => Symbology::UpcA,
                "UPC_E" => Symbology::UpcE,
                "EAN_8" => Symbology::Ean8,
                "EAN_13" => Symbology::Ean13,
                _ => panic!("bad format"),
            };
            let result = Barcode::new(symbology, digits);
            if expected == "reject" {
                assert_eq!(
                    result,
                    Err(BarcodeError::InvalidChecksum),
                    "{format} {digits}"
                );
            } else {
                let barcode = result.unwrap();
                assert_eq!(barcode.symbology(), symbology);
                assert_eq!(barcode.original(), digits);
                assert_eq!(barcode.gtin14(), expected, "{format} {digits}");
            }
        }
    }

    #[test]
    fn rejects_invalid_input_and_upce_number_systems() {
        assert_eq!(
            Barcode::new(Symbology::UpcA, "123"),
            Err(BarcodeError::InvalidLength)
        );
        assert_eq!(
            Barcode::new(Symbology::Ean8, "0123456x"),
            Err(BarcodeError::InvalidDigits)
        );
        assert_eq!(
            Barcode::new(Symbology::Ean8, "０123456"),
            Err(BarcodeError::InvalidDigits)
        );
        assert_eq!(
            Barcode::new(Symbology::UpcE, "21234505"),
            Err(BarcodeError::InvalidUpcENumberSystem)
        );
    }

    #[test]
    fn rejects_oversized_input_before_inspecting_its_digits() {
        let input = "0".repeat(100_000) + "x";
        assert_eq!(
            Barcode::new(Symbology::Ean13, &input),
            Err(BarcodeError::InvalidLength)
        );
    }

    #[test]
    fn equivalent_formats_share_one_key_but_retain_the_input() {
        let compact = Barcode::new(Symbology::UpcE, "01234505").unwrap();
        let expanded = Barcode::new(Symbology::UpcA, "012000003455").unwrap();
        let padded = Barcode::new(Symbology::Ean13, "0012000003455").unwrap();
        for code in [&compact, &expanded, &padded] {
            assert_eq!(code.gtin14(), "00012000003455");
        }
        assert_eq!(compact.original(), "01234505");
        assert_eq!(expanded.original(), "012000003455");
        assert_eq!(padded.original(), "0012000003455");
    }

    #[test]
    fn eight_digit_codes_require_explicit_format() {
        // Both interpretations have valid checksums, but represent different keys.
        let upce = Barcode::new(Symbology::UpcE, "00000116").unwrap();
        let ean8 = Barcode::new(Symbology::Ean8, "00000116").unwrap();
        assert_eq!(upce.gtin14(), "00000100000016");
        assert_eq!(ean8.gtin14(), "00000000000116");
    }
}
