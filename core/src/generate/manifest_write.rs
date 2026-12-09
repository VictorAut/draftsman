//! The manifest JSON write (architecture §11.8, §12.2, §20.1): the updated
//! manifest is built by cloning the parsed original value and refreshing
//! only the generation record (`glossary_hash`, `generator_version`). Every
//! other field — `artefacts[]` and its records, the `initialised` object and
//! any unknown top-level field — survives the rewrite exactly as read, in
//! the same order (additive fields never bump versions, §15.1). A
//! byte-identical updated manifest is not written at all (mtime untouched),
//! which makes idempotence hold for the manifest.
//!
//! Manifest JSON cosmetics are §20.1-deferred with determinism required —
//! pretty JSON, 2-space indent, one trailing LF, UTF-8.

use std::path::Path;

use serde_json::Value;

/// Builds the updated manifest value from the parsed original (§11.8,
/// §12.2). The original is cloned and only the two generation-record fields
/// are inserted: `artefacts[]` is neither rebuilt nor sorted, the
/// `initialised` object is untouched, and unknown fields (including a
/// preserved legacy section) are preserved verbatim.
pub fn build_updated_manifest(
    original: &Value,
    glossary_hash: &str,
    generator_version: i64,
) -> Value {
    let mut updated = original.clone();
    let object = updated
        .as_object_mut()
        .expect("a valid manifest is an object");

    object.insert(
        "generator_version".to_string(),
        Value::from(generator_version),
    );
    object.insert("glossary_hash".to_string(), Value::from(glossary_hash));

    updated
}

/// Serialises the manifest the way the write emits it: pretty JSON,
/// 2-space indent, one trailing LF, UTF-8.
pub fn serialise(value: &Value) -> String {
    let mut json = serde_json::to_string_pretty(value).expect("manifest serialisation cannot fail");
    json.push('\n');
    json
}

/// Writes the updated manifest only when it differs from the current file
/// content (skip-on-identical, §11.8's idempotence rule): a byte-identical
/// updated manifest is not written, so the mtime stays untouched. Returns
/// whether a write happened. The write is an atomic single-file replacement
/// whose temporary file is created in the target file's own directory
/// (§12.5).
pub fn write_if_changed(
    manifest_path: &Path,
    current_bytes: &[u8],
    updated: &Value,
) -> std::io::Result<bool> {
    let serialised = serialise(updated);
    if serialised.as_bytes() == current_bytes {
        return Ok(false);
    }
    draftsman_core::atomic::atomic_write(manifest_path, serialised.as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::SystemTime;

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-manifest-write-test-{}-{}-{}",
            label,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("fixture directory can be created");
        dir
    }

    fn cleanup(path: &Path) {
        let _ = fs::remove_dir_all(path);
        let _ = fs::remove_file(path);
    }

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const HASH_B: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn original_manifest() -> Value {
        json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": HASH_A,
            "future_section": {"styles_path": "preserved"},
            "artefacts": [
                {"path": "rules/B.yml", "expected_hash": HASH_B, "kind": "future-kind"},
                {"path": "rules/A.yml", "expected_hash": HASH_A, "kind": "future-kind"}
            ]
        })
    }

    #[test]
    fn generation_record_refreshed_on_every_completing_run() {
        let updated = build_updated_manifest(&original_manifest(), HASH_B, 6);
        assert_eq!(updated["generator_version"], 6);
        assert_eq!(updated["glossary_hash"], HASH_B);
    }

    #[test]
    fn initialised_object_never_modified() {
        let updated = build_updated_manifest(&original_manifest(), HASH_B, 6);
        assert_eq!(
            updated["initialised"],
            json!({"state": true, "glossary_schema_version": 1})
        );
    }

    #[test]
    fn unknown_top_level_fields_preserved() {
        let mut original = original_manifest();
        original
            .as_object_mut()
            .unwrap()
            .insert("future_field".to_string(), json!({"a": 1}));
        let updated = build_updated_manifest(&original, HASH_B, 6);
        assert_eq!(updated["future_field"], json!({"a": 1}));
        assert_eq!(updated["future_section"]["styles_path"], "preserved");
    }

    #[test]
    fn manifest_write_preserves_unknown_fields_and_artefact_order() {
        let mut original = original_manifest();
        original["artefacts"][0]["future_field"] = json!(42);
        let updated = build_updated_manifest(&original, HASH_B, 6);
        assert_eq!(updated["artefacts"][0]["future_field"], 42);
        assert_eq!(updated["artefacts"][0]["path"], "rules/B.yml");
        assert_eq!(updated["artefacts"][1]["path"], "rules/A.yml");
        assert_eq!(updated["artefacts"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn artefacts_are_not_dropped_or_reordered() {
        let updated = build_updated_manifest(&original_manifest(), HASH_B, 6);
        let paths: Vec<&str> = updated["artefacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths, ["rules/B.yml", "rules/A.yml"]);
    }

    #[test]
    fn serialisation_is_pretty_with_one_trailing_newline() {
        let updated = build_updated_manifest(&original_manifest(), HASH_B, 6);
        let text = serialise(&updated);
        assert!(text.ends_with("}\n"));
        assert!(!text.ends_with("\n\n"));
        assert!(text.contains("\n  \"schema_version\""));
    }

    #[test]
    fn write_skipped_when_byte_identical() {
        let fixture = unique_dir("skip-identical");
        let manifest_path = fixture.join("manifest.json");
        let updated = build_updated_manifest(&original_manifest(), HASH_B, 6);
        let bytes = serialise(&updated).into_bytes();
        fs::write(&manifest_path, &bytes).unwrap();
        let before = fs::metadata(&manifest_path).unwrap().modified().unwrap();
        // Determinism aside, guarantee a different mtime window.
        std::thread::sleep(std::time::Duration::from_millis(2));
        let written = write_if_changed(&manifest_path, &bytes, &updated).expect("no error");
        assert!(!written, "a byte-identical manifest is not written");
        let after = fs::metadata(&manifest_path).unwrap().modified().unwrap();
        assert_eq!(before, after, "the mtime stays untouched");
        cleanup(&fixture);
    }

    #[test]
    fn write_happens_when_content_differs() {
        let fixture = unique_dir("write-differs");
        let manifest_path = fixture.join("manifest.json");
        fs::write(&manifest_path, b"{\n  \"old\": true\n}\n").unwrap();
        let updated = build_updated_manifest(&original_manifest(), HASH_B, 6);
        let written = write_if_changed(&manifest_path, b"{\n  \"old\": true\n}\n", &updated)
            .expect("no error");
        assert!(written);
        let on_disk = fs::read_to_string(&manifest_path).unwrap();
        assert_eq!(on_disk, serialise(&updated));
        cleanup(&fixture);
    }

    #[test]
    fn system_time_is_not_needed_for_determinism() {
        // A guard against accidental non-determinism sneaking into the
        // serialised manifest: two builds from the same inputs are equal.
        let first = build_updated_manifest(&original_manifest(), HASH_B, 6);
        let second = build_updated_manifest(&original_manifest(), HASH_B, 6);
        assert_eq!(first, second);
        let _ = SystemTime::now();
    }
}
