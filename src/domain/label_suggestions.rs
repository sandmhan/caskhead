use std::ops::Range;

/// Maximum UTF-8 byte length of OCR text accepted by this parser.
pub const MAX_OCR_BYTES: usize = 16 * 1024;

/// An exact candidate and its byte range in the original OCR text.
/// Candidates are tentative: the owner must inspect and confirm them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate<T> {
    /// The proposed value, in the units specified by the containing field.
    pub value: T,
    /// UTF-8 byte range including the label or unit, suitable for slicing the input.
    pub source: Range<usize>,
}

/// All candidates in source order, including repetitions and conflicts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LabelSuggestions {
    /// Explicitly labelled or tentatively inferred release names.
    pub names: Vec<Candidate<String>>,
    /// Explicitly labelled or tentatively inferred brands.
    pub brands: Vec<Candidate<String>>,
    /// Stated ages in whole years.
    pub age_years: Vec<Candidate<u16>>,
    /// Percentage values in the inclusive range 0–10000 basis points.
    pub abv: Vec<Candidate<u16>>,
    /// Positive whole-millilitre values representable as u32.
    pub volume: Vec<Candidate<u32>>,
}

/// The input is rejected rather than silently truncated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelError {
    /// OCR output exceeds the parser's byte limit.
    TextTooLong,
}

/// Extract `Name:` and `Brand:` lines and explicit year, `%`, `ml`, `cl`, and `l`
/// quantities (ASCII case-insensitive). When neither field is labelled, propose
/// the first two plausible text lines as brand and name (or one as name only).
/// Decimal points must be `.`; conversions must be exact.
/// No candidate is selected or persisted. Spans refer to the supplied text,
/// which the caller must retain for review. Missing OCR yields empty lists.
///
/// ```
/// use caskhead::domain::label_suggestions::suggest_label;
/// let text = "Name: Example\n12 years 46.25% 75 cl";
/// let suggestions = suggest_label(Some(text)).unwrap();
/// let volume = &suggestions.volume[0];
/// assert_eq!((&text[volume.source.clone()], volume.value), ("75 cl", 750));
/// ```
pub fn suggest_label(text: Option<&str>) -> Result<LabelSuggestions, LabelError> {
    let Some(text) = text else {
        return Ok(LabelSuggestions::default());
    };
    if text.len() > MAX_OCR_BYTES {
        return Err(LabelError::TextTooLong);
    }
    let mut result = LabelSuggestions::default();
    let mut offset = 0;
    let mut explicit = false;
    let mut headings = Vec::new();
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        let start = offset + line.len() - line.trim_start().len();
        let source = start..start + trimmed.len();
        let labelled = trimmed.split_once(':').and_then(|(key, value)| {
            if key.eq_ignore_ascii_case("name") {
                Some((&mut result.names, value.trim()))
            } else if key.eq_ignore_ascii_case("brand") {
                Some((&mut result.brands, value.trim()))
            } else {
                None
            }
        });
        if let Some((list, value)) = labelled {
            explicit = true;
            if super::valid_text(value, 512) && !value.contains(char::is_control) {
                list.push(Candidate {
                    value: value.to_owned(),
                    source,
                });
            }
        } else {
            let before = quantity_count(&result);
            quantities(line, offset, &mut result);
            if headings.len() < 2
                && quantity_count(&result) == before
                && plausible_heading(trimmed)
                && !headings
                    .iter()
                    .any(|c: &Candidate<String>| c.value.eq_ignore_ascii_case(trimmed))
            {
                headings.push(Candidate {
                    value: trimmed.to_owned(),
                    source,
                });
            }
        }
        offset += line.len();
    }
    if !explicit {
        result.names.extend(headings.pop());
        result.brands = headings;
    }
    Ok(result)
}

fn quantity_count(result: &LabelSuggestions) -> usize {
    result.age_years.len() + result.abv.len() + result.volume.len()
}

fn plausible_heading(line: &str) -> bool {
    // Keep conservative guesses short, and skip quantity lines even when a
    // damaged number wasn't parsed. Do not invent text or combine lines.
    let words = line.split_whitespace();
    let alphabetic = words
        .clone()
        .filter(|word| word.chars().any(char::is_alphabetic))
        .count();
    (3..=80).contains(&line.len())
        && !line.contains([':', '%'])
        && !line.contains(char::is_control)
        && line.starts_with(char::is_alphabetic)
        && (alphabetic >= 2 || (alphabetic == 1 && words.count() == 1))
}

