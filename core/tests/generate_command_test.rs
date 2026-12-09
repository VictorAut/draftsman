//! End-to-end `generate` command tests (architecture §11.8, §11.5, §12.3–
//! §12.5, §13.2, §16.1, §16.4): the built binary is spawned in temp project
//! trees, verifying the pinned exit edges, the §13.2 scoping matrix with
//! the shipped zero-rules provider, the crafted-manifest conflict/leftover/
//! discontinuation flows, idempotence, no-touch behaviour and the envelope
//! shapes.
//!
//! With the shipped provider the intended artefact set is empty, so the
//! content-bearing state-machine rows are exercised through hand-crafted
//! manifest fixtures (test-written manifest bytes with `vale-rule` records
//! pointing at real files, hashes computed here with the core's own
//! hashing).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use draftsman_core::manifest::sha256_hex;
use serde_json::{Value, json};

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A unique directory under the system temporary directory.
fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-generate-test-{}-{}-{}",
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

/// Runs `generate --json` on the root with extra arguments.
fn generate_json(root: &Path, extra: &[&str]) -> (Option<i32>, Value, String) {
    let mut args = vec![
        "--json",
        "generate",
        "--project-root",
        root.to_str().unwrap(),
    ];
    args.extend_from_slice(extra);
    let (code, stdout, stderr) = run(&args);
    (code, parse_json(&stdout), stderr)
}

fn generate_human(root: &Path, extra: &[&str]) -> (Option<i32>, String) {
    let mut args = vec!["generate", "--project-root", root.to_str().unwrap()];
    args.extend_from_slice(extra);
    let (code, stdout, stderr) = run(&args);
    if code == Some(0) {
        (code, stdout)
    } else {
        (code, stderr)
    }
}

/// The glossary content the standard fixtures use.
const GLOSSARY: &str = "## Term\n\n### Definition\n\nText.\n";
const CONTENT_A: &[u8] = b"generated rule content A\n";

/// A valid v1 manifest (§12.2) whose recorded glossary hash matches the
/// fixture glossary.
fn manifest_json(vale: Option<&str>, artefacts: Value) -> String {
    let mut value = json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 2,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
        "artefacts": artefacts,
    });
    if let Some(styles_path) = vale {
        value["vale"] = json!({"styles_path": styles_path});
    }
    value.to_string()
}

fn record(path: &str, content: &[u8]) -> Value {
    json!({"path": path, "expected_hash": sha256_hex(content), "kind": "vale-rule"})
}

/// An initialised project tree with the given manifest and an optional
/// file written at `artefact_path`.
struct Tree {
    root: PathBuf,
}

impl Tree {
    fn new(label: &str, manifest: &str) -> Tree {
        let root = unique_dir(label);
        std::fs::create_dir_all(root.join(".draftsman")).unwrap();
        std::fs::write(root.join(".draftsman/glossary.md"), GLOSSARY).unwrap();
        std::fs::write(root.join(".draftsman/manifest.json"), manifest).unwrap();
        Tree { root }
    }

    fn without_glossary(self) -> Tree {
        std::fs::remove_file(self.root.join(".draftsman/glossary.md")).unwrap();
        self
    }

    fn with_glossary_content(self, content: &str) -> Tree {
        std::fs::write(self.root.join(".draftsman/glossary.md"), content).unwrap();
        self
    }

    fn manifest_path(&self) -> PathBuf {
        self.root.join(".draftsman/manifest.json")
    }

    fn manifest_bytes(&self) -> Vec<u8> {
        std::fs::read(self.manifest_path()).unwrap()
    }

    fn manifest_mtime(&self) -> std::time::SystemTime {
        std::fs::metadata(self.manifest_path())
            .unwrap()
            .modified()
            .unwrap()
    }

    fn manifest_value(&self) -> Value {
        serde_json::from_slice(&self.manifest_bytes()).unwrap()
    }

    fn write_manifest(&self, value: &Value) {
        std::fs::write(self.manifest_path(), value.to_string()).unwrap();
    }
}

fn finding_codes(envelope: &Value) -> Vec<String> {
    envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["code"].as_str().unwrap().to_string())
        .collect()
}

fn has_code(envelope: &Value, code: &str) -> bool {
    finding_codes(envelope)
        .iter()
        .any(|candidate| candidate == code)
}

fn error_count(envelope: &Value) -> usize {
    envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["severity"] == "error")
        .count()
}

