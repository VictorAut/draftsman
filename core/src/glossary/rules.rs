//! Validation rules (architecture A.2, A.4, A.6): the A.4
//! collision table row by row, the A.2 content checks and the A.6
//! references.
//!
//! Collision semantics: each collision situation yields one
//! finding per unordered collision pair (not one per participant); the
//! case-variant group situation yields one finding per folded-key group
//! with more than one distinct identity key.

use std::collections::BTreeMap;

use super::findings::{GlossaryFinding, GlossarySeverity};
use super::identity::{FoldedKey, IdentityKey, folded_key, identity_key};
use super::items::{self, DeprecatedDeclaration, Extracted};
use super::model::{GlossaryDocument, SectionKind, TermPosition, TermRole, Vocabulary};
use super::{codes, unicode15};

/// Runs every content and collision rule over the parsed document.
pub fn validate(document: &GlossaryDocument) -> Vec<GlossaryFinding> {
    let Extracted {
        findings: item_findings,
        positions,
        deprecated_declarations,
    } = items::extract(document);
    let mut findings = item_findings;

    for entry in &document.entries {
        if let Some(finding) = missing_definition(entry) {
            findings.push(finding);
        }
    }

    check_collisions(&positions, &deprecated_declarations, &mut findings);
    check_replacement_resolution(&positions, &deprecated_declarations, &mut findings);
    check_references(document, &mut findings);

    if document.entries.is_empty() {
        // A glossary with zero entries is valid and is reported as an
        // informational finding (A.2); a whitespace-only file is the
        // zero-entry case at the core layer.
        findings.push(GlossaryFinding::new(
            GlossarySeverity::Info,
            codes::EMPTY_GLOSSARY,
            "the glossary has no entries",
            super::findings::Location::at(1),
        ));
    }

    findings
}

/// The required-section check (A.2): at least one `Definition` section
/// whose raw content contains a non-whitespace character. The entry
/// preamble never satisfies `Definition` (A.1).
fn missing_definition(entry: &super::model::Entry) -> Option<GlossaryFinding> {
    let satisfied = entry.sections.iter().any(|section| {
        matches!(section.kind, SectionKind::Known(Vocabulary::Definition))
            && section
                .items
                .iter()
                .map(|item| item.text.as_str())
                .chain(section.prose.iter().map(|prose| prose.text.as_str()))
                .any(|text| text.chars().any(|c| !unicode15::is_unicode_white_space(c)))
    });
    if satisfied {
        return None;
    }
    Some(GlossaryFinding::new(
        GlossarySeverity::Error,
        codes::MISSING_DEFINITION,
        format!(
            "the entry `{}` has no `Definition` section with content; the entry preamble never satisfies `Definition`",
            entry.canonical_raw
        ),
        super::findings::Location::at(entry.heading_line),
    ))
}

/// A grouped view of all parsed term positions by identity key, preserving
/// document order within each group. A `BTreeMap` keeps finding order
/// deterministic.
struct Positions<'a> {
    by_key: BTreeMap<IdentityKey, Vec<&'a TermPosition>>,
}

impl<'a> Positions<'a> {
    fn new(positions: &'a [TermPosition]) -> Self {
        let mut by_key: BTreeMap<IdentityKey, Vec<&'a TermPosition>> = BTreeMap::new();
        for position in positions {
            by_key
                .entry(identity_key(&position.raw))
                .or_default()
                .push(position);
        }
        Positions { by_key }
    }
}

/// The disposition of a `Deprecated` declaration for the contradictory /
/// duplicate rules: the replacement's identity, or none for a
/// single-form item.
fn disposition_key(declaration: &DeprecatedDeclaration) -> Option<IdentityKey> {
    declaration.replacement.as_ref().map(|r| identity_key(r))
}

/// Two dispositions are contradictory: two distinct replacement
/// identities, or a replacement part against a single-form item without one.
fn contradictory(a: &DeprecatedDeclaration, b: &DeprecatedDeclaration) -> bool {
    match (disposition_key(a), disposition_key(b)) {
        (Some(x), Some(y)) => x != y,
        (Some(_), None) | (None, Some(_)) => true,
        (None, None) => false,
    }
}

