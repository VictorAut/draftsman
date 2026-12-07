//! The standard-input transport of the internal initialisation operation
//! (§8.4): two length-prefixed streams — the candidate glossary first, then
//! the governance content — each framed as a decimal-ASCII byte count, a
//! newline, then exactly that many bytes.
//!
//! The reader consumes exactly the declared byte counts and never requires
//! end-of-stream; trailing bytes after the second stream are detected by
//! one bounded, advisory read with a fixed budget, so a conforming adapter
//! (which closes standard input after the second stream) is never waited
//! on indefinitely. The 16 MiB per-stream cap applies to the declared
//! count; over-cap counts are classified immediately, without buffering.

use std::io::Read;
use std::sync::mpsc;
use std::time::Duration;

/// The 16 MiB per-stream cap (§8.4): a declared count above the cap is
/// malformed and reports the dedicated size finding.
pub const TRANSPORT_CAP: u64 = 16 * 1024 * 1024;

/// The decimal digit count of [`TRANSPORT_CAP`]; a count line whose
/// significant digit run is longer cannot name a value within the cap and
/// is classified immediately, without buffering.
const CAP_DIGITS: usize = 8;

/// The fixed governance-template marker token (§8.4, §6.7): stream 2 must
/// begin with these bytes, checked as a byte prefix of the stream as
/// received.
pub const GOVERNANCE_MARKER_PREFIX: &str = "<!-- draftsman:governance-template";

/// The two transport streams in their fixed order (§8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    /// Stream 1: the candidate glossary.
    Glossary,
    /// Stream 2: the governance content.
    Governance,
}

impl Stream {
    /// The stream's name as used in finding messages (§8.4: the size
    /// finding names which stream exceeded the cap).
    pub fn description(self) -> &'static str {
        match self {
            Stream::Glossary => "the candidate glossary",
            Stream::Governance => "the governance content",
        }
    }
}

/// A transport defect (§8.4): every variant is reported before any file is
/// written and exits as a validation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// End-of-stream before the count line's newline or before the
    /// declared byte count.
    PrematureEnd { stream: Stream },
    /// The count line is empty or contains something other than decimal
    /// ASCII digits (letters, signs, whitespace, carriage returns).
    CountLine { stream: Stream },
    /// The declared count exceeds the per-stream cap.
    SizeExceeded { stream: Stream },
    /// Data was immediately available after the second stream's declared
    /// bytes (the advisory trailing read).
    TrailingData,
}

/// Reads the two framed streams from `source` in their fixed order: the
/// candidate glossary first, then the governance content. Each frame's
/// content is read exactly to its declared count without requiring
/// end-of-stream; after the second stream one bounded, advisory read
/// checks for trailing bytes — data returned within `trailing_budget` is
/// a malformed frame, budget expiry or end-of-stream passes.
pub fn read_framed_pair(
    source: Box<dyn Read + Send>,
    trailing_budget: Duration,
) -> Result<(Vec<u8>, Vec<u8>), TransportError> {
    let mut source = source;
    let glossary = read_frame(source.as_mut(), Stream::Glossary)?;
    let governance = read_frame(source.as_mut(), Stream::Governance)?;
    check_trailing(source, trailing_budget)?;
    Ok((glossary, governance))
}

/// Reads one frame: the count line, then exactly the declared bytes.
fn read_frame(source: &mut dyn Read, stream: Stream) -> Result<Vec<u8>, TransportError> {
    let count = read_count_line(source, stream)?;
    // The declared count passed the cap check, so the allocation is
    // bounded by the cap and the conversion cannot truncate.
    let count = usize::try_from(count).expect("the declared count is within the cap");
    let mut content = vec![0u8; count];
    let mut filled = 0usize;
    while filled < count {
        let read = source
            .read(&mut content[filled..])
            .map_err(|_| TransportError::PrematureEnd { stream })?;
        if read == 0 {
            return Err(TransportError::PrematureEnd { stream });
        }
        filled += read;
    }
    Ok(content)
}

