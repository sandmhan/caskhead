//! Output for a CSV import preview.

use std::fmt::Write as _;

use serde_json::{Map, Value, json};

use crate::application::{CsvPreview, CsvPreviewIssueKind};

/// Render counts and diagnostics without submitted values or a trailing newline.
/// An invalid field contains a schema field name, not the contents of the cell.
pub(super) fn render(report: &CsvPreview, json: bool) -> String {
    if json {
        let issues = report
            .issues
            .iter()
            .map(|issue| {
                let (kind, _, field) = describe(issue.kind);
                let mut diagnostic = json!({"record": issue.record, "kind": kind});
                if let Some(field) = field {
                    diagnostic["field"] = Value::from(field);
                }
                diagnostic
            })
            .collect();
        return Value::Object(Map::from_iter([
            ("data_records".into(), Value::from(report.data_records)),
            ("issues".into(), Value::Array(issues)),
        ]))
        .to_string();
    }

    let records = report.data_records;
    let issues = report.issues.len();
    let plural = |count| if count == 1 { "" } else { "s" };
    let mut output = format!(
        "CSV preview: {records} data record{}, {issues} issue{}",
        plural(records),
        plural(issues),
    );
    for issue in &report.issues {
        let (_, reason, field) = describe(issue.kind);
        // Writing these numbers and strings to a String cannot fail.
        let _ = write!(output, "\nRecord {}: {reason}", issue.record);
        if let Some(field) = field {
            let _ = write!(output, ": {field}");
        }
    }
    output
}

fn describe(kind: CsvPreviewIssueKind) -> (&'static str, &'static str, Option<&'static str>) {
    use CsvPreviewIssueKind::*;
    match kind {
        InvalidField(field) => ("invalid_field", "invalid field", Some(field)),
        RepeatedBottleId => ("repeated_bottle_id", "repeated bottle ID in CSV", None),
        ConflictingReleaseRows => (
            "conflicting_release_rows",
            "conflicting CSV rows for the same release",
            None,
        ),
        ExistingBottle => ("existing_bottle", "bottle ID already exists", None),
        RetiredRelease => ("retired_release", "release is retired", None),
        ChangedRelease => (
            "changed_release",
            "release details differ from the current collection",
            None,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::render;
    use crate::application::{CsvPreview, CsvPreviewIssue, CsvPreviewIssueKind::*};
    use serde_json::{Value, json};

    fn assert_compact_json(report: &CsvPreview, expected: Value) {
        let output = render(report, true);
        let parsed = serde_json::from_str::<Value>(&output).unwrap();
        assert_eq!(parsed, expected);
        assert_eq!(output, parsed.to_string());
    }

    #[test]
    fn empty_preview_renders_a_count_and_no_issues() {
        let report = CsvPreview {
            data_records: 0,
            issues: vec![],
        };
        assert_eq!(
            render(&report, false),
            "CSV preview: 0 data records, 0 issues"
        );
        assert_compact_json(&report, json!({"data_records": 0, "issues": []}));
    }

    #[test]
    fn every_reason_renders_with_its_supplied_logical_record_number() {
        let report = CsvPreview {
            data_records: 8,
            issues: [
                (2, InvalidField("abv_percent")),
                (4, RepeatedBottleId),
                (4, ConflictingReleaseRows),
                (6, ExistingBottle),
                (7, RetiredRelease),
                (9, ChangedRelease),
            ]
            .into_iter()
            .map(|(record, kind)| CsvPreviewIssue { record, kind })
            .collect(),
        };
        assert_eq!(
            render(&report, false).lines().collect::<Vec<_>>(),
            [
                "CSV preview: 8 data records, 6 issues",
                "Record 2: invalid field: abv_percent",
                "Record 4: repeated bottle ID in CSV",
                "Record 4: conflicting CSV rows for the same release",
                "Record 6: bottle ID already exists",
                "Record 7: release is retired",
                "Record 9: release details differ from the current collection",
            ]
        );
        assert_compact_json(
            &report,
            json!({
                "data_records": 8,
                "issues": [
                    {"record": 2, "kind": "invalid_field", "field": "abv_percent"},
                    {"record": 4, "kind": "repeated_bottle_id"},
                    {"record": 4, "kind": "conflicting_release_rows"},
                    {"record": 6, "kind": "existing_bottle"},
                    {"record": 7, "kind": "retired_release"},
                    {"record": 9, "kind": "changed_release"},
                ],
            }),
        );
    }

    #[test]
    fn human_preview_uses_singular_counts_for_one_record_and_one_issue() {
        let report = CsvPreview {
            data_records: 1,
            issues: vec![CsvPreviewIssue {
                record: 2,
                kind: InvalidField("name"),
            }],
        };
        assert_eq!(
            render(&report, false),
            "CSV preview: 1 data record, 1 issue\nRecord 2: invalid field: name"
        );
    }
}
