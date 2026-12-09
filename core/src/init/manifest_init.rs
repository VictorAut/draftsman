//! The initial manifest content (§12.2): the manifest written at the
//! initialisation commit point contains exactly the five normative fields
//! — `schema_version`, `initialised`, `generator_version`, `glossary_hash`
//! and an empty `artefacts` list — with no `vale` section and no unknown
//! fields. The first `generate` fills the artefact records.

use serde_json::{Value, json};

use crate::manifest::gate::CORE_CONTRACT_VERSION;
use crate::manifest::registry::SUPPORTED_SCHEMA_VERSION;

/// The glossary schema version recorded at initialisation (§12.2: the
/// `initialised.glossary_schema_version` provenance is set at
/// initialisation and by approved migrations only).
pub const GLOSSARY_SCHEMA_VERSION: i64 = 1;

/// Builds the initial manifest value for a committed glossary hash
/// (§12.2: hashes over the exact committed glossary bytes, no
/// normalisation; rule 6: manifest writes always carry the core's
/// supported contract version).
pub fn initial_manifest(glossary_hash: &str) -> Value {
    json!({
        "schema_version": SUPPORTED_SCHEMA_VERSION,
        "initialised": {
            "state": true,
            "glossary_schema_version": GLOSSARY_SCHEMA_VERSION,
        },
        "generator_version": CORE_CONTRACT_VERSION,
        "glossary_hash": glossary_hash,
        "artefacts": [],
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
    use serde_json::Value as V;

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn the_initial_manifest_carries_exactly_the_five_fields() {
        let manifest = initial_manifest(HASH_A);
        let object = manifest.as_object().expect("an object");
        assert_eq!(
            object.keys().cloned().collect::<Vec<_>>(),
            [
                "artefacts",
                "generator_version",
                "glossary_hash",
                "initialised",
                "schema_version"
            ],
            "exactly the five normative fields, in serde_json's sorted order"
        );
        assert_eq!(manifest["schema_version"], 1);
        assert_eq!(manifest["initialised"]["state"], true);
        assert_eq!(manifest["initialised"]["glossary_schema_version"], 1);
        assert_eq!(manifest["initialised"].as_object().unwrap().len(), 2);
        assert_eq!(manifest["generator_version"], 2);
        assert_eq!(manifest["glossary_hash"], HASH_A);
        assert_eq!(manifest["artefacts"], V::Array(vec![]));
        // No `vale` section is written at initialisation.
        assert!(manifest.get("vale").is_none());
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
        assert!(first.contains("\n  \"schema_version\""));
    }
}
