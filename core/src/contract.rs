//! Core contract constants: the core contract version, the supported manifest
//! schema version and the effective Unicode version (architecture §15.1,
//! §A.4).

/// The core contract version: a single integer governing the command surface
/// and the JSON contract (§15.1).
pub const CORE_CONTRACT_VERSION: u64 = 6;

/// The core's supported manifest schema version (§15.1).
pub const MANIFEST_SCHEMA_VERSION: u64 = 1;

/// The Unicode version of the normalisation data the glossary identity
/// pipeline uses (§A.4), reported by `version` (§11.10). The value comes
/// from the `unicode-normalization` crate, which is pinned exactly, so it
/// cannot drift without a deliberate dependency change.
pub fn unicode_version() -> String {
    let (major, minor, patch) = unicode_normalization::UNICODE_VERSION;
    format!("{major}.{minor}.{patch}")
}
