//! Exact symbol decoding for the straight-bar raster reader.

use crate::domain::{Barcode, Symbology};

// L (odd) encodings, listed in digit order. R is the seven-bit complement of
// L, and G (even) is R read in reverse module order.
const L_DIGITS: [u8; 10] = [
    0b0001101, 0b0011001, 0b0010011, 0b0111101, 0b0100011, 0b0110001, 0b0101111, 0b0111011,
    0b0110111, 0b0001011,
];
const DIGIT_MASK: u8 = 0b1111111;

// One bit per left-side digit, most significant first: L = 0, G = 1.
// EAN-13 encodes its leading digit; UPC-E encodes its check digit and uses
// the complementary masks for number system 1.
const EAN13_PARITY: [u8; 10] = [
    0b000000, 0b001011, 0b001101, 0b001110, 0b010011, 0b011001, 0b011100, 0b010101, 0b010110,
    0b011010,
];
const UPCE_NS0_PARITY: [u8; 10] = [
    0b111000, 0b110100, 0b110010, 0b110001, 0b101100, 0b100110, 0b100011, 0b101010, 0b101001,
    0b100101,
];

/// Read one forward UPC/EAN symbol, including all guards and no quiet zones.
/// Modules are numeric bytes: 1 for a bar and 0 for a space. The input is
/// already aligned to one byte per module; this function does not search.
pub(super) fn decode(bits: &[u8]) -> Option<Barcode> {
    match bits {
        [1, 0, 1, body @ .., 0, 1, 0, 1, 0, 1] if bits.len() == 51 => decode_upce(body),
        [1, 0, 1, body @ .., 1, 0, 1] => match bits.len() {
            67 => decode_ean(body, 4),
            95 => decode_ean(body, 6),
            _ => None,
        },
        _ => None,
    }
}

fn decode_upce(body: &[u8]) -> Option<Barcode> {
    let mut digits = [0; 8];
    let parity = read_digits(body, &mut digits[1..7], Side::Left)?;
    let (number_system, check) = match decimal_digit(&UPCE_NS0_PARITY, parity) {
        Some(check) => (b'0', check),
        None => (b'1', decimal_digit(&UPCE_NS0_PARITY, parity ^ 0b111111)?),
    };
    digits[0] = number_system;
    digits[7] = check;
    validated_barcode(Symbology::UpcE, &digits)
}

