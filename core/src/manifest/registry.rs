//! The predecessor-validator registry (architecture §12.2 validity rule 3,
//! §15.3): every future approved migration adds its predecessor manifest
//! version's validator to the table, so the migration-gated assessment is
//! implementable and no shape-changing migration misroutes an old manifest
//! into recovery.
//!
//! v1 ships only the v1 validator, so the migration-gated set is empty in
//! v1: any `schema_version` below the floor is unknown to this core.

use serde_json::Value;

use crate::manifest::model::ManifestProblem;
use crate::manifest::validity::validate_v1;

/// A per-schema-version shape validator: a function over the parsed
/// manifest object returning its named shape problems.
pub type ShapeValidator = fn(&Value) -> Result<(), Vec<ManifestProblem>>;

/// The manifest schema version this core supports (§15.1).
pub const SUPPORTED_SCHEMA_VERSION: i64 = 1;

/// The shipped registry: v1 ships only the v1 validator.
pub const VALIDATORS: &[(i64, ShapeValidator)] = &[(1, validate_v1)];

/// The shipped shape validator for `version`, if any.
pub fn validator_for(version: i64) -> Option<ShapeValidator> {
    VALIDATORS
        .iter()
        .find(|(registered, _)| *registered == version)
        .map(|(_, validator)| *validator)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_contains_only_v1() {
        assert_eq!(VALIDATORS.len(), 1);
        assert_eq!(VALIDATORS[0].0, 1);
    }

    #[test]
    fn validator_for_v1_some_v0_none() {
        assert!(validator_for(1).is_some());
        assert!(validator_for(0).is_none());
        assert!(validator_for(2).is_none());
    }
}
