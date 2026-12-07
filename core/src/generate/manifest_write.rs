//! The manifest JSON write (§11.8, §12.2, §20.1): the updated manifest
//! is built from the parsed original value with the known fields updated in
//! place — generation record, `vale` section, `artefacts[]` — so unknown
//! top-level fields and unknown fields of kept records survive the rewrite
//! (additive fields never bump versions, §15.1). `initialised` is never
//! modified (§12.2 lifecycle). The `artefacts[]` array is sorted by the
//! canonical recorded form on write. A byte-identical updated manifest is
//! not written at all (mtime untouched), which makes idempotence hold for
//! the manifest as well as the artefacts.
//!
//! Two serialisation regimes are pinned so they cannot be conflated:
//! the canonical NFC-sorted form is normative for *generated artefact
//! bytes* (provider-owned); the manifest's JSON cosmetics are §20.1-deferred
//! with determinism required — pretty JSON, 2-space indent, one trailing
//! LF, UTF-8.

use std::path::Path;

use serde_json::Value;

use draftsman_core::manifest::canonical_recorded_form;

use crate::generate::write::atomic_write;

/// How the write leaves the `vale` section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValeDisposition {
    /// The section is left exactly as it is (absent stays absent; a
    /// present section keeps its recorded value verbatim).
    Unchanged,
    /// The section is omitted (a fully-cleared Vale state, §13.2).
    Omit,
    /// The section is written with the given canonical `styles_path`.
    Set(String),
}

/// One surviving `artefacts[]` record. Kept records preserve their unknown
/// fields (§15.1's additive rule); newly written or updated records are constructed fresh
/// from the known fields.
#[derive(Debug, Clone)]
pub enum RecordSource<'a> {
    /// The original record object, preserved verbatim.
    Verbatim(&'a Value),
    /// A fresh record object from the known fields.
    Fresh {
        path: String,
        expected_hash: String,
        kind: String,
    },
}

