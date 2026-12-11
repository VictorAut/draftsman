//! Command-level finding codes (Appendix B.2): the fixed Appendix B
//! spellings this build reports, plus the additive codes the manifest
//! states and canonical-file edges introduce. Codes evolve additively
//! (B.4); integrations treat unknown codes generically.

// Manifest write failure (§11.8) and the initialisation failures that
// reuse the filesystem code.
pub const ROLLBACK_INCOMPLETE: &str = "ROLLBACK_INCOMPLETE";
pub const FILESYSTEM_ERROR: &str = "FILESYSTEM_ERROR";

// Internal initialisation (§8.4, §6.6): refusal and governance-content
// codes; the probe failures reuse the filesystem code above. The non-regular
// canonical-path condition carries the established canonical spelling used by
// the canonical-file observation edges.
pub const NON_REGULAR_CANONICAL_PATH: &str = "NON_REGULAR_CANONICAL_PATH";
pub const ALREADY_INITIALISED: &str = "ALREADY_INITIALISED";
pub const ALREADY_EXISTS: &str = "ALREADY_EXISTS";
pub const GOVERNANCE_MARKER_MISSING: &str = "GOVERNANCE_MARKER_MISSING";

// The staged-file initialisation inputs (§8.4): the path-safety, lstat
// regular-file and read-failure conditions.
pub const INIT_INPUT_PATH_INVALID: &str = "INIT_INPUT_PATH_INVALID";
pub const INIT_INPUT_NOT_REGULAR: &str = "INIT_INPUT_NOT_REGULAR";
pub const INIT_INPUT_UNREADABLE: &str = "INIT_INPUT_UNREADABLE";

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixed Appendix B spellings are contract tokens: a spelling
    /// change is a breaking change, so the exact strings are pinned here.
    #[test]
    fn the_fixed_appendix_b_spellings_are_pinned() {
        assert_eq!(ROLLBACK_INCOMPLETE, "ROLLBACK_INCOMPLETE");
        assert_eq!(FILESYSTEM_ERROR, "FILESYSTEM_ERROR");
        assert_eq!(NON_REGULAR_CANONICAL_PATH, "NON_REGULAR_CANONICAL_PATH");
    }
}
