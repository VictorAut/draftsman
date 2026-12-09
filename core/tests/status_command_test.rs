//! End-to-end `status` command tests (architecture §11.9, §11.5, §12.2,
//! §12.3): the built binary is spawned in temp project trees, verifying the
//! pinned edges applicable to `status`, the per-record cheap health, the
//! staleness findings, the version-gate reporting, the suppression rules
//! and the strictly read-only behaviour.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use draftsman_core::manifest::sha256_hex;
use serde_json::Value;

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-status-test-{}-{}-{}",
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

fn parse_json(text: &str) -> Value {
    serde_json::from_str(text).expect("output is valid JSON")
}

fn run_json(root: &Path) -> (Option<i32>, Value, String) {
    let (code, stdout, stderr) =
        run(&["--json", "status", "--project-root", root.to_str().unwrap()]);
    (code, parse_json(&stdout), stderr)
}

fn run_human(root: &Path) -> (Option<i32>, String) {
    let (code, stdout, stderr) = run(&["status", "--project-root", root.to_str().unwrap()]);
    if code == Some(0) {
        (code, stdout)
    } else {
        (code, stderr)
    }
}

/// The glossary content the standard fixtures use.
const GLOSSARY: &str = "## Term\n\n### Definition\n\nText.\n";

const HASH_EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// A valid v1 manifest (§12.2) whose recorded glossary hash is the hash of
/// `glossary_content`.
fn manifest_json(glossary_content: &str, artefacts: Value) -> String {
    serde_json::json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 6,
        "glossary_hash": sha256_hex(glossary_content.as_bytes()),
        "artefacts": artefacts
    })
    .to_string()
}

fn write_manifest(dir: &Path, content: &str) {
    std::fs::create_dir_all(dir.join(".draftsman")).unwrap();
    std::fs::write(dir.join(".draftsman/manifest.json"), content).unwrap();
    std::fs::write(dir.join(".draftsman/governance.md"), b"governance").unwrap();
}

fn write_glossary(dir: &Path, content: &str) {
    std::fs::write(dir.join(".draftsman/glossary.md"), content).unwrap();
}

#[cfg(unix)]
enum UnreadableOutcome {
    Applied,
    Privileged,
}

#[cfg(unix)]
fn make_unreadable(path: &Path) -> UnreadableOutcome {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(path).is_ok() {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
        UnreadableOutcome::Privileged
    } else {
        UnreadableOutcome::Applied
    }
}

#[cfg(unix)]
fn restore_readable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
}

fn finding_code(envelope: &Value, index: usize) -> String {
    envelope["findings"][index]["code"]
        .as_str()
        .expect("code is a string")
        .to_string()
}

fn artefact_state(envelope: &Value, index: usize) -> String {
    envelope["artefacts"][index]["state"]
        .as_str()
        .expect("state is a string")
        .to_string()
}

// --- Edge 2: no manifest ---

#[test]
fn status_no_manifest_success_not_initialised() {
    let dir = unique_dir("no-manifest");
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(envelope["command"], "status");
    assert_eq!(envelope["project_root"], dir.to_str().unwrap());
    assert_eq!(envelope["findings"].as_array().unwrap().len(), 1);
    assert_eq!(envelope["findings"][0]["domain"], "manifest");
    assert_eq!(envelope["findings"][0]["severity"], "info");
    assert_eq!(envelope["findings"][0]["code"], "NOT_INITIALISED");
    assert_eq!(envelope["artefacts"], serde_json::json!([]));
    cleanup(&dir);
}

// --- The canonicalisation failure edge ---

#[test]
fn status_unresolvable_root_invocation_failure() {
    let missing = std::env::temp_dir().join("draftsman-status-test-nowhere");
    cleanup(&missing);
    let (code, stdout, _) = run(&[
        "--json",
        "status",
        "--project-root",
        missing.to_str().unwrap(),
    ]);
    assert_eq!(code, Some(2));
    let envelope = parse_json(&stdout);
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert!(envelope.get("project_root").is_none());
    assert_eq!(envelope["findings"][0]["code"], "PROJECT_ROOT_UNRESOLVABLE");
}

// --- Edges 6 and 7: the manifest probe ladder ---