// --- Exit edges (§11.5) ---

#[test]
fn generate_no_manifest_operational_failure() {
    let fixture = unique_dir("no-manifest");
    let (code, envelope, _) = generate_json(&fixture, &[]);
    assert_eq!(
        code,
        Some(4),
        "the no-manifest edge exits operational_failure"
    );
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(envelope["findings"][0]["code"], "NOT_INITIALISED");
    assert_eq!(envelope["findings"][0]["severity"], "info");
    assert_eq!(envelope["artefacts"], json!([]));
    assert_eq!(envelope["generation"]["generator_version"], 5);
    assert!(envelope["generation"].get("styles_path").is_none());
    cleanup(&fixture);
}

#[test]
fn generate_unresolvable_root_invocation_failure() {
    let missing = std::env::temp_dir().join("draftsman-generate-nowhere");
    cleanup(&missing);
    let (code, envelope, _) = generate_json(&missing, &[]);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert_eq!(envelope["findings"][0]["code"], "PROJECT_ROOT_UNRESOLVABLE");
    assert!(
        envelope.get("project_root").is_none(),
        "the canonicalisation-failure edge omits project_root"
    );
}

#[test]
fn generate_newer_schema_invocation_failure() {
    let manifest = json!({
        "schema_version": 2,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 1,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
        "artefacts": [],
    });
    let tree = Tree::new("newer-schema", &manifest.to_string());
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(
        code,
        Some(2),
        "the precondition gate exits invocation_failure"
    );
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert_eq!(envelope["findings"][0]["domain"], "manifest");
    assert_eq!(envelope["findings"][0]["severity"], "error");
    assert_eq!(envelope["findings"][0]["code"], "SCHEMA_VERSION_NEWER");
    cleanup(&tree.root);
}

#[test]
fn generate_older_schema_validation_failure() {
    // An older-schema manifest is refused exactly as before: the
    // not-initialised invalid-manifest refusal as a manifest-domain error,
    // exiting validation_failure, and nothing is written.
    let manifest = json!({
        "schema_version": 0,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 1,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
        "artefacts": [],
    });
    let tree = Tree::new("older-schema", &manifest.to_string());
    let before = tree.manifest_bytes();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["exit_category"], "validation_failure");
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["domain"], "manifest");
    assert_eq!(findings[0]["severity"], "error");
    assert_eq!(findings[0]["code"], "INVALID_MANIFEST");
    assert!(envelope["artefacts"].as_array().unwrap().is_empty());
    assert_eq!(tree.manifest_bytes(), before, "the refusal writes nothing");
    cleanup(&tree.root);
}

#[test]
fn generate_generator_gated_invocation_failure() {
    let manifest = json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 6,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
        "artefacts": [],
    });
    let tree = Tree::new("generator-gated", &manifest.to_string());
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert_eq!(
        envelope["findings"][0]["code"],
        "GENERATOR_VERSION_MISMATCH"
    );
    cleanup(&tree.root);
}

#[test]
fn generate_invalid_manifest_validation_failure() {
    let tree = Tree::new("invalid-manifest", "not json");
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    assert_eq!(envelope["findings"][0]["domain"], "manifest");
    assert_eq!(envelope["findings"][0]["severity"], "error");
    assert_eq!(envelope["findings"][0]["code"], "INVALID_MANIFEST");
    cleanup(&tree.root);
}

#[test]
#[cfg(unix)]
fn generate_manifest_unreadable_operational_failure() {
    use std::os::unix::fs::PermissionsExt;
    let tree = Tree::new("unreadable-manifest", &manifest_json(None, json!([])));
    let manifest = tree.manifest_path();
    std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&manifest).is_ok() {
        std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o644)).unwrap();
        return; // running privileged: the edge cannot be exercised
    }
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(code, Some(4));
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(envelope["findings"][0]["code"], "MANIFEST_UNREADABLE");
    cleanup(&tree.root);
}

#[test]
fn generate_manifest_non_regular_operational_failure() {
    let tree = Tree::new("non-regular-manifest", &manifest_json(None, json!([])));
    std::fs::remove_file(tree.manifest_path()).unwrap();
    std::fs::create_dir(tree.manifest_path()).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(4));
    assert_eq!(envelope["findings"][0]["domain"], "filesystem");
    assert_eq!(
        envelope["findings"][0]["code"],
        "NON_REGULAR_CANONICAL_PATH"
    );
    cleanup(&tree.root);
}