fn decode_ean(body: &[u8], digits_per_side: usize) -> Option<Barcode> {
    let (left, tail) = body.split_at_checked(digits_per_side * 7)?;
    let right = tail.strip_prefix(&[0, 1, 0, 1, 0])?;
    let mut digits = [0; 13];
    let end = 1 + 2 * digits_per_side;
    let (left_digits, right_digits) = digits[1..end].split_at_mut(digits_per_side);
    let parity = read_digits(left, left_digits, Side::Left)?;
    read_digits(right, right_digits, Side::Right)?;
    match digits_per_side {
        4 if parity == 0 => validated_barcode(Symbology::Ean8, &digits[1..end]),
        6 => {
            digits[0] = decimal_digit(&EAN13_PARITY, parity)?;
            if digits[0] == b'0' {
                // UPC-A and zero-prefixed EAN-13 are the same bars.
                validated_barcode(Symbology::UpcA, &digits[1..])
            } else {
                validated_barcode(Symbology::Ean13, &digits)
            }
        }
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
}

fn read_digits(bits: &[u8], digits: &mut [u8], side: Side) -> Option<u8> {
    let (groups, remainder) = bits.as_chunks::<7>();
    if !remainder.is_empty() || groups.len() != digits.len() {
        return None;
    }
    let mut parity = 0;
    for (group, output) in groups.iter().zip(digits) {
        let pattern = group
            .iter()
            .try_fold(0_u8, |value, &bit| (bit <= 1).then_some((value << 1) | bit))?;
        let (digit, even) = match side {
            Side::Left => match decimal_digit(&L_DIGITS, pattern) {
                Some(digit) => (digit, 0),
                None => {
                    let reversed = pattern.reverse_bits() >> 1;
                    (decimal_digit(&L_DIGITS, reversed ^ DIGIT_MASK)?, 1)
                }
            },
            Side::Right => (decimal_digit(&L_DIGITS, pattern ^ DIGIT_MASK)?, 0),
        };
        *output = digit;
        parity = (parity << 1) | even;
    }
    Some(parity)
}

fn decimal_digit(table: &[u8; 10], pattern: u8) -> Option<u8> {
    let index = table.iter().position(|&value| value == pattern)?;
    Some(b'0' + index as u8)
}

fn validated_barcode(symbology: Symbology, digits: &[u8]) -> Option<Barcode> {
    Barcode::new(symbology, str::from_utf8(digits).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::decode;
    use crate::domain::{Barcode, Symbology};

    fn modules(text: &str) -> Vec<u8> {
        text.bytes().map(|byte| byte - b'0').collect()
    }

    fn fields(code: &Barcode) -> (Symbology, &str, &str) {
        (code.symbology(), code.original(), code.gtin14())
    }

    fn zero_ean(digits_per_side: usize) -> Vec<u8> {
        modules(&format!(
            "101{}01010{}101",
            "0001101".repeat(digits_per_side),
            "1110010".repeat(digits_per_side)
        ))
    }

    const COMPACT: &str = concat!(
        "101", "0100111", "0001101", "0001101", "0001101", "0110011", "0110011", "010101"
    );

    #[test]
    fn decodes_all_retail_fixtures_and_rejects_bad_checksums() {
        for line in include_str!("../../fixtures/retail-codes.txt").lines() {
            let columns: Vec<_> = line.split_whitespace().collect();
            let &[format, digits, gtin, bits] = columns.as_slice() else {
                panic!("malformed fixture: {line}");
            };
            let symbology = match format {
                "UPC_A" => Symbology::UpcA,
                "UPC_E" => Symbology::UpcE,
                "EAN_8" => Symbology::Ean8,
                "EAN_13" => Symbology::Ean13,
                _ => panic!("unexpected format: {format}"),
            };
            let expected = (gtin != "reject").then_some((symbology, digits, gtin));
            assert_eq!(
                decode(&modules(bits)).as_ref().map(fields),
                expected,
                "{format} {digits}"
            );
        }
    }

    #[test]
    fn identifies_eight_digit_symbologies_from_the_bars() {
        let ean8 = modules(concat!(
            "101",
            "0001101000110100011010001101",
            "01010",
            "1110010110011011001101010000",
            "101"
        ));
        assert_eq!(
            decode(&ean8).as_ref().map(fields),
            Some((Symbology::Ean8, "00000116", "00000000000116"))
        );
        assert_eq!(
            decode(&modules(COMPACT)).as_ref().map(fields),
            Some((Symbology::UpcE, "00000116", "00000100000016"))
        );
    }

    #[test]
    fn rejects_damage_to_each_guard() {
        let cases = [
            (zero_ean(4), vec![0..3, 31..36, 64..67]),
            (zero_ean(6), vec![0..3, 45..50, 92..95]),
            (modules(COMPACT), vec![0..3, 45..51]),
        ];
        for (bits, guards) in cases {
            assert!(decode(&bits).is_some(), "undamaged symbol");
            for index in guards.into_iter().flatten() {
                let mut damaged = bits.clone();
                damaged[index] ^= 1;
                assert_eq!(decode(&damaged), None, "guard module {index}");
            }
        }
    }

    #[test]
    fn rejects_invalid_digit_patterns_and_non_binary_bytes() {
        let good = zero_ean(4);
        assert!(decode(&good).is_some());
        for (offset, digit) in [
            (3, "0000000"),
            (3, "1110010"),  // R-encoded zero on the left.
            (3, "0100111"),  // G-encoded zero is not allowed in EAN-8.
            (36, "0001101"), // L-encoded zero on the right.
            (36, "0100111"), // G-encoded zero on the right.
            (36, "1111111"),
        ] {
            let mut bits = good.clone();
            bits[offset..offset + 7].copy_from_slice(&modules(digit));
            assert_eq!(decode(&bits), None, "digit at {offset}: {digit}");
        }
        for (index, byte) in [(0, b'1'), (3, 2), (39, b'0'), (40, u8::MAX)] {
            let mut bits = good.clone();
            bits[index] = byte;
            assert_eq!(decode(&bits), None, "byte {byte} at {index}");
        }
    }

    #[test]
    fn rejects_unknown_parity_even_with_legal_digit_patterns() {
        let mut ean = zero_ean(6);
        assert!(decode(&ean).is_some());
        // GLLLLL is not a leading-digit encoding, even though each digit is zero.
        ean[3..10].copy_from_slice(&modules("0100111"));
        assert_eq!(decode(&ean), None);
        // UPC-E requires mixed parity to encode its number system and check digit.
        let upce = modules(&format!("101{}010101", "0001101".repeat(6)));
        assert_eq!(decode(&upce), None);
    }

    #[test]
    fn requires_one_forward_symbol_with_no_quiet_zones() {
        let bits = modules(COMPACT);
        assert!(decode(&bits).is_some());
        let mut padded = vec![0; 8];
        padded.extend_from_slice(&bits);
        padded.extend_from_slice(&[0; 8]); // Total is an otherwise supported width.
        assert_eq!(decode(&padded), None);
        assert_eq!(decode(&bits[..bits.len() - 1]), None);
        assert_eq!(decode(&bits.repeat(2)), None);
        assert_eq!(decode(&bits.into_iter().rev().collect::<Vec<_>>()), None);
        assert_eq!(decode(&[]), None);
    }
}
