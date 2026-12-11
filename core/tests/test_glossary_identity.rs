//! Identity pipeline (spec §4, todos 1.4–1.5): whitespace folding, NFC →
//! trim → collapse ordering, ASCII case-insensitive comparison through the
//! public behaviour.

use draftsman_core::glossary::findings::GlossarySeverity;
use draftsman_core::glossary::{codes, validate_glossary};

fn validate(source: &str) -> Vec<(GlossarySeverity, &'static str, u32)> {
    let (_, findings) = validate_glossary(source.as_bytes());
    findings
        .iter()
        .map(|f| (f.severity, f.code, f.location.line))
        .collect()
}

fn entry(name: &str) -> String {
    format!("## {name}\n\n### Definition\n\nThe {name} definition.\n")
}

#[test]
fn white_space_trimming_covers_unicode_whitespace() {
    // NBSP (U+00A0) and the ideographic space (U+3000) are whitespace, so
    // a padded term is the same term.
    let source = format!("{}\n{}", entry("\u{00A0}Term\u{3000}"), entry("Term"),);
    let findings = validate(&source);
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.1 == codes::DUPLICATE_CANONICAL)
            .count(),
        1,
        "Unicode whitespace trimming makes the padded term identical"
    );
}

#[test]
fn zwsp_is_not_whitespace_and_is_preserved_in_identity() {
    // U+200B (ZWSP) is not whitespace: `T\u{200B}erm` is a distinct term.
    let source = format!("{}\n{}", entry("T\u{200B}erm"), entry("Term"));
    let findings = validate(&source);
    assert!(
        findings.iter().all(|f| f.1 != codes::DUPLICATE_CANONICAL),
        "ZWSP is not trimmed or collapsed"
    );
    assert!(
        findings.iter().all(|f| f.1 != codes::CASE_VARIANT_TERMS),
        "the folded keys differ too"
    );
}

#[test]
fn internal_whitespace_runs_collapse_to_one_space() {
    let source = format!("{}\n{}", entry("Foo  Bar"), entry("Foo Bar"));
    let findings = validate(&source);
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.1 == codes::DUPLICATE_CANONICAL)
            .count(),
        1
    );
}

#[test]
fn nfc_composition_applies_before_comparison() {
    let source = format!("{}\n{}", entry("e\u{0301}clair"), entry("\u{00E9}clair"));
    let findings = validate(&source);
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.1 == codes::DUPLICATE_CANONICAL)
            .count(),
        1
    );
}

#[test]
fn nfc_applies_to_non_ascii_terms_before_comparison() {
    // The decomposed and composed forms of `É` are one term after NFC;
    // normalisation is unchanged by the ASCII-only case folding.
    let source = format!("{}\n{}", entry("E\u{0301}clair"), entry("\u{00C9}clair"));
    let findings = validate(&source);
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.1 == codes::DUPLICATE_CANONICAL)
            .count(),
        1
    );
}

#[test]
fn comparison_is_case_sensitive_but_reports_case_variants() {
    let source = format!("{}\n{}", entry("API"), entry("api"));
    let findings = validate(&source);
    assert!(
        findings.iter().all(|f| f.1 != codes::DUPLICATE_CANONICAL),
        "`API` and `api` are distinct terms"
    );
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.1 == codes::CASE_VARIANT_TERMS)
            .count(),
        1,
        "one informational finding per folded-key group"
    );
}

#[test]
fn non_ascii_case_folding_is_a_documented_limitation() {
    // Case folding is ASCII-only: `Éclair` and `éclair` are two distinct
    // terms, not one term and not a case-variant pair.
    let source = format!("{}\n{}", entry("\u{00C9}clair"), entry("\u{00E9}clair"));
    let findings = validate(&source);
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.1 == codes::DUPLICATE_CANONICAL)
            .count(),
        0,
        "non-ASCII case variants are distinct terms"
    );
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.1 == codes::CASE_VARIANT_TERMS)
            .count(),
        0,
        "non-ASCII case variants do not fold together"
    );
}