/// Builds the updated manifest value from the parsed original (§12.2).
pub fn build_updated_manifest(
    original: &Value,
    glossary_hash: &str,
    generator_version: i64,
    vale: ValeDisposition,
    records: Vec<RecordSource<'_>>,
) -> Value {
    let mut updated = original.clone();
    let object = updated
        .as_object_mut()
        .expect("a valid manifest is an object");

    // The generation record is refreshed on every completing run (§12.2).
    object.insert(
        "generator_version".to_string(),
        Value::from(generator_version),
    );
    object.insert("glossary_hash".to_string(), Value::from(glossary_hash));

    match vale {
        ValeDisposition::Unchanged => {}
        ValeDisposition::Omit => {
            object.remove("vale");
        }
        ValeDisposition::Set(styles_path) => {
            object.insert(
                "vale".to_string(),
                serde_json::json!({ "styles_path": styles_path }),
            );
        }
    }

    // The `artefacts[]` array is rebuilt from the surviving records, sorted
    // by the canonical recorded form (byte-wise).
    let mut sorted: Vec<(String, Value)> = records
        .into_iter()
        .map(|record| match record {
            RecordSource::Verbatim(value) => {
                let path = value
                    .get("path")
                    .and_then(|path| path.as_str())
                    .unwrap_or_default()
                    .to_string();
                (canonical_recorded_form(&path), value.clone())
            }
            RecordSource::Fresh {
                path,
                expected_hash,
                kind,
            } => {
                let value = serde_json::json!({
                    "path": path,
                    "expected_hash": expected_hash,
                    "kind": kind,
                });
                (canonical_recorded_form(&path), value)
            }
        })
        .collect();
    sorted.sort_by(|left, right| left.0.cmp(&right.0));
    object.insert(
        "artefacts".to_string(),
        Value::from(
            sorted
                .into_iter()
                .map(|(_, value)| value)
                .collect::<Vec<_>>(),
        ),
    );

    // `initialised` is never modified here (§12.2 lifecycle).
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
/// content (skip-on-identical, §11.8's idempotence rule): a byte-identical updated manifest is
/// not written, so the mtime stays untouched. Returns whether a write
/// happened. The write is an atomic single-file replacement whose
/// temporary file is created in the target file's own directory (§12.5).
pub fn write_if_changed(
    manifest_path: &Path,
    current_bytes: &[u8],
    updated: &Value,
) -> std::io::Result<bool> {
    let serialised = serialise(updated);
    if serialised.as_bytes() == current_bytes {
        return Ok(false);
    }
    atomic_write(manifest_path, serialised.as_bytes())?;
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
            "vale": {"styles_path": "styles"},
            "artefacts": [
                {"path": "styles/Draftsman/A.yml", "expected_hash": HASH_B, "kind": "vale-rule"}
            ]
        })
    }

    fn verbatim_record(value: &Value) -> RecordSource<'_> {
        RecordSource::Verbatim(value)
    }

    #[test]
    fn generation_record_refreshed_on_every_completing_run() {
        let updated = build_updated_manifest(
            &original_manifest(),
            "new-hash",
            7,
            ValeDisposition::Unchanged,
            Vec::new(),
        );
        assert_eq!(updated["generator_version"], 7);
        assert_eq!(updated["glossary_hash"], "new-hash");
    }

    #[test]
    fn initialised_object_never_modified() {
        let updated = build_updated_manifest(
            &original_manifest(),
            HASH_B,
            1,
            ValeDisposition::Omit,
            Vec::new(),
        );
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
        let updated =
            build_updated_manifest(&original, HASH_B, 1, ValeDisposition::Unchanged, Vec::new());
        assert_eq!(updated["future_field"], json!({"a": 1}));
    }

    #[test]
    fn unknown_fields_of_kept_records_preserved() {
        let mut original = original_manifest();
        original["artefacts"][0]["future_field"] = json!(42);
        let records = vec![verbatim_record(&original["artefacts"][0])];
        let updated =
            build_updated_manifest(&original, HASH_B, 1, ValeDisposition::Unchanged, records);
        assert_eq!(updated["artefacts"][0]["future_field"], 42);
        assert_eq!(updated["artefacts"][0]["path"], "styles/Draftsman/A.yml");
    }

    #[test]
    fn new_records_constructed_fresh() {
        let updated = build_updated_manifest(
            &original_manifest(),
            HASH_B,
            1,
            ValeDisposition::Unchanged,
            vec![RecordSource::Fresh {
                path: "styles/Draftsman/New.yml".to_string(),
                expected_hash: HASH_A.to_string(),
                kind: "vale-rule".to_string(),
            }],
        );
        let value = &updated["artefacts"][0];
        assert_eq!(value["path"], "styles/Draftsman/New.yml");
        assert_eq!(value["expected_hash"], HASH_A);
        assert_eq!(value["kind"], "vale-rule");
        // A fresh record carries no unknown fields.
        assert!(value.as_object().unwrap().len() == 3);
    }

    #[test]
    fn updated_records_drop_unknown_fields_but_keep_their_path() {
        // An updated record is constructed fresh from the known fields
        // (§12.2); the path spelling is preserved so the record identifies
        // the same file.
        let mut original = original_manifest();
        original["artefacts"][0]["future_field"] = json!(42);
        let updated = build_updated_manifest(
            &original,
            HASH_B,
            1,
            ValeDisposition::Unchanged,
            vec![RecordSource::Fresh {
                path: "styles/Draftsman/A.yml".to_string(),
                expected_hash: HASH_A.to_string(),
                kind: "vale-rule".to_string(),
            }],
        );
        assert_eq!(updated["artefacts"][0]["expected_hash"], HASH_A);
        assert!(updated["artefacts"][0].get("future_field").is_none());
    }

    #[test]
    fn artefacts_sorted_by_canonical_form() {
        let original = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": HASH_A,
            "artefacts": []
        });
        let records = vec![
            RecordSource::Fresh {
                path: "b/R.yml".to_string(),
                expected_hash: HASH_A.to_string(),
                kind: "vale-rule".to_string(),
            },
            RecordSource::Fresh {
                path: "a//R.yml".to_string(), // canonical form "a/R.yml"
                expected_hash: HASH_B.to_string(),
                kind: "vale-rule".to_string(),
            },
            RecordSource::Fresh {
                path: "a/R.yml".to_string(),
                expected_hash: HASH_A.to_string(),
                kind: "vale-rule".to_string(),
            },
        ];
        let updated =
            build_updated_manifest(&original, HASH_B, 1, ValeDisposition::Unchanged, records);
        let paths: Vec<String> = updated["artefacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["path"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(paths, ["a//R.yml", "a/R.yml", "b/R.yml"]);
    }

    #[test]
    fn vale_section_omitted_when_all_removed() {
        let updated = build_updated_manifest(
            &original_manifest(),
            HASH_B,
            1,
            ValeDisposition::Omit,
            Vec::new(),
        );
        assert!(updated.get("vale").is_none());
    }

    #[test]
    fn vale_section_kept_when_any_retained() {
        let original = original_manifest();
        let records = vec![verbatim_record(&original["artefacts"][0])];
        let updated = build_updated_manifest(
            &original_manifest(),
            HASH_B,
            1,
            ValeDisposition::Unchanged,
            records,
        );
        assert_eq!(updated["vale"]["styles_path"], "styles");
    }

    #[test]
    fn styles_path_recorded_on_creation_even_with_blocked() {
        // A creation run completing with blocked findings still records
        // the styles path with whatever records it created, possibly none
        // (§13.2).
        let original = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": HASH_A,
            "artefacts": []
        });
        let updated = build_updated_manifest(
            &original,
            HASH_B,
            1,
            ValeDisposition::Set("new-styles".to_string()),
            Vec::new(),
        );
        assert_eq!(updated["vale"]["styles_path"], "new-styles");
        assert_eq!(updated["artefacts"], json!([]));
    }

    #[test]
    fn serialisation_is_pretty_with_one_trailing_newline() {
        let updated = build_updated_manifest(
            &original_manifest(),
            HASH_B,
            1,
            ValeDisposition::Unchanged,
            Vec::new(),
        );
        let text = serialise(&updated);
        assert!(text.ends_with("}\n"));
        assert!(!text.ends_with("\n\n"));
        assert!(text.contains("\n  \"schema_version\""));
    }

    #[test]
    fn write_skipped_when_byte_identical() {
        let fixture = unique_dir("skip-identical");
        let manifest_path = fixture.join("manifest.json");
        let updated = build_updated_manifest(
            &original_manifest(),
            HASH_B,
            1,
            ValeDisposition::Unchanged,
            Vec::new(),
        );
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
        let updated = build_updated_manifest(
            &original_manifest(),
            HASH_B,
            1,
            ValeDisposition::Unchanged,
            Vec::new(),
        );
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
        let first = build_updated_manifest(
            &original_manifest(),
            HASH_B,
            1,
            ValeDisposition::Set("styles".to_string()),
            vec![RecordSource::Fresh {
                path: "styles/Draftsman/R.yml".to_string(),
                expected_hash: HASH_A.to_string(),
                kind: "vale-rule".to_string(),
            }],
        );
        let second = build_updated_manifest(
            &original_manifest(),
            HASH_B,
            1,
            ValeDisposition::Set("styles".to_string()),
            vec![RecordSource::Fresh {
                path: "styles/Draftsman/R.yml".to_string(),
                expected_hash: HASH_A.to_string(),
                kind: "vale-rule".to_string(),
            }],
        );
        assert_eq!(first, second);
        let _ = SystemTime::now();
    }
}
