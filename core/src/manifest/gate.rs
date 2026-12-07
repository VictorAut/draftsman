//! Manifest assessment: the five-state version-gate state machine
//! (architecture §12.2 rules 3–5) realised as a pure function of manifest
//! bytes and the validator registry, plus the mutation-gate derivation for
//! valid manifests.

use serde_json::Value;

use crate::manifest::model::{ManifestProblem, ValidManifest};
use crate::manifest::registry::{SUPPORTED_SCHEMA_VERSION, ValidatorRegistry, shipped};
use crate::manifest::validity;

/// The core contract version the recorded `generator_version` is compared
/// against (§12.2 rule 5). Mirrors the command surface's handshake
/// constant; the command wiring pins the two together with a test.
pub const CORE_CONTRACT_VERSION: i64 = 1;

/// The assessment outcome for a manifest (§12.2). `Absent` and
/// `Unreadable` are constructed by the command ladders, which own the
/// manifest probe and distinguish the I/O cases; the byte-level assessment
/// produces the remaining variants.
#[derive(Debug, Clone, PartialEq)]
pub enum ManifestState {
    /// No manifest file (the caller distinguishes I/O).
    Absent,
    /// Exists as a regular file but the read failed — I/O.
    Unreadable,
    /// Read, but not a parseable JSON object.
    NotAnObject,
    /// Validity rules 1–2 fail; the problems name each violation.
    ShapeInvalid { problems: Vec<ManifestProblem> },
    /// Below the predecessor floor: unknown to this core, invalid, routed
    /// to recovery (§12.2 rule 3's final clause, §16.5).
    UnknownOlder { recorded: i64 },
    /// At or above the floor, below the supported version: structurally
    /// valid per its own recorded version's rules; valid for read
    /// operations, mutations gated (§12.2 rule 3).
    MigrationGated { recorded: i64, supported: i64 },
    /// Above the supported version: invalid for mutations, reported
    /// informationally (§12.2 rule 4).
    NewerSchema { recorded: i64, supported: i64 },
    /// Current schema, shape-valid.
    Valid { document: ValidManifest },
}

/// The mutation gate for a valid manifest (§12.2 rule 5): an older core
/// must not regenerate a newer project. The schema-version gates are
/// command-level precondition states (§11.5 edge 3), not part of this
/// derivation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationGate {
    Allowed,
    GeneratorGated,
}

/// Derives the mutation gate from a valid manifest's recorded
/// `generator_version`.
pub fn mutation_gate(document: &ValidManifest) -> MutationGate {
    if document.generator_version > CORE_CONTRACT_VERSION {
        MutationGate::GeneratorGated
    } else {
        MutationGate::Allowed
    }
}

/// A manifest assessment: the state plus the raw parsed value, which the
/// newer-schema plausibility test and the migration-gated read view need.
#[derive(Debug, Clone)]
pub struct Assessment {
    pub state: ManifestState,
    raw: Option<Value>,
}

impl Assessment {
    /// The assessment for the no-manifest state (the command ladder
    /// distinguishes the I/O case separately).
    pub fn absent() -> Assessment {
        Assessment {
            state: ManifestState::Absent,
            raw: None,
        }
    }

    /// The assessment for a manifest that exists but cannot be read (I/O).
    pub fn unreadable() -> Assessment {
        Assessment {
            state: ManifestState::Unreadable,
            raw: None,
        }
    }

    /// Whether the project may be treated as initialised (§6.5): a valid or
    /// migration-gated manifest always; a newer-schema manifest only when
    /// the plausibility shape holds.
    pub fn is_initialised(&self) -> bool {
        match &self.state {
            ManifestState::Valid { .. } | ManifestState::MigrationGated { .. } => true,
            ManifestState::NewerSchema { .. } => self.is_plausibly_initialised(),
            _ => false,
        }
    }

    /// The plausibility shape over the raw parsed value (JSON object,
    /// integer `schema_version`, `initialised.state == true`).
    pub fn is_plausibly_initialised(&self) -> bool {
        self.raw
            .as_ref()
            .is_some_and(validity::is_plausibly_initialised)
    }

    /// The typed view of a current-schema manifest, when the state is
    /// `Valid`.
    pub fn document(&self) -> Option<&ValidManifest> {
        match &self.state {
            ManifestState::Valid { document } => Some(document),
            _ => None,
        }
    }

    /// The typed document for read operations (§12.2 rule 3): the parsed
    /// document for a valid manifest, and a best-effort re-extraction of the
    /// recorded version's shape for a migration-gated manifest. The
    /// migration-gated state is unreachable with the shipped v1 registry;
    /// each registered migration owns its recorded version's view, so the
    /// extraction here serves the registry-injected states and yields
    /// `None` when the recorded shape does not carry the v1 fields.
    pub fn read_document(&self) -> Option<ValidManifest> {
        match &self.state {
            ManifestState::Valid { document } => Some(document.clone()),
            ManifestState::MigrationGated { .. } => self
                .raw
                .as_ref()
                .and_then(|value| ValidManifest::from_value(value).ok()),
            _ => None,
        }
    }

