//! End-to-end `generate` tests with real rule content (§13.2, §13.4): the
//! built binary is spawned in temp project trees whose glossaries carry
//! deprecated terminology, closing the content-bearing side of the §13.2
//! scoping matrix — creation (including recording when blocked findings
//! occur), regeneration from the record, the out-of-scope note, changed-path
//! reconciliation, the discontinuation parameter, the styles-path
//! validation refusals, and the directory-removal rules including user-file
//! blocking.
//!
//! The engine's state-machine rows themselves are verified with crafted
//! fixtures elsewhere; here the generated `Draftsman` rule files are the
//! real bytes the rule generator produces, and the §13.4 construction is
//! asserted byte-for-byte where a file is written.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use draftsman_core::manifest::sha256_hex;
use serde_json::{Value, json};

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A unique directory under the system temporary directory.
fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-vale-generation-test-{}-{}-{}",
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

fn artefact_paths(envelope: &Value) -> Vec<String> {
    envelope["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].as_str().unwrap().to_string())
        .collect()
}

/// A glossary whose deprecated terminology produces both rule files: one
/// deprecated term with a replacement (substitution) and one without
/// (existence).
const GLOSSARY_WITH_RULES: &str = "\
## API Gateway

### Definition

The front door for HTTP APIs.

### Deprecated

- API Front Door → API Gateway

## Terminal Mode

### Definition

An old mode.

### Deprecated

- Legacy Mode
";

/// A glossary with no deprecated terminology: zero rules (§13.2).
const GLOSSARY_ZERO_DEPRECATED: &str = "## Term\n\n### Definition\n\nText.\n";

/// A glossary whose `Deprecated` section carries contradictory replacement
/// dispositions for one term (an A.4 error).
const GLOSSARY_CONTRADICTORY: &str = "\
## Canonical

### Definition

Text.

## Other

### Definition

Text.

### Deprecated

- Same → Canonical
- Same
";

const SUBSTITUTION_YAML: &str = "\
extends: substitution
message: 'Use the canonical term %s instead of the deprecated term %s.'
level: suggestion
nonword: true
swap:
  '\\bAPI\\s+Front\\s+Door\\b': 'API Gateway'
";

const EXISTENCE_YAML: &str = "\
extends: existence
message: 'The term %s is deprecated; consult the glossary for current terminology.'
level: suggestion
raw:
  - '(?:\\bLegacy\\s+Mode\\b)'
";

/// An initialised project tree with the given glossary and manifest.
struct Tree {
    root: PathBuf,
}

impl Tree {
    fn new(label: &str, glossary: &str, artefacts: Value) -> Tree {
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(glossary.as_bytes()),
            "artefacts": artefacts,
        });
        let root = unique_dir(label);
        std::fs::create_dir_all(root.join(".draftsman")).unwrap();
        std::fs::write(root.join(".draftsman/glossary.md"), glossary).unwrap();
        std::fs::write(root.join(".draftsman/manifest.json"), manifest.to_string()).unwrap();
        Tree { root }
    }

    /// A tree whose manifest additionally records a Vale section.
    fn with_vale(self, styles_path: &str) -> Tree {
        let path = self.root.join(".draftsman/manifest.json");
        let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        value["vale"] = json!({"styles_path": styles_path});
        std::fs::write(&path, value.to_string()).unwrap();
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

    fn file_mtime(&self, path: &Path) -> std::time::SystemTime {
        std::fs::metadata(path).unwrap().modified().unwrap()
    }

    fn write_glossary(&self, content: &str) {
        std::fs::write(self.root.join(".draftsman/glossary.md"), content).unwrap();
    }
}

// --- §13.2 creation ---

#[test]
fn generate_write_run_never_touches_staging() {
    // A real creation write — and a subsequent recreate of a deleted rule
    // file — never creates or uses the staging area: generated artefact
    // bytes are written directly by atomic in-place replacement.
    let tree = Tree::new("vale-write-no-staging", GLOSSARY_WITH_RULES, json!([]));
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    let substitution = tree
        .root
        .join("styles/Draftsman/DeprecatedSubstitution.yml");
    let existence = tree.root.join("styles/Draftsman/DeprecatedExistence.yml");
    assert!(
        substitution.is_file() && existence.is_file(),
        "the creation run wrote both rule files"
    );
    assert!(
        !tree.root.join(".draftsman-staging").exists(),
        "a writing run never creates the staging area"
    );

    // Deleting one rule file forces a recreate write on the next run.
    std::fs::remove_file(&existence).unwrap();
    let (code, _, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert!(existence.is_file(), "the missing rule is recreated");
    assert!(
        !tree.root.join(".draftsman-staging").exists(),
        "the recreate run never creates the staging area"
    );
    cleanup(&tree.root);
}

#[test]
fn creation_run_creates_style_directory_writes_rules_and_records_styles_path() {
    let tree = Tree::new("vale-creation", GLOSSARY_WITH_RULES, json!([]));
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["generation"]["styles_path"], "styles");
    // Both rule files are written with the exact §13.4 bytes.
    let substitution = tree
        .root
        .join("styles/Draftsman/DeprecatedSubstitution.yml");
    let existence = tree.root.join("styles/Draftsman/DeprecatedExistence.yml");
    assert_eq!(
        std::fs::read(&substitution).unwrap(),
        SUBSTITUTION_YAML.as_bytes()
    );
    assert_eq!(
        std::fs::read(&existence).unwrap(),
        EXISTENCE_YAML.as_bytes()
    );
    // The manifest records the style directory and both artefacts, sorted
    // by path (§13.2, §12.2).
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "styles");
    let paths: Vec<String> = manifest["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        paths,
        [
            "styles/Draftsman/DeprecatedExistence.yml",
            "styles/Draftsman/DeprecatedSubstitution.yml"
        ]
    );
    assert_eq!(
        manifest["artefacts"][0]["expected_hash"],
        sha256_hex(EXISTENCE_YAML.as_bytes())
    );
    assert_eq!(
        manifest["artefacts"][1]["expected_hash"],
        sha256_hex(SUBSTITUTION_YAML.as_bytes())
    );
    // The envelope reports both as created.
    let paths = artefact_paths(&envelope);
    assert_eq!(
        paths,
        [
            "styles/Draftsman/DeprecatedExistence.yml",
            "styles/Draftsman/DeprecatedSubstitution.yml"
        ]
    );
    for entry in envelope["artefacts"].as_array().unwrap() {
        assert_eq!(entry["action"], "created");
        assert_eq!(entry["state"], "missing");
    }
    cleanup(&tree.root);
}

