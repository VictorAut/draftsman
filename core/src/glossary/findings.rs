//! Glossary findings (Appendix B.2): the library's own finding struct with the
//! Appendix B.2 fields, converted into the envelope type by the command
//! wiring. All glossary findings are `glossary`-domain; codes evolve
//! additively (B.4).

/// A finding severity (Appendix B.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlossarySeverity {
    Error,
    Warning,
    Info,
}

impl GlossarySeverity {
    /// The envelope vocabulary string (B.2).
    pub fn as_str(self) -> &'static str {
        match self {
            GlossarySeverity::Error => "error",
            GlossarySeverity::Warning => "warning",
            GlossarySeverity::Info => "info",
        }
    }
}

/// A finding location (Appendix B.2): the project-root-relative canonical path
/// plus the 1-based line of the offending construct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    pub line: u32,
}

impl Location {
    pub fn at(line: u32) -> Self {
        Location { line }
    }
}

/// The project-root-relative canonical glossary path used in locations
/// `.draftsman/glossary.md:<line>`: the unambiguous project-root-relative form.
pub const GLOSSARY_PATH: &str = ".draftsman/glossary.md";

/// A structured glossary finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlossaryFinding {
    pub severity: GlossarySeverity,
    pub code: &'static str,
    pub message: String,
    pub location: Location,
}

impl GlossaryFinding {
    pub fn new(
        severity: GlossarySeverity,
        code: &'static str,
        message: impl Into<String>,
        location: Location,
    ) -> Self {
        GlossaryFinding {
            severity,
            code,
            message: message.into(),
            location,
        }
    }

    /// The rendered location string (`<path>:<line>`).
    pub fn location_text(&self) -> String {
        format!("{}:{}", GLOSSARY_PATH, self.location.line)
    }
}

/// Stable finding codes — one per Appendix A.4 collision-table row plus
/// the additional codes required by A.1–A.3, A.6 and §11.5.
pub mod codes {
    // A.4 collision-table rows.
    pub const DUPLICATE_CANONICAL: &str = "DUPLICATE_CANONICAL";
    pub const ALIAS_COLLIDES_CANONICAL: &str = "ALIAS_COLLIDES_CANONICAL";
    pub const DUPLICATE_ALIAS_ENTRY: &str = "DUPLICATE_ALIAS_ENTRY";
    pub const DUPLICATE_ALIAS_GLOBAL: &str = "DUPLICATE_ALIAS_GLOBAL";
    pub const DEPRECATED_COLLIDES_CANONICAL: &str = "DEPRECATED_COLLIDES_CANONICAL";
    pub const DEPRECATED_COLLIDES_ALIAS: &str = "DEPRECATED_COLLIDES_ALIAS";
    pub const CONTRADICTORY_REPLACEMENT_ENTRY: &str = "CONTRADICTORY_REPLACEMENT_ENTRY";
    pub const CONTRADICTORY_REPLACEMENT_GLOBAL: &str = "CONTRADICTORY_REPLACEMENT_GLOBAL";
    pub const DUPLICATE_DEPRECATED_GROUP: &str = "DUPLICATE_DEPRECATED_GROUP";
    pub const DUPLICATE_DEPRECATED_GLOBAL: &str = "DUPLICATE_DEPRECATED_GLOBAL";
    pub const DEPRECATED_COLLIDES_HISTORICAL: &str = "DEPRECATED_COLLIDES_HISTORICAL";
    pub const HISTORICAL_COLLIDES: &str = "HISTORICAL_COLLIDES";
    pub const DUPLICATE_HISTORICAL: &str = "DUPLICATE_HISTORICAL";
    pub const CASE_VARIANT_TERMS: &str = "CASE_VARIANT_TERMS";
    pub const MISSING_DEFINITION: &str = "MISSING_DEFINITION";
    pub const TERM_ESCAPING_VIOLATION: &str = "TERM_ESCAPING_VIOLATION";
    pub const DUPLICATE_SECTION: &str = "DUPLICATE_SECTION";
    pub const MULTILINE_TERM_ITEM: &str = "MULTILINE_TERM_ITEM";
    pub const EMPTY_REPLACEMENT: &str = "EMPTY_REPLACEMENT";
    pub const ABSORBED_PROSE: &str = "ABSORBED_PROSE";
    pub const TERM_SECTION_NON_LIST: &str = "TERM_SECTION_NON_LIST";
    pub const UNCLOSED_FENCE: &str = "UNCLOSED_FENCE";
    pub const UNRESOLVED_REPLACEMENT: &str = "UNRESOLVED_REPLACEMENT";
    pub const HISTORICAL_EXACT_ARROW: &str = "HISTORICAL_EXACT_ARROW";
    pub const HISTORICAL_ARROWLIKE: &str = "HISTORICAL_ARROWLIKE";
    pub const DEPRECATED_ARROWLIKE: &str = "DEPRECATED_ARROWLIKE";

    // Additional codes outside the collision table.
    pub const INVALID_ENCODING: &str = "INVALID_ENCODING";
    pub const SECTION_CASE_NEAR_MISS: &str = "SECTION_CASE_NEAR_MISS";
    pub const EMPTY_GLOSSARY: &str = "EMPTY_GLOSSARY";
    pub const UNRESOLVED_REFERENCE: &str = "UNRESOLVED_REFERENCE";
    pub const MISSING_GLOSSARY: &str = "MISSING_GLOSSARY";
    // Wiring-level codes for the §11.5 edges and the §11.7 manifest rule.
    pub const INVALID_MANIFEST: &str = "INVALID_MANIFEST";
    pub const GLOSSARY_UNREADABLE: &str = "GLOSSARY_UNREADABLE";
    pub const MANIFEST_UNREADABLE: &str = "MANIFEST_UNREADABLE";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severities_render_the_envelope_vocabulary() {
        assert_eq!(GlossarySeverity::Error.as_str(), "error");
        assert_eq!(GlossarySeverity::Warning.as_str(), "warning");
        assert_eq!(GlossarySeverity::Info.as_str(), "info");
    }

    #[test]
    fn the_location_renders_as_the_canonical_path_and_line() {
        let finding = GlossaryFinding::new(
            GlossarySeverity::Error,
            codes::DUPLICATE_CANONICAL,
            "message",
            Location::at(7),
        );
        assert_eq!(finding.location_text(), ".draftsman/glossary.md:7");
    }
}
