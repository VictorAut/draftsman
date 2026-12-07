//! The v1 manifest shape validator (architecture §12.2 validity rules 1–2)
//! and the plausibility check used for the newer-schema initialised claim.
//!
//! The validator inspects the parsed JSON object directly: unknown fields
//! and unknown `kind` values are tolerated, absent required fields are not,
//! and every failure is a named, stable problem.

use serde_json::Value;

use crate::manifest::model::{ManifestProblem, is_hash_string, is_integer};

/// The supported-kind value of v1 (§12.2): v1 has exactly `vale-rule`.
pub const SUPPORTED_KIND: &str = "vale-rule";

/// Validates a parsed manifest object against the v1 shape rules.
///
/// Rule 1: `schema_version` an integer; `initialised` an object with
/// `state` literally `true` and an integer `glossary_schema_version`;
/// `generator_version` an integer; `glossary_hash` well-formed; `artefacts`
/// an array whose records each carry a string `path`, a well-formed
/// `expected_hash` and a string `kind`. Rule 2: any `vale-rule` record
/// requires a present, well-formed `vale` section, and a present `vale`
/// section requires a non-empty string `styles_path`. All problems are
/// collected and reported; the path-under-`styles_path` and containment
/// checks are operation-time and deliberately not part of validity.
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

    let artefacts = value.get("artefacts");
    let records: Vec<&Value> = match artefacts {
        Some(records) if records.is_array() => {
            records.as_array().expect("checked").iter().collect()
        }
        _ => {
            problems.push(ManifestProblem::new(
                "artefacts",
                "must be an array".to_string(),
            ));
            Vec::new()
        }
    };
    let mut has_vale_rule_record = false;
    for (index, record) in records.iter().enumerate() {
        let name = format!("artefacts[{index}]");
        let Some(record) = record.as_object() else {
            problems.push(ManifestProblem::new(name, "must be an object".to_string()));
            continue;
        };
        if !record.get("path").is_some_and(|v| v.is_string()) {
            problems.push(ManifestProblem::new(
                format!("{name}.path"),
                "must be a string".to_string(),
            ));
        }
        if !record.get("expected_hash").is_some_and(is_hash_string) {
            problems.push(ManifestProblem::new(
                format!("{name}.expected_hash"),
                "must be 64 lowercase hexadecimal characters".to_string(),
            ));
        }
        match record.get("kind").and_then(|v| v.as_str()) {
            None => problems.push(ManifestProblem::new(
                format!("{name}.kind"),
                "must be a string".to_string(),
            )),
            Some(kind) if kind == SUPPORTED_KIND => has_vale_rule_record = true,
            // Unknown kind values are tolerated (§12.2); the record is
            // preserved and never touched by the core.
            Some(_) => {}
        }
    }

    match value.get("vale") {
        Some(section) if section.is_object() => {
            let styles_path = section.get("styles_path").and_then(|v| v.as_str());
            if !styles_path.is_some_and(|s| !s.is_empty()) {
                problems.push(ManifestProblem::new(
                    "vale.styles_path",
                    "must be a non-empty string".to_string(),
                ));
            }
        }
        Some(_) => problems.push(ManifestProblem::new(
            "vale",
            "must be an object with a non-empty string `styles_path`".to_string(),
        )),
        None => {
            if has_vale_rule_record {
                problems.push(ManifestProblem::new(
                    "vale",
                    "a `vale-rule` record requires a present `vale` section".to_string(),
                ));
            }
        }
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
    const HASH_B: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn valid_manifest() -> Value {
        json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": HASH_A,
            "artefacts": []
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

            let mut value = valid_manifest();
            set(
                &mut value,
                "artefacts",
                json!([{"path": "a.md", "expected_hash": hash, "kind": "future-kind"}]),
            );
            assert_single_problem(&value, "artefacts[0].expected_hash");
        }
    }

    #[test]
    fn rule1_missing_artefacts_field_invalid() {
        let mut value = valid_manifest();
        value.as_object_mut().unwrap().remove("artefacts");
        assert_single_problem(&value, "artefacts");
    }

    #[test]
    fn rule1_empty_artefacts_array_valid() {
        assert_eq!(validate_v1(&valid_manifest()), Ok(()));
    }

    #[test]
    fn rule1_record_missing_path_invalid() {
        let mut value = valid_manifest();
        set(
            &mut value,
            "artefacts",
            json!([{"expected_hash": HASH_B, "kind": "future-kind"}]),
        );
        assert_single_problem(&value, "artefacts[0].path");
    }

    #[test]
    fn rule1_record_missing_expected_hash_invalid() {
        let mut value = valid_manifest();
        set(
            &mut value,
            "artefacts",
            json!([{"path": "a.md", "kind": "future-kind"}]),
        );
        assert_single_problem(&value, "artefacts[0].expected_hash");
    }

    #[test]
    fn rule1_record_missing_kind_invalid() {
        let mut value = valid_manifest();
        set(
            &mut value,
            "artefacts",
            json!([{"path": "a.md", "expected_hash": HASH_B}]),
        );
        assert_single_problem(&value, "artefacts[0].kind");
    }

    #[test]
    fn rule1_record_path_empty_string_is_present() {
        // An empty string `path` is present, hence shape-valid (§12.2 rule 1
        // requires the field's presence); it is
        // caught operation-time (the recorded form denotes the project
        // root, which is a non-regular target).
        let mut value = valid_manifest();
        set(&mut value, "vale", json!({"styles_path": "styles"}));
        set(
            &mut value,
            "artefacts",
            json!([{"path": "", "expected_hash": HASH_B, "kind": "vale-rule"}]),
        );
        assert_eq!(validate_v1(&value), Ok(()));
    }

    #[test]
    fn rule1_unknown_kind_value_tolerated() {
        let mut value = valid_manifest();
        set(
            &mut value,
            "artefacts",
            json!([{"path": "a.md", "expected_hash": HASH_B, "kind": "future-kind"}]),
        );
        assert_eq!(validate_v1(&value), Ok(()));
    }

    #[test]
    fn rule1_non_object_record_invalid() {
        let mut value = valid_manifest();
        set(&mut value, "artefacts", json!(["not-a-record"]));
        assert_single_problem(&value, "artefacts[0]");
    }

    #[test]
    fn rule2_vale_rule_record_without_vale_section_invalid() {
        let mut value = valid_manifest();
        set(
            &mut value,
            "artefacts",
            json!([{"path": "styles/Draftsman/Rule.md", "expected_hash": HASH_B, "kind": "vale-rule"}]),
        );
        assert_single_problem(&value, "vale");
    }

    #[test]
    fn rule2_vale_section_without_styles_path_invalid() {
        let mut value = valid_manifest();
        set(&mut value, "vale", json!({}));
        assert_single_problem(&value, "vale.styles_path");
    }

    #[test]
    fn rule2_vale_section_empty_styles_path_invalid() {
        let mut value = valid_manifest();
        set(&mut value, "vale", json!({"styles_path": ""}));
        assert_single_problem(&value, "vale.styles_path");
    }

    #[test]
    fn rule2_vale_section_non_string_styles_path_invalid() {
        for replacement in [json!(5), json!(null), json!(["styles"])] {
            let mut value = valid_manifest();
            set(&mut value, "vale", json!({"styles_path": replacement}));
            assert_single_problem(&value, "vale.styles_path");
        }
    }

    #[test]
    fn rule2_vale_section_without_vale_rule_records_valid() {
        // A recorded Vale state with no Vale artefacts (e.g. after a
        // removal run) is valid: the section alone is well-formed.
        let mut value = valid_manifest();
        set(&mut value, "vale", json!({"styles_path": "styles"}));
        assert_eq!(validate_v1(&value), Ok(()));
    }

    #[test]
    fn rule2_vale_rule_record_with_well_formed_vale_section_valid() {
        let mut value = valid_manifest();
        set(&mut value, "vale", json!({"styles_path": "styles"}));
        set(
            &mut value,
            "artefacts",
            json!([{"path": "styles/Draftsman/Rule.md", "expected_hash": HASH_B, "kind": "vale-rule"}]),
        );
        assert_eq!(validate_v1(&value), Ok(()));
    }

    #[test]
    fn rule2_containment_not_part_of_validity() {
        // The path-under-`styles_path` and containment checks are
        // operation-time only (§12.3); an out-of-root recorded form passes
        // the shape assessment and is rejected later by the walk.
        let mut value = valid_manifest();
        set(&mut value, "vale", json!({"styles_path": "../../outside"}));
        assert_eq!(validate_v1(&value), Ok(()));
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