#[test]
fn creation_run_with_blocked_findings_still_records_styles_path() {
    // A creation run completing with blocked findings records the style
    // directory together with the records it actually created, possibly
    // none (§13.2). Here one intended path is occupied by an unknown-kind
    // record (a user-owned file the manifest already tracks): its artefact
    // is blocked, the other is created.
    let occupied = b"user-owned rule file\n";
    let tree = Tree::new(
        "vale-creation-blocked",
        GLOSSARY_WITH_RULES,
        json!([{
            "path": "styles/Draftsman/DeprecatedSubstitution.yml",
            "expected_hash": sha256_hex(occupied),
            "kind": "future-kind"
        }]),
    );
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(
        tree.root
            .join("styles/Draftsman/DeprecatedSubstitution.yml"),
        occupied,
    )
    .unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(code, Some(0), "blocked findings are warnings");
    assert!(has_code(&envelope, "UNOWNED_PATH"));
    assert_eq!(error_count(&envelope), 0);
    // The unoccupied rule file is created with its exact bytes.
    assert_eq!(
        std::fs::read(tree.root.join("styles/Draftsman/DeprecatedExistence.yml")).unwrap(),
        EXISTENCE_YAML.as_bytes()
    );
    // The occupied file is never touched.
    assert_eq!(
        std::fs::read(
            tree.root
                .join("styles/Draftsman/DeprecatedSubstitution.yml")
        )
        .unwrap(),
        occupied
    );
    // The style directory is recorded with only the actually-created
    // record; the unknown-kind record is preserved verbatim (§13.2, §12.2).
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "styles");
    let paths: Vec<String> = manifest["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        paths,
        [
            "styles/Draftsman/DeprecatedExistence.yml",
            "styles/Draftsman/DeprecatedSubstitution.yml"
        ]
    );
    assert_eq!(
        manifest["artefacts"][0]["expected_hash"],
        sha256_hex(EXISTENCE_YAML.as_bytes())
    );
    assert_eq!(manifest["artefacts"][1]["kind"], "future-kind");
    assert_eq!(
        manifest["artefacts"][1]["expected_hash"],
        sha256_hex(occupied)
    );
    cleanup(&tree.root);
}

#[test]
fn zero_deprecated_creation_run_creates_empty_directory_and_records() {
    // Zero deprecated terms produce zero rules: the (possibly empty) style
    // directory is created, the zero-rules note is reported, and the style
    // path is recorded with an empty artefact list (§13.2).
    let tree = Tree::new("vale-zero-creation", GLOSSARY_ZERO_DEPRECATED, json!([]));
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(code, Some(0));
    assert!(has_code(&envelope, "VALE_ZERO_RULES"));
    assert_eq!(envelope["generation"]["styles_path"], "styles");
    assert!(tree.root.join("styles/Draftsman").is_dir());
    assert_eq!(
        std::fs::read_dir(tree.root.join("styles/Draftsman"))
            .unwrap()
            .count(),
        0
    );
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "styles");
    assert_eq!(manifest["artefacts"], json!([]));
    cleanup(&tree.root);
}

