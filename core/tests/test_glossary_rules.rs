//! A.4 collision and content rules row by row, plus the non-table rules
//! (spec §6.1, todos 3.1–3.7, A4.01–A4.29). Every row has one test with a
//! fixed expected severity, code and location.

use draftsman_core::glossary::findings::GlossarySeverity;
use draftsman_core::glossary::{codes, validate_glossary};

type Finding = (GlossarySeverity, &'static str, u32);

fn validate(source: &str) -> Vec<Finding> {
    let (_, findings) = validate_glossary(source.as_bytes());
    findings
        .iter()
        .map(|f| (f.severity, f.code, f.location.line))
        .collect()
}

/// The findings carrying one code.
fn with_code(findings: &[Finding], code: &str) -> Vec<Finding> {
    findings.iter().filter(|f| f.1 == code).copied().collect()
}

/// A minimal valid entry with the given body.
fn entry(name: &str, body: &str) -> String {
    format!("## {name}\n\n### Definition\n\nThe {name} definition.\n\n{body}")
}

// --- A4.01: two identical canonical terms ---

#[test]
fn row01_two_identical_canonical_terms() {
    let source = format!("{}\n{}", entry("Foo", ""), entry("Foo", ""),);
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_CANONICAL),
        vec![(GlossarySeverity::Error, codes::DUPLICATE_CANONICAL, 8)],
        "one finding per unordered pair, at the later position"
    );
}

// --- A4.02: alias identical to a canonical term ---

#[test]
fn row02_alias_identical_to_the_own_entrys_canonical() {
    let source = entry("Foo", "### Aliases\n\n- Foo\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::ALIAS_COLLIDES_CANONICAL),
        vec![(GlossarySeverity::Error, codes::ALIAS_COLLIDES_CANONICAL, 9)]
    );
}

