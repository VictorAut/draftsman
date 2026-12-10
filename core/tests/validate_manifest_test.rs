//! End-to-end `validate` manifest-integration tests (architecture §11.7,
//! §12.2): the manifest assessment's findings are manifest-domain
//! warnings and informational version states — validate never fails on
//! them — and the missing-glossary condition applies only when the
//! manifest assesses as initialised.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-validate-manifest-test-{}-{}-{}",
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

fn run_json(root: &Path) -> (Option<i32>, Value, String) {
    let output: Output = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .args([
            "--json",
            "validate",
            "--project-root",
            root.to_str().unwrap(),
        ])
        .output()
        .expect("the binary can be spawned");
    (
        output.status.code(),
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout))
            .expect("output is valid JSON"),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

const HASH_EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

const GLOSSARY: &str = "## Term\n\n### Definition\n\nText.\n";

fn write_manifest(dir: &Path, content: &str) {
    std::fs::create_dir_all(dir.join(".draftsman")).unwrap();
    std::fs::write(dir.join(".draftsman/manifest.json"), content).unwrap();
}

fn write_glossary(dir: &Path, content: &str) {
    std::fs::write(dir.join(".draftsman/glossary.md"), content).unwrap();
}

fn valid_manifest(generator_version: i64) -> String {
    serde_json::json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": generator_version,
        "glossary_hash": HASH_EMPTY
    })
    .to_string()
}

fn code_at(envelope: &Value, index: usize) -> String {
    envelope["findings"][index]["code"]
        .as_str()
        .expect("code is a string")
        .to_string()
}

// --- §11.7: a valid manifest adds no manifest finding ---

#[test]
fn validate_valid_manifest_no_manifest_findings() {
    let dir = unique_dir("valid");
    write_manifest(&dir, &valid_manifest(1));
    write_glossary(&dir, GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["exit_category"], "success");
    assert!(envelope["findings"].as_array().unwrap().is_empty());
    cleanup(&dir);
}

#[test]
fn validate_legacy_artefacts_value_is_tolerated() {
    // A legacy `artefacts` value, array or not, is unknown data: the
    // manifest is valid and validate reports no manifest finding.
    for records in [
        serde_json::json!([{"path": "a.md", "expected_hash": HASH_EMPTY, "kind": "preserved"}]),
        serde_json::json!("not an array"),
    ] {
        let dir = unique_dir("legacy-artefacts");
        let mut manifest = serde_json::from_str::<Value>(&valid_manifest(1)).unwrap();
        manifest["artefacts"] = records;
        write_manifest(&dir, &manifest.to_string());
        write_glossary(&dir, GLOSSARY);
        let (code, envelope, _) = run_json(&dir);
        assert_eq!(code, Some(0));
        assert!(envelope["findings"].as_array().unwrap().is_empty());
        cleanup(&dir);
    }
}

// --- §11.7: manifest problems are warnings; the glossary is still validated ---

#[test]
fn validate_shape_invalid_manifest_warning_glossary_still_validated() {
    let dir = unique_dir("shape-invalid");
    write_manifest(
        &dir,
        "{\"schema_version\":1,\"initialised\":{\"state\":false}}",
    );
    write_glossary(
        &dir,
        "## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n",
    );
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(3), "the glossary error still fails validate");
    assert_eq!(envelope["exit_category"], "validation_failure");
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["code"], "INVALID_MANIFEST");
    assert_eq!(findings[0]["severity"], "warning");
    assert_eq!(findings[0]["domain"], "manifest");
    assert!(
        findings[0]["message"]
            .as_str()
            .unwrap()
            .contains("initialised.state"),
        "the message names the problem"
    );
    assert_eq!(findings[1]["code"], "ALIAS_COLLIDES_CANONICAL");
    cleanup(&dir);
}

// --- §12.2 rules 3–5: the version-gate states are informational ---

#[test]
fn validate_newer_schema_informational_never_fails() {
    let dir = unique_dir("newer-schema");
    let mut manifest = serde_json::from_str::<Value>(&valid_manifest(1)).unwrap();
    manifest["schema_version"] = serde_json::json!(2);
    write_manifest(&dir, &manifest.to_string());
    write_glossary(&dir, GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["exit_category"], "success");
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["code"], "SCHEMA_VERSION_NEWER");
    assert_eq!(findings[0]["severity"], "info");
    cleanup(&dir);
}

#[test]
fn validate_older_schema_informational_never_fails() {
    let dir = unique_dir("unknown-older");
    let mut manifest = serde_json::from_str::<Value>(&valid_manifest(1)).unwrap();
    manifest["schema_version"] = serde_json::json!(0);
    write_manifest(&dir, &manifest.to_string());
    write_glossary(&dir, GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["code"], "UNKNOWN_SCHEMA_VERSION");
    assert_eq!(findings[0]["severity"], "info");
    cleanup(&dir);
}

#[test]
fn validate_older_schema_still_validates_existing_glossary() {
    // An older-schema manifest is not an initialised project, but a
    // present glossary is still validated: the glossary's error is
    // reported alongside the informational version-mismatch finding.
    let dir = unique_dir("older-invalid-glossary");
    let mut manifest = serde_json::from_str::<Value>(&valid_manifest(1)).unwrap();
    manifest["schema_version"] = serde_json::json!(0);
    write_manifest(&dir, &manifest.to_string());
    write_glossary(
        &dir,
        "## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n",
    );
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["code"], "UNKNOWN_SCHEMA_VERSION");
    assert_eq!(findings[0]["severity"], "info");
    assert_eq!(findings[1]["code"], "ALIAS_COLLIDES_CANONICAL");
    assert_eq!(findings[1]["severity"], "error");
    cleanup(&dir);
}