/// Reads the count line: a non-empty run of decimal ASCII digits
/// (`0`–`9`) terminated by exactly one `\n`. Leading zeros are digits and
/// therefore permitted; the numeric value is what matters. A significant
/// digit run longer than the cap's own digit count, or a value above the
/// cap, is classified immediately as size-exceeded — no unbounded
/// count-line buffer and no arithmetic overflow. An empty line is a
/// malformed frame (a zero-length stream is expressed as `0\n`).
fn read_count_line(source: &mut dyn Read, stream: Stream) -> Result<u64, TransportError> {
    let mut value: u64 = 0;
    let mut significant_digits: usize = 0;
    let mut saw_digit = false;
    let mut leading_zeros = true;
    loop {
        let mut byte = [0u8; 1];
        match source.read(&mut byte) {
            Ok(0) | Err(_) => return Err(TransportError::PrematureEnd { stream }),
            Ok(_) => {}
        }
        let byte = byte[0];
        if byte == b'\n' {
            if !saw_digit {
                return Err(TransportError::CountLine { stream });
            }
            return Ok(value);
        }
        if !byte.is_ascii_digit() {
            return Err(TransportError::CountLine { stream });
        }
        saw_digit = true;
        let digit = u64::from(byte - b'0');
        if digit != 0 {
            leading_zeros = false;
        }
        if leading_zeros {
            continue;
        }
        significant_digits += 1;
        if significant_digits > CAP_DIGITS {
            return Err(TransportError::SizeExceeded { stream });
        }
        value = value
            .checked_mul(10)
            .and_then(|value| value.checked_add(digit))
            .ok_or(TransportError::SizeExceeded { stream })?;
        if value >= TRANSPORT_CAP {
            return Err(TransportError::SizeExceeded { stream });
        }
    }
}

/// The one bounded, advisory trailing read (§8.4): the finished-with
/// source is moved to a helper thread that performs one 1-byte read and
/// reports the result over a channel; the engine waits at most
/// `trailing_budget`. Data within the budget is a malformed frame; budget
/// expiry (an open, silent source) or end-of-stream passes — a conforming
/// adapter closes standard input, so absence of data is the expected case,
/// and the core never requires end-of-stream. A thread still blocked at
/// budget expiry is abandoned and dies with the process, which performs no
/// further reads of the source.
fn check_trailing(source: Box<dyn Read + Send>, budget: Duration) -> Result<(), TransportError> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut source = source;
        let mut byte = [0u8; 1];
        // A read error is not data: the advisory check passes.
        let result = source.read(&mut byte).map(|read| read > 0);
        let _ = sender.send(result);
    });
    match receiver.recv_timeout(budget) {
        Ok(Ok(true)) => Err(TransportError::TrailingData),
        // End-of-stream, a read error, or budget expiry: pass.
        _ => Ok(()),
    }
}

/// A stream-2 content defect (§8.4): the marker check or, on the retention
/// path, the non-empty check failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream2Error {
    /// The stream does not begin with the governance-template marker.
    MarkerMissing,
    /// The retention path requires a non-empty stream.
    EmptyStream,
}

