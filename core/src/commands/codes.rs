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

// Generation-engine codes (§11.8, §12.3–§12.5, §13.2, §16.1).
pub const RECORD_NOT_UNDER_STYLES_PATH: &str = "RECORD_NOT_UNDER_STYLES_PATH";
pub const RETAINED_OUTSIDE_STYLES_PATH: &str = "RETAINED_OUTSIDE_STYLES_PATH";
pub const CONFLICTING_VALE_PARAMETERS: &str = "CONFLICTING_VALE_PARAMETERS";
pub const UNOWNED_PATH: &str = "UNOWNED_PATH";
pub const ROLLBACK_INCOMPLETE: &str = "ROLLBACK_INCOMPLETE";
pub const UNRECOGNISABLE_STAGING_ENTRY: &str = "UNRECOGNISABLE_STAGING_ENTRY";
pub const FILESYSTEM_ERROR: &str = "FILESYSTEM_ERROR";
pub const NON_REGULAR_PATH: &str = "NON_REGULAR_PATH";
pub const VALE_OUT_OF_SCOPE: &str = "VALE_OUT_OF_SCOPE";
pub const VALE_ZERO_RULES: &str = "VALE_ZERO_RULES";
pub const VALE_DISCONTINUE_NOOP: &str = "VALE_DISCONTINUE_NOOP";
pub const ARTEFACT_CONFLICT: &str = "ARTEFACT_CONFLICT";

// Internal initialisation (§8.4, §6.6): refusal and transport codes; the
// probe and staging failures reuse the filesystem codes above. The
// non-regular canonical-path condition carries the established canonical
// spelling used by the canonical-file observation edges.
pub const NON_REGULAR_CANONICAL_PATH: &str = "NON_REGULAR_CANONICAL_PATH";
pub const ALREADY_INITIALISED: &str = "ALREADY_INITIALISED";
pub const ALREADY_EXISTS: &str = "ALREADY_EXISTS";
pub const RETENTION_REQUIRES_OVERRIDE: &str = "RETENTION_REQUIRES_OVERRIDE";
pub const RETENTION_WITHOUT_EXISTING_GOVERNANCE: &str = "RETENTION_WITHOUT_EXISTING_GOVERNANCE";
pub const TRANSPORT_SIZE_EXCEEDED: &str = "TRANSPORT_SIZE_EXCEEDED";
pub const MALFORMED_FRAME: &str = "MALFORMED_FRAME";
pub const GOVERNANCE_MARKER_MISSING: &str = "GOVERNANCE_MARKER_MISSING";
pub const EMPTY_GOVERNANCE_STREAM: &str = "EMPTY_GOVERNANCE_STREAM";
pub const STAGING_CLEANUP_INCOMPLETE: &str = "STAGING_CLEANUP_INCOMPLETE";

// Approved migration (§15.3): the refusal matrix, the positional-input
// contract and the applied-step note. The version-state refusals reuse
// `SCHEMA_VERSION_NEWER` and `UNKNOWN_SCHEMA_VERSION`; manifest
// invalidity, filesystem conditions and staging reuse the spellings above
// and the manifest codes.
pub const MIGRATION_NOT_NEEDED: &str = "MIGRATION_NOT_NEEDED";
pub const MIGRATION_INPUT_MISSING: &str = "MIGRATION_INPUT_MISSING";
pub const MIGRATION_INPUT_NOT_CANONICAL: &str = "MIGRATION_INPUT_NOT_CANONICAL";
pub const MIGRATION_INPUT_SCOPE: &str = "MIGRATION_INPUT_SCOPE";
pub const MIGRATION_TRANSFORM_FAILED: &str = "MIGRATION_TRANSFORM_FAILED";
pub const MIGRATION_APPLIED: &str = "MIGRATION_APPLIED";
pub const MIGRATION_TABLE_MALFORMED: &str = "MIGRATION_TABLE_MALFORMED";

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