#[test]
fn status_manifest_unreadable_non_failing() {
    let dir = unique_dir("unreadable-manifest");
    write_manifest(&dir, &manifest_json(GLOSSARY, serde_json::json!([])));
    write_glossary(&dir, GLOSSARY);
    let manifest = dir.join(".draftsman/manifest.json");
    if cfg!(unix) && matches!(make_unreadable(&manifest), UnreadableOutcome::Privileged) {
        return;
    }
    let (code, envelope, _) = run_json(&dir);
    #[cfg(unix)]
    restore_readable(&manifest);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(envelope["findings"][0]["domain"], "filesystem");
    assert_eq!(envelope["findings"][0]["severity"], "error");
    assert_eq!(envelope["findings"][0]["code"], "MANIFEST_UNREADABLE");
    assert!(envelope["artefacts"].as_array().unwrap().is_empty());
    cleanup(&dir);
}

#[test]
fn status_manifest_non_regular_names_path() {
    let dir = unique_dir("nonregular-manifest");
    write_manifest(&dir, "{}");
    std::fs::remove_file(dir.join(".draftsman/manifest.json")).unwrap();
    std::fs::create_dir(dir.join(".draftsman/manifest.json")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    let finding = &envelope["findings"][0];
    assert_eq!(finding["domain"], "filesystem");
    assert_eq!(finding["severity"], "error");
    assert_eq!(finding["code"], "NON_REGULAR_CANONICAL_PATH");
    assert!(
        finding["message"]
            .as_str()
            .unwrap()
            .contains("manifest.json"),
        "the message names the path"
    );
    cleanup(&dir);
}

#[test]
fn status_draftsman_dir_symlink_short_circuits() {
    let dir = unique_dir("draftsman-symlink");
    let target = dir.join("elsewhere");
    std::fs::create_dir_all(&target).unwrap();
    std::os::unix::fs::symlink(&target, dir.join(".draftsman")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["findings"].as_array().unwrap().len(), 1);
    assert_eq!(
        envelope["findings"][0]["code"],
        "NON_REGULAR_CANONICAL_PATH"
    );
    assert!(
        envelope["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains(".draftsman"),
        "the message names the directory"
    );
    cleanup(&dir);
}

// --- Edge 5: missing or unreadable canonical files ---

#[test]
fn status_missing_glossary_error_indeterminate_staleness() {
    let dir = unique_dir("missing-glossary");
    write_manifest(&dir, &manifest_json(GLOSSARY, serde_json::json!([])));
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    let finding = &envelope["findings"][0];
    assert_eq!(finding["domain"], "filesystem");
    assert_eq!(finding["severity"], "error");
    assert_eq!(finding["code"], "CANONICAL_FILE_MISSING");
    assert!(
        finding["message"].as_str().unwrap().contains("glossary.md"),
        "the message names the file"
    );
    let codes: Vec<&str> = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap())
        .collect();
    assert!(!codes.contains(&"INPUTS_CHANGED"));
    assert!(!codes.contains(&"GENERATOR_VERSION_MISMATCH"));
    cleanup(&dir);
}

#[test]
fn status_unreadable_glossary_error_indeterminate_staleness() {
    let dir = unique_dir("unreadable-glossary");
    write_manifest(&dir, &manifest_json(GLOSSARY, serde_json::json!([])));
    write_glossary(&dir, GLOSSARY);
    let glossary = dir.join(".draftsman/glossary.md");
    if cfg!(unix) && matches!(make_unreadable(&glossary), UnreadableOutcome::Privileged) {
        return;
    }
    let (code, envelope, _) = run_json(&dir);
    #[cfg(unix)]
    restore_readable(&glossary);
    assert_eq!(code, Some(0));
    let finding = &envelope["findings"][0];
    assert_eq!(finding["domain"], "filesystem");
    assert_eq!(finding["severity"], "error");
    assert_eq!(finding["code"], "CANONICAL_FILE_UNREADABLE");
    let codes: Vec<&str> = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap())
        .collect();
    assert!(!codes.contains(&"INPUTS_CHANGED"));
    cleanup(&dir);
}