#[test]
fn row02_alias_identical_to_another_entrys_canonical() {
    let source = format!(
        "{}\n{}",
        entry("Foo", ""),
        entry("Baz", "### Aliases\n\n- Foo\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::ALIAS_COLLIDES_CANONICAL),
        vec![(GlossarySeverity::Error, codes::ALIAS_COLLIDES_CANONICAL, 16)]
    );
}

// --- A4.03 / A4.04: repeated aliases ---

#[test]
fn row03_same_alias_repeated_within_one_entry() {
    let source = entry("Foo", "### Aliases\n\n- Bar\n\n- Bar\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_ALIAS_ENTRY),
        vec![(GlossarySeverity::Error, codes::DUPLICATE_ALIAS_ENTRY, 11)]
    );
}

#[test]
fn row04_same_alias_in_two_different_entries() {
    let source = format!(
        "{}\n{}",
        entry("Foo", "### Aliases\n\n- Bar\n"),
        entry("Baz", "### Aliases\n\n- Bar\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_ALIAS_GLOBAL),
        vec![(GlossarySeverity::Error, codes::DUPLICATE_ALIAS_GLOBAL, 19)]
    );
}

// --- A4.05: deprecated declared term vs canonical ---

#[test]
fn row05_deprecated_declared_term_identical_to_the_own_entrys_canonical() {
    let source = entry("Foo", "### Deprecated\n\n- Foo\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DEPRECATED_COLLIDES_CANONICAL),
        vec![(
            GlossarySeverity::Error,
            codes::DEPRECATED_COLLIDES_CANONICAL,
            9
        )]
    );
}

#[test]
fn row05_deprecated_declared_term_identical_to_another_entrys_canonical() {
    let source = format!(
        "{}\n{}",
        entry("Foo", ""),
        entry("Baz", "### Deprecated\n\n- Foo\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DEPRECATED_COLLIDES_CANONICAL),
        vec![(
            GlossarySeverity::Error,
            codes::DEPRECATED_COLLIDES_CANONICAL,
            16
        )]
    );
}

// --- A4.06 + A4.14: deprecated declared term vs alias (one pair, R5) ---

#[test]
fn row06_row14_deprecated_declared_term_identical_to_an_alias_is_one_finding() {
    // Own entry: the pair appears in both row 6 and row 14's perspective,
    // but yields exactly one warning (R5).
    let source = entry("Foo", "### Aliases\n\n- Bar\n\n### Deprecated\n\n- Bar\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DEPRECATED_COLLIDES_ALIAS),
        vec![(
            GlossarySeverity::Warning,
            codes::DEPRECATED_COLLIDES_ALIAS,
            13
        )]
    );
    assert!(
        with_code(&findings, codes::HISTORICAL_COLLIDES).is_empty(),
        "no double-reporting of the same collision pair"
    );
}

#[test]
fn row06_row14_deprecated_declared_term_identical_to_an_alias_in_another_entry() {
    let source = format!(
        "{}\n{}",
        entry("Foo", "### Aliases\n\n- Bar\n"),
        entry("Baz", "### Deprecated\n\n- Bar\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DEPRECATED_COLLIDES_ALIAS),
        vec![(
            GlossarySeverity::Warning,
            codes::DEPRECATED_COLLIDES_ALIAS,
            19
        )]
    );
}

// --- A4.07 / A4.08: contradictory replacement dispositions ---

#[test]
fn row07_contradictory_replacements_within_one_entry() {
    let source = entry(
        "Target",
        "### Deprecated\n\n- Foo → Alpha\n\n- Foo → Beta\n",
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::CONTRADICTORY_REPLACEMENT_ENTRY),
        vec![(
            GlossarySeverity::Error,
            codes::CONTRADICTORY_REPLACEMENT_ENTRY,
            11
        )]
    );
}

#[test]
fn row07_replacement_against_a_single_form_item_within_one_entry() {
    // R6: a replacement part against a single-form item without one is
    // contradictory within one entry too.
    let source = entry("Target", "### Deprecated\n\n- Foo → Alpha\n\n- Foo\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::CONTRADICTORY_REPLACEMENT_ENTRY),
        vec![(
            GlossarySeverity::Error,
            codes::CONTRADICTORY_REPLACEMENT_ENTRY,
            11
        )]
    );
}

#[test]
fn row08_contradictory_replacements_across_entries() {
    let source = format!(
        "{}\n{}",
        entry("Target", "### Deprecated\n\n- Foo → Alpha\n"),
        entry("Other", "### Deprecated\n\n- Foo → Beta\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::CONTRADICTORY_REPLACEMENT_GLOBAL),
        vec![(
            GlossarySeverity::Error,
            codes::CONTRADICTORY_REPLACEMENT_GLOBAL,
            19
        )]
    );
}

#[test]
fn row08_replacement_against_a_single_form_item_across_entries() {
    let source = format!(
        "{}\n{}",
        entry("Target", "### Deprecated\n\n- Foo → Alpha\n"),
        entry("Other", "### Deprecated\n\n- Foo\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::CONTRADICTORY_REPLACEMENT_GLOBAL),
        vec![(
            GlossarySeverity::Error,
            codes::CONTRADICTORY_REPLACEMENT_GLOBAL,
            19
        )]
    );
}

// --- A4.09 / A4.10: duplicate deprecated declarations ---

#[test]
fn row09_exact_duplicates_within_one_entry() {
    let source = entry(
        "Target",
        "### Deprecated\n\n- Foo → Alpha\n\n- Foo → Alpha\n",
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_DEPRECATED_GROUP),
        vec![(
            GlossarySeverity::Warning,
            codes::DUPLICATE_DEPRECATED_GROUP,
            11
        )]
    );
    assert!(with_code(&findings, codes::CONTRADICTORY_REPLACEMENT_ENTRY).is_empty());
}

#[test]
fn row09_exact_single_form_duplicates_within_one_entry() {
    let source = entry("Target", "### Deprecated\n\n- Foo\n\n- Foo\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_DEPRECATED_GROUP),
        vec![(
            GlossarySeverity::Warning,
            codes::DUPLICATE_DEPRECATED_GROUP,
            11
        )]
    );
}

#[test]
fn row10_identical_deprecated_declarations_in_different_entries() {
    let source = format!(
        "{}\n{}",
        entry("Target", "### Deprecated\n\n- Foo → Alpha\n"),
        entry("Other", "### Deprecated\n\n- Foo → Alpha\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_DEPRECATED_GLOBAL),
        vec![(
            GlossarySeverity::Warning,
            codes::DUPLICATE_DEPRECATED_GLOBAL,
            19
        )]
    );
}

#[test]
fn row10_identical_single_form_declarations_in_different_entries() {
    let source = format!(
        "{}\n{}",
        entry("Target", "### Deprecated\n\n- Foo\n"),
        entry("Other", "### Deprecated\n\n- Foo\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_DEPRECATED_GLOBAL),
        vec![(
            GlossarySeverity::Warning,
            codes::DUPLICATE_DEPRECATED_GLOBAL,
            19
        )]
    );
}

// --- A4.11 + A4.12-part / A4.12 / A4.13: Historical collisions ---

#[test]
fn row11_row12_deprecated_declared_term_identical_to_a_historical_item_is_one_finding() {
    // Rows 11/12 describe the same collision pair; one warning (R5) with
    // the row-11 code that names both roles.
    let source = format!(
        "{}\n{}",
        entry("Target", "### Deprecated\n\n- Foo\n"),
        entry("Other", "### Historical\n\n- Foo\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DEPRECATED_COLLIDES_HISTORICAL),
        vec![(
            GlossarySeverity::Warning,
            codes::DEPRECATED_COLLIDES_HISTORICAL,
            19
        )]
    );
    assert!(with_code(&findings, codes::HISTORICAL_COLLIDES).is_empty());
}

#[test]
fn row12_historical_item_identical_to_a_canonical_term() {
    let source = format!(
        "{}\n{}",
        entry("Foo", ""),
        entry("Other", "### Historical\n\n- Foo\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::HISTORICAL_COLLIDES),
        vec![(GlossarySeverity::Warning, codes::HISTORICAL_COLLIDES, 16)]
    );
}

#[test]
fn row12_historical_item_identical_to_an_alias() {
    let source = format!(
        "{}\n{}",
        entry("Foo", "### Aliases\n\n- Bar\n"),
        entry("Other", "### Historical\n\n- Bar\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::HISTORICAL_COLLIDES),
        vec![(GlossarySeverity::Warning, codes::HISTORICAL_COLLIDES, 19)]
    );
}

#[test]
fn row13_two_identical_historical_items() {
    let source = entry("Target", "### Historical\n\n- Foo\n\n- Foo\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_HISTORICAL),
        vec![(GlossarySeverity::Warning, codes::DUPLICATE_HISTORICAL, 11)]
    );
}

// --- A4.15: case variants ---

#[test]
fn row15_case_variant_canonical_terms_are_informational() {
    let source = format!("{}\n{}", entry("API", ""), entry("api", ""));
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::CASE_VARIANT_TERMS),
        vec![(GlossarySeverity::Info, codes::CASE_VARIANT_TERMS, 8)],
        "one finding per folded-key group, at the latest position"
    );
    assert!(with_code(&findings, codes::DUPLICATE_CANONICAL).is_empty());
}

#[test]
fn row15_case_variant_aliases_across_roles() {
    let source = format!(
        "{}\n{}",
        entry("Foo", "### Aliases\n\n- Bar\n"),
        entry("Baz", "### Aliases\n\n- bar\n"),
    );
    let findings = validate(&source);
    let case_variants = with_code(&findings, codes::CASE_VARIANT_TERMS);
    assert_eq!(case_variants.len(), 1);
    assert_eq!(case_variants[0].0, GlossarySeverity::Info);
}

#[test]
fn row15_one_finding_per_folded_key_group() {
    // `a`, `A` and `a ` fold into one group with two distinct identity keys
    // (`a` and `A` — trailing whitespace collapses out), yielding one
    // finding naming both variants.
    let source = entry("Target", "### Aliases\n\n- a\n\n- A\n\n- a\n");
    let findings = validate(&source);
    let case_variants = with_code(&findings, codes::CASE_VARIANT_TERMS);
    assert_eq!(case_variants.len(), 1);
    // The aliases also collide identically (row 3).
    assert_eq!(with_code(&findings, codes::DUPLICATE_ALIAS_ENTRY).len(), 1);
}

// --- A4.16: missing/empty Definition ---

#[test]
fn row16_a_missing_definition_is_an_error() {
    let findings = validate("## Foo\n\n### Aliases\n\n- Bar\n");
    assert_eq!(
        with_code(&findings, codes::MISSING_DEFINITION),
        vec![(GlossarySeverity::Error, codes::MISSING_DEFINITION, 1)]
    );
}

#[test]
fn row16_an_empty_definition_section_is_an_error() {
    let findings = validate("## Foo\n\n### Definition\n\n### Aliases\n\n- Bar\n");
    assert_eq!(
        with_code(&findings, codes::MISSING_DEFINITION),
        vec![(GlossarySeverity::Error, codes::MISSING_DEFINITION, 1)]
    );
}

#[test]
fn row16_a_whitespace_only_definition_section_is_an_error() {
    let findings = validate("## Foo\n\n### Definition\n\n   \n\t\n");
    assert_eq!(
        with_code(&findings, codes::MISSING_DEFINITION),
        vec![(GlossarySeverity::Error, codes::MISSING_DEFINITION, 1)]
    );
}

#[test]
fn row16_entry_preamble_never_satisfies_the_definition() {
    let findings = validate("## Foo\n\nPreamble prose with content.\n\n### Aliases\n\n- Bar\n");
    assert_eq!(
        with_code(&findings, codes::MISSING_DEFINITION),
        vec![(GlossarySeverity::Error, codes::MISSING_DEFINITION, 1)]
    );
}

// --- A4.17: A.5 violations at canonical/alias positions ---

#[test]
fn row17_an_empty_canonical_term_violates_a5() {
    let findings = validate("## \n\n### Definition\n\nT.\n");
    assert_eq!(
        with_code(&findings, codes::TERM_ESCAPING_VIOLATION),
        vec![(GlossarySeverity::Error, codes::TERM_ESCAPING_VIOLATION, 1)]
    );
}

#[test]
fn row17_a_hash_prefixed_canonical_term_violates_a5() {
    let findings = validate("## #Tag\n\n### Definition\n\nT.\n");
    assert_eq!(
        with_code(&findings, codes::TERM_ESCAPING_VIOLATION),
        vec![(GlossarySeverity::Error, codes::TERM_ESCAPING_VIOLATION, 1)]
    );
}

#[test]
fn row17_an_alias_containing_the_exact_arrow_violates_a5() {
    let source = entry("Foo", "### Aliases\n\n- Bar → Baz\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::TERM_ESCAPING_VIOLATION),
        vec![(GlossarySeverity::Error, codes::TERM_ESCAPING_VIOLATION, 9)]
    );
}

#[test]
fn row17_an_alias_containing_closing_brackets_violates_a5() {
    let source = entry("Foo", "### Aliases\n\n- Ba]]r\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::TERM_ESCAPING_VIOLATION),
        vec![(GlossarySeverity::Error, codes::TERM_ESCAPING_VIOLATION, 9)]
    );
}

#[test]
fn row17_an_alias_containing_a_tab_violates_a5() {
    let source = entry("Foo", "### Aliases\n\n- Ba\tr\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::TERM_ESCAPING_VIOLATION),
        vec![(GlossarySeverity::Error, codes::TERM_ESCAPING_VIOLATION, 9)]
    );
}

// --- A4.18 / A4.19: structural table rows ---

#[test]
fn row18_two_sections_with_the_same_known_vocabulary_name() {
    let findings = validate("## Foo\n\n### Definition\n\nT.\n\n### Definition\n\nAlso T.\n");
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_SECTION),
        vec![(GlossarySeverity::Error, codes::DUPLICATE_SECTION, 7)]
    );
}

#[test]
fn row19_a_term_item_spanning_multiple_lines() {
    let findings = validate(&entry("Foo", "### Aliases\n\n- Bar\n  continued\n"));
    assert_eq!(
        with_code(&findings, codes::MULTILINE_TERM_ITEM),
        vec![(GlossarySeverity::Error, codes::MULTILINE_TERM_ITEM, 9)]
    );
    // No cascading findings from the term that was never formed (R8).
    assert_eq!(findings.len(), 1);
}

// --- A4.20: empty replacement side ---

#[test]
fn row20_an_empty_replacement_side_after_a_valid_split() {
    let source = entry("Target", "### Deprecated\n\n- Foo → \n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::EMPTY_REPLACEMENT),
        vec![(GlossarySeverity::Error, codes::EMPTY_REPLACEMENT, 9)]
    );
    // No cascading findings (R8): the old part is not parsed either.
    assert_eq!(findings.len(), 1);
}

// --- A4.21: absorbed prose ---

#[test]
fn row21_absorbed_prose_in_an_alias() {
    let source = entry("Foo", "### Aliases\n\n- Bar. Also see X.\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::ABSORBED_PROSE),
        vec![(GlossarySeverity::Warning, codes::ABSORBED_PROSE, 9)]
    );
}

#[test]
fn row21_absorbed_prose_in_a_single_form_deprecated_item() {
    let source = entry("Foo", "### Deprecated\n\n- Old Thing!\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::ABSORBED_PROSE),
        vec![(GlossarySeverity::Warning, codes::ABSORBED_PROSE, 9)]
    );
}

#[test]
fn row21_absorbed_prose_in_a_historical_item() {
    let source = entry("Foo", "### Historical\n\n- Old Thing — see notes\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::ABSORBED_PROSE),
        vec![(GlossarySeverity::Warning, codes::ABSORBED_PROSE, 9)]
    );
}

#[test]
fn row21_the_term_is_still_parsed_despite_absorbed_prose() {
    // The absorbed-prose alias still collides as a term.
    let source = format!(
        "{}\n{}",
        entry("Foo", "### Aliases\n\n- Bar.\n"),
        entry("Baz", "### Aliases\n\n- Bar.\n"),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_ALIAS_GLOBAL),
        vec![(GlossarySeverity::Error, codes::DUPLICATE_ALIAS_GLOBAL, 19)]
    );
    assert_eq!(with_code(&findings, codes::ABSORBED_PROSE).len(), 2);
}

// --- A4.22: non-list content in a term section ---

#[test]
fn row22_non_list_content_inside_a_term_section() {
    let findings = validate(&entry("Foo", "### Aliases\n\n1. ordered item\n"));
    assert_eq!(
        with_code(&findings, codes::TERM_SECTION_NON_LIST),
        vec![(GlossarySeverity::Warning, codes::TERM_SECTION_NON_LIST, 9)]
    );
}

// --- A4.23: A.5 violations at Deprecated/Historical positions ---

#[test]
fn row23_an_empty_old_part_after_a_split_is_an_a5_error_at_the_deprecated_position() {
    let source = entry("Target", "### Deprecated\n\n-  → Target\n");
    let findings = validate(&source);
    let escaping = with_code(&findings, codes::TERM_ESCAPING_VIOLATION);
    assert_eq!(escaping.len(), 1);
    assert_eq!(escaping[0].0, GlossarySeverity::Error);
    assert_eq!(escaping[0].2, 9);
    // The position is named in the message.
    let (_, all_findings) = validate_glossary(source.as_bytes());
    assert!(
        all_findings
            .iter()
            .any(|f| f.code == codes::TERM_ESCAPING_VIOLATION && f.message.contains("deprecated")),
        "the message names the Deprecated position"
    );
}

#[test]
fn row23_a_hash_prefixed_historical_term_is_an_a5_error() {
    let source = entry("Foo", "### Historical\n\n- #Old\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::TERM_ESCAPING_VIOLATION),
        vec![(GlossarySeverity::Error, codes::TERM_ESCAPING_VIOLATION, 9)]
    );
}

#[test]
fn row23_a_deprecated_part_containing_closing_brackets_is_an_a5_error() {
    let source = entry("Target", "### Deprecated\n\n- Fo]]o → Target\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::TERM_ESCAPING_VIOLATION),
        vec![(GlossarySeverity::Error, codes::TERM_ESCAPING_VIOLATION, 9)]
    );
}

#[test]
fn row23_a_deprecated_replacement_with_a_control_character_is_an_a5_error() {
    let source = entry("Target", "### Deprecated\n\n- Foo → Tar\u{1}get\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::TERM_ESCAPING_VIOLATION),
        vec![(GlossarySeverity::Error, codes::TERM_ESCAPING_VIOLATION, 9)]
    );
}

// --- A4.24: unclosed fence ---

#[test]
fn row24_an_unclosed_fence_extending_to_eof() {
    let findings = validate("## Foo\n\n### Definition\n\n```\nunterminated\n");
    assert_eq!(
        with_code(&findings, codes::UNCLOSED_FENCE),
        vec![(GlossarySeverity::Error, codes::UNCLOSED_FENCE, 5)]
    );
}

// --- A4.25: unresolved replacement ---

#[test]
fn row25_a_replacement_not_resolving_to_an_existing_canonical_term() {
    let source = entry("Target", "### Deprecated\n\n- Foo → Nowhere\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::UNRESOLVED_REPLACEMENT),
        vec![(GlossarySeverity::Error, codes::UNRESOLVED_REPLACEMENT, 9)]
    );
}

#[test]
fn row25_a_replacement_resolving_to_the_own_entrys_canonical_is_valid() {
    let source = entry("Target", "### Deprecated\n\n- Foo → Target\n");
    let findings = validate(&source);
    assert!(with_code(&findings, codes::UNRESOLVED_REPLACEMENT).is_empty());
}

// --- A4.26 / A4.27 / A4.28: arrows ---

#[test]
fn row26_an_exact_arrow_in_a_historical_item_is_an_error() {
    let source = entry("Foo", "### Historical\n\n- Old → New\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::HISTORICAL_EXACT_ARROW),
        vec![(GlossarySeverity::Error, codes::HISTORICAL_EXACT_ARROW, 9)]
    );
    // The item's text is still parsed as its term (it collides as a term).
    assert_eq!(
        with_code(&findings, codes::TERM_ESCAPING_VIOLATION).len(),
        0
    );
}

#[test]
fn row27_an_arrowlike_sequence_in_a_historical_item_is_a_warning() {
    let source = entry("Foo", "### Historical\n\n- Old -> New\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::HISTORICAL_ARROWLIKE),
        vec![(GlossarySeverity::Warning, codes::HISTORICAL_ARROWLIKE, 9)]
    );
}

#[test]
fn row28_an_arrowlike_sequence_in_a_deprecated_item_is_a_warning() {
    let source = entry("Foo", "### Deprecated\n\n- Old -> New\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DEPRECATED_ARROWLIKE),
        vec![(GlossarySeverity::Warning, codes::DEPRECATED_ARROWLIKE, 9)]
    );
    // The text is parsed as a single-form term despite the warning.
    assert_eq!(with_code(&findings, codes::EMPTY_REPLACEMENT).len(), 0);
}

#[test]
fn row28_residual_arrows_after_a_valid_split_warn() {
    let source = entry("Target", "### Deprecated\n\n- Old → Target → Again\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DEPRECATED_ARROWLIKE),
        vec![(GlossarySeverity::Warning, codes::DEPRECATED_ARROWLIKE, 9)]
    );
}

// --- A4.29: `[[...]]` outside Related is ignored ---

#[test]
fn row29_references_outside_related_are_ignored_prose() {
    let source = "Preamble with [[Something]].\n\n## Foo\n\n### Definition\n\nProse [[Something]] here.\n\n### Notes\n\n- not even a list item [[Something]]\n";
    let findings = validate(source);
    assert!(
        findings.is_empty(),
        "no finding for outside references: {findings:?}"
    );
}

// --- 3.6: zero-entry glossaries ---

#[test]
fn an_empty_glossary_is_valid_with_the_informational_finding() {
    let findings = validate("");
    assert_eq!(
        findings,
        vec![(GlossarySeverity::Info, codes::EMPTY_GLOSSARY, 1)]
    );
}

#[test]
fn a_whitespace_only_glossary_is_valid_with_the_informational_finding() {
    // Ratified (approval.md): A.2 is normative for the core; the bare-file
    // verification failure is an agent-level rule.
    let findings = validate("   \n\n\t\n");
    assert_eq!(
        findings,
        vec![(GlossarySeverity::Info, codes::EMPTY_GLOSSARY, 1)]
    );
}

// --- 3.7: references (A.6) ---

#[test]
fn a_resolved_reference_produces_no_finding() {
    let source = format!(
        "{}\n{}",
        entry("Foo", "### Related\n\n- [[Foo]] provides routing.\n"),
        entry("Mesh", ""),
    );
    let findings = validate(&source);
    assert_eq!(with_code(&findings, codes::UNRESOLVED_REFERENCE), vec![]);
}

#[test]
fn multiple_references_per_item_are_recognised() {
    let source = format!(
        "{}\n{}",
        entry("Foo", "### Related\n\n- [[Mesh]] and [[Foo]] together.\n"),
        entry("Mesh", ""),
    );
    let findings = validate(&source);
    assert_eq!(with_code(&findings, codes::UNRESOLVED_REFERENCE), vec![]);
}

#[test]
fn an_unresolved_reference_is_an_error() {
    let source = entry("Foo", "### Related\n\n- [[Nowhere]] provides routing.\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::UNRESOLVED_REFERENCE),
        vec![(GlossarySeverity::Error, codes::UNRESOLVED_REFERENCE, 9)]
    );
}

#[test]
fn references_are_non_greedy_and_do_not_nest() {
    // The first `]]` ends the token: `a[[b` is the compared text, which is
    // unresolved.
    let source = entry("Foo", "### Related\n\n- [[a[[b]]\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::UNRESOLVED_REFERENCE),
        vec![(GlossarySeverity::Error, codes::UNRESOLVED_REFERENCE, 9)]
    );
}

#[test]
fn an_empty_reference_token_is_unresolved() {
    let source = entry("Foo", "### Related\n\n- [[ ]]\n");
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::UNRESOLVED_REFERENCE),
        vec![(GlossarySeverity::Error, codes::UNRESOLVED_REFERENCE, 9)]
    );
}

#[test]
fn references_are_recognised_only_in_related_list_items() {
    // `[[...]]` in an unknown section's prose, a near-miss section, and
    // non-list `Related` content is plain prose (row 29).
    let source = "## Foo\n\n### aliases\n\n- [[Foo]]\n\n### Notes\n\n[[Foo]] prose\n\n### Related\n\nplain [[Foo]] prose\n";
    let findings = validate(source);
    assert_eq!(with_code(&findings, codes::UNRESOLVED_REFERENCE), vec![]);
}

#[test]
fn references_inside_a_fenced_block_in_related_are_inert() {
    let source =
        "## Foo\n\n### Definition\n\nT.\n\n### Related\n\n```\n- [[Nothing]]\n```\n\n- [[Foo]]\n";
    let findings = validate(source);
    assert!(
        findings.is_empty(),
        "the fenced `[[Nothing]]` is inert: {findings:?}"
    );
}

// --- identity behaviour through the rules (A.4 pipeline) ---

#[test]
fn identity_is_nfc_then_trim_then_collapse_and_case_sensitive() {
    // The decomposed and composed forms of é are the same term: no
    // collision arises from a composed duplicate of a decomposed canonical.
    let source = format!(
        "{}\n{}",
        entry("e\u{0301}clair", ""),
        entry("\u{00E9}clair", ""),
    );
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_CANONICAL),
        vec![(GlossarySeverity::Error, codes::DUPLICATE_CANONICAL, 8)]
    );
}

#[test]
fn whitespace_collapses_before_comparison() {
    // `Foo  Bar` (two spaces) and `Foo Bar` are the same identity key.
    let source = format!("{}\n{}", entry("Foo  Bar", ""), entry("Foo Bar", ""),);
    let findings = validate(&source);
    assert_eq!(
        with_code(&findings, codes::DUPLICATE_CANONICAL),
        vec![(GlossarySeverity::Error, codes::DUPLICATE_CANONICAL, 8)]
    );
}

#[test]
fn api_and_api_are_distinct_terms() {
    let source = format!("{}\n{}", entry("API", ""), entry("api", ""));
    let findings = validate(&source);
    assert!(with_code(&findings, codes::DUPLICATE_CANONICAL).is_empty());
    assert_eq!(with_code(&findings, codes::CASE_VARIANT_TERMS).len(), 1);
}
