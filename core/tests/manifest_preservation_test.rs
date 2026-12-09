//! Preserve-unknown regression (architecture §12.2, §12.3; WI033 decision
//! (a)): a manifest written by an earlier version may carry `vale-rule`
//! records and a `vale` section. The core supports no artefact kind in v1,
//! so every such record is inert: `generate` preserves it verbatim and
//! never touches the file it names, and `status` reports its cheap health
//! with `action: none`.
//!
//! This file deliberately carries the legacy tokens: it is the single
//! allowlisted fixture for them.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use draftsman_core::manifest::sha256_hex;
use serde_json::{Value, json};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-preservation-test-{}-{}-{}",
        label,
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("fixture directory can be created");
    dir
}

fn cleanup(path: &Path) {
    let _ = std::fs::remove_dir_all(path);
    let _ = std::fs::remove_file(path);
}

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let output: Output = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .args(args)
        .output()
        .expect("the binary can be spawned");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn generate(root: &Path) -> (Option<i32>, Value) {
    let (code, stdout, _) = run(&[
        "--json",
        "generate",
        "--project-root",
        root.to_str().unwrap(),
    ]);
    (code, serde_json::from_str(&stdout).expect("valid JSON"))
}

fn status(root: &Path) -> (Option<i32>, Value) {
    let (code, stdout, _) = run(&["--json", "status", "--project-root", root.to_str().unwrap()]);
    (code, serde_json::from_str(&stdout).expect("valid JSON"))
}

const GLOSSARY: &str = "## Term\n\n### Definition\n\nText.\n";
const CONTENT_A: &[u8] = b"legacy rule content A\n";
const CONTENT_B: &[u8] = b"legacy rule content B\n";

fn tree(label: &str, manifest: &Value) -> PathBuf {
    let root = unique_dir(label);
    std::fs::create_dir_all(root.join(".draftsman")).unwrap();
    std::fs::write(root.join(".draftsman/glossary.md"), GLOSSARY).unwrap();
    std::fs::write(root.join(".draftsman/governance.md"), b"governance").unwrap();
    std::fs::write(root.join(".draftsman/manifest.json"), manifest.to_string()).unwrap();
    root
}

fn legacy_manifest(generator_version: i64, artefacts: Value) -> Value {
    json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": generator_version,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
        "vale": {"styles_path": "styles", "legacy_note": "kept"},
        "future_field": {"a": 1},
        "artefacts": artefacts,
    })
}

fn legacy_record(path: &str, content: &[u8], extra: Value) -> Value {
    let mut record = json!({
        "path": path,
        "expected_hash": sha256_hex(content),
        "kind": "vale-rule",
    });
    if let Value::Object(extra) = extra {
        for (key, value) in extra {
            record[key] = value;
        }
    }
    record
}

#[test]
fn generate_preserves_legacy_records_and_the_vale_section() {
    let manifest = legacy_manifest(
        2,
        json!([
            legacy_record(
                "styles/Draftsman/B.yml",
                CONTENT_B,
                json!({"future_field": 42})
            ),
            legacy_record("styles/Draftsman/A.yml", CONTENT_A, json!({}))
        ]),
    );
    let root = tree("generate-preserves", &manifest);
    std::fs::create_dir_all(root.join("styles/Draftsman")).unwrap();
    std::fs::write(root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
    std::fs::write(root.join("styles/Draftsman/B.yml"), CONTENT_B).unwrap();

    let (code, envelope) = generate(&root);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["artefacts"], json!([]));
    assert_eq!(envelope["generation"]["generator_version"], 6);
    assert!(envelope["generation"].get("styles_path").is_none());

    let written: Value =
        serde_json::from_slice(&std::fs::read(root.join(".draftsman/manifest.json")).unwrap())
            .unwrap();
    // The `vale` section and every unknown field survive verbatim.
    assert_eq!(written["vale"], manifest["vale"]);
    assert_eq!(written["future_field"], manifest["future_field"]);
    // Every record survives, in order, with its unknown fields.
    assert_eq!(written["artefacts"], manifest["artefacts"]);
    // The generation record was refreshed.
    assert_eq!(written["generator_version"], 6);
    // The files named by the records are untouched.
    assert_eq!(
        std::fs::read(root.join("styles/Draftsman/A.yml")).unwrap(),
        CONTENT_A
    );
    assert_eq!(
        std::fs::read(root.join("styles/Draftsman/B.yml")).unwrap(),
        CONTENT_B
    );

    // A second run is byte-identical (skip-on-identical idempotence holds
    // with preserved records present).
    let bytes = std::fs::read(root.join(".draftsman/manifest.json")).unwrap();
    let (second_code, _) = generate(&root);
    assert_eq!(second_code, Some(0));
    assert_eq!(
        std::fs::read(root.join(".draftsman/manifest.json")).unwrap(),
        bytes
    );

    cleanup(&root);
}