#[test]
fn generate_glossary_non_regular_operational_failure() {
    let tree = Tree::new("non-regular-glossary", &manifest_json(None, json!([])));
    std::fs::remove_file(tree.root.join(".draftsman/glossary.md")).unwrap();
    std::fs::create_dir(tree.root.join(".draftsman/glossary.md")).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(4));
    assert_eq!(
        envelope["findings"][0]["code"],
        "NON_REGULAR_CANONICAL_PATH"
    );
    assert!(
        envelope["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("glossary")
    );
    cleanup(&tree.root);
}

#[test]
fn generate_missing_glossary_validation_failure() {
    let tree = Tree::new("missing-glossary", &manifest_json(None, json!([]))).without_glossary();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    assert_eq!(envelope["findings"][0]["domain"], "glossary");
    assert_eq!(envelope["findings"][0]["code"], "MISSING_GLOSSARY");
    cleanup(&tree.root);
}

#[test]
fn generate_never_creates_draftsman_dir() {
    // Ordinary `generate` is never the first-time initialisation path
    // (§8.4): it must not create `.draftsman/`.
    let fixture = unique_dir("never-initialises");
    let (code, _, _) = generate_json(&fixture, &[]);
    assert_eq!(code, Some(4));
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

// --- §13.2 scoping matrix with the empty provider ---

#[test]
fn generate_creation_records_empty_styles_creates_dir_zero_rules_note() {
    let tree = Tree::new("creation", &manifest_json(None, json!([])));
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert!(has_code(&envelope, "VALE_ZERO_RULES"));
    assert_eq!(envelope["generation"]["styles_path"], "styles");
    assert!(tree.root.join("styles/Draftsman").is_dir());
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "styles");
    assert_eq!(manifest["artefacts"], json!([]));
    cleanup(&tree.root);
}

#[test]
fn generate_out_of_scope_note() {
    let tree = Tree::new("out-of-scope", &manifest_json(None, json!([])));
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert!(has_code(&envelope, "VALE_OUT_OF_SCOPE"));
    assert!(envelope["generation"].get("styles_path").is_none());
    cleanup(&tree.root);
}

#[test]
fn generate_regeneration_from_record_stays_recorded() {
    let tree = Tree::new("regeneration", &manifest_json(Some("styles"), json!([])));
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert!(!has_code(&envelope, "VALE_ZERO_RULES"));
    assert!(envelope["generation"].get("styles_path").is_some());
    // A regeneration run never re-creates the style directory.
    assert!(!tree.root.join("styles/Draftsman").exists());
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "styles");
    cleanup(&tree.root);
}

#[test]
fn generate_explicit_dir_equal_to_record_is_regeneration() {
    // Spelling variants of the same directory never trigger
    // reconciliation (§13.2): the record stays unchanged.
    let tree = Tree::new("equal-dir", &manifest_json(Some("styles"), json!([])));
    for spelling in ["styles/", "./styles", "styles/../styles"] {
        let (code, _, _) = generate_json(&tree.root, &["--vale-styles-path", spelling]);
        assert_eq!(code, Some(0), "spelling {spelling}");
        let manifest = tree.manifest_value();
        assert_eq!(manifest["vale"]["styles_path"], "styles");
        // Restore the compact fixture bytes for the next spelling.
        tree.write_manifest(
            &serde_json::from_str::<Value>(&manifest_json(Some("styles"), json!([]))).unwrap(),
        );
    }
    cleanup(&tree.root);
}

// --- Crafted-manifest flows (§12.3, §12.4, §13.2) ---

#[test]
fn generate_changed_leftover_kept_without_conflict() {
    // The shipped provider produces no intended artefacts, so this record is
    // a leftover: the changed file is kept with no write attempted and no
    // conflict finding (§11.8, §12.4).
    let tree = Tree::new(
        "changed-leftover",
        &manifest_json(
            Some("styles"),
            json!([record("styles/Draftsman/A.yml", CONTENT_A)]),
        ),
    );
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(tree.root.join("styles/Draftsman/A.yml"), b"user edit").unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert!(!has_code(&envelope, "ARTEFACT_CONFLICT"));
    assert!(has_code(&envelope, "ARTEFACT_LEFTOVER"));
    assert_eq!(error_count(&envelope), 0);
    assert_eq!(
        std::fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
        b"user edit"
    );
    // The record is left unchanged and the entry vocabulary is honest.
    let entry = &envelope["artefacts"][0];
    assert_eq!(entry["path"], "styles/Draftsman/A.yml");
    assert_eq!(entry["action"], "none");
    assert_eq!(entry["state"], "changed");
    let manifest = tree.manifest_value();
    assert_eq!(manifest["artefacts"].as_array().unwrap().len(), 1);
    cleanup(&tree.root);
}