// Don't reinterpret a denominator, range endpoint or grouped suffix as a
// quantity. Only treat a tight slash or comma as a separator after a unit.
fn ambiguous_prefix(prefix: &str) -> bool {
    let trimmed = prefix.trim_end();
    prefix.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | ',' | '/' | '⁄'))
        || trimmed.ends_with(|c: char| c.is_numeric() || matches!(c, '-' | '+' | '−' | '–' | '—'))
        || trimmed
            .strip_suffix(['/', '⁄', '.', ',', '\'', '’'])
            .is_some_and(|s| s.trim_end().ends_with(char::is_numeric))
}

fn quantities(text: &str, offset: usize, result: &mut LabelSuggestions) {
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut last_unit_end = None;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.' || bytes[i] == b',')
        {
            i += 1;
        }
        let number_end = i;
        let alternative = last_unit_end
            .take()
            .is_some_and(|end| matches!(text[end..start].trim(), "/" | "⁄" | ","));
        if !alternative && ambiguous_prefix(&text[..start]) {
            continue;
        }
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
            i += 1;
        }
        let rest = &text[i..];
        let Some(unit) = ["-year-old", "years", "year", "%", "ml", "cl", "l"]
            .into_iter()
            .find(|u| {
                rest.get(..u.len())
                    .is_some_and(|s| s.eq_ignore_ascii_case(u))
            })
        else {
            continue;
        };
        let end = i + unit.len();
        if text[end..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            continue;
        }
        let source = offset + start..offset + end;
        let number = &text[start..number_end];
        match unit {
            "year" | "years" | "-year-old" => {
                if let Ok(value) = number.parse::<u16>() {
                    result.age_years.push(Candidate { value, source });
                }
            }
            "%" => {
                if let Some(value) = exact_scaled(number, 100).filter(|v| *v <= 10_000) {
                    result.abv.push(Candidate {
                        value: value as u16,
                        source,
                    });
                }
            }
            _ => {
                let scale = match unit {
                    "ml" => 1,
                    "cl" => 10,
                    _ => 1000,
                };
                if let Some(value) = exact_scaled(number, scale)
                    .and_then(|v| u32::try_from(v).ok())
                    .filter(|v| *v > 0)
                {
                    result.volume.push(Candidate { value, source });
                }
            }
        }
        last_unit_end = Some(end);
        i = end;
    }
}

