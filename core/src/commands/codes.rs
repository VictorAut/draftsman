//! Command-level finding codes (Appendix B.2): the fixed Appendix B
//! spellings this build reports, plus the additive codes the manifest
//! states, canonical-file edges and preserved-record observation introduce.
//! Codes evolve additively (B.4); integrations treat unknown codes
//! generically.

// Fixed Appendix B codes (status staleness; `NOT_INITIALISED` is constructed
// by the shared prelude helpers).
pub const INPUTS_CHANGED: &str = "INPUTS_CHANGED";
pub const GENERATOR_VERSION_MISMATCH: &str = "GENERATOR_VERSION_MISMATCH";

// Manifest version-gate states (§12.2 rules 3–4).
pub const SCHEMA_VERSION_NEWER: &str = "SCHEMA_VERSION_NEWER";
pub const UNKNOWN_SCHEMA_VERSION: &str = "UNKNOWN_SCHEMA_VERSION";

// Canonical-file observation edges (§11.5 edge 5).
pub const CANONICAL_FILE_MISSING: &str = "CANONICAL_FILE_MISSING";
pub const CANONICAL_FILE_UNREADABLE: &str = "CANONICAL_FILE_UNREADABLE";

// Preserved-record observation (§11.5 edge 8) and the observation bound
// (§12.3).
pub const NON_REGULAR_ARTEFACT: &str = "NON_REGULAR_ARTEFACT";
pub const ARTEFACT_UNREADABLE: &str = "ARTEFACT_UNREADABLE";
pub const RECORDED_PATH_WALK_ERROR: &str = "RECORDED_PATH_WALK_ERROR";

// Generation-record write failure (§11.8) and the staging/initialisation
// failures that reuse the filesystem codes.
pub const ROLLBACK_INCOMPLETE: &str = "ROLLBACK_INCOMPLETE";
pub const UNRECOGNISABLE_STAGING_ENTRY: &str = "UNRECOGNISABLE_STAGING_ENTRY";
pub const FILESYSTEM_ERROR: &str = "FILESYSTEM_ERROR";
pub const NON_REGULAR_PATH: &str = "NON_REGULAR_PATH";

// Internal initialisation (§8.4, §6.6): refusal and governance-content
// codes; the probe and staging failures reuse the filesystem codes above. The
// non-regular canonical-path condition carries the established canonical
// spelling used by the canonical-file observation edges.
pub const NON_REGULAR_CANONICAL_PATH: &str = "NON_REGULAR_CANONICAL_PATH";
pub const ALREADY_INITIALISED: &str = "ALREADY_INITIALISED";
pub const ALREADY_EXISTS: &str = "ALREADY_EXISTS";
pub const RETENTION_REQUIRES_OVERRIDE: &str = "RETENTION_REQUIRES_OVERRIDE";
pub const RETENTION_WITHOUT_EXISTING_GOVERNANCE: &str = "RETENTION_WITHOUT_EXISTING_GOVERNANCE";
pub const GOVERNANCE_MARKER_MISSING: &str = "GOVERNANCE_MARKER_MISSING";
pub const EMPTY_GOVERNANCE_STREAM: &str = "EMPTY_GOVERNANCE_STREAM";

// The staged-file initialisation inputs (§8.4): the path-safety, lstat
// regular-file and read-failure conditions.
pub const INIT_INPUT_PATH_INVALID: &str = "INIT_INPUT_PATH_INVALID";
pub const INIT_INPUT_NOT_REGULAR: &str = "INIT_INPUT_NOT_REGULAR";
pub const INIT_INPUT_UNREADABLE: &str = "INIT_INPUT_UNREADABLE";
pub const STAGING_CLEANUP_INCOMPLETE: &str = "STAGING_CLEANUP_INCOMPLETE";

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixed Appendix B spellings are contract tokens: a spelling
    /// change is a breaking change, so the exact strings are pinned here.
    #[test]
    fn the_fixed_appendix_b_spellings_are_pinned() {
        assert_eq!(INPUTS_CHANGED, "INPUTS_CHANGED");
        assert_eq!(GENERATOR_VERSION_MISMATCH, "GENERATOR_VERSION_MISMATCH");
    }
}