/// Two dispositions are identical (rows 9/10): same replacement identity or
/// both single-form.
fn same_disposition(a: &DeprecatedDeclaration, b: &DeprecatedDeclaration) -> bool {
    disposition_key(a) == disposition_key(b)
}

fn check_collisions(
    positions: &[TermPosition],
    declarations: &[DeprecatedDeclaration],
    findings: &mut Vec<GlossaryFinding>,
) {
    let grouped = Positions::new(positions);

    // Group declarations by declared-term identity key, preserving order.
    let mut declarations_by_key: BTreeMap<IdentityKey, Vec<&DeprecatedDeclaration>> =
        BTreeMap::new();
    for declaration in declarations {
        declarations_by_key
            .entry(identity_key(&declaration.declared))
            .or_default()
            .push(declaration);
    }

    for group in grouped.by_key.values() {
        // Rows operate on unordered pairs within each identity-key group;
        // `a` and `b` are in document order, so `b` is the later position
        // (the finding's location).
        for i in 0..group.len() {
            for j in (i + 1)..group.len() {
                let (a, b) = (group[i], group[j]);
                match (a.role, b.role) {
                    // Row 1: two identical canonical terms.
                    (TermRole::Canonical, TermRole::Canonical) => findings.push(pair_finding(
                        GlossarySeverity::Error,
                        codes::DUPLICATE_CANONICAL,
                        a,
                        b,
                    )),
                    // Row 2: an alias identical to any canonical term,
                    // including its own entry's.
                    (TermRole::Alias, TermRole::Canonical)
                    | (TermRole::Canonical, TermRole::Alias) => findings.push(pair_finding(
                        GlossarySeverity::Error,
                        codes::ALIAS_COLLIDES_CANONICAL,
                        a,
                        b,
                    )),
                    // Rows 3/4: the same alias within one entry or in two
                    // different entries — both errors.
                    (TermRole::Alias, TermRole::Alias) => {
                        let code = if a.entry_index == b.entry_index {
                            codes::DUPLICATE_ALIAS_ENTRY
                        } else {
                            codes::DUPLICATE_ALIAS_GLOBAL
                        };
                        findings.push(pair_finding(GlossarySeverity::Error, code, a, b));
                    }
                    // Rows 6/14: a declared deprecated term identical to an
                    // alias (own or another entry) — one warning per
                    // unordered collision pair.
                    (TermRole::DeprecatedOld, TermRole::Alias)
                    | (TermRole::Alias, TermRole::DeprecatedOld) => findings.push(pair_finding(
                        GlossarySeverity::Warning,
                        codes::DEPRECATED_COLLIDES_ALIAS,
                        a,
                        b,
                    )),
                    // Row 12's canonical and alias sub-cases: a Historical
                    // item identical to any canonical term or alias.
                    (TermRole::Historical, TermRole::Canonical)
                    | (TermRole::Canonical, TermRole::Historical)
                    | (TermRole::Historical, TermRole::Alias)
                    | (TermRole::Alias, TermRole::Historical) => findings.push(pair_finding(
                        GlossarySeverity::Warning,
                        codes::HISTORICAL_COLLIDES,
                        a,
                        b,
                    )),
                    // Rows 11/12's shared pair: a declared deprecated term
                    // identical to a Historical item — one warning per
                    // unordered collision pair, carrying the row-11 code
                    // that names both roles.
                    (TermRole::Historical, TermRole::DeprecatedOld)
                    | (TermRole::DeprecatedOld, TermRole::Historical) => {
                        findings.push(pair_finding(
                            GlossarySeverity::Warning,
                            codes::DEPRECATED_COLLIDES_HISTORICAL,
                            a,
                            b,
                        ));
                    }
                    // Row 13: two identical Historical items.
                    (TermRole::Historical, TermRole::Historical) => findings.push(pair_finding(
                        GlossarySeverity::Warning,
                        codes::DUPLICATE_HISTORICAL,
                        a,
                        b,
                    )),
                    // Row 5 (deprecated-vs-canonical) and the declared-term
                    // pairs among DeprecatedOld positions (rows 7–10) are
                    // handled through the declarations below so the
                    // declared term is compared once per item, not once per
                    // parsed part.
                    _ => {}
                }
            }
        }
    }

    // Row 5: a declared deprecated term identical to another entry's
    // canonical term, or to its own entry's canonical term.
    // Row 11/12's shared pair is handled above via positions; here the
    // declared terms collide with canonicals through the declarations so
    // the replacement part of the same item never creates a phantom
    // declared-term collision.
    for declarations in declarations_by_key.values() {
        for declaration in declarations {
            let key = identity_key(&declaration.declared);
            if let Some(canonicals) = grouped.by_key.get(&key) {
                for canonical in canonicals {
                    if canonical.role == TermRole::Canonical {
                        findings.push(declaration_pair_finding(
                            GlossarySeverity::Error,
                            codes::DEPRECATED_COLLIDES_CANONICAL,
                            declaration,
                            canonical,
                        ));
                    }
                }
            }
        }
    }

    // Rows 7–10: replacement dispositions over declarations sharing a
    // declared-term identity key.
    for declarations in declarations_by_key.values() {
        for i in 0..declarations.len() {
            for j in (i + 1)..declarations.len() {
                let (a, b) = (declarations[i], declarations[j]);
                let (first, second) = if a.line <= b.line { (a, b) } else { (b, a) };
                let situation = if a.entry_index == b.entry_index {
                    // Row 7: contradictory replacements within one entry,
                    // using the same definition the architecture gives for
                    // cross-entry cases (two different replacement identities,
                    // or a replacement part against a single-form item).
                    // Row 9: exact duplicates within one entry.
                    if contradictory(a, b) {
                        Some((
                            GlossarySeverity::Error,
                            codes::CONTRADICTORY_REPLACEMENT_ENTRY,
                        ))
                    } else if same_disposition(a, b) {
                        Some((GlossarySeverity::Warning, codes::DUPLICATE_DEPRECATED_GROUP))
                    } else {
                        None
                    }
                } else {
                    // Row 8: contradictory dispositions across entries.
                    // Row 10: identical declarations across entries.
                    if contradictory(a, b) {
                        Some((
                            GlossarySeverity::Error,
                            codes::CONTRADICTORY_REPLACEMENT_GLOBAL,
                        ))
                    } else if same_disposition(a, b) {
                        Some((
                            GlossarySeverity::Warning,
                            codes::DUPLICATE_DEPRECATED_GLOBAL,
                        ))
                    } else {
                        None
                    }
                };
                if let Some((severity, code)) = situation {
                    findings.push(GlossaryFinding::new(
                        severity,
                        code,
                        format!(
                            "the deprecated term `{}` (line {}) and the deprecated term `{}` (line {}) have {} replacement dispositions",
                            first.declared,
                            first.line,
                            second.declared,
                            second.line,
                            if contradictory(first, second) {
                                "contradictory"
                            } else {
                                "identical"
                            }
                        ),
                        super::findings::Location::at(second.line),
                    ));
                }
            }
        }
    }

    // Row 15: terms distinct under identity but equal case-insensitively —
    // one finding per folded-key group with more than one distinct identity
    // key, naming all raw variants.
    let mut folded_groups: BTreeMap<FoldedKey, Vec<&TermPosition>> = BTreeMap::new();
    for position in positions {
        folded_groups
            .entry(folded_key(&identity_key(&position.raw)))
            .or_default()
            .push(position);
    }
    for group in folded_groups.values() {
        let mut distinct: Vec<&TermPosition> = Vec::new();
        for position in group {
            if !distinct
                .iter()
                .any(|seen| identity_key(&seen.raw) == identity_key(&position.raw))
            {
                distinct.push(position);
            }
        }
        if distinct.len() < 2 {
            continue;
        }
        let variants: Vec<String> = distinct
            .iter()
            .map(|position| format!("`{}` (line {})", position.raw, position.line))
            .collect();
        let latest = group.iter().map(|p| p.line).max().expect("non-empty group");
        findings.push(GlossaryFinding::new(
            GlossarySeverity::Info,
            codes::CASE_VARIANT_TERMS,
            format!("terms differ only by case: {}", variants.join(", ")),
            super::findings::Location::at(latest),
        ));
    }
}

