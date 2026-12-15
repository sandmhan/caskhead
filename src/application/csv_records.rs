use std::borrow::Cow;

pub(crate) const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
const MAX_RECORD_BYTES: usize = 128 * 1024;
const MAX_DATA_RECORDS: usize = 10_000;

/// Read a strict UTF-8 CSV and return data rows in `columns` order. Only CSV
/// quoting is decoded; cell contents, including whitespace and line endings,
/// are otherwise untouched. Errors contain only a logical record number
/// (header = 1, also used for file-level errors) and a fixed reason.
pub(super) fn records(
    mut input: &[u8],
    columns: &[&str; 20],
) -> Result<Vec<[String; 20]>, (usize, &'static str)> {
    if input.len() > MAX_INPUT_BYTES {
        return Err((1, "input exceeds 64 MiB"));
    }
    if input.is_empty() {
        return Err((1, "missing header"));
    }
    let header = record(&mut input).map_err(|reason| (1, reason))?;
    let mut order = [0; 20];
    let mut seen = [false; 20];
    for (index, field) in header.into_iter().enumerate() {
        let name = decoded(field);
        let Some(slot) = columns.iter().position(|&column| column == name) else {
            return Err((1, "invalid header"));
        };
        if seen[slot] {
            return Err((1, "invalid header"));
        }
        seen[slot] = true;
        order[slot] = index;
    }

    let mut rows = Vec::new();
    while !input.is_empty() {
        let number = rows.len() + 2;
        if rows.len() == MAX_DATA_RECORDS {
            return Err((number, "too many data records"));
        }
        let fields = record(&mut input).map_err(|reason| (number, reason))?;
        rows.push(std::array::from_fn(|slot| {
            decoded(fields[order[slot]]).into_owned()
        }));
    }
    Ok(rows)
}

#[derive(Clone, Copy)]
enum State {
    Start,
    Unquoted,
    Quoted,
    AfterQuote,
}

// Keep only borrowed fields until the entire record passes the encoded byte,
// field count, syntax, and encoding checks. A record's separator is not payload.
fn record<'a>(input: &mut &'a [u8]) -> Result<[&'a str; 20], &'static str> {
    let bytes = *input;
    let mut fields = [""; 20];
    let mut count = 0;
    let mut start = 0;
    let mut state = State::Start;
    let mut end = bytes.len();
    let mut next = end;
    // Probe only disjoint blocks to keep dense syntax linear. At most one
    // block per record looks ahead past its separator. Leave the byte at the
    // limit to the state machine: only a record separator may start there.
    const SCAN_BYTES: usize = 128;
    let scan = &bytes[..bytes.len().min(MAX_RECORD_BYTES + 1)];
    'blocks: for (block_index, block) in scan.chunks(SCAN_BYTES).enumerate() {
        let base = block_index * SCAN_BYTES;
        if block.len() == SCAN_BYTES
            && base + SCAN_BYTES <= MAX_RECORD_BYTES
            && ordinary(state, block)
        {
            if matches!(state, State::Start) {
                state = State::Unquoted;
            }
            continue;
        }
        for (offset, &byte) in block.iter().enumerate() {
            let index = base + offset;
            if !matches!(state, State::Quoted) && matches!(byte, b'\r' | b'\n') {
                end = index;
                next = if byte == b'\n' {
                    index + 1
                } else if bytes.get(index + 1) == Some(&b'\n') {
                    index + 2
                } else {
                    return Err("bare carriage return");
                };
                break 'blocks;
            }
            if index == MAX_RECORD_BYTES {
                return Err("record exceeds 128 KiB");
            }
            state = match (state, byte) {
                (_, 0) => return Err("NUL byte in CSV"),
                (State::Quoted, b'"') => State::AfterQuote,
                (State::Quoted, _) | (State::Start | State::AfterQuote, b'"') => State::Quoted,
                (_, b',') => {
                    if count == fields.len() - 1 {
                        return Err("too many fields");
                    }
                    fields[count] = utf8(&bytes[start..index])?;
                    count += 1;
                    start = index + 1;
                    State::Start
                }
                (State::Unquoted, b'"') => return Err("quote in unquoted field"),
                (State::AfterQuote, _) => return Err("text after closing quote"),
                (State::Start | State::Unquoted, _) => State::Unquoted,
            };
        }
    }
    if matches!(state, State::Quoted) {
        return Err("unterminated quoted field");
    }
    if end == 0 {
        return Err("blank record");
    }
    if count != fields.len() - 1 {
        return Err("expected 20 fields");
    }
    fields[count] = utf8(&bytes[start..end])?;
    *input = &bytes[next..];
    Ok(fields)
}

fn ordinary(state: State, block: &[u8]) -> bool {
    // Only check bytes that change syntax here. UTF-8 is still checked at the
    // field boundary, in the same order as the scalar path.
    match state {
        State::AfterQuote => false,
        State::Quoted => !block.contains(&b'"') && !block.contains(&0),
        State::Start | State::Unquoted => {
            !block.contains(&b',')
                && !block.contains(&b'\n')
                && !block.contains(&b'\r')
                && !block.contains(&b'"')
                && !block.contains(&0)
        }
    }
}