#[test]
fn creation_run_with_foreign_file_at_planned_path_records_no_record_for_it() {
    // A planned path pre-occupied by a foreign user file blocks the
    // artefact: `UNOWNED_PATH` warning, `blocked`/`missing` entry, the file
    // untouched — and the manifest records the style directory and only the
    // actually-created record, with no record for the blocked path
    // (§11.8's recording rule, §13.2's recording clause). The run completes
    // successfully, and a later generation after the user clears the path
    // creates the artefact (the §13.2 continuation).
    let occupied = b"user-owned file\n";
    let tree = Tree::new("vale-foreign-blocked", GLOSSARY_WITH_RULES, json!([]));
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(
        tree.root.join("styles/Draftsman/DeprecatedExistence.yml"),
        occupied,
    )
    .unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(code, Some(0), "blocked findings are warnings");
    assert!(has_code(&envelope, "UNOWNED_PATH"));
    assert_eq!(error_count(&envelope), 0);
    let existence = &envelope["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == "styles/Draftsman/DeprecatedExistence.yml")
        .unwrap()
        .clone();
    assert_eq!(existence["action"], "blocked");
    assert_eq!(existence["state"], "missing");
    assert_eq!(
        std::fs::read(tree.root.join("styles/Draftsman/DeprecatedExistence.yml")).unwrap(),
        occupied,
        "the foreign file is never touched"
    );
    // The other rule file is created with its exact bytes and recorded.
    assert_eq!(
        std::fs::read(
            tree.root
                .join("styles/Draftsman/DeprecatedSubstitution.yml")
        )
        .unwrap(),
        SUBSTITUTION_YAML.as_bytes()
    );
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "styles");
    let paths: Vec<String> = manifest["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        paths,
        ["styles/Draftsman/DeprecatedSubstitution.yml"],
        "the blocked path contributes no record"
    );
    assert_eq!(
        manifest["artefacts"][0]["expected_hash"],
        sha256_hex(SUBSTITUTION_YAML.as_bytes())
    );

    // The §13.2 continuation: the user clears the path, the regeneration
    // run creates the artefact and the record.
    std::fs::remove_file(tree.root.join("styles/Draftsman/DeprecatedExistence.yml")).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    let entries: Vec<(String, String, String)> = envelope["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["path"].as_str().unwrap().to_string(),
                entry["action"].as_str().unwrap().to_string(),
                entry["state"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        entries,
        [
            (
                "styles/Draftsman/DeprecatedExistence.yml".to_string(),
                "created".to_string(),
                "missing".to_string()
            ),
            (
                "styles/Draftsman/DeprecatedSubstitution.yml".to_string(),
                "none".to_string(),
                "current".to_string()
            ),
        ]
    );
    assert_eq!(
        std::fs::read(tree.root.join("styles/Draftsman/DeprecatedExistence.yml")).unwrap(),
        EXISTENCE_YAML.as_bytes()
    );
    let manifest = tree.manifest_value();
    let paths: Vec<String> = manifest["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        paths,
        [
            "styles/Draftsman/DeprecatedExistence.yml",
            "styles/Draftsman/DeprecatedSubstitution.yml"
        ]
    );
    cleanup(&tree.root);
}

#[test]
fn creation_run_with_byte_equal_occupant_blocked_not_adopted() {
    // An occupant whose bytes equal the regenerated output is blocked on
    // exactly the same terms as any other occupant: ownership cannot be
    // established by comparing content, and no record is written for it
    // (§11.8). The §13.2 continuation proves nothing was adopted.
    let tree = Tree::new("vale-byte-equal-occupant", GLOSSARY_WITH_RULES, json!([]));
    let existence = tree.root.join("styles/Draftsman/DeprecatedExistence.yml");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(&existence, EXISTENCE_YAML.as_bytes()).unwrap();

    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(code, Some(0), "blocked findings are warnings");
    assert_eq!(envelope["outcome"], "success");
    let unowned = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["code"] == "UNOWNED_PATH")
        .count();
    assert_eq!(unowned, 1, "exactly one ownership warning: {envelope}");
    assert_eq!(error_count(&envelope), 0);
    let entry = &envelope["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == "styles/Draftsman/DeprecatedExistence.yml")
        .unwrap()
        .clone();
    assert_eq!(entry["action"], "blocked");
    assert_eq!(entry["state"], "missing");
    assert_eq!(
        std::fs::read(&existence).unwrap(),
        EXISTENCE_YAML.as_bytes(),
        "the byte-equal occupant is never touched"
    );

    // The style directory is recorded; only the actually-created sibling
    // rule has a record, and the blocked path (though byte-equal to the
    // regenerated output) has none.
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "styles");
    let paths: Vec<String> = manifest["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        paths,
        ["styles/Draftsman/DeprecatedSubstitution.yml"],
        "the blocked path contributes no record"
    );

    // The §13.2 continuation: once the user clears the path, the run
    // creates the artefact and its record.
    std::fs::remove_file(&existence).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    let entry = &envelope["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == "styles/Draftsman/DeprecatedExistence.yml")
        .unwrap()
        .clone();
    assert_eq!(entry["action"], "created");
    assert_eq!(entry["state"], "missing");
    assert_eq!(
        std::fs::read(&existence).unwrap(),
        EXISTENCE_YAML.as_bytes()
    );
    let manifest = tree.manifest_value();
    let paths: Vec<String> = manifest["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        paths,
        [
            "styles/Draftsman/DeprecatedExistence.yml",
            "styles/Draftsman/DeprecatedSubstitution.yml"
        ]
    );
    cleanup(&tree.root);
}

#[test]
fn status_reports_no_manifest_validity_finding_after_blocked_creation() {
    // §12.2 pin: the blocked creation run leaves a *valid* manifest — the
    // subsequent `status` reports no manifest-validity finding and no
    // error-severity finding at all.
    let occupied = b"user-owned file\n";
    let tree = Tree::new("vale-blocked-status", GLOSSARY_WITH_RULES, json!([]));
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    std::fs::write(
        tree.root.join("styles/Draftsman/DeprecatedExistence.yml"),
        occupied,
    )
    .unwrap();
    let (code, _, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(code, Some(0));
    // `status` checks the canonical file set, which `generate` does not;
    // the fixture provides the governance file so the only thing under
    // test is the manifest's validity.
    std::fs::write(tree.root.join(".draftsman/governance.md"), b"governance").unwrap();
    let (_, stdout, _) = run(&[
        "--json",
        "status",
        "--project-root",
        tree.root.to_str().unwrap(),
    ]);
    let status = parse_json(&stdout);
    assert_eq!(code, Some(0));
    assert_eq!(status["outcome"], "success");
    let invalid = status["findings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|finding| finding["code"] == "INVALID_MANIFEST");
    assert!(!invalid, "the manifest stayed valid: {status}");
    assert_eq!(
        error_count(&status),
        0,
        "no error-severity finding: {status}"
    );
    cleanup(&tree.root);
}

// --- §13.2 regeneration ---

#[test]
fn recorded_artefact_byte_equal_to_regenerated_output_retained_as_conflict() {
    // A recorded artefact whose content differs from the recorded hash is
    // a conflict even when its bytes equal the regenerated output: it is
    // not adopted, the file is untouched and the record is kept verbatim
    // (§11.8). Delete-and-regenerate is the resolution.
    let stale_hash = sha256_hex(b"stale earlier content");
    assert_ne!(stale_hash, sha256_hex(EXISTENCE_YAML.as_bytes()));
    let tree =
        Tree::new("vale-byte-equal-recorded", GLOSSARY_WITH_RULES, json!([])).with_vale("styles");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    let manifest_path = tree.manifest_path();
    let mut manifest = tree.manifest_value();
    manifest["artefacts"] = json!([
        {"path": "styles/Draftsman/DeprecatedExistence.yml", "expected_hash": stale_hash, "kind": "vale-rule"},
    ]);
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    let existence = tree.root.join("styles/Draftsman/DeprecatedExistence.yml");
    std::fs::write(&existence, EXISTENCE_YAML.as_bytes()).unwrap();

    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0), "conflicts are warnings");
    assert_eq!(envelope["outcome"], "success");
    let conflicts = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["code"] == "ARTEFACT_CONFLICT")
        .count();
    assert_eq!(conflicts, 1, "exactly one conflict warning: {envelope}");
    assert_eq!(error_count(&envelope), 0);
    let entry = &envelope["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == "styles/Draftsman/DeprecatedExistence.yml")
        .unwrap()
        .clone();
    assert_eq!(entry["action"], "retained");
    assert_eq!(entry["state"], "modified");
    assert_eq!(
        std::fs::read(&existence).unwrap(),
        EXISTENCE_YAML.as_bytes(),
        "the byte-equal file is never touched"
    );
    // The record is unchanged: the expected hash is still the stale value.
    let manifest = tree.manifest_value();
    let record = manifest["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["path"] == "styles/Draftsman/DeprecatedExistence.yml")
        .unwrap();
    assert_eq!(record["expected_hash"], stale_hash);

    // Delete-and-regenerate: with the path clear the artefact is recreated
    // and the record refreshed with the regenerated hash.
    std::fs::remove_file(&existence).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    let entry = &envelope["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == "styles/Draftsman/DeprecatedExistence.yml")
        .unwrap()
        .clone();
    assert_eq!(entry["action"], "created");
    assert_eq!(entry["state"], "missing");
    assert_eq!(
        std::fs::read(&existence).unwrap(),
        EXISTENCE_YAML.as_bytes()
    );
    let manifest = tree.manifest_value();
    let record = manifest["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["path"] == "styles/Draftsman/DeprecatedExistence.yml")
        .unwrap();
    assert_eq!(
        record["expected_hash"],
        sha256_hex(EXISTENCE_YAML.as_bytes())
    );
    cleanup(&tree.root);
}

#[test]
fn regeneration_from_record_reproduces_rule_content_and_stays_idempotent() {
    let tree = Tree::new("vale-regeneration", GLOSSARY_WITH_RULES, json!([])).with_vale("styles");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    // Simulate the recorded state a creation run leaves behind.
    let manifest_path = tree.manifest_path();
    let mut manifest = tree.manifest_value();
    manifest["artefacts"] = json!([
        {"path": "styles/Draftsman/DeprecatedExistence.yml", "expected_hash": sha256_hex(EXISTENCE_YAML.as_bytes()), "kind": "vale-rule"},
        {"path": "styles/Draftsman/DeprecatedSubstitution.yml", "expected_hash": sha256_hex(SUBSTITUTION_YAML.as_bytes()), "kind": "vale-rule"},
    ]);
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    std::fs::write(
        tree.root.join("styles/Draftsman/DeprecatedExistence.yml"),
        EXISTENCE_YAML.as_bytes(),
    )
    .unwrap();
    std::fs::write(
        tree.root
            .join("styles/Draftsman/DeprecatedSubstitution.yml"),
        SUBSTITUTION_YAML.as_bytes(),
    )
    .unwrap();

    // A settling run normalises the hand-crafted manifest bytes into the
    // canonical pretty serialisation; the artefacts are already current.
    let (settle_code, _, _) = generate_json(&tree.root, &[]);
    assert_eq!(settle_code, Some(0));

    // The regeneration run reproduces the rule content and touches
    // nothing: byte-identical manifest and artefacts, untouched mtimes.
    let manifest_before = tree.manifest_bytes();
    let manifest_mtime = tree.manifest_mtime();
    let existence_mtime =
        tree.file_mtime(&tree.root.join("styles/Draftsman/DeprecatedExistence.yml"));
    let substitution_mtime = tree.file_mtime(
        &tree
            .root
            .join("styles/Draftsman/DeprecatedSubstitution.yml"),
    );
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["generation"]["styles_path"], "styles");
    let paths = artefact_paths(&envelope);
    assert_eq!(
        paths,
        [
            "styles/Draftsman/DeprecatedExistence.yml",
            "styles/Draftsman/DeprecatedSubstitution.yml"
        ]
    );
    for entry in envelope["artefacts"].as_array().unwrap() {
        assert_eq!(entry["action"], "none");
        assert_eq!(entry["state"], "current");
    }
    assert_eq!(
        tree.manifest_bytes(),
        manifest_before,
        "the second run rewrites nothing"
    );
    assert_eq!(tree.manifest_mtime(), manifest_mtime);
    assert_eq!(
        tree.file_mtime(&tree.root.join("styles/Draftsman/DeprecatedExistence.yml")),
        existence_mtime
    );
    assert_eq!(
        tree.file_mtime(
            &tree
                .root
                .join("styles/Draftsman/DeprecatedSubstitution.yml")
        ),
        substitution_mtime
    );
    cleanup(&tree.root);
}

// --- §13.2 out of scope ---

#[test]
fn out_of_scope_run_reports_note_and_writes_no_vale_artefacts() {
    // With the `vale` section absent and no directory passed, Vale
    // artefacts are out of scope even when the glossary has deprecated
    // terms: nothing is created and the note is reported (§13.2).
    let tree = Tree::new("vale-out-of-scope", GLOSSARY_WITH_RULES, json!([]));
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert!(has_code(&envelope, "VALE_OUT_OF_SCOPE"));
    assert!(envelope["generation"].get("styles_path").is_none());
    assert_eq!(envelope["artefacts"], json!([]));
    assert!(!tree.root.join("styles").exists());
    assert!(tree.manifest_value().get("vale").is_none());
    cleanup(&tree.root);
}

// --- §13.2 changed-path reconciliation ---

#[test]
fn changed_path_reconciliation_removes_old_rules_and_updates_record() {
    let tree = Tree::new("vale-changed-path", GLOSSARY_WITH_RULES, json!([])).with_vale("old");
    std::fs::create_dir_all(tree.root.join("old/Draftsman")).unwrap();
    let manifest_path = tree.manifest_path();
    let mut manifest = tree.manifest_value();
    manifest["artefacts"] = json!([
        {"path": "old/Draftsman/DeprecatedExistence.yml", "expected_hash": sha256_hex(EXISTENCE_YAML.as_bytes()), "kind": "vale-rule"},
        {"path": "old/Draftsman/DeprecatedSubstitution.yml", "expected_hash": sha256_hex(SUBSTITUTION_YAML.as_bytes()), "kind": "vale-rule"},
    ]);
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    std::fs::write(
        tree.root.join("old/Draftsman/DeprecatedExistence.yml"),
        EXISTENCE_YAML.as_bytes(),
    )
    .unwrap();
    std::fs::write(
        tree.root.join("old/Draftsman/DeprecatedSubstitution.yml"),
        SUBSTITUTION_YAML.as_bytes(),
    )
    .unwrap();

    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "new"]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["generation"]["styles_path"], "new");
    // The hash-matching old rules are removed with their records dropped;
    // the new directory holds the same content (§13.2).
    assert!(
        !tree
            .root
            .join("old/Draftsman/DeprecatedExistence.yml")
            .exists()
    );
    assert!(
        !tree
            .root
            .join("old/Draftsman/DeprecatedSubstitution.yml")
            .exists()
    );
    assert!(
        !tree.root.join("old/Draftsman").exists(),
        "the emptied old style directory is removed"
    );
    assert_eq!(
        std::fs::read(tree.root.join("new/Draftsman/DeprecatedExistence.yml")).unwrap(),
        EXISTENCE_YAML.as_bytes()
    );
    assert_eq!(
        std::fs::read(tree.root.join("new/Draftsman/DeprecatedSubstitution.yml")).unwrap(),
        SUBSTITUTION_YAML.as_bytes()
    );
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "new");
    let paths: Vec<String> = manifest["artefacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        paths,
        [
            "new/Draftsman/DeprecatedExistence.yml",
            "new/Draftsman/DeprecatedSubstitution.yml"
        ]
    );
    cleanup(&tree.root);
}

