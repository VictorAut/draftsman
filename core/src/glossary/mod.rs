//! The glossary engine (architecture Appendix A): a pure, deterministic
//! parser and validation library for the canonical glossary format.
//!
//! The library takes raw file bytes and returns a parsed document plus
//! findings; it contains no CLI types. The `validate` command wiring converts
//! its findings into the Appendix B envelope.

pub mod compare;
pub mod findings;
mod identity;
mod items;
mod model;
mod parser;
mod rules;
mod source;
pub mod unicode15;

pub use findings::{GLOSSARY_PATH, Location};
pub use model::Vocabulary;

pub use compare::{IdentityChange, TermDelta, compare_term_multisets, entry_heading_lines};
pub use findings::{GlossaryFinding, GlossarySeverity, codes};
pub use identity::{IdentityKey, identity_key};
pub use items::{DeprecatedDeclaration, Extracted, extract};
pub use model::{
    Entry, GlossaryDocument, ListItem, ParseOutcome, ProseLine, Section, SectionKind, TermPosition,
    TermRole,
};

/// Parses the glossary source bytes into a document and structural findings
/// (Appendix A). `None` only when the source is not valid UTF-8, in which case
/// no document is produced and validation stops.
pub fn parse_glossary(source: &[u8]) -> ParseOutcome {
    let (lines, encoding_finding) = source::decode(source);
    let mut findings = Vec::new();
    if let Some(finding) = encoding_finding {
        findings.push(finding);
        return ParseOutcome {
            document: None,
            findings,
        };
    }
    let document = parser::parse(&lines, &mut findings);
    ParseOutcome {
        document: Some(document),
        findings,
    }
}

/// Runs the full glossary validation: parsing plus every content and
/// collision rule (Appendix A.4). Returns the parsed document (for callers
/// that need it) and all findings.
pub fn validate_glossary(source: &[u8]) -> (Option<GlossaryDocument>, Vec<GlossaryFinding>) {
    let outcome = parse_glossary(source);
    let Some(document) = outcome.document else {
        return (None, outcome.findings);
    };
    let rule_findings = rules::validate(&document);
    let mut findings = outcome.findings;
    findings.extend(rule_findings);
    (Some(document), findings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glossary::codes;
    use crate::glossary::findings::GlossarySeverity;

    #[test]
    fn the_a7_example_parses_and_validates_with_no_findings() {
        // The A.7 example is a fragment of a larger glossary: its
        // `[[Service Mesh]]` reference resolves against the entry the
        // fragment sits alongside. With that context the example parses
        // and validates with no findings (requirement AC 2).
        let source = format!("{A7_EXAMPLE}\n{SERVICE_MESH_ENTRY}");
        let (document, findings) = validate_glossary(source.as_bytes());
        assert!(findings.is_empty(), "unexpected findings: {findings:?}");
        let document = document.expect("valid UTF-8 parses");
        assert_eq!(document.entries.len(), 2);
        let entry = &document.entries[0];
        assert_eq!(entry.canonical_raw, "API Gateway");
        let names: Vec<&str> = entry.sections.iter().map(|s| s.name_raw.as_str()).collect();
        assert_eq!(
            names,
            ["Definition", "Aliases", "Deprecated", "Related"],
            "four sections in document order"
        );
    }

    /// The exact Appendix A.7 example.
    const A7_EXAMPLE: &str = "\
## API Gateway

### Definition

The service that fronts internal HTTP APIs.

### Aliases

- Gateway

### Deprecated

- API Front Door → API Gateway

### Related

- [[Service Mesh]] provides the routing policies.
";

    /// The entry the A.7 fragment's reference points at.
    const SERVICE_MESH_ENTRY: &str = "\
## Service Mesh

### Definition

The mesh that governs service-to-service traffic.
";

    #[test]
    fn invalid_utf8_stops_validation_with_one_encoding_error() {
        let (document, findings) = validate_glossary(&[0x23, 0x23, 0xFF, 0xFE]);
        assert!(document.is_none());
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code, codes::INVALID_ENCODING);
        assert_eq!(findings[0].severity, GlossarySeverity::Error);
    }
}
