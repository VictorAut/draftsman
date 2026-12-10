//! Manifest assessment: the manifest's structural state (architecture §12.2
//! validity rule) realised as a pure function of manifest bytes.

use serde_json::Value;

use crate::manifest::model::{ManifestProblem, ValidManifest};
use crate::manifest::validity;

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
    /// Validity rule 1 fails; the problems name each violation.
    ShapeInvalid { problems: Vec<ManifestProblem> },
    /// Shape-valid.
    Valid { document: ValidManifest },
}

/// A manifest assessment: the state alone.
#[derive(Debug, Clone)]
pub struct Assessment {
    pub state: ManifestState,
}

impl Assessment {
    /// The assessment for the no-manifest state (the command ladder
    /// distinguishes the I/O case separately).
    pub fn absent() -> Assessment {
        Assessment {
            state: ManifestState::Absent,
        }
    }

    /// The assessment for a manifest that exists but cannot be read (I/O).
    pub fn unreadable() -> Assessment {
        Assessment {
            state: ManifestState::Unreadable,
        }
    }

    /// Whether the project may be treated as initialised (§6.5): a valid
    /// manifest always.
    pub fn is_initialised(&self) -> bool {
        matches!(self.state, ManifestState::Valid { .. })
    }

    /// The typed view of a valid manifest, when the state is `Valid`.
    pub fn document(&self) -> Option<&ValidManifest> {
        match &self.state {
            ManifestState::Valid { document } => Some(document),
            _ => None,
        }
    }
}

/// Assesses manifest bytes against the shape rules.
///
/// Pipeline (§12.2): parse; classify a non-object as `NotAnObject`; run the
/// shape validator. The assessment performs no filesystem access.
pub fn assess(bytes: &[u8]) -> Assessment {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return Assessment {
            state: ManifestState::NotAnObject,
        };
    };
    if !value.is_object() {
        return Assessment {
            state: ManifestState::NotAnObject,
        };
    }

    match validity::validate(&value) {
        Ok(()) => match ValidManifest::from_value(&value) {
            Ok(document) => Assessment {
                state: ManifestState::Valid { document },
            },
            Err(problems) => shape_invalid(problems),
        },
        Err(problems) => shape_invalid(problems),
    }
}

fn shape_invalid(problems: Vec<ManifestProblem>) -> Assessment {
    Assessment {
        state: ManifestState::ShapeInvalid { problems },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn valid_manifest() -> String {
        serde_json::json!({
            "initialised": {"state": true},
            "glossary_hash": HASH_A
        })
        .to_string()
    }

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
        let assessment = assess(valid_manifest().as_bytes());
        let document = assessment.document().expect("valid manifest");
        assert_eq!(document.glossary_hash, HASH_A);
        assert!(assessment.is_initialised());
    }

    #[test]
    fn assess_shape_invalid_reports_problems() {
        let mut value: Value = serde_json::from_str(&valid_manifest()).unwrap();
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
        assert!(!assessment.is_initialised());
        assert!(assessment.document().is_none());
    }

    #[test]
    fn absent_and_unreadable_states_carry_no_derived_information() {
        let absent = Assessment::absent();
        assert!(!absent.is_initialised());
        assert!(absent.document().is_none());
        let unreadable = Assessment::unreadable();
        assert!(!unreadable.is_initialised());
        assert!(unreadable.document().is_none());
    }
}
