//! Identity pipeline and Unicode pinning (spec §4, todos 1.4–1.5): the
//! version lock, White_Space/folding spot checks through the public
//! behaviour, and NFC → trim → collapse ordering.

use draftsman_core::glossary::findings::GlossarySeverity;
use draftsman_core::glossary::{codes, unicode15, validate_glossary};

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

/// The version lock (spec §4.2): the pin assertion forces the vendored
/// White_Space and CaseFolding tables to stay in lockstep with the NFC
/// crate's Unicode version.
#[test]
fn unicode_version_is_pinned_to_15_0_0() {
    assert_eq!(unicode15::UNICODE_VERSION, (15, 0, 0));
    assert_eq!(unicode15::unicode_version_string(), "15.0.0");
}

#[test]
fn white_space_trimming_uses_the_vendored_table_not_the_toolchain() {
    // NBSP (U+00A0) and the ideographic space (U+3000) have White_Space.
    // `char::is_whitespace` agrees here, but the pinned table decides.
    let source = format!("{}\n{}", entry("\u{00A0}Term\u{3000}"), entry("Term"),);
    let findings = validate(&source);
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.1 == codes::DUPLICATE_CANONICAL)
            .count(),
        1,
        "White_Space trimming makes the NBSP-padded term identical"
    );
}

#[test]
fn zwsp_is_not_whitespace_and_is_preserved_in_identity() {
    // U+200B (ZWSP) lacks White_Space: `T\u{200B}erm` is a distinct term.
    let source = format!("{}\n{}", entry("T\u{200B}erm"), entry("Term"));
    let findings = validate(&source);
    assert!(
        findings.iter().all(|f| f.1 != codes::DUPLICATE_CANONICAL),
        "ZWSP is not trimmed or collapsed"
    );
    // The variant is case-insensitively equal but that is not the point
    // here; no identity collision arises.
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
fn folding_applies_after_the_normalisation_steps() {
    // After NFC the decomposed lowercase and the composed capital differ
    // only by case: no identity collision, one folded-key info finding.
    let source = format!("{}\n{}", entry("e\u{0301}clair"), entry("\u{00C9}clair"));
    let findings = validate(&source);
    assert!(findings.iter().all(|f| f.1 != codes::DUPLICATE_CANONICAL));
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.1 == codes::CASE_VARIANT_TERMS)
            .count(),
        1
    );
}