#[test]
fn status_missing_governance_error() {
    let dir = unique_dir("missing-governance");
    write_manifest(&dir, &manifest_json(GLOSSARY, serde_json::json!([])));
    write_glossary(&dir, GLOSSARY);
    std::fs::remove_file(dir.join(".draftsman/governance.md")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["findings"][0]["code"], "CANONICAL_FILE_MISSING");
    assert!(
        envelope["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("governance.md"),
        "the message names the file"
    );
    cleanup(&dir);
}

// --- Per-artefact health (§11.9) ---

#[test]
fn status_health_match_changed_missing() {
    let dir = unique_dir("health");
    let artefacts = serde_json::json!([
        {"path": "matching.md", "expected_hash": HASH_EMPTY, "kind": "preserved"},
        {"path": "sub/changed.md", "expected_hash": HASH_EMPTY, "kind": "preserved"},
        {"path": "a/../absent.md", "expected_hash": HASH_EMPTY, "kind": "preserved"}
    ]);
    write_manifest(&dir, &manifest_json(GLOSSARY, artefacts));
    write_glossary(&dir, GLOSSARY);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("matching.md"), b"").unwrap();
    std::fs::write(dir.join("sub/changed.md"), b"different content").unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["artefacts"].as_array().unwrap().len(), 3);
    assert_eq!(artefact_state(&envelope, 0), "match");
    assert_eq!(envelope["artefacts"][0]["action"], "none");
    assert_eq!(envelope["artefacts"][0]["path"], "matching.md");
    assert_eq!(artefact_state(&envelope, 1), "changed");
    assert_eq!(artefact_state(&envelope, 2), "missing");
    // The canonical recorded form is the entry path (a/../absent.md).
    assert_eq!(envelope["artefacts"][2]["path"], "absent.md");
    // Healthy states produce no findings.
    assert!(envelope["findings"].as_array().unwrap().is_empty());
    cleanup(&dir);
}

#[test]
fn a_preserved_record_is_reported_with_cheap_health() {
    // `status` computes no intended output set: a record the current inputs
    // no longer produce is reported like any other, with its cheap health,
    // and never labelled a leftover.
    let dir = unique_dir("preserved-cheap-health");
    let content = b"a preserved artefact the glossary no longer produces\n";
    let artefacts = serde_json::json!([
        {"path": "preserved/Gone.txt", "expected_hash": sha256_hex(content), "kind": "preserved"}
    ]);
    write_manifest(&dir, &manifest_json(GLOSSARY, artefacts));
    write_glossary(&dir, GLOSSARY);
    std::fs::create_dir_all(dir.join("preserved")).unwrap();
    std::fs::write(dir.join("preserved/Gone.txt"), content).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["artefacts"].as_array().unwrap().len(), 1);
    assert_eq!(envelope["artefacts"][0]["path"], "preserved/Gone.txt");
    assert_eq!(envelope["artefacts"][0]["action"], "none");
    assert_eq!(artefact_state(&envelope, 0), "match");
    assert!(envelope["findings"].as_array().unwrap().is_empty());
    cleanup(&dir);
}