#[test]
fn generate_leftover_hash_matching_kept_and_reported() {
    let tree = Tree::new(
        "leftover-kept",
        &manifest_json(
            Some("styles"),
            json!([record("styles/Draftsman/Gone.yml", CONTENT_A)]),
        ),
    );
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(tree.root.join("styles/Draftsman/Gone.yml"), CONTENT_A).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    let entry = &envelope["artefacts"][0];
    assert_eq!(entry["action"], "none");
    assert_eq!(entry["state"], "match");
    assert_eq!(entry["path"], "styles/Draftsman/Gone.yml");
    assert!(
        tree.root.join("styles/Draftsman/Gone.yml").exists(),
        "generate never removes a leftover file"
    );
    let leftovers: Vec<&Value> = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["code"] == "ARTEFACT_LEFTOVER")
        .collect();
    assert_eq!(leftovers.len(), 1, "{envelope:?}");
    assert_eq!(leftovers[0]["domain"], "manifest");
    assert_eq!(leftovers[0]["severity"], "info");
    assert!(
        leftovers[0]["message"]
            .as_str()
            .unwrap()
            .contains("styles/Draftsman/Gone.yml")
    );
    // The record is kept; the recorded Vale scope stays recorded (§13.2).
    let manifest = tree.manifest_value();
    assert_eq!(manifest["artefacts"].as_array().unwrap().len(), 1);
    assert_eq!(
        manifest["artefacts"][0]["path"],
        "styles/Draftsman/Gone.yml"
    );
    assert_eq!(manifest["vale"]["styles_path"], "styles");
    cleanup(&tree.root);
}

#[test]
fn generate_leftover_absent_record_kept_and_reported() {
    let tree = Tree::new(
        "leftover-absent",
        &manifest_json(
            Some("styles"),
            json!([record("styles/Draftsman/Gone.yml", CONTENT_A)]),
        ),
    );
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    let entry = &envelope["artefacts"][0];
    assert_eq!(entry["action"], "none");
    assert_eq!(entry["state"], "missing");
    assert!(has_code(&envelope, "ARTEFACT_LEFTOVER"));
    let manifest = tree.manifest_value();
    assert_eq!(manifest["artefacts"].as_array().unwrap().len(), 1);
    assert_eq!(
        manifest["artefacts"][0]["path"],
        "styles/Draftsman/Gone.yml"
    );
    cleanup(&tree.root);
}

#[test]
fn generate_leftover_deleted_file_is_not_recreated_and_record_kept() {
    let tree = Tree::new(
        "leftover-deleted",
        &manifest_json(
            Some("styles"),
            json!([record("styles/Draftsman/Gone.yml", CONTENT_A)]),
        ),
    );
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(tree.root.join("styles/Draftsman/Gone.yml"), CONTENT_A).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["artefacts"][0]["action"], "none");
    assert_eq!(envelope["artefacts"][0]["state"], "match");

    // The approved cleanup deletes the file; the next run keeps the record
    // and does not recreate it.
    std::fs::remove_file(tree.root.join("styles/Draftsman/Gone.yml")).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert!(
        !tree.root.join("styles/Draftsman/Gone.yml").exists(),
        "a deleted leftover is not recreated"
    );
    let entry = &envelope["artefacts"][0];
    assert_eq!(entry["action"], "none");
    assert_eq!(entry["state"], "missing");
    assert!(has_code(&envelope, "ARTEFACT_LEFTOVER"));
    let manifest = tree.manifest_value();
    assert_eq!(manifest["artefacts"].as_array().unwrap().len(), 1);
    assert_eq!(
        manifest["artefacts"][0]["path"],
        "styles/Draftsman/Gone.yml"
    );
    cleanup(&tree.root);
}