// --- §13.2 discontinuation ---

#[test]
fn discontinue_removes_hash_matching_rules_drops_records_and_omits_section() {
    let tree = Tree::new("vale-discontinue", GLOSSARY_WITH_RULES, json!([])).with_vale("styles");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    let manifest_path = tree.manifest_path();
    let mut manifest = tree.manifest_value();
    manifest["artefacts"] = json!([
        {"path": "styles/Draftsman/DeprecatedExistence.yml", "expected_hash": sha256_hex(EXISTENCE_YAML.as_bytes()), "kind": "vale-rule"},
        {"path": "styles/Draftsman/DeprecatedSubstitution.yml", "expected_hash": sha256_hex(SUBSTITUTION_YAML.as_bytes()), "kind": "vale-rule"},
    ]);
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    std::fs::write(
        tree.root.join("styles/Draftsman/DeprecatedExistence.yml"),
        EXISTENCE_YAML.as_bytes(),
    )
    .unwrap();
    std::fs::write(
        tree.root
            .join("styles/Draftsman/DeprecatedSubstitution.yml"),
        SUBSTITUTION_YAML.as_bytes(),
    )
    .unwrap();

    let (code, envelope, _) = generate_json(&tree.root, &["--vale-discontinue"]);
    assert_eq!(code, Some(0));
    for path in [
        "styles/Draftsman/DeprecatedExistence.yml",
        "styles/Draftsman/DeprecatedSubstitution.yml",
    ] {
        let entry = envelope["artefacts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["path"] == path)
            .unwrap_or_else(|| panic!("no entry for {path}"));
        assert_eq!(entry["action"], "removed");
        assert_eq!(entry["state"], "current");
        assert!(!tree.root.join(path).exists());
    }
    // Every recorded artefact was removed: the section is omitted.
    let manifest = tree.manifest_value();
    assert!(manifest.get("vale").is_none());
    assert_eq!(manifest["artefacts"], json!([]));
    cleanup(&tree.root);
}

#[test]
fn discontinue_retains_modified_rules_keeps_records_and_reports_conflicts() {
    let tree =
        Tree::new("vale-discontinue-modified", GLOSSARY_WITH_RULES, json!([])).with_vale("styles");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    let manifest_path = tree.manifest_path();
    let mut manifest = tree.manifest_value();
    manifest["artefacts"] = json!([
        {"path": "styles/Draftsman/DeprecatedExistence.yml", "expected_hash": sha256_hex(EXISTENCE_YAML.as_bytes()), "kind": "vale-rule"},
        {"path": "styles/Draftsman/DeprecatedSubstitution.yml", "expected_hash": sha256_hex(SUBSTITUTION_YAML.as_bytes()), "kind": "vale-rule"},
    ]);
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    std::fs::write(
        tree.root.join("styles/Draftsman/DeprecatedExistence.yml"),
        EXISTENCE_YAML.as_bytes(),
    )
    .unwrap();
    std::fs::write(
        tree.root
            .join("styles/Draftsman/DeprecatedSubstitution.yml"),
        b"user edit",
    )
    .unwrap();

    let (code, envelope, _) = generate_json(&tree.root, &["--vale-discontinue"]);
    assert_eq!(
        code,
        Some(0),
        "a run whose only findings are warnings succeeds"
    );
    assert!(has_code(&envelope, "ARTEFACT_CONFLICT"));
    assert_eq!(error_count(&envelope), 0);
    // The hash-matching rule is removed; the modified one is retained.
    assert!(
        !tree
            .root
            .join("styles/Draftsman/DeprecatedExistence.yml")
            .exists()
    );
    assert_eq!(
        std::fs::read(
            tree.root
                .join("styles/Draftsman/DeprecatedSubstitution.yml")
        )
        .unwrap(),
        b"user edit"
    );
    // The section and its remaining record stay, so the retained file
    // remains ownable and the conflict resolvable (§13.2).
    let manifest = tree.manifest_value();
    assert_eq!(manifest["vale"]["styles_path"], "styles");
    assert_eq!(manifest["artefacts"].as_array().unwrap().len(), 1);
    assert_eq!(
        manifest["artefacts"][0]["path"],
        "styles/Draftsman/DeprecatedSubstitution.yml"
    );
    cleanup(&tree.root);
}

#[test]
fn discontinue_with_zero_records_completes_vacuously_and_omits_section() {
    let tree =
        Tree::new("vale-discontinue-vacuous", GLOSSARY_WITH_RULES, json!([])).with_vale("styles");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-discontinue"]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["artefacts"], json!([]));
    // Every recorded artefact was (vacuously) removed: the section is
    // omitted and the emptied style directory is removed (§13.2).
    let manifest = tree.manifest_value();
    assert!(manifest.get("vale").is_none());
    assert!(!tree.root.join("styles/Draftsman").exists());
    cleanup(&tree.root);
}

#[test]
fn discontinue_without_vale_section_is_a_noop() {
    // Passed when the project never opted in: a no-op reported
    // informationally; the manifest is unchanged (§13.2).
    let tree = Tree::new("vale-discontinue-noop", GLOSSARY_WITH_RULES, json!([]));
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
    assert!(!tree.root.join("styles").exists());
    cleanup(&tree.root);
}

#[test]
fn discontinue_with_explicit_directory_is_an_invocation_error() {
    // The ambiguous parameter combination stops the operation (§13.2).
    let tree = Tree::new("vale-discontinue-conflict", GLOSSARY_WITH_RULES, json!([]));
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
    assert_eq!(envelope["findings"][0]["domain"], "invocation");
    assert!(!tree.root.join("styles").exists());
    cleanup(&tree.root);
}

// --- §13.2 styles-path validation (re-verified with real content) ---

#[test]
fn styles_path_outside_root_is_refused() {
    let tree = Tree::new("vale-outside-root", GLOSSARY_WITH_RULES, json!([]));
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "../outside"]);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert_eq!(envelope["findings"][0]["code"], "INVALID_STYLES_PATH");
    assert_eq!(envelope["findings"][0]["domain"], "invocation");
    assert!(!tree.root.join("styles").exists());
    cleanup(&tree.root);
}

