//! The initial manifest content (§12.2): the manifest written at the
//! initialisation commit point contains exactly the `initialised` section,
//! with no other fields.

use serde_json::{Value, json};

/// Builds the initial manifest value (§12.2).
pub fn initial_manifest() -> Value {
    json!({
        "initialised": {
            "state": true,
        },
    })
}

/// Serialises the manifest the way the write emits it (§12.2, §20.1):
/// pretty JSON, 2-space indent, one trailing LF, UTF-8. Key order is
/// `serde_json`'s map order (sorted); the cosmetics are pinned only for
/// determinism.
pub fn serialise(value: &Value) -> String {
    let mut json = serde_json::to_string_pretty(value).expect("manifest serialisation cannot fail");
    json.push('\n');
    json
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_initial_manifest_carries_exactly_the_one_section() {
        let manifest = initial_manifest();
        let object = manifest.as_object().expect("an object");
        assert_eq!(
            object.keys().cloned().collect::<Vec<_>>(),
            ["initialised"],
            "exactly the one field"
        );
        assert_eq!(manifest["initialised"]["state"], true);
        assert_eq!(manifest["initialised"].as_object().unwrap().len(), 1);
    }

    #[test]
    fn the_initial_manifest_serialises_byte_exactly() {
        let expected = "{\n  \"initialised\": {\n    \"state\": true\n  }\n}\n";
        assert_eq!(serialise(&initial_manifest()), expected);
    }

    #[test]
    fn the_serialisation_is_deterministic_pretty_json_with_one_trailing_lf() {
        let first = serialise(&initial_manifest());
        let second = serialise(&initial_manifest());
        assert_eq!(first, second, "same inputs produce byte-identical output");
        assert!(first.ends_with("}\n"));
        assert!(!first.ends_with("\n\n"));
    }
}