#[test]
fn generate_changed_path_old_records_reconciled_per_rules() {
    let tree = Tree::new(
        "changed-path",
        &manifest_json(
            Some("old"),
            json!([record("old/Draftsman/A.yml", CONTENT_A)]),
        ),
    );
    std::fs::create_dir_all(tree.root.join("old/Draftsman")).unwrap();
    std::fs::write(tree.root.join("old/Draftsman/A.yml"), CONTENT_A).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "new"]);
    assert_eq!(code, Some(0));
    // The hash-matching old artefact is removed with its record dropped.
    assert!(!tree.root.join("old/Draftsman/A.yml").exists());
    let entry = &envelope["artefacts"][0];
    assert_eq!(entry["path"], "old/Draftsman/A.yml");
    assert_eq!(entry["action"], "removed");
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "new");
    assert_eq!(manifest["artefacts"], json!([]));
    // The emptied old style directory is removed.
    assert!(!tree.root.join("old/Draftsman").exists());
    cleanup(&tree.root);
}

#[test]
fn generate_discontinue_removes_hash_matched_and_omits_section() {
    let tree = Tree::new(
        "discontinue-removed",
        &manifest_json(
            Some("styles"),
            json!([record("styles/Draftsman/A.yml", CONTENT_A)]),
        ),
    );
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-discontinue"]);
    assert_eq!(code, Some(0));
    let entry = &envelope["artefacts"][0];
    assert_eq!(entry["action"], "removed");
    assert_eq!(entry["state"], "current");
    assert!(!tree.root.join("styles/Draftsman/A.yml").exists());
    let manifest = tree.manifest_value();
    assert!(manifest.get("vale").is_none(), "the section is omitted");
    assert_eq!(manifest["artefacts"], json!([]));
    cleanup(&tree.root);
}

#[test]
fn generate_discontinue_retained_conflicts_keep_section() {
    let tree = Tree::new(
        "discontinue-retained",
        &manifest_json(
            Some("styles"),
            json!([record("styles/Draftsman/A.yml", CONTENT_A)]),
        ),
    );
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(tree.root.join("styles/Draftsman/A.yml"), b"user edit").unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-discontinue"]);
    assert_eq!(
        code,
        Some(0),
        "a run whose only findings are warnings succeeds"
    );
    assert!(has_code(&envelope, "ARTEFACT_CONFLICT"));
    assert!(tree.root.join("styles/Draftsman/A.yml").exists());
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "styles");
    assert_eq!(manifest["artefacts"].as_array().unwrap().len(), 1);
    cleanup(&tree.root);
}

#[test]
fn generate_discontinue_noop_manifest_untouched() {
    let tree = Tree::new("discontinue-noop", &manifest_json(None, json!([])));
    let before = tree.manifest_bytes();
    let mtime = tree.manifest_mtime();
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-discontinue"]);
    assert_eq!(code, Some(0));
    assert!(has_code(&envelope, "VALE_DISCONTINUE_NOOP"));
    assert_eq!(envelope["artefacts"], json!([]));
    assert!(envelope["generation"].get("styles_path").is_none());
    assert_eq!(
        tree.manifest_bytes(),
        before,
        "the manifest is byte-untouched"
    );
    assert_eq!(tree.manifest_mtime(), mtime);
    cleanup(&tree.root);
}

#[test]
fn generate_discontinue_with_dir_invocation_failure() {
    let tree = Tree::new(
        "discontinue-conflict",
        &manifest_json(Some("styles"), json!([])),
    );
    let (code, envelope, _) = generate_json(
        &tree.root,
        &["--vale-discontinue", "--vale-styles-path", "styles"],
    );
    assert_eq!(code, Some(2));
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert_eq!(
        envelope["findings"][0]["code"],
        "CONFLICTING_VALE_PARAMETERS"
    );
    cleanup(&tree.root);
}

#[test]
fn generate_styles_path_out_of_root_invocation_failure() {
    let tree = Tree::new("styles-out-of-root", &manifest_json(None, json!([])));
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "../outside"]);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["findings"][0]["code"], "INVALID_STYLES_PATH");
    assert_eq!(envelope["findings"][0]["domain"], "invocation");
    cleanup(&tree.root);
}

#[test]
fn generate_styles_path_into_staging_invocation_failure() {
    let tree = Tree::new("styles-into-staging", &manifest_json(None, json!([])));
    let (code, envelope, _) = generate_json(
        &tree.root,
        &["--vale-styles-path", ".draftsman-staging/styles"],
    );
    assert_eq!(code, Some(2));
    assert_eq!(envelope["findings"][0]["code"], "INVALID_STYLES_PATH");
    cleanup(&tree.root);
}