#[test]
fn generate_does_not_recreate_a_deleted_preserved_file() {
    let manifest = legacy_manifest(
        6,
        json!([legacy_record(
            "styles/Draftsman/Gone.yml",
            CONTENT_A,
            json!({})
        )]),
    );
    let root = tree("deleted-file", &manifest);
    std::fs::create_dir_all(root.join("styles/Draftsman")).unwrap();
    let file = root.join("styles/Draftsman/Gone.yml");
    std::fs::write(&file, CONTENT_A).unwrap();

    let (code, _) = generate(&root);
    assert_eq!(code, Some(0));
    std::fs::remove_file(&file).unwrap();

    let (code, _) = generate(&root);
    assert_eq!(code, Some(0));
    assert!(!file.exists(), "a deleted preserved file is not recreated");
    let (_, envelope) = status(&root);
    assert_eq!(envelope["artefacts"][0]["state"], "missing");
    cleanup(&root);
}

#[test]
fn status_reports_preserved_records_with_cheap_health() {
    let manifest = legacy_manifest(
        6,
        json!([
            legacy_record("styles/Draftsman/Match.yml", b"", json!({})),
            legacy_record("styles/Draftsman/Changed.yml", b"", json!({})),
            legacy_record("styles/Draftsman/Missing.yml", b"", json!({})),
            legacy_record("styles/Draftsman/Odd.yml", b"", json!({}))
        ]),
    );
    let root = tree("status-health", &manifest);
    std::fs::create_dir_all(root.join("styles/Draftsman")).unwrap();
    std::fs::write(root.join("styles/Draftsman/Match.yml"), b"").unwrap();
    std::fs::write(root.join("styles/Draftsman/Changed.yml"), b"different").unwrap();
    std::os::unix::fs::symlink("nowhere.yml", root.join("styles/Draftsman/Odd.yml")).unwrap();

    let (code, envelope) = status(&root);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    let entries = envelope["artefacts"].as_array().unwrap();
    assert_eq!(entries.len(), 4);
    assert_eq!(entries[0]["path"], "styles/Draftsman/Match.yml");
    assert_eq!(entries[0]["action"], "none");
    assert_eq!(entries[0]["state"], "match");
    assert_eq!(entries[1]["state"], "changed");
    assert_eq!(entries[2]["state"], "missing");
    assert_eq!(entries[3]["state"], "non-regular");
    // No validator-specific finding is produced.
    let codes: Vec<&str> = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["code"].as_str().unwrap())
        .collect();
    assert!(!codes.contains(&"RECORDED_STYLES_PATH"));
    assert!(!codes.contains(&"INVALID_STYLES_PATH"));
    assert!(codes.contains(&"NON_REGULAR_ARTEFACT"));
    // Compatibility is still reported for `status`.
    assert_eq!(envelope["compatibility"]["compatible"], true);
    cleanup(&root);
}

#[test]
fn status_ignores_a_vale_section() {
    let manifest = legacy_manifest(
        6,
        json!([legacy_record(
            "styles/Draftsman/A.yml",
            CONTENT_A,
            json!({})
        )]),
    );
    let root = tree("status-ignores-section", &manifest);
    std::fs::create_dir_all(root.join("styles/Draftsman")).unwrap();
    std::fs::write(root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();

    let (code, envelope) = status(&root);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert!(
        envelope["findings"].as_array().unwrap().is_empty(),
        "the recorded validator section produces no finding"
    );
    assert_eq!(envelope["artefacts"][0]["state"], "match");
    cleanup(&root);
}

#[test]
fn a_malformed_legacy_section_is_ignored_and_preserved() {
    // Validity no longer inspects the section: a malformed section is
    // ignored by validity and preserved verbatim by the write.
    let malformed = json!({"styles_path": 5, "extra": ["x"]});
    let mut manifest = legacy_manifest(
        2,
        json!([legacy_record(
            "styles/Draftsman/A.yml",
            CONTENT_A,
            json!({})
        )]),
    );
    manifest["vale"] = malformed.clone();
    let root = tree("malformed-section", &manifest);
    std::fs::create_dir_all(root.join("styles/Draftsman")).unwrap();
    std::fs::write(root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();

    let (code, envelope) = generate(&root);
    assert_eq!(code, Some(0), "{envelope}");
    let written: Value =
        serde_json::from_slice(&std::fs::read(root.join(".draftsman/manifest.json")).unwrap())
            .unwrap();
    assert_eq!(written["vale"], malformed);
    cleanup(&root);
}

#[test]
fn a_legacy_record_without_a_section_is_valid() {
    // §12.2 validity rule 2 is withdrawn: a `vale-rule` record no longer
    // requires a `vale` section.
    let manifest = json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 6,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
        "artefacts": [legacy_record("styles/Draftsman/A.yml", CONTENT_A, json!({}))],
    });
    let root = tree("no-section", &manifest);
    std::fs::create_dir_all(root.join("styles/Draftsman")).unwrap();
    std::fs::write(root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();

    let (code, envelope) = status(&root);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["artefacts"][0]["state"], "match");
    assert!(
        !envelope["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["code"] == "INVALID_MANIFEST")
    );
    cleanup(&root);
}
