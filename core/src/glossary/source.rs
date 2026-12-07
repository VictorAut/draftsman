//! Source handling (architecture A.1 encoding rules): bytes to
//! lines with UTF-8 validation, BOM stripping and terminator normalisation.

use super::findings::{GlossaryFinding, GlossarySeverity, Location, codes};

/// A decoded source line with its 1-based number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLine {
    pub number: u32,
    pub text: String,
}

/// Decodes raw bytes into lines (A.1). Invalid UTF-8 yields one
/// `glossary`-domain `INVALID_ENCODING` error and no lines: nothing further
/// is parseable, so validation stops.
pub fn decode(source: &[u8]) -> (Vec<SourceLine>, Option<GlossaryFinding>) {
    let Ok(text) = std::str::from_utf8(source) else {
        return (
            Vec::new(),
            Some(GlossaryFinding::new(
                GlossarySeverity::Error,
                codes::INVALID_ENCODING,
                "the glossary file is not valid UTF-8",
                Location::at(1),
            )),
        );
    };
    // A leading UTF-8 BOM (U+FEFF) is stripped before parsing.
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    // CR, LF and CRLF are all line terminators; normalise to LF. A lone CR
    // is a terminator, so CR must be replaced before LF splitting would
    // merge CRLF pairs incorrectly.
    let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
    if normalised.is_empty() {
        return (Vec::new(), None);
    }
    let mut lines = Vec::new();
    let total = normalised.split('\n').count();
    for (index, text) in normalised.split('\n').enumerate() {
        let is_last = index == total - 1;
        // A trailing final newline does not create an extra empty line, but
        // content after the final terminator is a line.
        if is_last && text.is_empty() {
            break;
        }
        lines.push(SourceLine {
            number: (index + 1) as u32,
            text: text.to_string(),
        });
    }
    (lines, None)
}

/// Trims leading and trailing whitespace, where whitespace is any character
/// with the Unicode `White_Space` property (not `char::is_whitespace`,
/// whose tables follow the Rust toolchain version).
pub fn trim_white_space(text: &str) -> String {
    text.trim_matches(super::unicode15::is_unicode_white_space)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines_of(source: &[u8]) -> Vec<String> {
        let (lines, finding) = decode(source);
        assert!(finding.is_none(), "unexpected finding: {finding:?}");
        lines.into_iter().map(|l| l.text).collect()
    }

    #[test]
    fn a_utf8_bom_is_stripped() {
        let lines = lines_of("\u{FEFF}## Term\n".as_bytes());
        assert_eq!(lines, ["## Term"]);
    }

    #[test]
    fn lf_crlf_and_cr_are_all_terminators() {
        let lines = lines_of(b"a\nb\r\nc\rd");
        assert_eq!(lines, ["a", "b", "c", "d"]);
    }

    #[test]
    fn line_numbers_are_one_based_across_mixed_terminators() {
        let (lines, _) = decode("one\r\ntwo\nthree\r".as_bytes());
        let numbers: Vec<u32> = lines.iter().map(|l| l.number).collect();
        assert_eq!(numbers, [1, 2, 3]);
    }

    #[test]
    fn a_trailing_final_newline_does_not_create_an_extra_empty_line() {
        let lines = lines_of(b"a\nb\n");
        assert_eq!(lines, ["a", "b"]);
    }

    #[test]
    fn content_after_the_final_terminator_is_a_line() {
        let lines = lines_of(b"a\nb");
        assert_eq!(lines, ["a", "b"]);
    }

    #[test]
    fn an_empty_source_yields_no_lines() {
        assert!(lines_of(b"").is_empty());
    }

    #[test]
    fn invalid_utf8_is_one_glossary_error_and_no_lines() {
        let (lines, finding) = decode(&[0x23, 0xC3, 0x28]);
        assert!(lines.is_empty());
        let finding = finding.expect("an encoding error");
        assert_eq!(finding.code, codes::INVALID_ENCODING);
        assert_eq!(finding.severity, GlossarySeverity::Error);
        assert_eq!(finding.location, Location::at(1));
        assert_eq!(finding.location_text(), ".draftsman/glossary.md:1");
    }

    #[test]
    fn trim_uses_the_white_space_property() {
        assert_eq!(trim_white_space("\u{00A0}API\u{3000}"), "API");
        assert_eq!(trim_white_space("API"), "API");
        assert_eq!(trim_white_space("  "), "");
        // ZWSP is not whitespace and survives.
        assert_eq!(trim_white_space("\u{200B}X"), "\u{200B}X");
    }
}
