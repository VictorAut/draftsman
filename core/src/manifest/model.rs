//! Typed views over the parsed manifest (architecture §12.2): the
//! `ValidManifest` view produced after shape validation, the named shape
//! problems, and the small well-formedness predicates the validators share.
//!
//! The manifest itself is inspected as a `serde_json::Value`, never a
//! derived struct (§12.2): missing-field and wrong-type failures must be
//! named, stable problems rather than serialisation error strings, and
//! unknown fields are tolerated by default.

use serde_json::Value;

/// A named, stable manifest shape problem (§12.2 validity rules 1–2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestProblem {
    /// The manifest location the problem names, e.g. `initialised.state`.
    pub name: String,
    /// The human-readable description of the violation.
    pub message: String,
}

impl ManifestProblem {
    pub fn new(name: impl Into<String>, message: impl Into<String>) -> Self {
        ManifestProblem {
            name: name.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ManifestProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.name, self.message)
    }
}

/// True when the value is a JSON integer (§12.2's integer fields). A float
/// such as `1.0` is not an integer, and there is no null encoding.
pub fn is_integer(value: &Value) -> bool {
    value.is_i64() || value.is_u64()
}

/// True when the value is a string of exactly 64 lowercase hexadecimal
/// characters (§12.2's well-formed SHA-256 encoding).
pub fn is_hash_string(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

/// The readable content of the `initialised` object (§12.2). `state` is the
/// literal `true` in every shape-valid manifest (checked by the validator);
/// `glossary_schema_version` is provenance only (§15.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitialisedRecord {
    pub glossary_schema_version: i64,
}

/// The readable content of the optional `vale` section (§12.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValeSection {
    pub styles_path: String,
}

/// One `artefacts[]` record (§12.2). Unknown kinds are tolerated and never
/// touched by the core; extra record fields are tolerated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtefactRecord {
    pub path: String,
    pub expected_hash: String,
    pub kind: String,
}

/// The typed view of a shape-valid manifest (§12.2). Extracted only after
/// the recorded schema version's shape validator has accepted the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidManifest {
    pub schema_version: i64,
    pub initialised: InitialisedRecord,
    pub generator_version: i64,
    pub glossary_hash: String,
    pub vale: Option<ValeSection>,
    pub artefacts: Vec<ArtefactRecord>,
}