fn exact_scaled(number: &str, scale: u64) -> Option<u64> {
    let (whole, fraction) = match number.split_once('.') {
        Some((whole, fraction)) if !fraction.is_empty() => (whole, fraction.trim_end_matches('0')),
        Some(_) => return None,
        None => (number, ""),
    };
    if whole.is_empty()
        || !whole.bytes().all(|c| c.is_ascii_digit())
        || !fraction.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let whole: u64 = whole.parse().ok()?;
    let divisor = 10u64.checked_pow(u32::try_from(fraction.len()).ok()?)?;
    let fractional: u64 = if fraction.is_empty() {
        0
    } else {
        fraction.parse().ok()?
    };
    let scaled_fraction = fractional.checked_mul(scale)?;
    if scaled_fraction % divisor != 0 {
        return None;
    }
    whole
        .checked_mul(scale)?
        .checked_add(scaled_fraction / divisor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_or_unlabelled_text_has_no_candidates() {
        assert_eq!(suggest_label(None), Ok(LabelSuggestions::default()));
        assert_eq!(
            suggest_label(Some("Whiskey 40 750")),
            Ok(LabelSuggestions::default())
        );
    }

    #[test]
    fn exact_units_and_source_are_preserved() {
        let text = "ABV 46.25% • 0.75 L / 75 cl / 750mL";
        let result = suggest_label(Some(text)).unwrap();
        assert_eq!(result.abv.len(), 1);
        assert_eq!(result.abv[0].value, 4625);
        assert_eq!(&text[result.abv[0].source.clone()], "46.25%");
        assert_eq!(
            result.volume.iter().map(|c| c.value).collect::<Vec<_>>(),
            vec![750, 750, 750]
        );
        assert_eq!(&text[result.volume[0].source.clone()], "0.75 L");
    }

    #[test]
    fn trailing_zeros_do_not_overflow_exact_conversions_or_hide_precision() {
        let text = "46.2500000000000000000% 0.7500000000000000000 L 1.000000000000000000001 ml";
        let result = suggest_label(Some(text)).unwrap();
        assert_eq!(result.abv.len(), 1);
        assert_eq!(result.abv[0].value, 4625);
        assert_eq!(result.volume.len(), 1);
        assert_eq!(result.volume[0].value, 750);
        assert_eq!(
            &text[result.volume[0].source.clone()],
            "0.7500000000000000000 L"
        );
    }

    #[test]
    fn unicode_boundaries_and_multibyte_source_offsets_are_safe() {
        let text = "🥃 45% é40% ０.７ L 0.7 L";
        let result = suggest_label(Some(text)).unwrap();
        assert_eq!(result.abv.len(), 1);
        assert_eq!(&text[result.abv[0].source.clone()], "45%");
        assert_eq!(result.volume.len(), 1);
        assert_eq!(&text[result.volume[0].source.clone()], "0.7 L");
        assert_eq!(result.volume[0].value, 700);
    }

    #[test]
    fn conflicts_and_repetitions_are_not_silently_resolved() {
        let result = suggest_label(Some("40% 43% 40% 700 ml 750 ml")).unwrap();
        assert_eq!(
            result.abv.iter().map(|c| c.value).collect::<Vec<_>>(),
            vec![4000, 4300, 4000]
        );
        assert_eq!(
            result.volume.iter().map(|c| c.value).collect::<Vec<_>>(),
            vec![700, 750]
        );
    }

    #[test]
    fn compact_alternatives_preserve_each_quantity_and_source() {
        let text = "🥃 40%/43% 700ml,750ml 8 years⁄12 years";
        let result = suggest_label(Some(text)).unwrap();
        assert_eq!(
            result
                .abv
                .iter()
                .map(|c| (c.value, &text[c.source.clone()]))
                .collect::<Vec<_>>(),
            [(4000, "40%"), (4300, "43%")]
        );
        assert_eq!(
            result
                .volume
                .iter()
                .map(|c| (c.value, &text[c.source.clone()]))
                .collect::<Vec<_>>(),
            [(700, "700ml"), (750, "750ml")]
        );
        assert_eq!(
            result
                .age_years
                .iter()
                .map(|c| (c.value, &text[c.source.clone()]))
                .collect::<Vec<_>>(),
            [(8, "8 years"), (12, "12 years")]
        );
    }

    #[test]
    fn rejects_malformed_numbers_and_inexact_quantities() {
        let text = "-40% +40% 1.2.3% 40,5% 40.001% 0.0001 L 1.5 ml 2..5 ml 4mls 8Litre X40%";
        assert_eq!(suggest_label(Some(text)), Ok(LabelSuggestions::default()));
    }

    #[test]
    fn never_turn_a_fraction_or_signed_suffix_into_a_quantity() {
        let text = "1/2 L −40% 40–45% 1 500 ml 1\u{202f}750ml ¼5cl 1 / 2 L 3 – 5 years - 40%";
        assert_eq!(suggest_label(Some(text)), Ok(LabelSuggestions::default()));
    }

    #[test]
    fn grouped_and_split_numbers_do_not_offer_the_last_digits() {
        for text in ["1'500 ml", "1’500 ml", "1, 500 ml", "46. 5%", "1 . 5 L"] {
            assert_eq!(
                suggest_label(Some(text)),
                Ok(LabelSuggestions::default()),
                "{text}"
            );
        }
        let text = "12 years, 45%, 750 ml";
        let result = suggest_label(Some(text)).unwrap();
        assert_eq!(result.age_years[0].value, 12);
        assert_eq!(result.abv[0].value, 4500);
        assert_eq!(result.volume[0].value, 750);
    }

    #[test]
    fn names_and_ages_require_explicit_labels_and_keep_source_order() {
        let text = "🥃 reserve 2020\r\n Name:  Oak Édition  \r\nNAME: Reserve\n12 Years Old / 8-year-old 1 YEAR 3.5 years 65536 years 12 yearling";
        let result = suggest_label(Some(text)).unwrap();
        assert_eq!(
            result
                .names
                .iter()
                .map(|c| c.value.as_str())
                .collect::<Vec<_>>(),
            ["Oak Édition", "Reserve"]
        );
        assert_eq!(&text[result.names[0].source.clone()], "Name:  Oak Édition");
        assert_eq!(
            result.age_years.iter().map(|c| c.value).collect::<Vec<_>>(),
            [12, 8, 1]
        );
        assert_eq!(&text[result.age_years[1].source.clone()], "8-year-old");
        let invalid = format!("Name: \nName: bad\0name\nName: {}", "é".repeat(257));
        assert!(suggest_label(Some(&invalid)).unwrap().names.is_empty());
    }

    #[test]
    fn validates_bounds_and_limits_input_without_truncation() {
        let result = suggest_label(Some(
            "0% 100% 100.01% 0 ml 1 ml 4294967295 ml 4294967296 ml",
        ))
        .unwrap();
        assert_eq!(
            result.abv.iter().map(|c| c.value).collect::<Vec<_>>(),
            vec![0, 10000]
        );
        assert_eq!(
            result.volume.iter().map(|c| c.value).collect::<Vec<_>>(),
            vec![1, u32::MAX]
        );
        assert_eq!(
            suggest_label(Some(&"a".repeat(MAX_OCR_BYTES + 1))),
            Err(LabelError::TextTooLong)
        );
        assert!(suggest_label(Some(&"a".repeat(MAX_OCR_BYTES))).is_ok());
    }
}
