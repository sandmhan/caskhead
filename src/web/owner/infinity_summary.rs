//! Read-only summary of a replayed infinity bottle for the native owner page.

use super::collection::text;
use crate::domain::infinity::{InfinityBottle, Ratio, Source};
use std::fmt::Write as _;

/// Number of composition rows per page, also used by the caller's navigation.
pub(super) const PAGE_SIZE: usize = 20;

/// Render a summary beneath the owner page's main heading. The caller authorizes
/// access and supplies navigation. Pages are one-based; only page one exists
/// for an empty blend. ABV and component volumes round half up to two decimal
/// places for display, with positive values that would round to zero shown as
/// less than 0.01 of the displayed unit.
pub(super) fn render(name: &str, blend: &InfinityBottle<Source>, page: usize) -> Option<String> {
    let components = blend.composition();
    let count = components.len();
    let pages = count.div_ceil(PAGE_SIZE).max(1);
    if page == 0 || page > pages {
        return None;
    }

    let name = text(name);
    let volume = blend.remaining_ml();
    let capacity = blend.capacity_ml();
    let mut html = format!(
        r#"<section><h2 class="purchase-values">{name}</h2><dl><dt>Volume</dt><dd>{volume} mL / {capacity} mL</dd><dt>Weighted ABV</dt><dd>"#,
    );
    if let Some(abv) = blend.abv_bp() {
        // Basis points already represent hundredths of a percent.
        let _ = write!(html, "{}%", ratio_decimal(abv, 1, 10_000));
    } else {
        html.push_str("Not applicable (empty)");
    }
    html.push_str("</dd></dl>");
    if count == 0 {
        html.push_str("<p>No remaining contributions.</p></section>");
        return Some(html);
    }

    let _ = write!(
        html,
        r#"<table><caption>Composition in addition order (page {page} of {pages})</caption><thead><tr><th scope="col">Source at addition</th><th scope="col">Source ABV</th><th scope="col">Remaining</th></tr></thead><tbody>"#,
    );
    let start = (page - 1) * PAGE_SIZE;
    // Consume all earlier contributions: their replay advances the iterator's
    // prefix, but only visible rows need decimal conversion or HTML escaping.
    for (index, component) in components.take(start + PAGE_SIZE).enumerate() {
        if index < start {
            continue;
        }
        let name = text(&component.source().name);
        let strength = hundredths(u64::from(component.abv_bp()));
        let remaining = ratio_decimal(component.remaining_ml(), 100, u64::from(volume) * 100);
        let _ = writeln!(
            html,
            r#"<tr><th scope="row" class="purchase-values">{name}</th><td>{strength}%</td><td>{remaining} mL</td></tr>"#,
        );
    }
    html.push_str("</tbody></table></section>");
    Some(html)
}

fn hundredths(value: u64) -> String {
    format!("{}.{:02}", value / 100, value % 100)
}

fn ratio_decimal(ratio: &Ratio, scale: u64, max_hundredths: u64) -> String {
    let numerator = ratio.numerator_decimal();
    if numerator == "0" {
        return hundredths(0);
    }

    // The rounded value is at least k iff 2 * scale * N >= (2*k - 1) * D.
    // Search the bounded display value, not the potentially very wide N or D.
    let denominator = ratio.denominator_decimal();
    let mut scaled = Vec::new();
    multiply_decimal(&numerator, 2 * scale, &mut scaled);
    let mut threshold = Vec::new();
    let (mut low, mut high) = (0, max_hundredths);
    while low < high {
        let k = low + (high - low).div_ceil(2);
        multiply_decimal(&denominator, 2 * k - 1, &mut threshold);
        let at_least_k = scaled
            .len()
            .cmp(&threshold.len())
            .then_with(|| scaled.iter().rev().cmp(threshold.iter().rev()))
            .is_ge();
        if at_least_k {
            low = k;
        } else {
            high = k - 1;
        }
    }
    if low == 0 {
        "&lt;0.01".into()
    } else {
        hundredths(low)
    }
}