impl ValidManifest {
    /// Extracts the typed view from a parsed manifest object. Callers run
    /// the shape validator first; an extraction failure (which the
    /// validator rules make unreachable for a validated manifest) is
    /// returned as problems instead of a panic.
    pub fn from_value(value: &Value) -> Result<ValidManifest, Vec<ManifestProblem>> {
        let problems = |name: &str, message: String| vec![ManifestProblem::new(name, message)];
        let schema_version = value
            .get("schema_version")
            .filter(|v| is_integer(v))
            .and_then(|v| v.as_i64())
            .ok_or_else(|| problems("schema_version", "must be an integer".to_string()))?;
        let initialised_value = value
            .get("initialised")
            .filter(|v| v.is_object())
            .ok_or_else(|| problems("initialised", "must be an object".to_string()))?;
        let glossary_schema_version = initialised_value
            .get("glossary_schema_version")
            .filter(|v| is_integer(v))
            .and_then(|v| v.as_i64())
            .ok_or_else(|| {
                problems(
                    "initialised.glossary_schema_version",
                    "must be an integer".to_string(),
                )
            })?;
        let generator_version = value
            .get("generator_version")
            .filter(|v| is_integer(v))
            .and_then(|v| v.as_i64())
            .ok_or_else(|| problems("generator_version", "must be an integer".to_string()))?;
        let glossary_hash = value
            .get("glossary_hash")
            .filter(|v| is_hash_string(v))
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                problems(
                    "glossary_hash",
                    "must be 64 lowercase hexadecimal characters".to_string(),
                )
            })?
            .to_string();
        let vale = match value.get("vale") {
            None | Some(Value::Null) => None,
            Some(section) => {
                let styles_path = section
                    .get("styles_path")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        problems("vale.styles_path", "must be a non-empty string".to_string())
                    })?
                    .to_string();
                Some(ValeSection { styles_path })
            }
        };
        let artefacts_value = value
            .get("artefacts")
            .filter(|v| v.is_array())
            .ok_or_else(|| problems("artefacts", "must be an array".to_string()))?;
        let mut artefacts = Vec::new();
        for (index, record) in artefacts_value
            .as_array()
            .expect("checked")
            .iter()
            .enumerate()
        {
            let name = format!("artefacts[{index}]");
            let record = record
                .as_object()
                .ok_or_else(|| problems(&name, "must be an object".to_string()))?;
            let path = record
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| problems(&format!("{name}.path"), "must be a string".to_string()))?
                .to_string();
            let expected_hash = record
                .get("expected_hash")
                .filter(|v| is_hash_string(v))
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    problems(
                        &format!("{name}.expected_hash"),
                        "must be 64 lowercase hexadecimal characters".to_string(),
                    )
                })?
                .to_string();
            let kind = record
                .get("kind")
                .and_then(|v| v.as_str())
                .ok_or_else(|| problems(&format!("{name}.kind"), "must be a string".to_string()))?
                .to_string();
            artefacts.push(ArtefactRecord {
                path,
                expected_hash,
                kind,
            });
        }
        Ok(ValidManifest {
            schema_version,
            initialised: InitialisedRecord {
                glossary_schema_version,
            },
            generator_version,
            glossary_hash,
            vale,
            artefacts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const HASH_B: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn minimal_manifest() -> Value {
        // The manifest written at initialisation (§12.2): no vale section,
        // an empty artefact list.
        json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": HASH_A,
            "artefacts": []
        })
    }

    #[test]
    fn view_minimal_init_shape_manifest() {
        let view = ValidManifest::from_value(&minimal_manifest()).expect("valid shape");
        assert_eq!(view.schema_version, 1);
        assert_eq!(view.initialised.glossary_schema_version, 1);
        assert_eq!(view.generator_version, 1);
        assert_eq!(view.glossary_hash, HASH_A);
        assert_eq!(view.vale, None);
        assert!(view.artefacts.is_empty());
    }

    #[test]
    fn view_full_manifest() {
        let value = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 2},
            "generator_version": 1,
            "glossary_hash": HASH_A,
            "vale": {"styles_path": "styles"},
            "artefacts": [
                {"path": "styles/Draftsman/Rule.md", "expected_hash": HASH_B, "kind": "vale-rule"}
            ]
        });
        let view = ValidManifest::from_value(&value).expect("valid shape");
        assert_eq!(
            view.vale.as_ref().map(|v| v.styles_path.as_str()),
            Some("styles")
        );
        assert_eq!(view.artefacts.len(), 1);
        assert_eq!(view.artefacts[0].path, "styles/Draftsman/Rule.md");
        assert_eq!(view.artefacts[0].expected_hash, HASH_B);
        assert_eq!(view.artefacts[0].kind, "vale-rule");
    }

    #[test]
    fn unknown_fields_ignored() {
        // Additive manifest fields do not bump `schema_version` (§15.1), so
        // an older core reads a newer manifest carrying additive fields.
        let mut value = minimal_manifest();
        value
            .as_object_mut()
            .unwrap()
            .insert("future_field".to_string(), json!({"a": 1}));
        value
            .as_object_mut()
            .unwrap()
            .get_mut("initialised")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("extra".to_string(), json!(7));
        let view = ValidManifest::from_value(&value).expect("unknown fields tolerated");
        assert_eq!(view.schema_version, 1);
        assert!(view.artefacts.is_empty());
    }

    #[test]
    fn no_panics_on_malformed_value() {
        for value in [
            json!(null),
            json!([]),
            json!("text"),
            json!({"schema_version": "1"}),
            json!({"schema_version": 1, "initialised": null}),
            json!({"schema_version": 1, "initialised": {}, "generator_version": 1, "glossary_hash": HASH_A, "artefacts": [1, 2]}),
            json!({"schema_version": 1, "initialised": {"state": true}, "generator_version": 1, "glossary_hash": HASH_A, "artefacts": [{"path": "a", "expected_hash": HASH_A}]}),
            json!({"schema_version": 1, "initialised": {"state": true, "glossary_schema_version": 1}, "generator_version": 1, "glossary_hash": HASH_A, "vale": null, "artefacts": []}),
        ] {
            let _ = ValidManifest::from_value(&value);
        }
    }
}