    /// The mutation gate for a valid manifest; `None` for every other
    /// state, whose mutation refusal is the command-level precondition
    /// mapping, not a gate derived from the manifest's content.
    pub fn mutation_gate(&self) -> Option<MutationGate> {
        self.document().map(mutation_gate)
    }
}

/// Assesses manifest bytes against the shipped validator registry.
pub fn assess(bytes: &[u8]) -> Assessment {
    assess_with_registry(bytes, &shipped())
}

/// Assesses manifest bytes against an injected validator registry
/// (§12.2 rule 3's predecessor-validator mechanism).
///
/// Pipeline (§12.2): parse; classify the schema version against the
/// supported version and the registry; run the recorded version's shape
/// validator for the current and migration-gated versions. The assessment
/// performs no filesystem access.
pub fn assess_with_registry(bytes: &[u8], registry: &ValidatorRegistry) -> Assessment {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return Assessment {
            state: ManifestState::NotAnObject,
            raw: None,
        };
    };
    if !value.is_object() {
        return Assessment {
            state: ManifestState::NotAnObject,
            raw: None,
        };
    }

    let Some(recorded) = value.get("schema_version").and_then(|v| v.as_i64()) else {
        // Rule 1: a missing or non-integer `schema_version` is a shape
        // violation; the full problem list names every violation found.
        let mut problems = validity::validate_v1(&value).err().unwrap_or_default();
        if problems.is_empty() {
            problems.push(ManifestProblem::new(
                "schema_version",
                "must be an integer".to_string(),
            ));
        }
        return shape_invalid(problems, Some(value));
    };

    let supported = SUPPORTED_SCHEMA_VERSION;
    if recorded > supported {
        return Assessment {
            state: ManifestState::NewerSchema {
                recorded,
                supported,
            },
            raw: Some(value),
        };
    }
    if recorded < supported {
        return match registry.validator_for(recorded) {
            Some(validator) => match validator(&value) {
                Ok(()) => Assessment {
                    state: ManifestState::MigrationGated {
                        recorded,
                        supported,
                    },
                    raw: Some(value),
                },
                Err(problems) => shape_invalid(problems, Some(value)),
            },
            None => Assessment {
                state: ManifestState::UnknownOlder { recorded },
                raw: Some(value),
            },
        };
    }

    match validity::validate_v1(&value) {
        Ok(()) => match ValidManifest::from_value(&value) {
            Ok(document) => Assessment {
                state: ManifestState::Valid { document },
                raw: Some(value),
            },
            Err(problems) => shape_invalid(problems, Some(value)),
        },
        Err(problems) => shape_invalid(problems, Some(value)),
    }
}