// Multiplication by a small positive factor into little-endian base-10 digits.
// The largest factor here is 2 * u32::MAX * 100; 9 * factor + carry fits u64.
fn multiply_decimal(decimal: &str, factor: u64, digits: &mut Vec<u8>) {
    digits.clear();
    let mut carry = 0;
    for digit in decimal.bytes().rev() {
        let product = u64::from(digit - b'0') * factor + carry;
        digits.push((product % 10) as u8);
        carry = product / 10;
    }
    while carry != 0 {
        digits.push((carry % 10) as u8);
        carry /= 10;
    }
}

#[cfg(test)]
mod tests {
    use super::render;
    use crate::domain::{
        BottleId,
        infinity::{InfinityBottle, LedgerEntry, Source},
    };
    use LedgerEntry::{Add, Withdraw};

    fn add(name: &str, volume_ml: u32, abv_bp: u16) -> LedgerEntry<Source> {
        Add {
            source: Source {
                // Additions from the same physical bottle still have separate snapshots.
                bottle: BottleId([1; 16]),
                name: name.into(),
            },
            volume_ml,
            abv_bp,
        }
    }

    #[test]
    fn summary_escapes_names_and_shows_weighted_abv_and_historic_composition() {
        let blend = InfinityBottle::replay(
            75,
            [
                add("Old <Rye>\n &  oak", 30, 4000),
                add("New &lt;Rye&gt;", 20, 6000),
                Withdraw { volume_ml: 13 },
            ],
        )
        .unwrap();
        let html = render("Blend <b> & \"reserve\"", &blend, 1).unwrap();
        assert!(
            html.contains("<h2 class=\"purchase-values\">Blend &lt;b&gt; &amp; \"reserve\"</h2>")
        );
        assert!(!html.contains("<Rye>") && !html.contains("<b>"));
        assert!(html.contains("<dt>Volume</dt><dd>37 mL / 75 mL</dd>"));
        assert!(html.contains("<dt>Weighted ABV</dt><dd>48.00%</dd>"));
        assert!(html.contains("<caption>Composition in addition order (page 1 of 1)</caption>"));
        for header in ["Source at addition", "Source ABV", "Remaining"] {
            assert!(html.contains(&format!(r#"<th scope="col">{header}</th>"#)));
        }
        let first = html
            .find("Old &lt;Rye&gt;\n &amp;  oak</th><td>40.00%</td><td>22.20 mL</td>")
            .unwrap();
        let second = html
            .find("New &amp;lt;Rye&amp;gt;</th><td>60.00%</td><td>14.80 mL</td>")
            .unwrap();
        assert!(first < second);
    }

    #[test]
    fn only_the_first_empty_page_exists_and_empty_is_not_zero_abv() {
        let mut blend =
            InfinityBottle::replay(10, [add("Drained", 5, 4800), Withdraw { volume_ml: 5 }])
                .unwrap();
        let empty = render("Blend", &blend, 1).unwrap();
        assert!(empty.contains("0 mL / 10 mL"));
        assert!(empty.contains("<dt>Weighted ABV</dt><dd>Not applicable (empty)</dd>"));
        assert!(empty.contains("<p>No remaining contributions.</p>"));
        assert!(!empty.contains("Drained") && !empty.contains("0.00%"));
        assert!(render("Blend", &blend, 2).is_none());

        blend.apply(add("Nonalcoholic", 1, 0)).unwrap();
        let zero = render("Blend", &blend, 1).unwrap();
        assert!(zero.contains("<dt>Weighted ABV</dt><dd>0.00%</dd>"));
        assert!(zero.contains("Nonalcoholic</th><td>0.00%</td><td>1.00 mL</td>"));
        assert!(!zero.contains("Drained"));
    }

    #[test]
    fn composition_has_twenty_rows_per_page_in_addition_order() {
        let blend = InfinityBottle::replay(
            41,
            (1..=41).map(|i| add(&format!("Source {:02}", 42 - i), 1, 4800)),
        )
        .unwrap();
        for (page, expected) in [(1, 20), (2, 20), (3, 1)] {
            let html = render("Blend", &blend, page).unwrap();
            assert!(html.contains(&format!("page {page} of 3")));
            let mut rows = html
                .split(r#"<tr><th scope="row" class="purchase-values">"#)
                .skip(1);
            for row in 0..expected {
                let number = 41 - (page - 1) * 20 - row;
                assert!(rows.next().unwrap().starts_with(&format!(
                    "Source {number:02}</th><td>48.00%</td><td>1.00 mL</td></tr>"
                )));
            }
            assert!(rows.next().is_none());
        }
        for page in [0, 4, usize::MAX] {
            assert!(render("Blend", &blend, page).is_none());
        }
        let exact_page =
            InfinityBottle::replay(20, (0..20).map(|_| add("Source", 1, 4800))).unwrap();
        assert!(render("Blend", &exact_page, 2).is_none());
    }

    #[test]
    fn rounds_half_up_and_handles_u32_maximum_volume() {
        let blend = InfinityBottle::replay(
            8,
            [
                add("One", 1, 4807),
                add("Seven", 7, 4799),
                Withdraw { volume_ml: 7 },
            ],
        )
        .unwrap();
        let html = render("Blend", &blend, 1).unwrap();
        assert!(html.contains("<dt>Weighted ABV</dt><dd>48.00%</dd>"));
        assert!(html.contains("One</th><td>48.07%</td><td>0.13 mL</td>"));
        assert!(html.contains("Seven</th><td>47.99%</td><td>0.88 mL</td>"));
        let half = InfinityBottle::replay(2, [add("One", 1, 4799), add("Two", 1, 4800)]).unwrap();
        assert!(
            render("Blend", &half, 1)
                .unwrap()
                .contains("<dt>Weighted ABV</dt><dd>48.00%</dd>")
        );

        let max = InfinityBottle::replay(u32::MAX, [add("Max", u32::MAX, 10000)]).unwrap();
        let html = render("Blend", &max, 1).unwrap();
        assert!(html.contains("4294967295 mL / 4294967295 mL"));
        assert!(html.contains("<dt>Weighted ABV</dt><dd>100.00%</dd>"));
        assert!(html.contains("Max</th><td>100.00%</td><td>4294967295.00 mL</td>"));
    }

    #[test]
    fn wide_ratios_round_on_the_correct_side_of_a_half_without_false_zero() {
        for (seed, expected) in [(4798, "47.99%"), (4800, "48.00%")] {
            let mut blend = InfinityBottle::replay(
                2,
                [add("Oldest", 1, seed), add("Historic refill", 1, 4799)],
            )
            .unwrap();
            for _ in 0..1099 {
                blend.apply(Withdraw { volume_ml: 1 }).unwrap();
                blend.apply(add("Historic refill", 1, 4799)).unwrap();
            }
            blend.apply(Withdraw { volume_ml: 1 }).unwrap();
            blend.apply(add("Latest", 1, 4800)).unwrap();
            // 4799.5 bp ± 2^-1101: too close to distinguish with a float.
            let strength = blend.abv_bp().unwrap();
            assert!(strength.numerator_decimal().parse::<u128>().is_err());
            assert!(strength.denominator_decimal().parse::<u128>().is_err());
            let html = render("Blend", &blend, 1).unwrap();
            assert!(html.contains(&format!("<dt>Weighted ABV</dt><dd>{expected}</dd>")));
            assert!(html.contains(&format!(
                "Oldest</th><td>{}.{:02}%</td><td>&lt;0.01 mL</td>",
                seed / 100,
                seed % 100,
            )));
            assert!(
                render("Blend", &blend, 56)
                    .unwrap()
                    .contains("Latest</th><td>48.00%</td><td>1.00 mL</td>")
            );
        }

        let mut tiny = InfinityBottle::replay(2, [add("Trace", 1, 1)]).unwrap();
        for _ in 0..1100 {
            tiny.apply(add("Zero", 1, 0)).unwrap();
            tiny.apply(Withdraw { volume_ml: 1 }).unwrap();
        }
        assert!(
            render("Blend", &tiny, 1)
                .unwrap()
                .contains("<dt>Weighted ABV</dt><dd>&lt;0.01%</dd>")
        );
    }
}