#[test]
fn styles_path_into_staging_is_refused() {
    let tree = Tree::new("vale-into-staging", GLOSSARY_WITH_RULES, json!([]));
    let (code, envelope, _) = generate_json(
        &tree.root,
        &["--vale-styles-path", ".draftsman-staging/styles"],
    );
    assert_eq!(code, Some(2));
    assert_eq!(envelope["findings"][0]["code"], "INVALID_STYLES_PATH");
    assert!(!tree.root.join(".draftsman-staging").exists());
    cleanup(&tree.root);
}

#[test]
fn styles_path_into_draftsman_is_refused() {
    let tree = Tree::new("vale-into-draftsman", GLOSSARY_WITH_RULES, json!([]));
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", ".draftsman"]);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["findings"][0]["code"], "INVALID_STYLES_PATH");
    assert_eq!(
        std::fs::read_dir(tree.root.join(".draftsman"))
            .unwrap()
            .count(),
        2,
        "only the manifest and glossary remain"
    );
    cleanup(&tree.root);
}

// --- §13.2 directory-removal rules ---

#[test]
fn full_discontinuation_removes_empty_style_directory() {
    let tree =
        Tree::new("vale-discontinue-dir", GLOSSARY_WITH_RULES, json!([])).with_vale("styles");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    let manifest_path = tree.manifest_path();
    let mut manifest = tree.manifest_value();
    manifest["artefacts"] = json!([
        {"path": "styles/Draftsman/DeprecatedExistence.yml", "expected_hash": sha256_hex(EXISTENCE_YAML.as_bytes()), "kind": "vale-rule"},
        {"path": "styles/Draftsman/DeprecatedSubstitution.yml", "expected_hash": sha256_hex(SUBSTITUTION_YAML.as_bytes()), "kind": "vale-rule"},
    ]);
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    std::fs::write(
        tree.root.join("styles/Draftsman/DeprecatedExistence.yml"),
        EXISTENCE_YAML.as_bytes(),
    )
    .unwrap();
    std::fs::write(
        tree.root
            .join("styles/Draftsman/DeprecatedSubstitution.yml"),
        SUBSTITUTION_YAML.as_bytes(),
    )
    .unwrap();

    let (code, _, _) = generate_json(&tree.root, &["--vale-discontinue"]);
    assert_eq!(code, Some(0));
    assert!(
        !tree.root.join("styles/Draftsman").exists(),
        "the emptied generated style directory is removed"
    );
    assert!(
        tree.root.join("styles").exists(),
        "only the `Draftsman` directory is removed"
    );
    cleanup(&tree.root);
}

