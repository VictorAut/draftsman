//! Packaging compatibility metadata guard (architecture §14.2, §14.3): the
//! `packaged/compatibility.json` file must keep declaring the core contract
//! version range the packaged build supports and the target platform of the
//! packaged executable. The range is a release declaration, not a runtime
//! input: compatibility is guaranteed by bundling the core with the
//! integration.

use std::path::Path;

/// The metadata file, relative to the test's working directory (`core/`).
const METADATA_PATH: &str = "../packaged/compatibility.json";

/// The packaged core target the integrations must bundle (§14.3).
const PACKAGED_CORE_TARGET: &str = "x86_64-unknown-linux-musl";

#[test]
fn compatibility_metadata_matches_the_core() {
    let path = Path::new(METADATA_PATH);
    let raw = std::fs::read_to_string(path).unwrap_or_else(|error| {
        panic!(
            "packaging compatibility metadata is missing or unreadable at \
             {METADATA_PATH} (expected relative to the core directory): \
             {error}"
        )
    });

    let metadata: serde_json::Value = serde_json::from_str(&raw)
        .unwrap_or_else(|error| panic!("{METADATA_PATH} is not valid JSON: {error}"));

    let range = metadata
        .get("supported_core_contract_range")
        .unwrap_or_else(|| panic!("{METADATA_PATH} lacks supported_core_contract_range"));
    let min = range
        .get("min")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or_else(|| panic!("{METADATA_PATH} lacks supported_core_contract_range.min"));
    let max = range
        .get("max")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or_else(|| panic!("{METADATA_PATH} lacks supported_core_contract_range.max"));

    let contract = draftsman_core::manifest::CORE_CONTRACT_VERSION;
    assert!(
        min <= contract && contract <= max,
        "{METADATA_PATH} declares supported_core_contract_range {min}..{max}, \
         which does not cover the core contract version {contract}"
    );

    let target = metadata
        .get("packaged_core_target")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| panic!("{METADATA_PATH} lacks packaged_core_target"));
    assert_eq!(
        target, PACKAGED_CORE_TARGET,
        "{METADATA_PATH} declares packaged_core_target {target:?}, expected \
         {PACKAGED_CORE_TARGET:?}"
    );
}
