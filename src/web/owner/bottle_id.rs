//! Display-only bottle references for one rendered group of results.
use std::collections::HashMap;

const SUFFIX_DIGITS: usize = 6;

fn tail(hex: &str) -> &str {
    &hex[32 - SUFFIX_DIGITS..]
}

pub(super) struct BottleIds(HashMap<[u8; 16], String>);

impl BottleIds {
    pub(super) fn new(ids: impl IntoIterator<Item = [u8; 16]>) -> Self {
        let mut ids: Vec<_> = ids
            .into_iter()
            .map(|id| (id, format!("{:032x}", u128::from_be_bytes(id))))
            .collect();
        // Sorting by reversed hex puts all matching suffixes next to each other;
        // only the two neighbors can require us to show more digits.
        ids.sort_unstable_by(|(_, a), (_, b)| a.bytes().rev().cmp(b.bytes().rev()));
        ids.dedup_by_key(|(id, _)| *id);
        let mut widths = vec![SUFFIX_DIGITS; ids.len()];
        for (i, pair) in ids.windows(2).enumerate() {
            let width = 1 + pair[0]
                .1
                .bytes()
                .rev()
                .zip(pair[1].1.bytes().rev())
                .take_while(|(a, b)| a == b)
                .count();
            widths[i] = widths[i].max(width);
            widths[i + 1] = widths[i + 1].max(width);
        }
        let mut labels = HashMap::with_capacity(ids.len());
        let mut widths = widths.into_iter();
        for group in ids.chunk_by(|(_, a), (_, b)| tail(a) == tail(b)) {
            for ((id, full), width) in group.iter().zip(widths.by_ref()) {
                // For a long shared ending, try a short distinguishing prefix
                // plus the usual suffix rather than exposing nearly every digit.
                let prefix = (width > SUFFIX_DIGITS + 1).then(|| {
                    1 + group
                        .iter()
                        .filter(|(other, _)| other != id)
                        .map(|(_, other)| {
                            full.bytes()
                                .zip(other.bytes())
                                .take_while(|(a, b)| a == b)
                                .count()
                        })
                        .max()
                        .unwrap_or(0)
                });
                let short = match prefix {
                    Some(n) if n + SUFFIX_DIGITS < width => {
                        format!("{}…{}", &full[..n], tail(full))
                    }
                    _ if width == full.len() => full.clone(),
                    _ => format!("…{}", &full[full.len() - width..]),
                };
                labels.insert(*id, short);
            }
        }
        Self(labels)
    }

    pub(super) fn disclosure(&self, id: [u8; 16], index: Option<usize>) -> String {
        let full = format!("{:032x}", u128::from_be_bytes(id));
        let summary_id = index.map_or_else(String::new, |i| format!(r#" id="bottle-ref-{i}""#));
        let short = self.0.get(&id).unwrap_or(&full);
        // The full paragraph also supplies the exact identity to existing card reviews.
        // Keep other disclosure text out of their paragraph-based summaries.
        format!(
            r#"<details class="bottle-id-reference"><summary{summary_id}>Bottle ID: {short}</summary><p class="bottle-id">Bottle ID: {full}</p><button type="button" hidden data-copy-bottle-id="{full}" aria-label="Copy full Bottle ID {short}">Copy full Bottle ID</button><div role="status" data-bottle-id-status></div></details>"#,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::BottleIds;

    #[test]
    fn suffixes_expand_only_for_distinct_ids_with_matching_endings() {
        let ids = [0xc9_u128, 0xca, 0x10000c9].map(u128::to_be_bytes);
        let scope = BottleIds::new([ids[2], ids[0], ids[1], ids[1]]);
        assert_eq!(scope.0[&ids[0]], "…00000c9");
        assert_eq!(scope.0[&ids[1]], "…0000ca");
        assert_eq!(scope.0[&ids[2]], "…10000c9");
        assert_eq!(
            BottleIds::new(ids[..2].iter().copied()).0[&ids[0]],
            "…0000c9"
        );
    }

    #[test]
    fn ids_differing_in_only_the_first_digit_remain_distinguishable() {
        let a = 0xc9_u128.to_be_bytes();
        let b = ((1 << 124) + 0xc9_u128).to_be_bytes();
        let scope = BottleIds::new([a, b]);
        assert_eq!(scope.0[&a], "0…0000c9");
        assert_eq!(scope.0[&b], "1…0000c9");
    }

    #[test]
    fn disclosure_starts_closed_and_keeps_copy_value_and_readback_exact() {
        let id = 0xc9_u128.to_be_bytes();
        let html = BottleIds::new([id]).disclosure(id, Some(0));
        assert!(html.starts_with(r#"<details class="bottle-id-reference"><summary id="bottle-ref-0">Bottle ID: …0000c9</summary>"#));
        assert!(
            html.contains(
                r#"<p class="bottle-id">Bottle ID: 000000000000000000000000000000c9</p>"#
            )
        );
        assert!(html.contains(
            r#"<button type="button" hidden data-copy-bottle-id="000000000000000000000000000000c9""#
        ));
        assert!(html.contains(r#"role="status" data-bottle-id-status"#));
    }
}