#[test]
fn user_file_blocks_style_directory_removal() {
    // A user file inside the generated style directory always blocks its
    // removal, even when discontinuation fully cleared the records (§13.2).
    let tree =
        Tree::new("vale-discontinue-user-file", GLOSSARY_WITH_RULES, json!([])).with_vale("styles");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    let manifest_path = tree.manifest_path();
    let mut manifest = tree.manifest_value();
    manifest["artefacts"] = json!([
        {"path": "styles/Draftsman/DeprecatedExistence.yml", "expected_hash": sha256_hex(EXISTENCE_YAML.as_bytes()), "kind": "vale-rule"},
        {"path": "styles/Draftsman/DeprecatedSubstitution.yml", "expected_hash": sha256_hex(SUBSTITUTION_YAML.as_bytes()), "kind": "vale-rule"},
    ]);
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    std::fs::write(
        tree.root.join("styles/Draftsman/DeprecatedExistence.yml"),
        EXISTENCE_YAML.as_bytes(),
    )
    .unwrap();
    std::fs::write(
        tree.root
            .join("styles/Draftsman/DeprecatedSubstitution.yml"),
        SUBSTITUTION_YAML.as_bytes(),
    )
    .unwrap();
    std::fs::write(tree.root.join("styles/Draftsman/Keep.yml"), b"user file").unwrap();

    let (code, _, _) = generate_json(&tree.root, &["--vale-discontinue"]);
    assert_eq!(code, Some(0));
    // The recorded rules are gone and the section is omitted, but the user
    // file keeps the directory in place.
    assert!(
        !tree
            .root
            .join("styles/Draftsman/DeprecatedExistence.yml")
            .exists()
    );
    assert!(
        !tree
            .root
            .join("styles/Draftsman/DeprecatedSubstitution.yml")
            .exists()
    );
    assert!(tree.manifest_value().get("vale").is_none());
    assert!(tree.root.join("styles/Draftsman").is_dir());
    assert_eq!(
        std::fs::read(tree.root.join("styles/Draftsman/Keep.yml")).unwrap(),
        b"user file"
    );
    cleanup(&tree.root);
}