/// A collision finding between two term positions.
fn pair_finding(
    severity: GlossarySeverity,
    code: &'static str,
    a: &TermPosition,
    b: &TermPosition,
) -> GlossaryFinding {
    GlossaryFinding::new(
        severity,
        code,
        format!(
            "the {} `{}` (line {}) is identical to the {} `{}` (line {})",
            a.role.name(),
            a.raw,
            a.line,
            b.role.name(),
            b.raw,
            b.line
        ),
        super::findings::Location::at(b.line),
    )
}

/// A collision finding between a declared deprecated term and another
/// position.
fn declaration_pair_finding(
    severity: GlossarySeverity,
    code: &'static str,
    declaration: &DeprecatedDeclaration,
    other: &TermPosition,
) -> GlossaryFinding {
    let (first, second) = if declaration.line <= other.line {
        (declaration.line, other.line)
    } else {
        (other.line, declaration.line)
    };
    GlossaryFinding::new(
        severity,
        code,
        format!(
            "the deprecated term `{}` (line {}) is identical to the {} `{}` (line {})",
            declaration.declared,
            first,
            other.role.name(),
            other.raw,
            second
        ),
        super::findings::Location::at(second),
    )
}

/// Row 25: a `Deprecated` replacement must resolve to an existing canonical
/// term (per item).
fn check_replacement_resolution(
    positions: &[TermPosition],
    declarations: &[DeprecatedDeclaration],
    findings: &mut Vec<GlossaryFinding>,
) {
    let canonical_keys: Vec<IdentityKey> = positions
        .iter()
        .filter(|position| position.role == TermRole::Canonical)
        .map(|position| identity_key(&position.raw))
        .collect();
    for declaration in declarations {
        let Some(replacement) = &declaration.replacement else {
            continue;
        };
        let key = identity_key(replacement);
        if !canonical_keys.contains(&key) {
            findings.push(GlossaryFinding::new(
                GlossarySeverity::Error,
                codes::UNRESOLVED_REPLACEMENT,
                format!(
                    "the deprecated term `{}` is replaced by `{}`, which is not an existing canonical term",
                    declaration.declared, replacement
                ),
                super::findings::Location::at(declaration.line),
            ));
        }
    }
}

