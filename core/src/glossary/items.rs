//! Term extraction (architecture A.3, A.5): produces every parsed
//! term position from the parsed document, with the Deprecated split, the
//! arrow-like rules and the A.5 escaping constraints.
//!
//! Per the collision rule for malformed items, structurally invalid items
//! (multi-line items, empty-replacement
//! items) contribute no term to collision analysis; all other error/warning
//! positions still contribute their parsed term so collision checks remain
//! mechanical over everything parseable.

use super::codes;
use super::findings::{GlossaryFinding, GlossarySeverity};
use super::model::{GlossaryDocument, ListItem, SectionKind, TermPosition, TermRole, Vocabulary};
use super::source::trim_white_space;

/// The exact replacement-form arrow (A.3): U+2192 with single spaces on
/// both sides.
pub const EXACT_ARROW: &str = " \u{2192} ";

/// The fixed, documented set of arrow-like sequences (A.3), exact form
/// first: the exact ` → `, the bare `→`, and the ASCII sequences ` -> `,
/// ` => `, ` <- `, ` --> `, ` ==> `.
const ARROWLIKE_SEQUENCES: [&str; 7] = [
    EXACT_ARROW,
    "\u{2192}",
    " -> ",
    " => ",
    " <- ",
    " --> ",
    " ==> ",
];

/// The extraction result: every parsed term position plus the item-level
/// findings.
#[derive(Debug, Default)]
pub struct Extracted {
    pub positions: Vec<TermPosition>,
    pub findings: Vec<GlossaryFinding>,
    /// One record per parsed `Deprecated` item (for the A.4 rows 7–10
    /// replacement-disposition rules).
    pub deprecated_declarations: Vec<DeprecatedDeclaration>,
}

/// A parsed `Deprecated` item's declaration (A.3): the declared deprecated
/// term (a single-form item's text, or an arrow-form item's old part) and
/// the replacement disposition.
#[derive(Debug, Clone)]
pub struct DeprecatedDeclaration {
    pub entry_index: usize,
    /// 1-based line of the item.
    pub line: u32,
    /// The declared deprecated term, verbatim after trimming.
    pub declared: String,
    /// The replacement term, when the item is in the arrow form.
    pub replacement: Option<String>,
}

/// Extracts term positions from the document (A.3).
pub fn extract(document: &GlossaryDocument) -> Extracted {
    let mut extracted = Extracted::default();
    for (entry_index, entry) in document.entries.iter().enumerate() {
        extracted.push_term(
            TermRole::Canonical,
            entry.canonical_raw.clone(),
            entry_index,
            entry.heading_line,
        );
        for section in &entry.sections {
            if let SectionKind::Known(vocabulary) = section.kind {
                let kind = match vocabulary {
                    Vocabulary::Aliases => Some(TermItemKind::Alias),
                    Vocabulary::Deprecated => Some(TermItemKind::Deprecated),
                    Vocabulary::Historical => Some(TermItemKind::Historical),
                    Vocabulary::Definition
                    | Vocabulary::Context
                    | Vocabulary::Usage
                    | Vocabulary::Related => None,
                };
                if let Some(kind) = kind {
                    for item in &section.items {
                        extract_item(item, entry_index, &kind, &mut extracted);
                    }
                }
            }
        }
    }
    extracted
}

/// How a term-section item is interpreted (A.3).
enum TermItemKind {
    Alias,
    Deprecated,
    Historical,
}

impl Extracted {
    /// Pushes a term position and runs the A.5 escaping constraints on it,
    /// emitting one finding per violated constraint.
    fn push_term(&mut self, role: TermRole, raw: String, entry_index: usize, line: u32) {
        let position = TermPosition {
            role,
            raw,
            entry_index,
            line,
        };
        self.check_a5(&position);
        self.positions.push(position);
    }

    fn push_finding(
        &mut self,
        severity: GlossarySeverity,
        code: &'static str,
        message: impl Into<String>,
        line: u32,
    ) {
        self.findings.push(GlossaryFinding::new(
            severity,
            code,
            message,
            super::findings::Location::at(line),
        ));
    }