/// Checks stream 2's content (§8.4): on the replacement path the bytes
/// must begin with the fixed governance-template marker token, checked as
/// a byte prefix of the stream as received — no trimming, no BOM handling.
/// On the retention path the stream must merely be non-empty and is
/// written as the retained governance content.
pub fn check_stream2(bytes: &[u8], retention: bool) -> Result<(), Stream2Error> {
    if retention {
        if bytes.is_empty() {
            Err(Stream2Error::EmptyStream)
        } else {
            Ok(())
        }
    } else if bytes.starts_with(GOVERNANCE_MARKER_PREFIX.as_bytes()) {
        Ok(())
    } else {
        Err(Stream2Error::MarkerMissing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Write, pipe};

    const SHORT_GLOSSARY: &[u8] = b"## Term\n\n### Definition\n\nText.\n";
    const MARKED_GOVERNANCE: &[u8] = b"<!-- draftsman:governance-template v1 -->\n\nGovernance.\n";

    /// Frames one stream: decimal byte count, newline, the bytes.
    fn framed(bytes: &[u8]) -> Vec<u8> {
        let mut framed = format!("{}\n", bytes.len()).into_bytes();
        framed.extend_from_slice(bytes);
        framed
    }

    /// Writes the complete payload into a pipe and returns the reading
    /// end; `close` controls whether the writing end is dropped (closing
    /// standard input) or kept alive (an open, silent source).
    fn piped(payload: &[u8], close: bool) -> Box<dyn Read + Send> {
        let (reader, mut writer) = pipe().expect("pipe opens");
        writer.write_all(payload).expect("pipe write");
        if close {
            drop(writer);
        }
        Box::new(reader)
    }

    fn both_streams() -> Vec<u8> {
        let mut payload = framed(SHORT_GLOSSARY);
        payload.extend_from_slice(&framed(MARKED_GOVERNANCE));
        payload
    }

    fn read_pair(payload: &[u8], close: bool) -> Result<(Vec<u8>, Vec<u8>), TransportError> {
        read_framed_pair(piped(payload, close), Duration::from_millis(50))
    }

    #[test]
    fn happy_path_reads_both_streams_and_passes_the_trailing_check() {
        let (glossary, governance) = read_pair(&both_streams(), true).expect("read");
        assert_eq!(glossary, SHORT_GLOSSARY);
        assert_eq!(governance, MARKED_GOVERNANCE);
    }

    #[test]
    fn reads_exactly_the_declared_bytes_without_eof() {
        // The writing end stays open after the second stream: the core
        // never requires end-of-stream; the advisory read expires within
        // the budget and the operation proceeds.
        let (glossary, governance) = read_pair(&both_streams(), false).expect("read");
        assert_eq!(glossary, SHORT_GLOSSARY);
        assert_eq!(governance, MARKED_GOVERNANCE);
    }

    #[test]
    fn declared_counts_are_exact_per_stream() {
        // Extra pending bytes after the second stream are trailing data,
        // never absorbed into a stream's content: both stream contents
        // stay byte-exact.
        let mut payload = both_streams();
        payload.extend_from_slice(b"trailing");
        let error = read_pair(&payload, true).expect_err("trailing data");
        assert_eq!(error, TransportError::TrailingData);
    }

    #[test]
    fn premature_end_on_the_count_line_per_stream() {
        let governance_case = framed(SHORT_GLOSSARY);
        for (payload, stream) in [
            (b"".as_slice(), Stream::Glossary),
            (governance_case.as_slice(), Stream::Governance),
            (b"12".as_slice(), Stream::Glossary),
        ] {
            let error = read_pair(payload, true).expect_err("premature end");
            assert_eq!(error, TransportError::PrematureEnd { stream });
        }
    }

    #[test]
    fn premature_end_mid_content_per_stream() {
        // A count line promising more bytes than the stream carries.
        let governance_case = [framed(SHORT_GLOSSARY), b"100\nabc".to_vec()].concat();
        for (payload, stream) in [
            (b"100\nabc".as_slice(), Stream::Glossary),
            (governance_case.as_slice(), Stream::Governance),
        ] {
            let error = read_pair(payload, true).expect_err("premature end");
            assert_eq!(error, TransportError::PrematureEnd { stream });
        }
    }

    #[test]
    fn non_digit_count_lines_are_malformed() {
        let governance_case = [framed(SHORT_GLOSSARY), b"x\n".to_vec()].concat();
        for (payload, stream) in [
            (b"abc\n".as_slice(), Stream::Glossary),
            (b"-5\n".as_slice(), Stream::Glossary),
            (b"+5\n".as_slice(), Stream::Glossary),
            (b"1 2\n".as_slice(), Stream::Glossary),
            (b"12\r\n".as_slice(), Stream::Glossary),
            (b"\n".as_slice(), Stream::Glossary),
            (governance_case.as_slice(), Stream::Governance),
        ] {
            let error = read_pair(payload, true).expect_err("non-digit count line");
            assert_eq!(error, TransportError::CountLine { stream });
        }
    }

    #[test]
    fn leading_zeros_are_permitted() {
        // The count carries leading zeros; the value is what matters.
        let mut payload = format!("00000000{}\n", SHORT_GLOSSARY.len()).into_bytes();
        payload.extend_from_slice(SHORT_GLOSSARY);
        payload.extend_from_slice(&framed(MARKED_GOVERNANCE));
        let (glossary, _) = read_pair(&payload, true).expect("leading zeros accepted");
        assert_eq!(glossary, SHORT_GLOSSARY);
    }

    #[test]
    fn a_zero_length_stream_is_expressed_as_zero() {
        let mut payload = b"0\n".to_vec();
        payload.extend_from_slice(&framed(MARKED_GOVERNANCE));
        let (glossary, _) = read_pair(&payload, true).expect("zero-length stream");
        assert!(glossary.is_empty());
    }

    #[test]
    fn cap_boundary_values() {
        // 16_777_215 is within the cap: the count is accepted (the short
        // content then ends prematurely, proving the count passed the
        // size check). 16_777_216 is over the cap: size-exceeded.
        let under = read_pair(b"16777215\nshort", true).expect_err("under the cap");
        assert_eq!(
            under,
            TransportError::PrematureEnd {
                stream: Stream::Glossary
            }
        );
        let over = read_pair(b"16777216\n", true).expect_err("over the cap");
        assert_eq!(
            over,
            TransportError::SizeExceeded {
                stream: Stream::Glossary
            }
        );
    }

    #[test]
    fn oversize_count_lines_are_classified_without_buffering() {
        // Nine and twelve significant digits: classified immediately.
        for payload in [b"100000000\n".as_slice(), b"123456789012\n".as_slice()] {
            let error = read_pair(payload, true).expect_err("oversize count");
            assert_eq!(
                error,
                TransportError::SizeExceeded {
                    stream: Stream::Glossary
                }
            );
        }
        // Leading zeros do not make a small value oversize.
        let mut payload = b"0000000016777215\n".to_vec();
        payload.extend_from_slice(&framed(MARKED_GOVERNANCE));
        let error = read_pair(&payload, true).expect_err("under the cap");
        assert_eq!(
            error,
            TransportError::PrematureEnd {
                stream: Stream::Glossary
            }
        );
    }

    #[test]
    fn init_open_silent_stdin_does_not_hang() {
        // An open, silent source after the second stream: the operation
        // terminates within the advisory budget and proceeds (the
        // advisory check passes) — a conforming adapter that stays open is
        // never waited on indefinitely.
        let started = std::time::Instant::now();
        let (glossary, governance) = read_pair(&both_streams(), false).expect("read");
        let elapsed = started.elapsed();
        assert_eq!(glossary, SHORT_GLOSSARY);
        assert_eq!(governance, MARKED_GOVERNANCE);
        assert!(
            elapsed < Duration::from_secs(5),
            "the operation terminates within the budget: {elapsed:?}"
        );
    }

    #[test]
    fn trailing_data_is_detected_and_eof_passes() {
        let mut payload = both_streams();
        payload.extend_from_slice(b"x");
        let error = read_pair(&payload, true).expect_err("trailing data");
        assert_eq!(error, TransportError::TrailingData);
        // Exact payload then closed: the advisory read returns
        // end-of-stream and passes.
        read_pair(&both_streams(), true).expect("closed after the second stream");
    }

    #[test]
    fn stream_descriptions_name_the_streams() {
        assert_eq!(Stream::Glossary.description(), "the candidate glossary");
        assert_eq!(Stream::Governance.description(), "the governance content");
    }

    #[test]
    fn marker_prefix_is_checked_as_exact_bytes() {
        assert!(check_stream2(MARKED_GOVERNANCE, false).is_ok());
        // The marker must begin the stream: leading whitespace, a BOM and
        // near-miss tokens are rejected.
        assert!(check_stream2(b"  <!-- draftsman:governance-template", false).is_err());
        assert!(check_stream2(b"\xEF\xBB\xBF<!-- draftsman:governance-template", false).is_err());
        assert!(check_stream2(b"<!-- draftsman:governance-templeXt", false).is_err());
        assert!(check_stream2(b"x<!-- draftsman:governance-template", false).is_err());
        assert!(check_stream2(b"", false).is_err());
        // The marker in the middle of the stream is not a prefix.
        assert!(check_stream2(b"\n<!-- draftsman:governance-template", false).is_err());
    }

    #[test]
    fn retention_requires_merely_a_non_empty_stream() {
        assert!(check_stream2(b"any user-approved content", true).is_ok());
        assert!(check_stream2(b" ", true).is_ok());
        assert!(check_stream2(b"", true).is_err());
    }
}
