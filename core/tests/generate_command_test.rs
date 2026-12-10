//! End-to-end `generate` command tests (architecture §11.8, §11.5, §12.3,
//! §16.4): the built binary is spawned in temp project trees, verifying the
//! pinned exit edges, the glossary validation, the manifest generation-record
//! refresh, idempotence, legacy-data preservation and the envelope shapes.
//!
//! `generate` writes no file other than the manifest. Legacy `artefacts`
//! data written by earlier versions is preserved as unknown data and is
//! never interpreted or observed.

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

fn generate_json(root: &Path) -> (Option<i32>, Value, String) {
    let (code, stdout, stderr) = run(&[
        "--json",
        "generate",
        "--project-root",
        root.to_str().unwrap(),
    ]);
    (code, parse_json(&stdout), stderr)
}

fn generate_human(root: &Path) -> (Option<i32>, String) {
    let (code, stdout, stderr) = run(&["generate", "--project-root", root.to_str().unwrap()]);
    if code == Some(0) {
        (code, stdout)
    } else {
        (code, stderr)
    }
}

/// The glossary content the standard fixtures use.
const GLOSSARY: &str = "## Term\n\n### Definition\n\nText.\n";
const CONTENT_A: &[u8] = b"preserved artefact content A\n";

/// A valid v1 manifest (§12.2) whose recorded glossary hash matches the
/// fixture glossary.
fn manifest_json(generator_version: i64) -> String {
    json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": generator_version,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
    })
    .to_string()
}

/// A valid v1 manifest carrying the given legacy `artefacts` value as
/// unknown data.
fn manifest_json_with_legacy_records(generator_version: i64, records: Value) -> String {
    json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": generator_version,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
        "artefacts": records,
    })
    .to_string()
}

fn record(path: &str, content: &[u8]) -> Value {
    json!({"path": path, "expected_hash": sha256_hex(content), "kind": "future-kind"})
}

/// An initialised project tree with the given manifest.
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

// --- Exit edges (§11.5) ---

#[test]
fn generate_no_manifest_operational_failure() {
    let fixture = unique_dir("no-manifest");
    let (code, envelope, _) = generate_json(&fixture);
    assert_eq!(
        code,
        Some(4),
        "the no-manifest edge exits operational_failure"
    );
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(envelope["findings"][0]["code"], "NOT_INITIALISED");
    assert_eq!(envelope["findings"][0]["severity"], "info");
    assert_eq!(envelope["generation"]["generator_version"], 6);
    cleanup(&fixture);
}

#[test]
fn generate_unresolvable_root_invocation_failure() {
    let missing = std::env::temp_dir().join("draftsman-generate-nowhere");
    cleanup(&missing);
    let (code, envelope, _) = generate_json(&missing);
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
    });
    let tree = Tree::new("newer-schema", &manifest.to_string());
    let (code, envelope, _) = generate_json(&tree.root);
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
    });
    let tree = Tree::new("older-schema", &manifest.to_string());
    let before = tree.manifest_bytes();
    let (code, envelope, _) = generate_json(&tree.root);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["exit_category"], "validation_failure");
    let findings = envelope["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["domain"], "manifest");
    assert_eq!(findings[0]["severity"], "error");
    assert_eq!(findings[0]["code"], "INVALID_MANIFEST");
    assert_eq!(tree.manifest_bytes(), before, "the refusal writes nothing");
    cleanup(&tree.root);
}

#[test]
fn generate_generator_gated_invocation_failure() {
    let manifest = json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 7,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
    });
    let tree = Tree::new("generator-gated", &manifest.to_string());
    let (code, envelope, _) = generate_json(&tree.root);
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
    let (code, envelope, _) = generate_json(&tree.root);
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
    let tree = Tree::new("unreadable-manifest", &manifest_json(1));
    let manifest = tree.manifest_path();
    std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&manifest).is_ok() {
        std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o644)).unwrap();
        return; // running privileged: the edge cannot be exercised
    }
    let (code, envelope, _) = generate_json(&tree.root);
    std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(code, Some(4));
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(envelope["findings"][0]["code"], "MANIFEST_UNREADABLE");
    cleanup(&tree.root);
}

