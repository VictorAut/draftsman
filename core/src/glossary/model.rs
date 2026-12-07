//! Parsed data model (Appendix A): pure data, no I/O. Text fields are raw and
//! unrendered, verbatim.

use super::findings::GlossaryFinding;

/// The seven known section names (A.2). `Definition` is required; the rest
/// are optional.
pub const VOCABULARY: [&str; 7] = [
    "Definition",
    "Aliases",
    "Deprecated",
    "Historical",
    "Context",
    "Usage",
    "Related",
];

/// A vocabulary section name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vocabulary {
    Definition,
    Aliases,
    Deprecated,
    Historical,
    Context,
    Usage,
    Related,
}

impl Vocabulary {
    /// The exact section name (A.2 matching is case-sensitive after trim).
    pub fn name(self) -> &'static str {
        match self {
            Vocabulary::Definition => "Definition",
            Vocabulary::Aliases => "Aliases",
            Vocabulary::Deprecated => "Deprecated",
            Vocabulary::Historical => "Historical",
            Vocabulary::Context => "Context",
            Vocabulary::Usage => "Usage",
            Vocabulary::Related => "Related",
        }
    }

    /// The vocabulary name matching `text` exactly, if any.
    pub fn from_exact_name(text: &str) -> Option<Vocabulary> {
        VOCABULARY
            .iter()
            .position(|name| *name == text)
            .and_then(|index| Vocabulary::all().get(index).copied())
    }

    pub(crate) fn all() -> &'static [Vocabulary] {
        &[
            Vocabulary::Definition,
            Vocabulary::Aliases,
            Vocabulary::Deprecated,
            Vocabulary::Historical,
            Vocabulary::Context,
            Vocabulary::Usage,
            Vocabulary::Related,
        ]
    }

    pub fn is_term_section(self) -> bool {
        matches!(
            self,
            Vocabulary::Aliases | Vocabulary::Deprecated | Vocabulary::Historical
        )
    }
}

/// How a parsed H3 section relates to the vocabulary (Appendix A.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    /// An exact case-sensitive vocabulary match.
    Known(Vocabulary),
    /// Matches a vocabulary name under A.4 case folding but not exactly:
    /// warning + treated as unknown.
    NearMiss,
    /// Unknown supplementary section: preserved verbatim, never a finding.
    Unknown,
}

/// A verbatim prose line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProseLine {
    pub line: u32,
    pub text: String,
}

/// A parsed unordered list item (raw text; continuations joined with `\n`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    /// Raw, unrendered item text: the bullet text plus continuation lines,
    /// joined with `\n`.
    pub text: String,
    /// The 0-based column of the bullet character.
    pub bullet_column: u32,
    /// 1-based start line; findings' location line.
    pub start_line: u32,
    pub end_line: u32,
    pub is_multi_line: bool,
}

/// A parsed H3 section.
#[derive(Debug, Clone)]
pub struct Section {
    /// H3 heading text, trimmed (raw, unrendered).
    pub name_raw: String,
    pub kind: SectionKind,
    /// Term sections and `Related`: parsed list items in document order.
    pub items: Vec<ListItem>,
    /// Non-list content, verbatim.
    pub prose: Vec<ProseLine>,
    /// 1-based line of the section heading.
    pub start_line: u32,
}

/// A parsed entry (from a level-2 heading to the next one or EOF).
#[derive(Debug, Clone)]
pub struct Entry {
    /// H2 heading text, trimmed (raw, unrendered).
    pub canonical_raw: String,
    /// 1-based line of the entry heading.
    pub heading_line: u32,
    /// Between `##` and the first `###`: preserved verbatim, never
    /// satisfies `Definition`.
    pub preamble: Vec<ProseLine>,
    /// All sections in document order, unknowns included.
    pub sections: Vec<Section>,
}

/// The parsed document.
#[derive(Debug, Clone)]
pub struct GlossaryDocument {
    pub entries: Vec<Entry>,
    /// Before the first `##`; preserved, carries no entry meaning.
    pub doc_preamble: Vec<ProseLine>,
}

/// Every parsed term position (A.5 scope), produced by term extraction
/// (Appendix A).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermRole {
    Canonical,
    Alias,
    DeprecatedOld,
    DeprecatedReplacement,
    Historical,
}

impl TermRole {
    /// The human-readable role name used in violation messages (A.4 row 23:
    /// the position is named in the message).
    pub fn name(&self) -> &'static str {
        match self {
            TermRole::Canonical => "canonical term",
            TermRole::Alias => "alias",
            TermRole::DeprecatedOld => "deprecated term",
            TermRole::DeprecatedReplacement => "deprecated replacement",
            TermRole::Historical => "historical term",
        }
    }
}

/// One parsed term occurrence with its role and position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermPosition {
    pub role: TermRole,
    /// Trimmed item/part text, verbatim.
    pub raw: String,
    /// Index into `GlossaryDocument::entries`.
    pub entry_index: usize,
    /// 1-based line of the item (or heading, for the canonical term).
    pub line: u32,
}

/// The outcome of parsing the source (Appendix A).
#[derive(Debug)]
pub struct ParseOutcome {
    /// `None` only when the source is not valid UTF-8.
    pub document: Option<GlossaryDocument>,
    pub findings: Vec<GlossaryFinding>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vocabulary_names_match_exactly_and_case_sensitively() {
        assert_eq!(
            Vocabulary::from_exact_name("Aliases"),
            Some(Vocabulary::Aliases)
        );
        assert_eq!(Vocabulary::from_exact_name("aliases"), None);
        assert_eq!(Vocabulary::from_exact_name("ALIASES"), None);
        assert_eq!(Vocabulary::from_exact_name(" Aliases"), None);
    }

    #[test]
    fn the_three_term_sections_are_recognised() {
        assert!(Vocabulary::Aliases.is_term_section());
        assert!(Vocabulary::Deprecated.is_term_section());
        assert!(Vocabulary::Historical.is_term_section());
        assert!(!Vocabulary::Related.is_term_section());
        assert!(!Vocabulary::Definition.is_term_section());
    }

    #[test]
    fn roles_name_themselves_for_messages() {
        assert_eq!(TermRole::Canonical.name(), "canonical term");
        assert_eq!(TermRole::DeprecatedOld.name(), "deprecated term");
        assert_eq!(
            TermRole::DeprecatedReplacement.name(),
            "deprecated replacement"
        );
        assert_eq!(TermRole::Historical.name(), "historical term");
        assert_eq!(TermRole::Alias.name(), "alias");
    }
}
