//! Success output for a committed CSV import.

use std::io::{self, Write};

/// Write and flush the result of an already committed import.
pub(super) fn write_success(
    out: &mut impl Write,
    inserted: usize,
    skipped: usize,
    json: bool,
) -> io::Result<()> {
    if json {
        writeln!(out, "{{\"inserted\":{inserted},\"skipped\":{skipped}}}")?;
    } else {
        writeln!(out, "CSV import: {inserted} inserted, {skipped} skipped")?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::write_success;
    use std::io::{self, Write};

    #[test]
    fn human_output_contains_counts_and_one_newline() {
        let mut output = Vec::new();
        write_success(&mut output, 1, 0, false).unwrap();
        assert_eq!(output, b"CSV import: 1 inserted, 0 skipped\n");
    }

    #[test]
    fn json_output_contains_numeric_counts_and_one_newline() {
        let mut output = Vec::new();
        write_success(&mut output, 0, usize::MAX, true).unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            format!("{{\"inserted\":0,\"skipped\":{}}}\n", usize::MAX)
        );
    }

    struct FailingWriter {
        fail_write: bool,
        flushed: bool,
    }

    impl Write for FailingWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.fail_write {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "write failed"))
            } else {
                Ok(buf.len())
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flushed = true;
            Err(io::Error::other("flush failed"))
        }
    }

    #[test]
    fn propagates_write_failure() {
        let mut output = FailingWriter {
            fail_write: true,
            flushed: false,
        };
        assert_eq!(
            write_success(&mut output, 1, 2, false).unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        assert!(!output.flushed);
    }

    #[test]
    fn flushes_and_propagates_flush_failure() {
        let mut output = FailingWriter {
            fail_write: false,
            flushed: false,
        };
        assert_eq!(
            write_success(&mut output, 1, 2, true)
                .unwrap_err()
                .to_string(),
            "flush failed"
        );
        assert!(output.flushed);
    }
}