fn utf8(bytes: &[u8]) -> Result<&str, &'static str> {
    std::str::from_utf8(bytes).map_err(|_| "invalid UTF-8")
}

fn decoded(field: &str) -> Cow<'_, str> {
    match field
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
    {
        Some(inner) if inner.contains('"') => Cow::Owned(inner.replace("\"\"", "\"")),
        Some(inner) => Cow::Borrowed(inner),
        None => Cow::Borrowed(field),
    }
}

#[cfg(test)]
mod tests {
    use super::{super::csv_columns::COLUMNS, MAX_RECORD_BYTES, record, records};

    fn with_header(data: &str) -> String {
        format!("{}\r\n{data}", COLUMNS.join(","))
    }

    #[test]
    fn reordered_header_preserves_raw_cells_and_logical_rows() {
        let mut reversed = COLUMNS;
        reversed.reverse();
        let header = format!("\"{}\"", reversed.join("\",\""));
        let mut row = std::array::from_fn(|i| COLUMNS[i].to_string());
        row[0].clear();
        row[2] = "  Aged\tRye  ".into();
        row[3] = "\"Bottlé, No. \"\"2\"\"\"".into();
        row[18] = "\"[\"\"peat\"\",\"\"oak\"\"]\"".into();
        row[19] = "\" =raw\r\n second\n third\r end \"".into();
        let data = row.iter().rev().cloned().collect::<Vec<_>>().join(",");
        let empty = ",".repeat(19);
        let input = format!("{header}\r\n{data}\n{empty}");

        row[3] = "Bottlé, No. \"2\"".into();
        row[18] = "[\"peat\",\"oak\"]".into();
        row[19] = " =raw\r\n second\n third\r end ".into();
        let parsed = records(input.as_bytes(), &COLUMNS).unwrap();
        assert_eq!(parsed, vec![row, std::array::from_fn(|_| String::new())]);
    }

    #[test]
    fn optional_final_terminator_does_not_create_a_phantom_record() {
        for end in ["", "\n", "\r\n"] {
            let input = format!("{}{end}", COLUMNS.join(","));
            assert_eq!(records(input.as_bytes(), &COLUMNS), Ok(Vec::new()));
            let input = with_header(&format!("{}{end}", ",".repeat(19)));
            assert_eq!(records(input.as_bytes(), &COLUMNS).unwrap().len(), 1);
        }
    }

    #[test]
    fn syntax_errors_report_logical_record_not_physical_line_or_cell_text() {
        let good = format!("\"private\r\nnotes\nmore\"{}\r\n", ",".repeat(19));
        for (bad, reason) in [
            ("do\"not-disclose", "quote in unquoted field"),
            (" \"private\"", "quote in unquoted field"),
            ("\"private\"text", "text after closing quote"),
            ("\"private\" ", "text after closing quote"),
            ("\"private\"\"", "unterminated quoted field"),
            ("\"private\r\n", "unterminated quoted field"),
            ("plain\rprivate", "bare carriage return"),
            ("plain\r", "bare carriage return"),
        ] {
            let input = with_header(&format!("{good}{bad}"));
            assert_eq!(records(input.as_bytes(), &COLUMNS), Err((3, reason)));
        }
    }

    #[test]
    fn rejects_invalid_utf8_and_nul_in_header_and_data() {
        for (byte, reason) in [(0xff, "invalid UTF-8"), (0, "NUL byte in CSV")] {
            let mut header = COLUMNS.join(",").into_bytes();
            header[0] = byte;
            assert_eq!(records(&header, &COLUMNS), Err((1, reason)));

            let mut input = with_header("\"private\n").into_bytes();
            input.push(byte);
            input.push(b'"');
            input.extend([b','; 19]);
            assert_eq!(records(&input, &COLUMNS), Err((2, reason)));
        }
    }

    #[test]
    fn requires_exact_unique_header_names() {
        for name in [
            "location",
            "Notes",
            " notes",
            "unknown",
            "",
            "\u{feff}notes",
        ] {
            let mut header = COLUMNS;
            header[19] = name;
            assert_eq!(
                records(header.join(",").as_bytes(), &COLUMNS),
                Err((1, "invalid header"))
            );
        }
        assert_eq!(records(b"", &COLUMNS), Err((1, "missing header")));
    }

    #[test]
    fn requires_exact_field_count_and_no_blank_records() {
        let header = COLUMNS.join(",");
        let row = ",".repeat(19);
        for (input, number, reason) in [
            (COLUMNS[..19].join(","), 1, "expected 20 fields"),
            (format!("{header},"), 1, "too many fields"),
            (with_header(&",".repeat(18)), 2, "expected 20 fields"),
            (with_header(&",".repeat(131_073)), 2, "too many fields"),
            (format!("\r\n{header}"), 1, "blank record"),
            (with_header(&format!("\n{row}")), 2, "blank record"),
            (with_header(&format!("{row}\r\n\r\n")), 3, "blank record"),
        ] {
            assert_eq!(records(input.as_bytes(), &COLUMNS), Err((number, reason)));
        }
    }