    /// The A.5 escaping constraints at a parsed term position: non-empty
    /// after trim; single line; not beginning with `#`; not containing the
    /// exact ` → ` (canonical/alias only); not containing `]]`; no C0
    /// control characters (a literal TAB inside a term is an error).
    fn check_a5(&mut self, position: &TermPosition) {
        let role = position.role;
        let raw = &position.raw;
        let line = position.line;
        let position_name = role.name();

        if raw.is_empty() {
            self.push_finding(
                GlossarySeverity::Error,
                codes::TERM_ESCAPING_VIOLATION,
                format!("the {position_name} is empty"),
                line,
            );
        }
        // Single line: guaranteed for extracted terms (multi-line items
        // contribute no term); checked defensively so the constraint is
        // mechanical wherever a position arises.
        if raw.contains('\n') || raw.contains('\r') {
            self.push_finding(
                GlossarySeverity::Error,
                codes::TERM_ESCAPING_VIOLATION,
                format!("the {position_name} spans multiple lines"),
                line,
            );
        }
        if raw.starts_with('#') {
            self.push_finding(
                GlossarySeverity::Error,
                codes::TERM_ESCAPING_VIOLATION,
                format!("the {position_name} begins with `#`"),
                line,
            );
        }
        // The ` → ` prohibition applies to canonical and alias positions
        // only; Deprecated/Historical arrows are governed by the arrow
        // rules (A.4 row 23's parenthetical).
        if matches!(role, TermRole::Canonical | TermRole::Alias) && raw.contains(EXACT_ARROW) {
            self.push_finding(
                GlossarySeverity::Error,
                codes::TERM_ESCAPING_VIOLATION,
                format!("the {position_name} contains the ` → ` sequence"),
                line,
            );
        }
        if raw.contains("]]") {
            self.push_finding(
                GlossarySeverity::Error,
                codes::TERM_ESCAPING_VIOLATION,
                format!("the {position_name} contains `]]`"),
                line,
            );
        }
        if raw.chars().any(|c| (c as u32) <= 0x1F) {
            self.push_finding(
                GlossarySeverity::Error,
                codes::TERM_ESCAPING_VIOLATION,
                format!("the {position_name} contains a control character"),
                line,
            );
        }
    }
}

/// Extracts one item's term(s) with the A.3/A.5 rules.
fn extract_item(
    item: &ListItem,
    entry_index: usize,
    kind: &TermItemKind,
    extracted: &mut Extracted,
) {
    // A multi-line term item yields the error at parse time and no parsed
    // term (no cascading collision findings from a term that was never
    // validly formed) — Appendix A.1.
    if item.is_multi_line {
        return;
    }
    match kind {
        TermItemKind::Alias => {
            let raw = trim_white_space(&item.text);
            check_absorbed_prose(&raw, item.start_line, "an alias", extracted);
            extracted.push_term(TermRole::Alias, raw, entry_index, item.start_line);
        }
        TermItemKind::Deprecated => extract_deprecated_item(item, entry_index, extracted),
        TermItemKind::Historical => {
            let raw = trim_white_space(&item.text);
            // An exact ` → ` anywhere in a Historical item is an error; the
            // item's text is still parsed as its term (A.3).
            for occurrence in arrow_occurrences(&item.text) {
                if occurrence.sequence == EXACT_ARROW {
                    extracted.push_finding(
                        GlossarySeverity::Error,
                        codes::HISTORICAL_EXACT_ARROW,
                        "a Historical item contains the exact ` → ` replacement arrow",
                        item.start_line,
                    );
                } else {
                    extracted.push_finding(
                        GlossarySeverity::Warning,
                        codes::HISTORICAL_ARROWLIKE,
                        format!(
                            "a Historical item contains an arrow-like sequence (`{}`); the text is parsed as a term",
                            occurrence.sequence
                        ),
                        item.start_line,
                    );
                }
            }
            check_absorbed_prose(&raw, item.start_line, "a Historical item", extracted);
            extracted.push_term(TermRole::Historical, raw, entry_index, item.start_line);
        }
    }
}

