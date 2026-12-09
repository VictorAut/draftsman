//! Core contract constants: the core contract version, the supported manifest
//! schema version and the effective Unicode version (architecture §15.1,
//! §A.4).

/// The core contract version: a single integer governing the command surface
/// and the JSON contract (§15.1).
pub const CORE_CONTRACT_VERSION: u64 = 6;

/// The core's supported manifest schema version (§15.1).
pub const MANIFEST_SCHEMA_VERSION: u64 = 1;

/// The effective vendored Unicode version used for glossary identity
/// (§A.4); reported by `version` (§11.10). Derived from the single source
/// of truth in the glossary engine's Unicode 15 module, so the reported
/// value cannot disagree with the NFC tables in force (A.4).
pub fn unicode_version() -> String {
    crate::glossary::unicode15::unicode_version_string()
}
