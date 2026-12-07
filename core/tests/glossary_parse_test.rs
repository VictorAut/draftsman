//! A.1 structural rules (spec §3, todos 2.1–2.6): heading recognition,
//! fences, entries and sections, term-section list items, `Related`.

use draftsman_core::glossary::codes;
use draftsman_core::glossary::findings::GlossarySeverity;
use draftsman_core::glossary::{
    GlossaryDocument, ListItem, ProseLine, Section, SectionKind, parse_glossary,
};

/// Parses and asserts no findings, returning the document.
fn parse_ok(source: &str) -> GlossaryDocument {
    let outcome = parse_glossary(source.as_bytes());
    assert!(
        outcome.findings.is_empty(),
        "unexpected findings: {:?}",
        outcome.findings
    );
    outcome.document.expect("valid UTF-8 parses")
}

/// Parses and returns (document, findings).
fn parse(
    source: &str,
) -> (
    Option<GlossaryDocument>,
    Vec<(GlossarySeverity, &'static str, u32)>,
) {
    let outcome = parse_glossary(source.as_bytes());
    (
        outcome.document,
        outcome
            .findings
            .iter()
            .map(|f| (f.severity, f.code, f.location.line))
            .collect(),
    )
}

fn items_of(section: &Section) -> &Vec<ListItem> {
    &section.items
}

// --- Heading recognition (2.1) ---

#[test]
fn a_level_two_heading_starts_an_entry() {
    let document = parse_ok("## Term\n\n### Definition\n\nText.\n");
    assert_eq!(document.entries.len(), 1);
    assert_eq!(document.entries[0].canonical_raw, "Term");
    assert_eq!(document.entries[0].heading_line, 1);
}

#[test]
fn headings_up_to_three_leading_spaces_are_recognised() {
    let document = parse_ok("  ## Term\n");
    assert_eq!(document.entries[0].canonical_raw, "Term");
}

#[test]
fn four_leading_spaces_make_a_heading_line_inert() {
    let (document, findings) = parse("    ## Term\n");
    let document = document.expect("parses");
    assert!(document.entries.is_empty());
    assert_eq!(document.doc_preamble.len(), 1, "the line is inert prose");
    assert!(findings.is_empty());
}

#[test]
fn hash_without_a_following_space_is_plain_text() {
    let (document, findings) = parse("#Term\n");
    assert!(document.expect("parses").entries.is_empty());
    assert!(findings.is_empty());
}

#[test]
fn seven_hashes_are_plain_text() {
    let (document, _) = parse("####### Term\n");
    assert!(document.expect("parses").entries.is_empty());
}

#[test]
fn setext_underlines_are_plain_text_and_create_nothing() {
    let document = parse_ok("Title\n===\n\n## Term\n\n### Definition\n\nText.\n");
    // The `===` line does not create a heading; the entry starts at `##`.
    assert_eq!(document.entries.len(), 1);
    assert_eq!(
        document.doc_preamble.len(),
        2,
        "title and underline preserved"
    );
}

#[test]
fn a_leading_tab_is_inert_for_heading_recognition() {
    // R7: a leading tab counts as four columns, beyond the three tolerated.
    let (document, _) = parse("\t## Term\n");
    assert!(document.expect("parses").entries.is_empty());
}

#[test]
fn a_trailing_hash_run_preceded_by_a_space_is_stripped() {
    let document = parse_ok("## Term ##\n");
    assert_eq!(document.entries[0].canonical_raw, "Term");
}

#[test]
fn a_trailing_hash_run_without_a_space_is_kept() {
    let document = parse_ok("## Term#\n");
    assert_eq!(document.entries[0].canonical_raw, "Term#");
}

#[test]
fn heading_text_is_raw_and_unrendered() {
    let document = parse_ok("## `Code` and **bold**\n");
    assert_eq!(document.entries[0].canonical_raw, "`Code` and **bold**");
}

// --- Fences (2.2) ---

#[test]
fn a_fenced_block_is_inert_and_headings_inside_do_not_create_entries() {
    let document = parse_ok(
        "```markdown\n## Not An Entry\n### Neither A Section\n```\n\n## Term\n\n### Definition\n\nText.\n",
    );
    assert_eq!(document.entries.len(), 1, "the fenced headings are inert");
    assert_eq!(document.doc_preamble.len(), 2, "fence content preserved");
}

#[test]
fn a_closing_fence_must_be_at_least_as_long_and_have_no_info_string() {
    // A four-backtick fence is not closed by three backticks.
    let (document, findings) = parse("````\n```\n````\n\n## Term\n\n### Definition\n\nText.\n");
    assert!(findings.is_empty());
    assert_eq!(document.expect("parses").entries.len(), 1);

    // A closing fence may not carry an info string, so this one stays open.
    let (_, findings) = parse("```\ncode\n``` rust\n");
    assert_eq!(
        findings,
        vec![(GlossarySeverity::Error, codes::UNCLOSED_FENCE, 1)]
    );
}

#[test]
fn tilde_fences_work_and_backtick_info_strings_must_not_contain_backticks() {
    let (document, findings) = parse("~~~\n### Inert\n~~~\n\n## Term\n\n### Definition\n\nT.\n");
    assert!(findings.is_empty());
    assert_eq!(document.expect("parses").entries.len(), 1);

    // A backtick in the info string means the line is not a fence opener.
    let (_, findings) = parse("``` ` info\nplain prose\n");
    assert!(findings.is_empty(), "no fence opened, so no unclosed fence");
}

#[test]
fn an_unclosed_fence_extends_to_eof_and_is_an_error() {
    let (document, findings) = parse("## Term\n\n### Definition\n\n```\nunterminated\n");
    let document = document.expect("parses");
    // The fence is inert throughout, but the parse continues so the rest is
    // still structured.
    assert_eq!(document.entries.len(), 1);
    assert_eq!(
        findings,
        vec![(GlossarySeverity::Error, codes::UNCLOSED_FENCE, 5)]
    );
}

#[test]
fn fence_state_persists_across_a_term_section_opened_before_it() {
    // R2: the fence opened inside Definition stays open across the Aliases
    // heading, so everything up to the closing fence is inert fence
    // content; the Aliases section never starts.
    let (document, findings) = parse(
        "## Term\n\n### Definition\n\n```\nopen\n### Aliases\n\n- Swallowed\n```\n\n### Usage\n\n- Also prose\n",
    );
    let document = document.expect("parses");
    assert_eq!(document.entries.len(), 1);
    let entry = &document.entries[0];
    let names: Vec<&str> = entry.sections.iter().map(|s| s.name_raw.as_str()).collect();
    assert_eq!(
        names,
        ["Definition", "Usage"],
        "the fence swallowed the Aliases heading inertly"
    );
    let usage = &entry.sections[1];
    // `Usage` is prose-only: the bullet-looking line is preserved prose
    // there (only term sections and `Related` parse list items).
    assert_eq!(usage.items.len(), 0);
    assert_eq!(
        usage.prose.last().map(|p| p.text.as_str()),
        Some("- Also prose")
    );
    assert!(findings.is_empty());
}

// --- Entries and sections (2.3) ---

#[test]
fn an_entry_ends_at_the_next_level_two_heading_or_eof() {
    let document = parse_ok("## A\n\n### Definition\n\nA.\n\n## B\n\n### Definition\n\nB.\n");
    assert_eq!(document.entries.len(), 2);
    assert_eq!(document.entries[0].canonical_raw, "A");
    assert_eq!(document.entries[1].canonical_raw, "B");
}

#[test]
fn a_level_one_heading_inside_an_entry_does_not_end_it() {
    let document = parse_ok("## Term\n\n# Document Level\n\n### Definition\n\nT.\n");
    assert_eq!(document.entries.len(), 1);
    let entry = &document.entries[0];
    assert_eq!(entry.sections.len(), 1, "the H1 is preamble prose");
    assert_eq!(
        entry
            .preamble
            .iter()
            .map(|p: &ProseLine| p.text.as_str())
            .collect::<Vec<_>>(),
        ["# Document Level"]
    );
}

#[test]
fn level_four_headings_inside_a_term_section_do_not_end_the_section() {
    // R1/R3: H4+ is preserved prose and the section continues parsing items.
    let document = parse_ok(
        "## Term\n\n### Aliases\n\n- Foo\n\n#### A Sub Heading\n\n- Bar\n\n### Definition\n\nT.\n",
    );
    let entry = &document.entries[0];
    let aliases = &entry.sections[0];
    assert_eq!(aliases.name_raw, "Aliases");
    let texts: Vec<&str> = items_of(aliases).iter().map(|i| i.text.as_str()).collect();
    assert_eq!(texts, ["Foo", "Bar"], "the H4 did not end the section");
}

#[test]
fn entry_preamble_is_preserved_and_doc_preamble_is_captured() {
    let document =
        parse_ok("Doc level prose.\n\n## Term\n\nEntry preamble.\n\n### Definition\n\nT.\n");
    assert_eq!(
        document
            .doc_preamble
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>(),
        ["Doc level prose."]
    );
    assert_eq!(
        document.entries[0]
            .preamble
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>(),
        ["Entry preamble."]
    );
}

// --- Section kinds (2.4) ---

#[test]
fn the_seven_vocabulary_sections_are_recognised() {
    let source = "## Term\n### Definition\n\nT.\n### Aliases\n\n- a\n### Deprecated\n\n- d\n### Historical\n\n- h\n### Context\n\nC.\n### Usage\n\nU.\n### Related\n\n- [[Term]]\n";
    let document = parse_ok(source);
    let entry = &document.entries[0];
    let names: Vec<&str> = entry.sections.iter().map(|s| s.name_raw.as_str()).collect();
    assert_eq!(
        names,
        [
            "Definition",
            "Aliases",
            "Deprecated",
            "Historical",
            "Context",
            "Usage",
            "Related"
        ]
    );
    for section in &entry.sections {
        assert!(matches!(section.kind, SectionKind::Known(_)));
    }
}

#[test]
fn a_case_insensitive_vocabulary_match_warns_and_is_treated_as_unknown() {
    let (document, findings) = parse("## Term\n\n### aliases\n\n- Foo\n\n### Definition\n\nT.\n");
    assert_eq!(
        findings,
        vec![(GlossarySeverity::Warning, codes::SECTION_CASE_NEAR_MISS, 3)]
    );
    let document = document.expect("parses");
    let aliases = &document.entries[0].sections[0];
    assert_eq!(aliases.kind, SectionKind::NearMiss);
    // The near-miss section is not parsed as terms: its item is prose.
    assert!(aliases.items.is_empty());
    assert_eq!(
        aliases
            .prose
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>(),
        ["- Foo"]
    );
}

#[test]
fn unknown_sections_are_preserved_verbatim_without_findings() {
    let (document, findings) = parse(
        "## Term\n\n### Allocation Notes\n\nSome *verbatim* prose.\n\n  indented line\n\n### Definition\n\nT.\n",
    );
    assert!(findings.is_empty());
    let entry = &document.expect("parses").entries[0];
    let unknown = &entry.sections[0];
    assert_eq!(unknown.kind, SectionKind::Unknown);
    assert_eq!(unknown.name_raw, "Allocation Notes");
    assert_eq!(
        unknown
            .prose
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>(),
        ["Some *verbatim* prose.", "  indented line"]
    );
}

#[test]
fn duplicate_known_sections_are_an_error_and_duplicated_unknown_sections_are_silent() {
    let (_, findings) = parse("## Term\n\n### Definition\n\nT.\n\n### Definition\n\nAlso T.\n");
    assert_eq!(
        findings,
        vec![(GlossarySeverity::Error, codes::DUPLICATE_SECTION, 7)]
    );

    let (_, findings) =
        parse("## Term\n\n### Notes\n\nA.\n\n### Notes\n\nB.\n\n### Definition\n\nT.\n");
    assert!(findings.is_empty(), "unknown duplicates are preserved");
}

// --- Term-section list items (2.5) ---

#[test]
fn the_continuation_rule_wins_over_the_indented_code_block_rule() {
    // CommonMark would re-open the item or treat the indented line as code;
    // A.1 makes it a continuation, which is the multi-line error.
    let (_, findings) =
        parse("## Term\n\n### Aliases\n\n- Foo\n    continued\n\n### Definition\n\nT.\n");
    assert_eq!(
        findings,
        vec![(GlossarySeverity::Error, codes::MULTILINE_TERM_ITEM, 5)]
    );
}

#[test]
fn a_fence_looking_line_in_a_term_section_is_not_a_fence() {
    // No fence semantics inside term sections: the fence-looking line is
    // non-list content (a warning) and the following items still parse.
    let (_, findings) =
        parse("## Term\n\n### Aliases\n\n```\nnot a fence\n```\n\n- Foo\n\n### Definition\n\nT.\n");
    assert_eq!(
        findings,
        vec![
            (GlossarySeverity::Warning, codes::TERM_SECTION_NON_LIST, 5),
            (GlossarySeverity::Warning, codes::TERM_SECTION_NON_LIST, 6),
            (GlossarySeverity::Warning, codes::TERM_SECTION_NON_LIST, 7),
        ]
    );
    let (document, _) =
        parse("## Term\n\n### Aliases\n\n```\nnot a fence\n```\n\n- Foo\n\n### Definition\n\nT.\n");
    let aliases = &document.expect("parses").entries[0].sections[0];
    assert_eq!(
        items_of(aliases).len(),
        1,
        "the item after the fence parses"
    );
    assert_eq!(items_of(aliases)[0].text, "Foo");
}

#[test]
fn a_blank_line_terminates_the_item_and_an_indented_line_after_it_is_not_a_continuation() {
    let (_, findings) = parse(
        "## Term\n\n### Aliases\n\n- Foo\n\n    indented after blank\n\n### Definition\n\nT.\n",
    );
    assert_eq!(
        findings,
        vec![(GlossarySeverity::Warning, codes::TERM_SECTION_NON_LIST, 7)],
        "the indented line is a fresh block, not a continuation"
    );
}

#[test]
fn a_nested_bullet_becomes_a_multi_line_item() {
    let (_, findings) =
        parse("## Term\n\n### Aliases\n\n- Foo\n  - Nested\n\n### Definition\n\nT.\n");
    assert_eq!(
        findings,
        vec![(GlossarySeverity::Error, codes::MULTILINE_TERM_ITEM, 5)]
    );
}

#[test]
fn a_multi_line_item_contributes_no_term_but_other_items_still_parse() {
    let (document, findings) =
        parse("## Term\n\n### Aliases\n\n- Foo\n  continued\n\n- Bar\n\n### Definition\n\nT.\n");
    assert_eq!(
        findings,
        vec![(GlossarySeverity::Error, codes::MULTILINE_TERM_ITEM, 5)]
    );
    let aliases = &document.expect("parses").entries[0].sections[0];
    assert_eq!(items_of(aliases).len(), 2);
    assert_eq!(items_of(aliases)[0].text, "Foo\n  continued");
    assert!(items_of(aliases)[0].is_multi_line);
    assert_eq!(items_of(aliases)[1].text, "Bar");
}

#[test]
fn items_split_at_equal_or_lower_bullet_columns() {
    let document =
        parse_ok("## Term\n\n### Aliases\n\n  - Foo\n\n  * Bar\n\n- Baz\n\n### Definition\n\nT.\n");
    let aliases = &document.entries[0].sections[0];
    let texts: Vec<&str> = items_of(aliases).iter().map(|i| i.text.as_str()).collect();
    assert_eq!(texts, ["Foo", "Bar", "Baz"]);
    assert_eq!(items_of(aliases)[0].bullet_column, 2);
}

#[test]
fn ordered_lists_and_paragraphs_warn_and_are_preserved() {
    let (_, findings) =
        parse("## Term\n\n### Aliases\n\n1. ordered\n\nparagraph\n\n### Definition\n\nT.\n");
    assert_eq!(
        findings,
        vec![
            (GlossarySeverity::Warning, codes::TERM_SECTION_NON_LIST, 5),
            (GlossarySeverity::Warning, codes::TERM_SECTION_NON_LIST, 7),
        ]
    );
    let (document, _) =
        parse("## Term\n\n### Aliases\n\n1. ordered\n\nparagraph\n\n### Definition\n\nT.\n");
    let aliases = &document.expect("parses").entries[0].sections[0];
    assert!(items_of(aliases).is_empty());
    assert_eq!(
        aliases
            .prose
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>(),
        ["1. ordered", "paragraph"]
    );
}

#[test]
fn h1_and_h4_to_h6_heading_lines_in_a_term_section_carry_no_warning() {
    let (_, findings) = parse(
        "## Term\n\n### Aliases\n\n# H1 prose\n\n#### H4 prose\n\n- Foo\n\n### Definition\n\nT.\n",
    );
    assert!(findings.is_empty());
}

#[test]
fn all_three_bullet_characters_recognise_items() {
    let document =
        parse_ok("## Term\n\n### Aliases\n\n- dash\n\n* star\n\n+ plus\n\n### Definition\n\nT.\n");
    let aliases = &document.entries[0].sections[0];
    let texts: Vec<&str> = items_of(aliases).iter().map(|i| i.text.as_str()).collect();
    assert_eq!(texts, ["dash", "star", "plus"]);
}

// --- A.7 example shape ---

#[test]
fn the_a7_example_parses_into_the_expected_document_shape() {
    let document = parse_ok(
        "## API Gateway\n\n### Definition\n\nThe service that fronts internal HTTP APIs.\n\n### Aliases\n\n- Gateway\n\n### Deprecated\n\n- API Front Door → API Gateway\n\n### Related\n\n- [[Service Mesh]] provides the routing policies.\n",
    );
    assert_eq!(document.entries.len(), 1);
    let entry = &document.entries[0];
    assert_eq!(entry.canonical_raw, "API Gateway");
    assert_eq!(entry.heading_line, 1);
    let sections: Vec<&Section> = entry.sections.iter().collect();
    assert_eq!(sections.len(), 4);
    assert_eq!(sections[0].name_raw, "Definition");
    assert_eq!(sections[1].name_raw, "Aliases");
    assert_eq!(
        items_of(sections[1])
            .iter()
            .map(|i| i.text.as_str())
            .collect::<Vec<_>>(),
        ["Gateway"]
    );
    assert_eq!(sections[2].name_raw, "Deprecated");
    assert_eq!(
        items_of(sections[2])
            .iter()
            .map(|i| i.text.as_str())
            .collect::<Vec<_>>(),
        ["API Front Door → API Gateway"]
    );
    assert_eq!(sections[3].name_raw, "Related");
    assert_eq!(
        items_of(sections[3])
            .iter()
            .map(|i| i.text.as_str())
            .collect::<Vec<_>>(),
        ["[[Service Mesh]] provides the routing policies."]
    );
}

// --- Related list items (2.6) ---

#[test]
fn related_items_parse_with_the_same_mechanics_and_continuations_are_not_errors() {
    let document = parse_ok(
        "## Term\n\n### Definition\n\nT.\n\n### Related\n\n- [[Term]]\n  continued prose\n\n- other\n",
    );
    let related = &document.entries[0].sections[1];
    assert_eq!(items_of(related).len(), 2);
    assert_eq!(items_of(related)[0].text, "[[Term]]\n  continued prose");
}

#[test]
fn non_list_content_in_related_is_plain_prose_without_a_warning() {
    let (_, findings) =
        parse("## Term\n\n### Definition\n\nT.\n\n### Related\n\nplain prose here\n");
    assert!(findings.is_empty());
    let document = parse_ok("## Term\n\n### Definition\n\nT.\n\n### Related\n\nplain prose here\n");
    let related = &document.entries[0].sections[1];
    assert!(items_of(related).is_empty());
    assert_eq!(related.prose[0].text, "plain prose here");
}
