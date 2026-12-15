//! Private host output for a read-only flight draw.

use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use crate::{
    application::{
        flights::{FlightError, draw_flight},
        uuid,
    },
    domain::{BottleId, CollectionQuery},
    storage::open_current_read_only,
};

/// Draw and print private host assignments from an existing current collection.
/// The CLI validates arguments before calling this adapter. It never saves a
/// flight or updates the collection. Do not share either output format with participants.
pub async fn generate_flight(
    dir: &Path,
    query: CollectionQuery,
    count: usize,
    json: bool,
) -> ExitCode {
    let pool = match open_current_read_only(dir).await {
        Ok(pool) => pool,
        Err(error) => {
            return super::report_collection_open_error(
                &error,
                "flight draw requires an existing, valid current database",
            );
        }
    };
    let result = draw_flight(&pool, &query, count).await;
    pool.close().await;
    let flight = match result {
        Ok(flight) => flight,
        Err(error) => {
            let (code, message) = draw_diagnostic(error);
            return fail(code, message);
        }
    };
    if write_assignments(io::stdout().lock(), flight.assignments(), json).is_err() {
        return fail(
            ExitCode::FAILURE,
            "could not write private host assignments",
        );
    }
    ExitCode::SUCCESS
}

fn fail(code: ExitCode, message: &'static str) -> ExitCode {
    let _ = writeln!(io::stderr().lock(), "caskhead: {message}");
    code
}

fn draw_diagnostic(error: FlightError) -> (ExitCode, &'static str) {
    let usage = ExitCode::from(2);
    match error {
        FlightError::InvalidCount => (usage, "choose between 2 and 24 flight slots"),
        FlightError::InvalidFilter(_) => {
            (usage, "invalid flight filter; use tasting generate --help")
        }
        FlightError::NotEnough => (usage, "not enough eligible bottles for this flight"),
        FlightError::TooMany => (
            usage,
            "more than 10000 eligible bottles; narrow the flight filters",
        ),
        FlightError::Entropy => (ExitCode::FAILURE, "could not randomize the flight"),
        FlightError::Storage
        | FlightError::Missing
        | FlightError::Conflict
        | FlightError::InvalidSlot => (ExitCode::FAILURE, "could not read flight data"),
    }
}

fn write_assignments(mut out: impl Write, assignments: &[BottleId], json: bool) -> io::Result<()> {
    if json {
        // Project only the bounded pouring order, never the flight or its filters.
        #[derive(serde::Serialize)]
        struct Assignment {
            slot: usize,
            bottle_id: String,
        }
        #[derive(serde::Serialize)]
        struct Report {
            host_assignments: Vec<Assignment>,
        }
        let host_assignments = assignments
            .iter()
            .enumerate()
            .map(|(index, id)| Assignment {
                slot: index + 1,
                bottle_id: uuid(id.0),
            })
            .collect();
        serde_json::to_writer(&mut out, &Report { host_assignments })?;
        writeln!(out)?;
    } else {
        writeln!(out, "Private host assignments")?;
        for (index, id) in assignments.iter().enumerate() {
            writeln!(out, "{}: {}", index + 1, uuid(id.0))?;
        }
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use std::{
        io::{self, Write},
        process::ExitCode,
    };

    use super::{draw_diagnostic, write_assignments};
    use crate::{application::flights::FlightError, domain::BottleId};

    // Deliberately reverse UUID order. The first ID has alphabetic hex digits,
    // and the second has leading zeroes; neither may change case or width.
    const ASSIGNMENTS: [BottleId; 2] = [
        BottleId(0xabcdef12_34564789_8abcdef0_12345678_u128.to_be_bytes()),
        BottleId(0x00112233_44554677_8899aabb_ccddeeff_u128.to_be_bytes()),
    ];
    const JSON: &str = concat!(
        r#"{"host_assignments":[{"slot":1,"bottle_id":"abcdef12-3456-4789-8abc-def012345678"},"#,
        r#"{"slot":2,"bottle_id":"00112233-4455-4677-8899-aabbccddeeff"}]}"#,
        "\n"
    );
    const TEXT: &str = concat!(
        "Private host assignments\n",
        "1: abcdef12-3456-4789-8abc-def012345678\n",
        "2: 00112233-4455-4677-8899-aabbccddeeff\n"
    );

    #[test]
    fn json_contains_only_the_private_slot_to_bottle_mapping() {
        let mut out = Vec::new();
        write_assignments(&mut out, &ASSIGNMENTS, true).unwrap();
        assert_eq!(out, JSON.as_bytes());
    }

    #[test]
    fn text_marks_assignments_private_and_preserves_slot_order() {
        let mut out = Vec::new();
        write_assignments(&mut out, &ASSIGNMENTS, false).unwrap();
        assert_eq!(out, TEXT.as_bytes());
    }

    #[test]
    fn both_formats_propagate_write_and_flush_failures() {
        #[derive(Default)]
        struct FlushFails {
            bytes: Vec<u8>,
            flush_calls: usize,
        }

        impl Write for FlushFails {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.bytes.write(bytes)
            }

            fn flush(&mut self) -> io::Result<()> {
                self.flush_calls += 1;
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }

        for (json, expected) in [(true, JSON), (false, TEXT)] {
            let mut out = FlushFails::default();
            let error = write_assignments(&mut out, &ASSIGNMENTS, json).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
            assert_eq!(out.bytes, expected.as_bytes());
            assert_eq!(out.flush_calls, 1);

            let error = write_assignments(&mut [][..], &ASSIGNMENTS, json).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::WriteZero);
        }
    }

    #[test]
    fn draw_rejections_are_redacted_and_distinct_from_operational_failures() {
        for error in [
            FlightError::InvalidCount,
            FlightError::InvalidFilter("DO NOT ECHO"),
            FlightError::NotEnough,
            FlightError::TooMany,
        ] {
            let (code, diagnostic) = draw_diagnostic(error);
            assert_eq!(code, ExitCode::from(2));
            assert!(!diagnostic.contains("DO NOT ECHO"));
        }
        for error in [FlightError::Entropy, FlightError::Storage] {
            let (code, _) = draw_diagnostic(error);
            assert_eq!(code, ExitCode::FAILURE);
        }
    }
}