/// Extracts a `Deprecated` item: the first-occurrence ` → ` split on the
/// untrimmed item text, then part-trimming (A.3).
fn extract_deprecated_item(item: &ListItem, entry_index: usize, extracted: &mut Extracted) {
    let text = &item.text;
    let split_index = text.find(EXACT_ARROW);
    let split = split_index.map(|index| {
        let old = text[..index].to_string();
        let replacement = text[index + EXACT_ARROW.len()..].to_string();
        (old, replacement)
    });

    // Arrow-like occurrences that are not the item's valid split point warn,
    // including residual arrows inside a valid split's parts, exact or not.
    for occurrence in arrow_occurrences(text) {
        let is_split_point = split_index
            .is_some_and(|index| occurrence.sequence == EXACT_ARROW && occurrence.offset == index);
        if !is_split_point {
            extracted.push_finding(
                GlossarySeverity::Warning,
                codes::DEPRECATED_ARROWLIKE,
                format!(
                    "a Deprecated item contains an arrow-like sequence (`{}`) that is not the exact ` → ` replacement form",
                    occurrence.sequence
                ),
                item.start_line,
            );
        }
    }

    let Some((old_raw, replacement_raw)) = split else {
        // Single form: the trimmed full text is the declared deprecated term.
        let raw = trim_white_space(text);
        check_absorbed_prose(&raw, item.start_line, "a Deprecated item", extracted);
        extracted.push_term(
            TermRole::DeprecatedOld,
            raw.clone(),
            entry_index,
            item.start_line,
        );
        extracted
            .deprecated_declarations
            .push(DeprecatedDeclaration {
                entry_index,
                line: item.start_line,
                declared: raw,
                replacement: None,
            });
        return;
    };

    let old = trim_white_space(&old_raw);
    let replacement = trim_white_space(&replacement_raw);
    if replacement.is_empty() {
        // A Deprecated item whose replacement side is empty after a valid
        // split is an error and contributes no term; the old part is
        // not parsed either.
        extracted.push_finding(
            GlossarySeverity::Error,
            codes::EMPTY_REPLACEMENT,
            "a Deprecated item has an empty replacement side after the ` → ` split",
            item.start_line,
        );
        return;
    }
    extracted.push_term(
        TermRole::DeprecatedOld,
        old.clone(),
        entry_index,
        item.start_line,
    );
    extracted.push_term(
        TermRole::DeprecatedReplacement,
        replacement.clone(),
        entry_index,
        item.start_line,
    );
    extracted
        .deprecated_declarations
        .push(DeprecatedDeclaration {
            entry_index,
            line: item.start_line,
            declared: old,
            replacement: Some(replacement),
        });
}

/// An arrow-like sequence occurrence in a text.
pub struct ArrowOccurrence {
    pub sequence: &'static str,
    /// Byte offset of the occurrence.
    pub offset: usize,
}

/// Finds all arrow-like sequence occurrences in a text, left to right. The
/// longest applicable sequence wins at each position so ` --> ` is not also
/// reported as ` -> ` at an overlapping offset.
fn arrow_occurrences(text: &str) -> Vec<ArrowOccurrence> {
    let mut occurrences = Vec::new();
    let mut index = 0;
    while index < text.len() {
        let mut matched: Option<&'static str> = None;
        for sequence in ARROWLIKE_SEQUENCES {
            if text[index..].starts_with(sequence)
                && matched.is_none_or(|best| sequence.len() > best.len())
            {
                matched = Some(sequence);
            }
        }
        if let Some(sequence) = matched {
            occurrences.push(ArrowOccurrence {
                sequence,
                offset: index,
            });
            index += sequence.len();
        } else {
            // Advance one character.
            index += 1;
            while index < text.len() && !text.is_char_boundary(index) {
                index += 1;
            }
        }
    }
    occurrences
}

/// The absorbed-prose check (A.4 table): an `Aliases` item, a single-form
/// `Deprecated` item, or a `Historical` item whose trimmed text contains
/// ` — ` (em dash with single spaces) or ends with `.`, `!` or `?` warns;
/// the term is still parsed.
fn check_absorbed_prose(raw: &str, line: u32, position: &str, extracted: &mut Extracted) {
    let absorbed = raw.contains(" \u{2014} ")
        || raw.ends_with('.')
        || raw.ends_with('!')
        || raw.ends_with('?');
    if absorbed {
        extracted.push_finding(
            GlossarySeverity::Warning,
            codes::ABSORBED_PROSE,
            format!("{position} looks like absorbed prose (an em dash or sentence punctuation); the term is still parsed"),
            line,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrowlike_set_is_fixed_and_documented() {
        assert_eq!(
            ARROWLIKE_SEQUENCES,
            [
                " \u{2192} ",
                "\u{2192}",
                " -> ",
                " => ",
                " <- ",
                " --> ",
                " ==> ",
            ]
        );
    }

    #[test]
    fn occurrences_are_found_and_longest_sequence_wins() {
        let occurrences = arrow_occurrences("A --> B");
        assert_eq!(occurrences.len(), 1);
        assert_eq!(occurrences[0].sequence, " --> ");

        let occurrences = arrow_occurrences("A -> B");
        assert_eq!(occurrences.len(), 1);
        assert_eq!(occurrences[0].sequence, " -> ");

        let occurrences = arrow_occurrences("A → B");
        assert_eq!(occurrences.len(), 1);
        assert_eq!(occurrences[0].sequence, " → ");

        assert!(arrow_occurrences("A to B").is_empty());
        assert!(arrow_occurrences("").is_empty());
    }

    #[test]
    fn the_exact_arrow_is_found_at_its_first_occurrence() {
        assert_eq!("A → B → C".find(EXACT_ARROW), Some(1));
        assert_eq!("A→B".find(EXACT_ARROW), None);
        assert_eq!("A →B".find(EXACT_ARROW), None);
    }
}