/// A `[[...]]` reference token: the text between the brackets and the byte
/// offset where the token started.
struct Reference {
    text: String,
}

/// Scans a text for `[[...]]` references (A.6): non-greedy, the first `]]`
/// ends the token, no nesting.
fn references_in(text: &str) -> Vec<Reference> {
    let mut references = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        match after.find("]]") {
            Some(end) => {
                references.push(Reference {
                    text: after[..end].to_string(),
                });
                rest = &after[end + 2..];
            }
            None => break,
        }
    }
    references
}

/// The A.6 reference check: recognised only in `Related` list items; each
/// token must match exactly one existing canonical term.
fn check_references(document: &GlossaryDocument, findings: &mut Vec<GlossaryFinding>) {
    let canonical_keys: Vec<IdentityKey> = document
        .entries
        .iter()
        .map(|entry| identity_key(&entry.canonical_raw))
        .collect();
    for entry in &document.entries {
        for section in &entry.sections {
            if section.kind != SectionKind::Known(Vocabulary::Related) {
                continue;
            }
            for item in &section.items {
                for reference in references_in(&item.text) {
                    let key = identity_key(&reference.text);
                    let matches = canonical_keys
                        .iter()
                        .filter(|candidate| **candidate == key)
                        .count();
                    if matches != 1 {
                        findings.push(GlossaryFinding::new(
                            GlossarySeverity::Error,
                            codes::UNRESOLVED_REFERENCE,
                            format!(
                                "the reference `[[{}]]` does not match exactly one canonical term",
                                reference.text
                            ),
                            super::findings::Location::at(item.start_line),
                        ));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_non_greedy_and_do_not_nest() {
        let references = references_in("see [[A]] and [[B]]");
        let texts: Vec<&str> = references.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["A", "B"]);

        // The first `]]` ends the token; `[[a[[b]]` yields `a[[b`.
        let references = references_in("[[a[[b]]");
        assert_eq!(references.len(), 1);
        assert_eq!(references[0].text, "a[[b");

        assert!(references_in("no references").is_empty());
        assert!(references_in("[[unclosed").is_empty());
    }
}
