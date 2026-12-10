//! Typed views over the parsed manifest (architecture §12.2): the
//! `ValidManifest` view produced after shape validation, the named shape
//! problems, and the small well-formedness predicates the validators share.
//!
//! The manifest itself is inspected as a `serde_json::Value`, never a
//! derived struct (§12.2): missing-field and wrong-type failures must be
//! named, stable problems rather than serialisation error strings, and
//! unknown fields are tolerated by default.

use serde_json::Value;

/// A named, stable manifest shape problem (§12.2 validity rule).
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

/// The typed view of a shape-valid manifest (§12.2). Extracted only after
/// the shape validator has accepted the value. `initialised.state` needs no
/// field: validity guarantees it is literally `true`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidManifest {
    pub glossary_hash: String,
}

impl ValidManifest {
    /// Extracts the typed view from a parsed manifest object. Callers run
    /// the shape validator first; an extraction failure (which the
    /// validator rules make unreachable for a validated manifest) is
    /// returned as problems instead of a panic.
    pub fn from_value(value: &Value) -> Result<ValidManifest, Vec<ManifestProblem>> {
        let glossary_hash = value
            .get("glossary_hash")
            .filter(|v| is_hash_string(v))
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                vec![ManifestProblem::new(
                    "glossary_hash",
                    "must be 64 lowercase hexadecimal characters".to_string(),
                )]
            })?
            .to_string();
        Ok(ValidManifest { glossary_hash })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn minimal_manifest() -> Value {
        // The manifest written at initialisation (§12.2): no unknown fields.
        json!({
            "initialised": {"state": true},
            "glossary_hash": HASH_A
        })
    }

    #[test]
    fn view_minimal_init_shape_manifest() {
        let view = ValidManifest::from_value(&minimal_manifest()).expect("valid shape");
        assert_eq!(view.glossary_hash, HASH_A);
    }

    #[test]
    fn view_full_manifest() {
        let value = json!({
            "initialised": {"state": true},
            "glossary_hash": HASH_A,
            "future_section": {"styles_path": "preserved"}
        });
        let view = ValidManifest::from_value(&value).expect("valid shape");
        assert_eq!(view.glossary_hash, HASH_A);
    }

    #[test]
    fn no_panics_on_malformed_value() {
        for value in [
            json!(null),
            json!([]),
            json!("text"),
            json!({"initialised": null}),
            json!({"initialised": {}}),
            json!({"initialised": {"state": true}}),
            json!({"initialised": {"state": true}, "glossary_hash": "abc"}),
        ] {
            let _ = ValidManifest::from_value(&value);
        }
    }
}