#[test]
fn generate_styles_path_into_draftsman_invocation_failure() {
    let tree = Tree::new("styles-into-draftsman", &manifest_json(None, json!([])));
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", ".draftsman"]);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["findings"][0]["code"], "INVALID_STYLES_PATH");
    cleanup(&tree.root);
}

#[test]
fn generate_styles_path_root_itself_invocation_failure() {
    let tree = Tree::new("styles-root", &manifest_json(None, json!([])));
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "."]);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["findings"][0]["code"], "INVALID_STYLES_PATH");
    cleanup(&tree.root);
}

#[test]
fn generate_unknown_kind_record_bypassed_end_to_end() {
    // An unknown-kind record bypasses the state machine entirely: cheap
    // vocabulary, `action: none`, record preserved verbatim including
    // unknown fields.
    let manifest = json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 1,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
        "artefacts": [
            {"path": "unknown/A.yml", "expected_hash": sha256_hex(CONTENT_A), "kind": "future-kind", "future_field": 42}
        ],
    });
    let tree = Tree::new("unknown-kind", &manifest.to_string());
    std::fs::create_dir_all(tree.root.join("unknown")).unwrap();
    std::fs::write(tree.root.join("unknown/A.yml"), CONTENT_A).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    let entry = &envelope["artefacts"][0];
    assert_eq!(entry["path"], "unknown/A.yml");
    assert_eq!(entry["action"], "none");
    assert_eq!(entry["state"], "match");
    let written = tree.manifest_value();
    assert_eq!(written["artefacts"][0]["kind"], "future-kind");
    assert_eq!(written["artefacts"][0]["future_field"], 42);
    cleanup(&tree.root);
}

// --- Idempotence and no-touch (§11.8, §16.4) ---

