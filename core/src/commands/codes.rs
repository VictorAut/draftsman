//! Command-level finding codes (Appendix B.2): the fixed Appendix B
//! spellings this build reports, plus the additive codes the manifest
//! states, canonical-file edges and operation-time path checks introduce.
//! Codes evolve additively (B.4); integrations treat unknown codes
//! generically.

// Fixed Appendix B codes (status staleness and the recorded style
// directory; `NOT_INITIALISED` is constructed by the shared prelude
// helpers).
pub const INPUTS_CHANGED: &str = "INPUTS_CHANGED";
pub const GENERATOR_VERSION_MISMATCH: &str = "GENERATOR_VERSION_MISMATCH";
pub const RECORDED_STYLES_PATH: &str = "RECORDED_STYLES_PATH";

// Manifest version-gate states (§12.2 rules 3–5).
pub const SCHEMA_VERSION_NEWER: &str = "SCHEMA_VERSION_NEWER";
pub const MIGRATION_GATED: &str = "MIGRATION_GATED";
pub const UNKNOWN_SCHEMA_VERSION: &str = "UNKNOWN_SCHEMA_VERSION";

// Canonical-file observation edges (§11.5 edge 5).
pub const CANONICAL_FILE_MISSING: &str = "CANONICAL_FILE_MISSING";
pub const CANONICAL_FILE_UNREADABLE: &str = "CANONICAL_FILE_UNREADABLE";

// Artefact observation (§11.5 edge 8) and recorded-path path checks
// (§12.3).
pub const NON_REGULAR_ARTEFACT: &str = "NON_REGULAR_ARTEFACT";
pub const ARTEFACT_UNREADABLE: &str = "ARTEFACT_UNREADABLE";
pub const DUPLICATE_RECORDED_PATH: &str = "DUPLICATE_RECORDED_PATH";
pub const EXCLUDED_RECORDED_PATH: &str = "EXCLUDED_RECORDED_PATH";
pub const RECORDED_PATH_ESCAPES_ROOT: &str = "RECORDED_PATH_ESCAPES_ROOT";
pub const RECORDED_PATH_WALK_ERROR: &str = "RECORDED_PATH_WALK_ERROR";
pub const INVALID_STYLES_PATH: &str = "INVALID_STYLES_PATH";

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixed Appendix B spellings are contract tokens: a spelling
    /// change is a breaking change, so the exact strings are pinned here.
    #[test]
    fn the_fixed_appendix_b_spellings_are_pinned() {
        assert_eq!(INPUTS_CHANGED, "INPUTS_CHANGED");
        assert_eq!(GENERATOR_VERSION_MISMATCH, "GENERATOR_VERSION_MISMATCH");
        assert_eq!(RECORDED_STYLES_PATH, "RECORDED_STYLES_PATH");
    }
}