#[test]
fn generate_manifest_non_regular_operational_failure() {
    let tree = Tree::new("non-regular-manifest", &manifest_json(1));
    std::fs::remove_file(tree.manifest_path()).unwrap();
    std::fs::create_dir(tree.manifest_path()).unwrap();
    let (code, envelope, _) = generate_json(&tree.root);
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
    let tree = Tree::new("non-regular-glossary", &manifest_json(1));
    std::fs::remove_file(tree.root.join(".draftsman/glossary.md")).unwrap();
    std::fs::create_dir(tree.root.join(".draftsman/glossary.md")).unwrap();
    let (code, envelope, _) = generate_json(&tree.root);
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
    let tree = Tree::new("missing-glossary", &manifest_json(1)).without_glossary();
    let (code, envelope, _) = generate_json(&tree.root);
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
    let (code, _, _) = generate_json(&fixture);
    assert_eq!(code, Some(4));
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

// --- The generation-record refresh (§11.8) ---

#[test]
fn generate_refreshes_the_generation_record() {
    let tree = Tree::new(
        "refresh",
        &manifest_json_with_legacy_records(2, json!([record("preserved/A.txt", CONTENT_A)])),
    );
    std::fs::create_dir_all(tree.root.join("preserved")).unwrap();
    std::fs::write(tree.root.join("preserved/A.txt"), CONTENT_A).unwrap();
    let original_legacy = tree.manifest_value()["artefacts"].clone();
    let (code, envelope, _) = generate_json(&tree.root);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert!(envelope.get("artefacts").is_none());
    assert_eq!(envelope["generation"]["generator_version"], 6);

    let written = tree.manifest_value();
    assert_eq!(written["generator_version"], 6);
    assert_eq!(written["glossary_hash"], sha256_hex(GLOSSARY.as_bytes()));
    // The preserved record and its file are untouched.
    assert_eq!(written["artefacts"], original_legacy);
    assert_eq!(
        std::fs::read(tree.root.join("preserved/A.txt")).unwrap(),
        CONTENT_A
    );
    cleanup(&tree.root);
}

#[test]
fn generate_is_idempotent_and_never_rewrites_an_unchanged_manifest() {
    let tree = Tree::new("idempotence", &manifest_json(2));
    let (first_code, _, _) = generate_json(&tree.root);
    assert_eq!(first_code, Some(0));
    let bytes = tree.manifest_bytes();
    let mtime = tree.manifest_mtime();

    // Guarantee a different mtime window if a rewrite were attempted.
    std::thread::sleep(std::time::Duration::from_millis(2));
    let (second_code, _, _) = generate_json(&tree.root);
    assert_eq!(second_code, Some(0));
    assert_eq!(
        tree.manifest_bytes(),
        bytes,
        "the second run rewrites nothing"
    );
    assert_eq!(tree.manifest_mtime(), mtime, "the mtime stays untouched");

    let (third_code, _, _) = generate_json(&tree.root);
    assert_eq!(third_code, Some(0));
    assert_eq!(tree.manifest_bytes(), bytes);
    assert_eq!(tree.manifest_mtime(), mtime);
    cleanup(&tree.root);
}

#[test]
fn generate_reports_glossary_warnings_on_success() {
    let tree = Tree::new("warning-glossary", &manifest_json(1))
        .with_glossary_content("## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Alias.\n");
    let (code, envelope, _) = generate_json(&tree.root);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert!(has_code(&envelope, "ABSORBED_PROSE"), "{envelope}");
    assert_eq!(envelope["findings"][0]["severity"], "warning");
    cleanup(&tree.root);
}

#[test]
fn generate_invalid_glossary_touches_nothing() {
    let tree = Tree::new(
        "invalid-glossary",
        &manifest_json_with_legacy_records(1, json!([record("preserved/A.txt", CONTENT_A)])),
    )
    .with_glossary_content("## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n");
    std::fs::create_dir_all(tree.root.join("preserved")).unwrap();
    std::fs::write(tree.root.join("preserved/A.txt"), CONTENT_A).unwrap();
    let before = tree.manifest_bytes();
    let (code, envelope, _) = generate_json(&tree.root);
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
        std::fs::read(tree.root.join("preserved/A.txt")).unwrap(),
        CONTENT_A,
        "preserved files remain untouched"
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
        &manifest_json_with_legacy_records(1, json!([record("preserved/A.txt", CONTENT_A)])),
    )
    .without_glossary();
    std::fs::create_dir_all(tree.root.join("preserved")).unwrap();
    std::fs::write(tree.root.join("preserved/A.txt"), CONTENT_A).unwrap();
    let before = tree.manifest_bytes();
    let (code, _, _) = generate_json(&tree.root);
    assert_eq!(code, Some(3));
    assert_eq!(tree.manifest_bytes(), before);
    assert!(tree.root.join("preserved/A.txt").exists());
    cleanup(&tree.root);
}