#[test]
fn regeneration_leaves_last_rules_as_leftovers() {
    // An ordinary regeneration never removes a generated rule: when the
    // glossary stops producing one, its file and record stay and the run
    // reports it informationally (§12.4).
    let tree = Tree::new("vale-regen-leftover", GLOSSARY_WITH_RULES, json!([])).with_vale("styles");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    let manifest_path = tree.manifest_path();
    let mut manifest = tree.manifest_value();
    manifest["artefacts"] = json!([
        {"path": "styles/Draftsman/DeprecatedExistence.yml", "expected_hash": sha256_hex(EXISTENCE_YAML.as_bytes()), "kind": "vale-rule"},
        {"path": "styles/Draftsman/DeprecatedSubstitution.yml", "expected_hash": sha256_hex(SUBSTITUTION_YAML.as_bytes()), "kind": "vale-rule"},
    ]);
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    let existence = tree.root.join("styles/Draftsman/DeprecatedExistence.yml");
    let substitution = tree
        .root
        .join("styles/Draftsman/DeprecatedSubstitution.yml");
    std::fs::write(&existence, EXISTENCE_YAML.as_bytes()).unwrap();
    std::fs::write(&substitution, SUBSTITUTION_YAML.as_bytes()).unwrap();

    // The glossary no longer deprecates any term.
    tree.write_glossary(GLOSSARY_ZERO_DEPRECATED);
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(
        std::fs::read(&existence).unwrap(),
        EXISTENCE_YAML.as_bytes(),
        "the leftover rule is kept byte-for-byte"
    );
    assert_eq!(
        std::fs::read(&substitution).unwrap(),
        SUBSTITUTION_YAML.as_bytes()
    );
    let entries = envelope["artefacts"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for entry in entries {
        assert_eq!(entry["action"], "none");
        assert_eq!(entry["state"], "match");
    }
    let leftovers = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["code"] == "ARTEFACT_LEFTOVER")
        .count();
    assert_eq!(leftovers, 2, "{envelope}");
    assert!(
        tree.root.join("styles/Draftsman").is_dir(),
        "the style directory keeps its contents"
    );
    let manifest = tree.manifest_value();
    assert_eq!(
        manifest["vale"]["styles_path"], "styles",
        "the recorded scope stays recorded"
    );
    assert_eq!(manifest["artefacts"].as_array().unwrap().len(), 2);
    cleanup(&tree.root);
}