#[test]
fn generate_two_runs_identical_bytes_and_no_rewrites() {
    let tree = Tree::new("idempotence", &manifest_json(None, json!([])));
    let (first_code, _, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(first_code, Some(0));
    let bytes = tree.manifest_bytes();
    let mtime = tree.manifest_mtime();

    let (second_code, _, _) = generate_json(&tree.root, &[]);
    assert_eq!(second_code, Some(0));
    assert_eq!(
        tree.manifest_bytes(),
        bytes,
        "the second run rewrites nothing"
    );
    assert_eq!(tree.manifest_mtime(), mtime, "the mtime stays untouched");

    // A third run is byte-identical again.
    let (third_code, _, _) = generate_json(&tree.root, &[]);
    assert_eq!(third_code, Some(0));
    assert_eq!(tree.manifest_bytes(), bytes);
    assert_eq!(tree.manifest_mtime(), mtime);
    cleanup(&tree.root);
}

#[test]
fn generate_invalid_glossary_touches_nothing() {
    let tree = Tree::new(
        "invalid-glossary",
        &manifest_json(
            Some("styles"),
            json!([record("styles/Draftsman/A.yml", CONTENT_A)]),
        ),
    )
    .with_glossary_content("## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
    let before = tree.manifest_bytes();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    assert!(
        envelope["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["domain"] == "glossary")
    );
    assert_eq!(tree.manifest_bytes(), before, "the manifest is untouched");
    assert_eq!(
        std::fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
        CONTENT_A,
        "existing generated artefacts remain untouched"
    );
    assert!(
        !tree.root.join(".draftsman-staging").exists(),
        "a failing run never creates the staging area"
    );
    cleanup(&tree.root);
}

#[test]
fn generate_missing_glossary_touches_nothing() {
    let tree = Tree::new(
        "missing-glossary-touch",
        &manifest_json(
            Some("styles"),
            json!([record("styles/Draftsman/A.yml", CONTENT_A)]),
        ),
    )
    .without_glossary();
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
    let before = tree.manifest_bytes();
    let (code, _, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(3));
    assert_eq!(tree.manifest_bytes(), before);
    assert!(tree.root.join("styles/Draftsman/A.yml").exists());
    cleanup(&tree.root);
}

// --- Envelope shapes (Appendix B) ---

#[test]
fn generate_envelope_presence_table() {
    let tree = Tree::new("presence", &manifest_json(None, json!([])));
    let (_, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(envelope["schema_version"], 3);
    assert_eq!(envelope["command"], "generate");
    assert_eq!(envelope["project_root"], tree.root.to_str().unwrap());
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert!(envelope["findings"].is_array());
    assert!(envelope["artefacts"].is_array());
    assert!(envelope["generation"].is_object());
    // The presence table assigns `compatibility` to status, version, init,
    // migrate and verify — not to generate.
    assert!(envelope.get("compatibility").is_none());
    cleanup(&tree.root);
}

#[test]
fn generate_generation_object_shapes() {
    // Out of scope: `styles_path` absent.
    let tree = Tree::new("generation-absent", &manifest_json(None, json!([])));
    let (_, envelope, _) = generate_json(&tree.root, &[]);
    assert!(envelope["generation"].get("styles_path").is_none());
    cleanup(&tree.root);
    // Creation run: `styles_path` present.
    let tree = Tree::new("generation-present", &manifest_json(None, json!([])));
    let (_, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(envelope["generation"]["styles_path"], "styles");
    cleanup(&tree.root);
    // A pre-scoping failure: `styles_path` absent.
    let tree = Tree::new("generation-gate", &manifest_json(None, json!([])));
    let manifest = json!({
        "schema_version": 2,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 1,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
        "artefacts": [],
    });
    tree.write_manifest(&manifest);
    let (_, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert!(envelope["generation"].get("styles_path").is_none());
    assert_eq!(envelope["artefacts"], json!([]));
    cleanup(&tree.root);
}

#[test]
fn generate_artefact_entry_vocabulary() {
    // The crafted fixtures exercise the B.3 vocabulary end-to-end.
    let tree = Tree::new(
        "vocabulary",
        &manifest_json(
            Some("styles"),
            json!([record("styles/Draftsman/A.yml", CONTENT_A)]),
        ),
    );
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
    let (_, envelope, _) = generate_json(&tree.root, &[]);
    let entry = &envelope["artefacts"][0];
    assert_eq!(entry["action"], "none");
    assert_eq!(entry["state"], "match");
    assert!(has_code(&envelope, "ARTEFACT_LEFTOVER"));

    // A non-regular file at a leftover's path: none + non-regular, with the
    // warning and the leftover informational finding.
    let tree = Tree::new(
        "vocabulary-non-regular",
        &manifest_json(
            Some("styles"),
            json!([record("styles/Draftsman/A.yml", CONTENT_A)]),
        ),
    );
    std::fs::create_dir_all(tree.root.join("styles/Draftsman/A.yml")).unwrap();
    let (_, envelope, _) = generate_json(&tree.root, &[]);
    let entry = &envelope["artefacts"][0];
    assert_eq!(entry["action"], "none");
    assert_eq!(entry["state"], "non-regular");
    assert!(has_code(&envelope, "NON_REGULAR_ARTEFACT"));
    assert!(has_code(&envelope, "ARTEFACT_LEFTOVER"));
    cleanup(&tree.root);
}

#[test]
fn generate_human_output_parity_spot_check() {
    // Human and JSON outputs convey the same substantive information
    // (§11.4): the human run names the note codes and the artefact lines.
    let tree = Tree::new("human-parity", &manifest_json(None, json!([])));
    let (code, human) = generate_human(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(code, Some(0));
    assert!(human.contains("VALE_ZERO_RULES"), "{human}");
    assert!(human.contains("generate: success"), "{human}");

    // A failure run's human output goes to stderr (checked by the helper)
    // and names the finding.
    let tree = Tree::new("human-failure", &manifest_json(None, json!([])));
    let (code, human) = generate_human(&tree.root, &["--vale-styles-path", "../outside"]);
    assert_eq!(code, Some(2));
    assert!(human.contains("INVALID_STYLES_PATH"), "{human}");
    cleanup(&tree.root);
    cleanup(&tree.root);
}

// --- Staging (§12.5): generate does not stage ---

#[test]
fn generate_no_write_run_never_touches_staging() {
    // A run that writes no artefact never creates the staging area.
    let tree = Tree::new("no-staging", &manifest_json(None, json!([])));
    let (_, _, _) = generate_json(&tree.root, &[]);
    let (_, _, _) = generate_json(&tree.root, &[]);
    assert!(
        !tree.root.join(".draftsman-staging").exists(),
        "a run with no writes never touches the staging area"
    );
    cleanup(&tree.root);
}