#[test]
fn validate_generator_gated_manifest_succeeds_no_manifest_findings() {
    // Staleness is not validity: a manifest recorded by a newer core
    // yields no manifest finding and validate succeeds.
    let dir = unique_dir("generator-gated");
    write_manifest(&dir, &valid_manifest(2));
    write_glossary(&dir, GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert!(envelope["findings"].as_array().unwrap().is_empty());
    cleanup(&dir);
}

// --- §11.5 edge 4: the missing-glossary matrix over manifest states ---

#[test]
fn missing_glossary_valid_manifest_validation_failure() {
    let dir = unique_dir("missing-valid");
    write_manifest(&dir, &valid_manifest(1));
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    assert_eq!(code_at(&envelope, 0), "MISSING_GLOSSARY");
    assert_eq!(envelope["findings"][0]["domain"], "glossary");
    cleanup(&dir);
}

#[test]
fn missing_glossary_newer_schema_manifest_validation_failure() {
    // A newer-schema manifest still claims the project initialised
    // (§12.2 rule 4), so edge 4 applies.
    let dir = unique_dir("missing-newer");
    let mut manifest = serde_json::from_str::<Value>(&valid_manifest(1)).unwrap();
    manifest["schema_version"] = serde_json::json!(2);
    write_manifest(&dir, &manifest.to_string());
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(3));
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["code"], "SCHEMA_VERSION_NEWER");
    assert_eq!(findings[1]["code"], "MISSING_GLOSSARY");
    cleanup(&dir);
}

#[test]
fn missing_glossary_invalid_manifest_no_missing_glossary() {
    // A shape-invalid manifest is not an initialised project (§6.5): the
    // manifest finding is the sole carrier and edge 4 does not apply.
    let dir = unique_dir("missing-invalid");
    write_manifest(&dir, "{}");
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["code"], "INVALID_MANIFEST");
    assert_eq!(findings[0]["severity"], "warning");
    cleanup(&dir);
}

#[test]
fn missing_glossary_no_manifest_not_initialised() {
    // Continuity of the no-manifest ladder (§11.5 edge 2).
    let dir = unique_dir("missing-no-manifest");
    std::fs::create_dir_all(dir.join(".draftsman")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(code_at(&envelope, 0), "NOT_INITIALISED");
    cleanup(&dir);
}

// --- §11.5 edges 6 and 7: the manifest's own readability ---

#[test]
fn validate_manifest_unreadable_operational_failure() {
    let dir = unique_dir("unreadable");
    write_manifest(&dir, &valid_manifest(1));
    write_glossary(&dir, GLOSSARY);
    let manifest = dir.join(".draftsman/manifest.json");
    // A directory at the manifest path is the portable unreadable shape:
    // nothing at the manifest path can be read as the manifest.
    std::fs::remove_file(&manifest).unwrap();
    std::fs::create_dir(&manifest).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(4));
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(code_at(&envelope, 0), "NON_REGULAR_CANONICAL_PATH");
    cleanup(&dir);
}

#[test]
#[cfg(unix)]
fn validate_manifest_io_unreadable_reports_the_manifest_unreadable_finding() {
    // §11.5 edge 6: a manifest that exists as a regular file but cannot be
    // read for I/O reasons exits operational_failure (root-guarded).
    use std::os::unix::fs::PermissionsExt;
    let dir = unique_dir("io-unreadable");
    write_manifest(&dir, &valid_manifest(1));
    write_glossary(&dir, GLOSSARY);
    let manifest = dir.join(".draftsman/manifest.json");
    std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o000)).unwrap();
    let still_readable = std::fs::read(&manifest).is_ok();
    if still_readable {
        // Running privileged: the permission edge cannot be exercised.
        std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o644)).unwrap();
        return;
    }
    let (code, envelope, _) = run_json(&dir);
    std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(code, Some(4));
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(code_at(&envelope, 0), "MANIFEST_UNREADABLE");
    cleanup(&dir);
}

#[test]
fn validate_manifest_non_regular_operational_failure() {
    let dir = unique_dir("nonregular");
    write_manifest(&dir, &valid_manifest(1));
    std::fs::remove_file(dir.join(".draftsman/manifest.json")).unwrap();
    std::os::unix::fs::symlink("elsewhere.json", dir.join(".draftsman/manifest.json")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(4));
    assert_eq!(code_at(&envelope, 0), "NON_REGULAR_CANONICAL_PATH");
    cleanup(&dir);
}

// --- §11.5's exit precedence: a filesystem error dominates ---

#[test]
fn filesystem_error_dominates_with_a_manifest_problem_also_present() {
    let dir = unique_dir("precedence");
    write_manifest(&dir, "not json");
    let target = dir.join("elsewhere.md");
    std::fs::write(&target, "not a glossary").unwrap();
    std::os::unix::fs::symlink(&target, dir.join(".draftsman/glossary.md")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(4));
    assert_eq!(envelope["exit_category"], "operational_failure");
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["code"], "INVALID_MANIFEST");
    assert_eq!(findings[1]["code"], "NON_REGULAR_CANONICAL_PATH");
    cleanup(&dir);
}