#[test]
fn status_non_regular_artefact_symlink() {
    let dir = unique_dir("nonregular-artefact-symlink");
    let artefacts = serde_json::json!([
        {"path": "odd.md", "expected_hash": HASH_EMPTY, "kind": "preserved"}
    ]);
    write_manifest(&dir, &manifest_json(GLOSSARY, artefacts));
    write_glossary(&dir, GLOSSARY);
    std::os::unix::fs::symlink("nowhere.md", dir.join("odd.md")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(artefact_state(&envelope, 0), "non-regular");
    let findings = envelope["findings"].as_array().unwrap();
    let artefact_finding = findings
        .iter()
        .find(|f| f["code"] == "NON_REGULAR_ARTEFACT")
        .expect("the edge-8 warning finding");
    assert_eq!(artefact_finding["domain"], "artefact");
    assert_eq!(artefact_finding["severity"], "warning");
    assert!(
        artefact_finding["message"]
            .as_str()
            .unwrap()
            .contains("odd.md"),
        "the finding names the path"
    );
    cleanup(&dir);
}

#[test]
fn status_non_regular_artefact_directory() {
    let dir = unique_dir("nonregular-artefact-dir");
    let artefacts = serde_json::json!([
        {"path": "odd.md", "expected_hash": HASH_EMPTY, "kind": "preserved"}
    ]);
    write_manifest(&dir, &manifest_json(GLOSSARY, artefacts));
    write_glossary(&dir, GLOSSARY);
    std::fs::create_dir_all(dir.join("odd.md")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(artefact_state(&envelope, 0), "non-regular");
    assert!(
        envelope["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["code"] == "NON_REGULAR_ARTEFACT")
    );
    cleanup(&dir);
}

// --- Staleness ---

#[test]
fn status_inputs_changed_fires() {
    let dir = unique_dir("inputs-changed");
    write_manifest(&dir, &manifest_json(GLOSSARY, serde_json::json!([])));
    write_glossary(&dir, "## Term\n\n### Definition\n\nDifferent.\n");
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(finding_code(&envelope, 0), "INPUTS_CHANGED");
    assert_eq!(envelope["findings"][0]["severity"], "info");
    assert_eq!(envelope["findings"][0]["domain"], "manifest");
    cleanup(&dir);
}

#[test]
fn status_generator_mismatch_older_and_newer_fire() {
    for generator_version in [7, 0] {
        let dir = unique_dir("generator-mismatch");
        let mut manifest =
            serde_json::from_str::<Value>(&manifest_json(GLOSSARY, serde_json::json!([]))).unwrap();
        manifest["generator_version"] = serde_json::json!(generator_version);
        write_manifest(&dir, &manifest.to_string());
        write_glossary(&dir, GLOSSARY);
        let (code, envelope, _) = run_json(&dir);
        assert_eq!(code, Some(0), "generator version {generator_version}");
        assert_eq!(finding_code(&envelope, 0), "GENERATOR_VERSION_MISMATCH");
        assert_eq!(envelope["findings"][0]["severity"], "info");
        cleanup(&dir);
    }
}

// --- Suppression on invalid manifests (§11.9) ---

#[test]
fn status_invalid_manifest_suppresses_health_and_record_findings() {
    let dir = unique_dir("invalid-manifest");
    write_manifest(
        &dir,
        "{\"schema_version\":1,\"initialised\":{\"state\":false}}",
    );
    write_glossary(&dir, GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["findings"].as_array().unwrap().len(), 1);
    assert_eq!(envelope["findings"][0]["domain"], "manifest");
    assert_eq!(envelope["findings"][0]["severity"], "warning");
    assert_eq!(envelope["findings"][0]["code"], "INVALID_MANIFEST");
    assert!(
        envelope["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("initialised.state"),
        "the message names the problem"
    );
    assert!(envelope["artefacts"].as_array().unwrap().is_empty());
    cleanup(&dir);
}

#[test]
fn status_not_an_object_same_suppression() {
    let dir = unique_dir("not-an-object");
    write_manifest(&dir, "[]");
    write_glossary(&dir, GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["findings"].as_array().unwrap().len(), 1);
    assert_eq!(envelope["findings"][0]["code"], "INVALID_MANIFEST");
    assert!(envelope["artefacts"].as_array().unwrap().is_empty());
    cleanup(&dir);
}

// --- Older-schema state (§12.2 rule 3) ---

#[test]
fn status_older_schema_informational_and_suppresses_health() {
    let dir = unique_dir("older-schema");
    let mut manifest =
        serde_json::from_str::<Value>(&manifest_json(GLOSSARY, serde_json::json!([]))).unwrap();
    manifest["schema_version"] = serde_json::json!(0);
    write_manifest(&dir, &manifest.to_string());
    write_glossary(&dir, GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["domain"], "manifest");
    assert_eq!(findings[0]["severity"], "info");
    assert_eq!(findings[0]["code"], "UNKNOWN_SCHEMA_VERSION");
    assert!(envelope["artefacts"].as_array().unwrap().is_empty());
    cleanup(&dir);
}

// --- Newer-schema state (§12.2 rule 4) ---

#[test]
fn status_newer_schema_reports_mismatch_suppresses_health_still_initialised() {
    let dir = unique_dir("newer-schema");
    let mut manifest =
        serde_json::from_str::<Value>(&manifest_json(GLOSSARY, serde_json::json!([]))).unwrap();
    manifest["schema_version"] = serde_json::json!(2);
    write_manifest(&dir, &manifest.to_string());
    write_glossary(&dir, "Different content entirely.\n");
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["code"], "SCHEMA_VERSION_NEWER");
    assert_eq!(findings[0]["severity"], "info");
    assert!(envelope["artefacts"].as_array().unwrap().is_empty());
    cleanup(&dir);
}

#[test]
fn status_newer_schema_implausible_adds_invalid_manifest() {
    let dir = unique_dir("newer-schema-implausible");
    write_manifest(&dir, "{\"schema_version\":2}");
    write_glossary(&dir, GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["code"], "SCHEMA_VERSION_NEWER");
    assert_eq!(findings[1]["code"], "INVALID_MANIFEST");
    assert_eq!(findings[1]["severity"], "warning");
    cleanup(&dir);
}

// --- Observation is bounded to the project root ---

#[test]
fn status_climbing_recorded_path_is_not_observed() {
    // A record whose canonical form climbs above the root with `..`
    // segments is never observed: a filesystem-domain finding, no artefact
    // entry, and `status` still succeeds.
    let dir = unique_dir("climb");
    let artefacts = serde_json::json!([
        {"path": "../../outside.md", "expected_hash": HASH_EMPTY, "kind": "preserved"}
    ]);
    write_manifest(&dir, &manifest_json(GLOSSARY, artefacts));
    write_glossary(&dir, GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert!(envelope["artefacts"].as_array().unwrap().is_empty());
    let findings = envelope["findings"].as_array().unwrap();
    let bound = findings
        .iter()
        .find(|f| f["code"] == "RECORDED_PATH_WALK_ERROR")
        .expect("the containment-bound finding");
    assert_eq!(bound["domain"], "filesystem");
    assert_eq!(bound["severity"], "error");
    assert!(
        bound["message"]
            .as_str()
            .unwrap()
            .contains("../../outside.md")
    );
    cleanup(&dir);
}

#[test]
fn duplicate_legacy_records_yield_duplicate_entries_without_the_check() {
    let dir = unique_dir("duplicates");
    let artefacts = serde_json::json!([
        {"path": "a/../rule.md", "expected_hash": HASH_EMPTY, "kind": "preserved"},
        {"path": "rule.md", "expected_hash": HASH_EMPTY, "kind": "preserved"}
    ]);
    write_manifest(&dir, &manifest_json(GLOSSARY, artefacts));
    write_glossary(&dir, GLOSSARY);
    std::fs::write(dir.join("rule.md"), b"").unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["artefacts"].as_array().unwrap().len(), 2);
    assert!(
        !envelope["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["code"] == "DUPLICATE_RECORDED_PATH"),
        "no supported kind means no uniqueness check"
    );
    cleanup(&dir);
}

#[test]
fn status_absolute_recorded_path_health_is_root_relative() {
    let dir = unique_dir("absolute");
    let artefacts = serde_json::json!([
        {"path": "/inside.md", "expected_hash": HASH_EMPTY, "kind": "preserved"}
    ]);
    write_manifest(&dir, &manifest_json(GLOSSARY, artefacts));
    write_glossary(&dir, GLOSSARY);
    std::fs::write(dir.join("inside.md"), b"").unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(artefact_state(&envelope, 0), "match");
    assert_eq!(envelope["artefacts"][0]["path"], "inside.md");
    cleanup(&dir);
}

#[test]
fn status_unknown_kind_record_health() {
    let dir = unique_dir("unknown-kind");
    let artefacts = serde_json::json!([
        {"path": "kept.md", "expected_hash": HASH_EMPTY, "kind": "future-kind"},
        {"path": "gone.md", "expected_hash": HASH_EMPTY, "kind": "future-kind"},
        {"path": "dir.md", "expected_hash": HASH_EMPTY, "kind": "future-kind"}
    ]);
    write_manifest(&dir, &manifest_json(GLOSSARY, artefacts));
    write_glossary(&dir, GLOSSARY);
    std::fs::write(dir.join("kept.md"), b"").unwrap();
    std::fs::create_dir_all(dir.join("dir.md")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(artefact_state(&envelope, 0), "match");
    assert_eq!(artefact_state(&envelope, 1), "missing");
    assert_eq!(artefact_state(&envelope, 2), "non-regular");
    cleanup(&dir);
}

// --- Strictly read-only (§11.9) ---

fn snapshot(root: &Path) -> Vec<(String, char, String, String)> {
    let mut entries = Vec::new();
    fn walk(root: &Path, dir: &Path, entries: &mut Vec<(String, char, String, String)>) {
        let mut children: Vec<(PathBuf, std::fs::FileType)> = std::fs::read_dir(dir)
            .expect("the fixture tree is readable")
            .map(|entry| {
                let entry = entry.expect("entry readable");
                let metadata = entry.metadata().expect("entry metadata readable");
                (entry.path(), metadata.file_type())
            })
            .collect();
        children.sort_by(|a, b| a.0.cmp(&b.0));
        for (path, file_type) in children {
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let (kind, content) = if file_type.is_symlink() {
                (
                    'l',
                    std::fs::read_link(&path)
                        .expect("link readable")
                        .to_string_lossy()
                        .into_owned(),
                )
            } else if file_type.is_dir() {
                ('d', String::new())
            } else {
                (
                    'f',
                    sha256_hex(&std::fs::read(&path).expect("file readable")),
                )
            };
            let mtime = std::fs::symlink_metadata(&path)
                .unwrap()
                .modified()
                .expect("mtime readable")
                .duration_since(std::time::UNIX_EPOCH)
                .expect("mtime after epoch")
                .as_nanos()
                .to_string();
            entries.push((relative, kind, content, mtime));
            if kind == 'd' {
                walk(root, &path, entries);
            }
        }
    }
    walk(root, root, &mut entries);
    entries.sort();
    entries
}

#[test]
fn status_read_only_snapshot() {
    let dir = unique_dir("read-only");
    let artefacts = serde_json::json!([
        {"path": "matching.md", "expected_hash": HASH_EMPTY, "kind": "preserved"},
        {"path": "changed.md", "expected_hash": HASH_EMPTY, "kind": "preserved"},
        {"path": "absent.md", "expected_hash": HASH_EMPTY, "kind": "preserved"},
        {"path": "linked.md", "expected_hash": HASH_EMPTY, "kind": "preserved"},
        {"path": ".draftsman-staging/scratch.txt", "expected_hash": HASH_EMPTY, "kind": "preserved"}
    ]);
    write_manifest(&dir, &manifest_json(GLOSSARY, artefacts));
    write_glossary(&dir, GLOSSARY);
    std::fs::write(dir.join("matching.md"), b"").unwrap();
    std::fs::write(dir.join("changed.md"), b"different content").unwrap();
    std::os::unix::fs::symlink("matching.md", dir.join("linked.md")).unwrap();
    std::fs::create_dir_all(dir.join(".draftsman-staging")).unwrap();
    std::fs::write(dir.join(".draftsman-staging/scratch.txt"), b"scratch").unwrap();

    let before = snapshot(&dir);
    let (code, _, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    let after = snapshot(&dir);
    assert_eq!(
        before, after,
        "no file in the project tree was created, modified or removed"
    );
    cleanup(&dir);
}

// --- Envelope shape (Appendix B.3) ---

#[test]
fn status_compatibility_object_shape() {
    let dir = unique_dir("compatibility");
    write_manifest(&dir, &manifest_json(GLOSSARY, serde_json::json!([])));
    write_glossary(&dir, GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    let compatibility = &envelope["compatibility"];
    assert_eq!(compatibility["manifest_schema_version"], 1);
    assert_eq!(compatibility["core_contract_version"], 6);
    assert_eq!(compatibility["compatible"], true);
    assert!(compatibility["core_version"].is_string());
    assert!(envelope.get("initialised").is_none());
    assert!(envelope.get("generation").is_none());
    cleanup(&dir);
}

#[test]
fn status_human_output_conveys_the_report() {
    let dir = unique_dir("human");
    write_manifest(&dir, &manifest_json(GLOSSARY, serde_json::json!([])));
    write_glossary(&dir, "## Term\n\n### Definition\n\nDifferent.\n");
    let (code, human) = run_human(&dir);
    assert_eq!(code, Some(0));
    assert!(human.contains("status: success"), "the outcome line");
    assert!(human.contains("INPUTS_CHANGED"), "the finding line");
    cleanup(&dir);
}
