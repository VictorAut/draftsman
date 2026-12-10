//! The initial manifest content (§12.2): the manifest written at the
//! initialisation commit point contains exactly two fields — `glossary_hash`
//! and `initialised` — with no unknown fields. `generate` refreshes only
//! `glossary_hash`.

use serde_json::{Value, json};

/// Builds the initial manifest value for a committed glossary hash
/// (§12.2: hashes over the exact committed glossary bytes, no
/// normalisation).
pub fn initial_manifest(glossary_hash: &str) -> Value {
    json!({
        "initialised": {
            "state": true,
        },
        "glossary_hash": glossary_hash,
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

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn the_initial_manifest_carries_exactly_the_two_fields() {
        let manifest = initial_manifest(HASH_A);
        let object = manifest.as_object().expect("an object");
        assert_eq!(
            object.keys().cloned().collect::<Vec<_>>(),
            ["glossary_hash", "initialised"],
            "exactly the two fields, in serde_json's sorted order"
        );
        assert_eq!(manifest["glossary_hash"], HASH_A);
        assert_eq!(manifest["initialised"]["state"], true);
        assert_eq!(manifest["initialised"].as_object().unwrap().len(), 1);
    }

    #[test]
    fn the_initial_manifest_serialises_byte_exactly() {
        let expected = format!(
            "{{\n  \"glossary_hash\": \"{HASH_A}\",\n  \"initialised\": {{\n    \"state\": true\n  }}\n}}\n"
        );
        assert_eq!(serialise(&initial_manifest(HASH_A)), expected);
    }

    #[test]
    fn the_hash_is_propagated_verbatim() {
        let manifest = initial_manifest("abc123");
        assert_eq!(manifest["glossary_hash"], "abc123");
    }

    #[test]
    fn the_serialisation_is_deterministic_pretty_json_with_one_trailing_lf() {
        let first = serialise(&initial_manifest(HASH_A));
        let second = serialise(&initial_manifest(HASH_A));
        assert_eq!(first, second, "same inputs produce byte-identical output");
        assert!(first.ends_with("}\n"));
        assert!(!first.ends_with("\n\n"));
        assert!(first.contains("\n  \"glossary_hash\""));
    }
}