    #[test]
    fn stops_before_parsing_data_record_10_001() {
        let mut input = with_header(&format!("{}\n", ",".repeat(19)).repeat(10_000));
        assert_eq!(records(input.as_bytes(), &COLUMNS).unwrap().len(), 10_000);
        input.push('"'); // Even malformed excess data is rejected by the row limit first.
        assert_eq!(
            records(input.as_bytes(), &COLUMNS),
            Err((10_002, "too many data records"))
        );
    }

    #[test]
    fn encoded_record_limit_counts_quotes_commas_and_embedded_line_endings() {
        const LIMIT: usize = 128 * 1024;
        let escaped = "\"\"".repeat((LIMIT - 24) / 2);
        let row = format!("\"\r\n{escaped}X\"{}", ",".repeat(19));
        assert_eq!(row.len(), LIMIT);
        for end in ["", "\n", "\r\n"] {
            let input = with_header(&format!("{row}{end}"));
            let parsed = records(input.as_bytes(), &COLUMNS).unwrap();
            assert_eq!(
                parsed[0][0],
                format!("\r\n{}X", "\"".repeat(escaped.len() / 2))
            );
        }
        let input = with_header(&format!("{row}x\r\n"));
        assert_eq!(
            records(input.as_bytes(), &COLUMNS),
            Err((2, "record exceeds 128 KiB"))
        );
        assert_eq!(
            records("é".repeat(LIMIT / 2 + 1).as_bytes(), &COLUMNS),
            Err((1, "record exceeds 128 KiB"))
        );
    }

    #[test]
    fn long_fields_preserve_encoded_bytes_and_next_record() {
        let next = ",".repeat(19);
        // Vary the placement of UTF-8 and syntax bytes around a long-run boundary.
        for len in 16_380..=16_388 {
            let plain = format!(" \t{}é ", "p".repeat(len));
            let quoted = format!(
                "\"{},\r\n\"\"é\"\"\n\r{}\"",
                "q".repeat(len),
                "q".repeat(len)
            );
            let data = format!("{plain},{quoted}{}\r\n{next}", ",".repeat(18));
            let mut input = data.as_bytes();
            let fields = record(&mut input).unwrap();
            assert_eq!(fields[..2], [plain.as_str(), quoted.as_str()]);
            assert_eq!(fields[2..], [""; 18]);
            assert_eq!(input, next.as_bytes());
            assert_eq!(record(&mut input), Ok([""; 20]));
            assert!(input.is_empty());
        }
    }

    #[test]
    fn long_runs_preserve_syntax_before_deferred_utf8_checks() {
        let mut row = vec![b'x'; 16 * 1024];
        row[16 * 1024 - 1] = 0xff;
        for (suffix, reason) in [
            (&b"\0,"[..], "NUL byte in CSV"),
            (b"\"\n", "quote in unquoted field"),
            (b",\0", "invalid UTF-8"),
            (b"\rX", "bare carriage return"),
            (b"\n", "expected 20 fields"),
        ] {
            let input = [row.as_slice(), suffix].concat();
            assert_eq!(record(&mut input.as_slice()), Err(reason));
        }
        for len in 16_380..=16_388 {
            let quoted = format!("\"{}\"{}", "q".repeat(len), "x".repeat(16 * 1024));
            assert_eq!(
                record(&mut quoted.as_bytes()),
                Err("text after closing quote")
            );
            let quoted = format!("\"{}\0{}\"", "q".repeat(len), "q".repeat(16 * 1024));
            assert_eq!(record(&mut quoted.as_bytes()), Err("NUL byte in CSV"));
        }
    }

    #[test]
    fn long_plain_record_checks_separator_before_limit_and_limit_before_syntax() {
        let mut row = vec![b','; 19];
        row.resize(MAX_RECORD_BYTES, b'x');
        for end in [&b""[..], b"\n", b"\r\n"] {
            let input = [row.as_slice(), end].concat();
            assert_eq!(
                record(&mut input.as_slice()).unwrap()[19].as_bytes(),
                &row[19..]
            );
        }
        for (suffix, reason) in [
            (&b"\rX"[..], "bare carriage return"),
            (b"\0", "record exceeds 128 KiB"),
            (b"\"", "record exceeds 128 KiB"),
            (b",", "record exceeds 128 KiB"),
        ] {
            let input = [row.as_slice(), suffix].concat();
            assert_eq!(record(&mut input.as_slice()), Err(reason));
        }
        row[19] = b'"';
        row.push(b'\n');
        assert_eq!(record(&mut row.as_slice()), Err("record exceeds 128 KiB"));
    }

    #[test]
    fn input_over_64_mib_is_rejected_before_examining_bytes() {
        const LIMIT: usize = 64 * 1024 * 1024;
        let input = vec![0; LIMIT + 1];
        assert_eq!(records(&input, &COLUMNS), Err((1, "input exceeds 64 MiB")));
        assert_eq!(
            records(&input[..LIMIT], &COLUMNS),
            Err((1, "NUL byte in CSV"))
        );
    }
}