#[test]
fn leftover_returning_to_the_intended_set_is_classified_normally() {
    // A leftover whose artefact returns to the intended output set is
    // classified through its existing record, with no leftover special case.
    let tree =
        Tree::new("vale-leftover-return", GLOSSARY_WITH_RULES, json!([])).with_vale("styles");
    std::fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
    let manifest_path = tree.manifest_path();
    let mut manifest = tree.manifest_value();
    manifest["artefacts"] = json!([
        {"path": "styles/Draftsman/DeprecatedExistence.yml", "expected_hash": sha256_hex(EXISTENCE_YAML.as_bytes()), "kind": "vale-rule"},
        {"path": "styles/Draftsman/DeprecatedSubstitution.yml", "expected_hash": sha256_hex(SUBSTITUTION_YAML.as_bytes()), "kind": "vale-rule"},
    ]);
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    let existence = tree.root.join("styles/Draftsman/DeprecatedExistence.yml");
    let substitution = tree
        .root
        .join("styles/Draftsman/DeprecatedSubstitution.yml");
    std::fs::write(&existence, EXISTENCE_YAML.as_bytes()).unwrap();
    std::fs::write(&substitution, SUBSTITUTION_YAML.as_bytes()).unwrap();

    // The glossary stops producing the rules, then produces them again.
    tree.write_glossary(GLOSSARY_ZERO_DEPRECATED);
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert!(has_code(&envelope, "ARTEFACT_LEFTOVER"));
    tree.write_glossary(GLOSSARY_WITH_RULES);
    let (code, envelope, _) = generate_json(&tree.root, &[]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert!(!has_code(&envelope, "ARTEFACT_LEFTOVER"));
    assert!(!has_code(&envelope, "UNOWNED_PATH"));
    let entries = envelope["artefacts"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for entry in entries {
        assert_eq!(entry["action"], "none");
        assert_eq!(entry["state"], "current");
    }
    let manifest = tree.manifest_value();
    assert_eq!(manifest["artefacts"].as_array().unwrap().len(), 2);
    cleanup(&tree.root);
}

// --- Contradictory dispositions are impossible downstream (§13.4) ---

#[test]
fn contradictory_dispositions_rejected_upstream() {
    // The contradictory-replacement-disposition glossary is an A.4 error:
    // `generate` fails with a validation failure before the rule generator
    // runs, no artefact is touched and no style directory is created.
    let tree = Tree::new("vale-contradictory", GLOSSARY_CONTRADICTORY, json!([]));
    let before = tree.manifest_bytes();
    let (code, envelope, _) = generate_json(&tree.root, &["--vale-styles-path", "styles"]);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    let finding = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|finding| finding["severity"] == "error")
        .expect("the contradiction is an error finding");
    assert_eq!(finding["domain"], "glossary");
    assert_eq!(finding["code"], "CONTRADICTORY_REPLACEMENT_ENTRY");
    assert_eq!(tree.manifest_bytes(), before);
    assert!(!tree.root.join("styles").exists());
    cleanup(&tree.root);
}
