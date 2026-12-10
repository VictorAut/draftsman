//! The manifest shape validator (architecture §12.2 validity rule).
//!
//! The validator inspects the parsed JSON object directly: unknown fields
//! and unknown top-level sections are tolerated, absent required fields are
//! not, and every failure is a named, stable problem.

use serde_json::Value;

use crate::manifest::model::{ManifestProblem, is_hash_string};

/// Validates a parsed manifest object against the shape rules.
///
/// The value must be a JSON object; `initialised` an object with `state`
/// literally `true`; `glossary_hash` well-formed. Every other field —
/// including a legacy `schema_version`, `generator_version`,
/// `glossary_schema_version` or `artefacts` value of any shape — is unknown
/// data and is tolerated. All problems are collected and reported.
pub fn validate(value: &Value) -> Result<(), Vec<ManifestProblem>> {
    let mut problems = Vec::new();
    if !value.is_object() {
        problems.push(ManifestProblem::new(
            "manifest",
            "must be a JSON object".to_string(),
        ));
        return Err(problems);
    }

    match value.get("initialised") {
        Some(section) if section.is_object() => {
            if section.get("state") != Some(&Value::Bool(true)) {
                problems.push(ManifestProblem::new(
                    "initialised.state",
                    "must be the literal `true`".to_string(),
                ));
            }
        }
        _ => {
            problems.push(ManifestProblem::new(
                "initialised",
                "must be an object with `state: true`".to_string(),
            ));
        }
    }

    if !value.get("glossary_hash").is_some_and(is_hash_string) {
        problems.push(ManifestProblem::new(
            "glossary_hash",
            "must be 64 lowercase hexadecimal characters".to_string(),
        ));
    }

    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn valid_manifest() -> Value {
        json!({
            "initialised": {"state": true},
            "glossary_hash": HASH_A
        })
    }

    fn problem_names(value: &Value) -> Vec<String> {
        validate(value)
            .unwrap_err()
            .into_iter()
            .map(|problem| problem.name)
            .collect()
    }

    fn assert_single_problem(value: &Value, name: &str) {
        let names = problem_names(value);
        assert_eq!(
            names,
            vec![name.to_string()],
            "expected exactly the problem `{name}`"
        );
    }

    fn set(value: &mut Value, key: &str, replacement: Value) {
        value
            .as_object_mut()
            .unwrap()
            .insert(key.into(), replacement);
    }

    #[test]
    fn a_shaped_manifest_is_valid() {
        assert_eq!(validate(&valid_manifest()), Ok(()));
    }

    #[test]
    fn rule_not_an_object_invalid() {
        for value in [json!([]), json!("text"), json!(null), json!(5)] {
            assert_single_problem(&value, "manifest");
        }
    }

    #[test]
    fn rule_state_false_invalid() {
        let mut value = valid_manifest();
        set(&mut value, "initialised", json!({"state": false}));
        assert_single_problem(&value, "initialised.state");
    }

    #[test]
    fn rule_state_missing_invalid() {
        let mut value = valid_manifest();
        set(&mut value, "initialised", json!({}));
        assert_single_problem(&value, "initialised.state");
    }

    #[test]
    fn rule_state_missing_section_invalid() {
        let mut value = valid_manifest();
        value.as_object_mut().unwrap().remove("initialised");
        assert_single_problem(&value, "initialised");
    }

    #[test]
    fn rule_state_non_boolean_invalid() {
        for replacement in [json!("true"), json!(1), json!(null)] {
            let mut value = valid_manifest();
            set(&mut value, "initialised", json!({"state": replacement}));
            assert_single_problem(&value, "initialised.state");
        }
    }

    #[test]
    fn rule_missing_glossary_hash_invalid() {
        let mut value = valid_manifest();
        value.as_object_mut().unwrap().remove("glossary_hash");
        assert_single_problem(&value, "glossary_hash");
    }

    #[test]
    fn rule_hash_malformed_invalid() {
        let malformed: Vec<String> = vec![
            // 63 characters.
            HASH_A[..63].to_string(),
            // 65 characters.
            format!("{HASH_A}0"),
            // Uppercase hex.
            HASH_A.to_uppercase(),
            // A non-hex character.
            format!("{}g", &HASH_A[..63]),
        ];
        for hash in malformed {
            let mut value = valid_manifest();
            set(&mut value, "glossary_hash", json!(hash));
            assert_single_problem(&value, "glossary_hash");
        }
    }

    #[test]
    fn legacy_version_fields_are_tolerated_as_unknown_data() {
        let mut value = valid_manifest();
        set(&mut value, "schema_version", json!(2));
        set(&mut value, "generator_version", json!(7));
        set(
            &mut value,
            "initialised",
            json!({"state": true, "glossary_schema_version": 1}),
        );
        assert_eq!(validate(&value), Ok(()));
    }

    #[test]
    fn a_legacy_artefacts_array_is_tolerated_as_unknown_data() {
        let mut value = valid_manifest();
        set(
            &mut value,
            "artefacts",
            json!([
                {"path": "rules/Rule.md", "expected_hash": HASH_A, "kind": "preserved"},
                {"path": "odd.json", "expected_hash": HASH_A, "kind": "future-kind", "extra": [1, 2]}
            ]),
        );
        assert_eq!(validate(&value), Ok(()));
    }

    #[test]
    fn a_non_array_artefacts_value_is_tolerated_as_unknown_data() {
        for replacement in [
            json!(null),
            json!("text"),
            json!(42),
            json!({"path": "a.md"}),
        ] {
            let mut value = valid_manifest();
            set(&mut value, "artefacts", replacement);
            assert_eq!(validate(&value), Ok(()));
        }
    }
}
