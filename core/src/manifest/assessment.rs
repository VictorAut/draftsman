//! Manifest assessment: the manifest's structural state (architecture §12.2
//! validity rule) realised as a pure function of manifest bytes.

use serde_json::Value;

use crate::manifest::model::ManifestProblem;
use crate::manifest::validity;

/// The assessment outcome for a manifest (§12.2).
#[derive(Debug, Clone, PartialEq)]
pub enum ManifestState {
    /// Read, but not a parseable JSON object.
    NotAnObject,
    /// Validity rule 1 fails; the problems name each violation.
    ShapeInvalid { problems: Vec<ManifestProblem> },
    /// Shape-valid.
    Valid,
}

/// Assesses manifest bytes against the shape rules.
///
/// Pipeline (§12.2): parse; classify a non-object as `NotAnObject`; run the
/// shape validator. The assessment performs no filesystem access.
pub fn assess(bytes: &[u8]) -> ManifestState {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return ManifestState::NotAnObject;
    };
    if !value.is_object() {
        return ManifestState::NotAnObject;
    }

    match validity::validate(&value) {
        Ok(()) => ManifestState::Valid,
        Err(problems) => ManifestState::ShapeInvalid { problems },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn valid_manifest() -> String {
        serde_json::json!({
            "initialised": {"state": true}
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
            assert_eq!(assess(bytes), ManifestState::NotAnObject);
        }
    }

    #[test]
    fn assess_valid_manifest_state() {
        assert_eq!(assess(valid_manifest().as_bytes()), ManifestState::Valid);
    }

    #[test]
    fn assess_shape_invalid_reports_problems() {
        let mut value: Value = serde_json::from_str(&valid_manifest()).unwrap();
        value["initialised"]["state"] = json!(false);
        let state = assess(value.to_string().as_bytes());
        let problems = match state {
            ManifestState::ShapeInvalid { problems } => problems,
            other => panic!("expected shape invalid, got {other:?}"),
        };
        assert!(
            problems
                .iter()
                .any(|problem| problem.name == "initialised.state")
        );
    }
}
