//! The predecessor-validator registry (architecture §12.2 validity rule 3,
//! §15.3): every future approved migration adds its predecessor manifest
//! version's validator to the table, so the migration-gated assessment is
//! implementable and no shape-changing migration misroutes an old manifest
//! into recovery.
//!
//! v1 ships only the v1 validator, so the migration-gated set is empty in
//! v1: any `schema_version` below the floor is unknown to this core. The
//! mechanism is exercised mechanically via injected test registries.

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

/// A validator table consulted by the assessment pipeline. The shipped
/// table is `VALIDATORS`; tests inject stub tables to reach the states the
/// shipped v1 registry cannot produce (e.g. migration-gated).
#[derive(Debug, Clone, Copy)]
pub struct ValidatorRegistry {
    pub validators: &'static [(i64, ShapeValidator)],
}

impl ValidatorRegistry {
    /// The shape validator recorded for `version`, if any.
    pub fn validator_for(&self, version: i64) -> Option<ShapeValidator> {
        self.validators
            .iter()
            .find(|(registered, _)| *registered == version)
            .map(|(_, validator)| *validator)
    }

    /// The lowest version the registry can assess: the unknown-older
    /// boundary (§12.2 rule 3's final clause).
    pub fn predecessor_floor(&self) -> i64 {
        self.validators
            .iter()
            .map(|(version, _)| *version)
            .min()
            .unwrap_or(SUPPORTED_SCHEMA_VERSION)
    }
}

/// The shipped registry.
pub fn shipped() -> ValidatorRegistry {
    ValidatorRegistry {
        validators: VALIDATORS,
    }
}

/// The shipped shape validator for `version`, if any.
pub fn validator_for(version: i64) -> Option<ShapeValidator> {
    shipped().validator_for(version)
}

/// The shipped registry's floor (1 in v1).
pub fn predecessor_floor() -> i64 {
    shipped().predecessor_floor()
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

    #[test]
    fn predecessor_floor_is_1() {
        assert_eq!(predecessor_floor(), 1);
    }
}