fn shape_invalid(problems: Vec<ManifestProblem>, raw: Option<Value>) -> Assessment {
    Assessment {
        state: ManifestState::ShapeInvalid { problems },
        raw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const HASH_B: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn valid_manifest(generator_version: i64) -> String {
        serde_json::json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": generator_version,
            "glossary_hash": HASH_A,
            "vale": {"styles_path": "styles"},
            "artefacts": [
                {"path": "styles/Draftsman/Rule.md", "expected_hash": HASH_B, "kind": "vale-rule"}
            ]
        })
        .to_string()
    }

    fn assess_json(value: serde_json::Value) -> Assessment {
        assess(value.to_string().as_bytes())
    }

    /// A stub v0 predecessor validator for the injected registry: accepts
    /// any object shape (v1 ships only the v1 validator; the mechanism is
    /// what the injected registry exercises).
    fn stub_v0_accept(_value: &Value) -> Result<(), Vec<ManifestProblem>> {
        Ok(())
    }

    fn stub_v0_reject(_value: &Value) -> Result<(), Vec<ManifestProblem>> {
        Err(vec![ManifestProblem::new("v0", "rejected".to_string())])
    }

    static TEST_REGISTRY: ValidatorRegistry = ValidatorRegistry {
        validators: &[(0, stub_v0_accept)],
    };

    static REJECTING_REGISTRY: ValidatorRegistry = ValidatorRegistry {
        validators: &[(0, stub_v0_reject)],
    };

    #[test]
    fn assess_unparseable_bytes_not_an_object() {
        for bytes in [
            b"not json".as_slice(),
            b"[]".as_slice(),
            b"\"text\"".as_slice(),
        ] {
            let assessment = assess(bytes);
            assert_eq!(assessment.state, ManifestState::NotAnObject);
        }
    }

    #[test]
    fn assess_valid_manifest_state() {
        let assessment = assess(valid_manifest(1).as_bytes());
        let document = assessment.document().expect("valid manifest");
        assert_eq!(document.schema_version, 1);
        assert_eq!(document.generator_version, 1);
        assert_eq!(document.artefacts.len(), 1);
        assert_eq!(assessment.mutation_gate(), Some(MutationGate::Allowed));
    }

    #[test]
    fn assess_shape_invalid_reports_problems() {
        let mut value: Value = serde_json::from_str(&valid_manifest(1)).unwrap();
        value["initialised"]["state"] = json!(false);
        let assessment = assess(value.to_string().as_bytes());
        let problems = match &assessment.state {
            ManifestState::ShapeInvalid { problems } => problems.clone(),
            other => panic!("expected shape invalid, got {other:?}"),
        };
        assert!(
            problems
                .iter()
                .any(|problem| problem.name == "initialised.state")
        );
    }

    #[test]
    fn gate_schema_version_2_is_newer_schema() {
        let mut value: Value = serde_json::from_str(&valid_manifest(1)).unwrap();
        value["schema_version"] = json!(2);
        let assessment = assess_json(value);
        assert_eq!(
            assessment.state,
            ManifestState::NewerSchema {
                recorded: 2,
                supported: 1
            }
        );
    }

    #[test]
    fn gate_schema_version_0_without_validator_is_unknown_older() {
        let mut value: Value = serde_json::from_str(&valid_manifest(1)).unwrap();
        value["schema_version"] = json!(0);
        let assessment = assess_json(value);
        assert_eq!(
            assessment.state,
            ManifestState::UnknownOlder { recorded: 0 }
        );
    }

    #[test]
    fn gate_schema_version_1_is_current() {
        let assessment = assess(valid_manifest(1).as_bytes());
        assert!(matches!(assessment.state, ManifestState::Valid { .. }));
    }

    #[test]
    fn migration_gated_state_with_injected_v0_validator() {
        let mut value: Value = serde_json::from_str(&valid_manifest(1)).unwrap();
        value["schema_version"] = json!(0);
        let bytes = value.to_string().into_bytes();
        let assessment = assess_with_registry(&bytes, &TEST_REGISTRY);
        assert_eq!(
            assessment.state,
            ManifestState::MigrationGated {
                recorded: 0,
                supported: 1
            }
        );
        assert!(assessment.is_initialised());
        // The read view re-extracts the recorded version's shape.
        let document = assessment.read_document().expect("v1-shaped record");
        assert_eq!(document.generator_version, 1);

        let assessment = assess_with_registry(&bytes, &REJECTING_REGISTRY);
        assert!(matches!(
            assessment.state,
            ManifestState::ShapeInvalid { .. }
        ));
    }

    #[test]
    fn mutation_gate_generator_version_2_gated() {
        let document = ValidManifest::from_value(
            &serde_json::from_slice::<Value>(valid_manifest(2).as_bytes()).unwrap(),
        )
        .unwrap();
        assert_eq!(mutation_gate(&document), MutationGate::GeneratorGated);
    }

    #[test]
    fn mutation_gate_generator_version_1_allowed() {
        let document = ValidManifest::from_value(
            &serde_json::from_slice::<Value>(valid_manifest(1).as_bytes()).unwrap(),
        )
        .unwrap();
        assert_eq!(mutation_gate(&document), MutationGate::Allowed);
    }

    #[test]
    fn mutation_gate_not_derived_for_non_valid_states() {
        let mut newer: Value = serde_json::from_str(&valid_manifest(2)).unwrap();
        newer["schema_version"] = json!(2);
        let cases: Vec<Vec<u8>> = vec![b"not json".to_vec(), newer.to_string().into_bytes()];
        for bytes in &cases {
            let assessment = assess(bytes);
            assert_eq!(assessment.mutation_gate(), None);
        }
    }

    #[test]
    fn plausibility_newer_schema_with_true_state_claims_initialised() {
        let assessment = assess_json(json!({
            "schema_version": 2,
            "initialised": {"state": true, "anything": 1}
        }));
        assert!(assessment.is_initialised());
        assert!(assessment.is_plausibly_initialised());
        assert!(assessment.read_document().is_none());
    }

    #[test]
    fn plausibility_newer_schema_missing_initialised_adds_invalid_manifest() {
        // A newer-schema manifest without the plausibility shape does not
        // claim initialisation; the command mapping adds the
        // `INVALID_MANIFEST` finding on top of the version-mismatch finding.
        let assessment = assess_json(json!({"schema_version": 2}));
        assert!(!assessment.is_initialised());
        assert!(!assessment.is_plausibly_initialised());
    }

    #[test]
    fn absent_and_unreadable_states_carry_no_derived_information() {
        let absent = Assessment::absent();
        assert!(!absent.is_initialised());
        assert_eq!(absent.mutation_gate(), None);
        let unreadable = Assessment::unreadable();
        assert!(!unreadable.is_initialised());
        assert_eq!(unreadable.mutation_gate(), None);
    }
}