#[test]
fn generate_preserves_legacy_records_and_ignores_their_files() {
    // Legacy records are inert: `generate` does not report them, does not
    // read, create or remove their files, and rewrites the value deep-equal.
    let manifest = json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 1,
        "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
        "artefacts": [
            {"path": "preserved/A.txt", "expected_hash": sha256_hex(CONTENT_A), "kind": "future-kind", "future_field": 42},
            {"path": "preserved/absent.txt", "expected_hash": sha256_hex(b""), "kind": "preserved"}
        ],
    });
    let tree = Tree::new("legacy-records", &manifest.to_string());
    std::fs::create_dir_all(tree.root.join("preserved")).unwrap();
    std::fs::write(tree.root.join("preserved/A.txt"), CONTENT_A).unwrap();
    let original_legacy = tree.manifest_value()["artefacts"].clone();
    let (code, envelope, _) = generate_json(&tree.root);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert!(envelope.get("artefacts").is_none());
    assert!(envelope["findings"].as_array().unwrap().is_empty());

    let written = tree.manifest_value();
    assert_eq!(written["artefacts"], original_legacy);
    assert_eq!(written["artefacts"][0]["kind"], "future-kind");
    assert_eq!(written["artefacts"][0]["future_field"], 42);
    assert_eq!(
        std::fs::read(tree.root.join("preserved/A.txt")).unwrap(),
        CONTENT_A
    );
    assert!(
        !tree.root.join("preserved/absent.txt").exists(),
        "the files a legacy record names are never created"
    );
    cleanup(&tree.root);
}

// --- Envelope shapes (Appendix B) ---

#[test]
fn generate_envelope_presence_table() {
    let tree = Tree::new("presence", &manifest_json(1));
    let (_, envelope, _) = generate_json(&tree.root);
    assert_eq!(envelope["schema_version"], 4);
    assert_eq!(envelope["command"], "generate");
    assert_eq!(envelope["project_root"], tree.root.to_str().unwrap());
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert!(envelope["findings"].is_array());
    let keys: Vec<&str> = envelope
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "command",
            "exit_category",
            "findings",
            "generation",
            "outcome",
            "project_root",
            "schema_version"
        ],
        "no artefacts or compatibility key on generate"
    );
    assert_eq!(envelope["generation"]["generator_version"], 6);
    // The generation object carries only `generator_version`.
    assert_eq!(
        envelope["generation"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        vec!["generator_version"]
    );
    // The presence table does not assign `compatibility` to generate.
    assert!(envelope.get("compatibility").is_none());
    cleanup(&tree.root);
}

#[test]
fn generate_human_output_names_the_generation_refresh() {
    let tree = Tree::new("human-generate", &manifest_json(1));
    let (code, human) = generate_human(&tree.root);
    assert_eq!(code, Some(0));
    assert!(human.contains("generate: success"), "{human}");
    assert!(
        human.contains("generation: the manifest generation record was refreshed"),
        "{human}"
    );
    cleanup(&tree.root);
}

#[test]
fn generate_human_failure_has_no_generation_line() {
    let tree = Tree::new("human-generate-failure", "not json");
    let (code, output) = generate_human(&tree.root);
    assert_eq!(code, Some(3));
    assert!(!output.contains("generation:"));
    cleanup(&tree.root);
}

// --- Staging (§12.5): generate does not stage ---

#[test]
fn generate_never_creates_staging() {
    let tree = Tree::new("no-staging", &manifest_json(1));
    let (_, _, _) = generate_json(&tree.root);
    let (_, _, _) = generate_json(&tree.root);
    assert!(
        !tree.root.join(".draftsman-staging").exists(),
        "generate never touches a staging area"
    );
    cleanup(&tree.root);
}
