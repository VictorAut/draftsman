//! The v1 manifest shape validator (architecture §12.2 validity rule 1)
//! and the plausibility check used for the newer-schema initialised claim.
//!
//! The validator inspects the parsed JSON object directly: unknown fields,
//! unknown top-level sections and unknown `kind` values are tolerated,
//! absent required fields are not, and every failure is a named, stable
//! problem.

use serde_json::Value;

use crate::manifest::model::{ManifestProblem, is_hash_string, is_integer};

/// Validates a parsed manifest object against the v1 shape rules.
///
/// Rule 1: `schema_version` an integer; `initialised` an object with
/// `state` literally `true` and an integer `glossary_schema_version`;
/// `generator_version` an integer; `glossary_hash` well-formed. Every other
/// field, including a legacy `artefacts` value of any shape, is unknown
/// data and is tolerated. All problems are collected and reported.
pub fn validate_v1(value: &Value) -> Result<(), Vec<ManifestProblem>> {
    let mut problems = Vec::new();
    if !value.is_object() {
        problems.push(ManifestProblem::new(
            "manifest",
            "must be a JSON object".to_string(),
        ));
        return Err(problems);
    }

    if !value.get("schema_version").is_some_and(is_integer) {
        problems.push(ManifestProblem::new(
            "schema_version",
            "must be an integer".to_string(),
        ));
    }

    let initialised = value.get("initialised");
    match initialised {
        Some(section) if section.is_object() => {
            if section.get("state") != Some(&Value::Bool(true)) {
                problems.push(ManifestProblem::new(
                    "initialised.state",
                    "must be the literal `true`".to_string(),
                ));
            }
            if !section
                .get("glossary_schema_version")
                .is_some_and(is_integer)
            {
                problems.push(ManifestProblem::new(
                    "initialised.glossary_schema_version",
                    "must be an integer".to_string(),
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

    if !value.get("generator_version").is_some_and(is_integer) {
        problems.push(ManifestProblem::new(
            "generator_version",
            "must be an integer".to_string(),
        ));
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

/// The plausibility shape for the newer-schema initialised claim: a JSON
/// object with an integer `schema_version` and `initialised.state` literally
/// `true`. A newer-schema manifest that does not hold this shape is
/// additionally reported as invalid rather than initialised.
pub fn is_plausibly_initialised(value: &Value) -> bool {
    value.is_object()
        && value.get("schema_version").is_some_and(is_integer)
        && value
            .get("initialised")
            .and_then(|initialised| initialised.get("state"))
            == Some(&Value::Bool(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn valid_manifest() -> Value {
        json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": HASH_A
        })
    }

    fn problem_names(value: &Value) -> Vec<String> {
        validate_v1(value)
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
    fn a_v1_shaped_manifest_is_valid() {
        assert_eq!(validate_v1(&valid_manifest()), Ok(()));
    }

    #[test]
    fn rule1_not_an_object_invalid() {
        for value in [json!([]), json!("text"), json!(null), json!(5)] {
            assert_single_problem(&value, "manifest");
        }
    }

    #[test]
    fn rule1_missing_schema_version_invalid() {
        let mut value = valid_manifest();
        value.as_object_mut().unwrap().remove("schema_version");
        assert_single_problem(&value, "schema_version");
    }

    #[test]
    fn rule1_non_integer_schema_version_invalid() {
        for replacement in [json!("1"), json!(1.0), json!(null)] {
            let mut value = valid_manifest();
            set(&mut value, "schema_version", replacement);
            assert_single_problem(&value, "schema_version");
        }
    }

    #[test]
    fn rule1_state_false_invalid() {
        let mut value = valid_manifest();
        set(
            &mut value,
            "initialised",
            json!({"state": false, "glossary_schema_version": 1}),
        );
        assert_single_problem(&value, "initialised.state");
    }

    #[test]
    fn rule1_state_missing_invalid() {
        let mut value = valid_manifest();
        set(
            &mut value,
            "initialised",
            json!({"glossary_schema_version": 1}),
        );
        assert_single_problem(&value, "initialised.state");
    }

    #[test]
    fn rule1_state_non_boolean_invalid() {
        for replacement in [json!("true"), json!(1), json!(null)] {
            let mut value = valid_manifest();
            set(
                &mut value,
                "initialised",
                json!({"state": replacement, "glossary_schema_version": 1}),
            );
            assert_single_problem(&value, "initialised.state");
        }
    }

    #[test]
    fn rule1_glossary_schema_version_missing_or_non_integer_invalid() {
        for replacement in [
            json!({"state": true}),
            json!({"state": true, "glossary_schema_version": "1"}),
            json!({"state": true, "glossary_schema_version": null}),
        ] {
            let mut value = valid_manifest();
            set(&mut value, "initialised", replacement);
            assert_single_problem(&value, "initialised.glossary_schema_version");
        }
    }

    #[test]
    fn rule1_missing_generator_version_invalid() {
        let mut value = valid_manifest();
        value.as_object_mut().unwrap().remove("generator_version");
        assert_single_problem(&value, "generator_version");
    }

    #[test]
    fn rule1_non_integer_generator_version_invalid() {
        for replacement in [json!("1"), json!(1.5), json!(null)] {
            let mut value = valid_manifest();
            set(&mut value, "generator_version", replacement);
            assert_single_problem(&value, "generator_version");
        }
    }

    #[test]
    fn rule1_missing_glossary_hash_invalid() {
        let mut value = valid_manifest();
        value.as_object_mut().unwrap().remove("glossary_hash");
        assert_single_problem(&value, "glossary_hash");
    }

    #[test]
    fn rule1_hash_malformed_invalid() {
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
        assert_eq!(validate_v1(&value), Ok(()));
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
            assert_eq!(validate_v1(&value), Ok(()));
        }
    }

    #[test]
    fn plausibility_shape_matches_exactly() {
        assert!(is_plausibly_initialised(&json!({
            "schema_version": 99,
            "initialised": {"state": true}
        })));
        assert!(!is_plausibly_initialised(&json!({
            "schema_version": 99,
            "initialised": {"state": false}
        })));
        assert!(!is_plausibly_initialised(&json!({"schema_version": 99})));
        assert!(!is_plausibly_initialised(&json!({
            "initialised": {"state": true}
        })));
        assert!(!is_plausibly_initialised(&json!([])));
    }
}
