//! End-to-end integration tests for the hidden internal initialisation
//! subcommand (§8.4, §6.6): the staged-file handoff, the refusal ladder and
//! override behaviour, the governance-content and retention rules, the
//! input-path defects, the manifest content and the non-regular-path edges.
//! The engine-level cases are unit tests beside their modules.

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

use draftsman_core::manifest::sha256_hex;

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A unique directory under the system temporary directory.
fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-init-test-{}-{}-{}",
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

/// Runs `draftsman init` against `root` with the two staged paths.
fn run_init(
    root: &Path,
    glossary: &Path,
    governance: &Path,
    extra_args: &[&str],
) -> (Option<i32>, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .arg("init")
        .arg("--project-root")
        .arg(root)
        .arg("--glossary-file")
        .arg(glossary)
        .arg("--governance-file")
        .arg(governance)
        .args(extra_args)
        .output()
        .expect("the binary can be spawned");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let envelope: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|error| panic!("the envelope is JSON: {error}: {stdout}"));
    (output.status.code(), envelope)
}

const GLOSSARY: &[u8] = b"## Term\n\n### Definition\n\nText.\n";
const GOVERNANCE: &[u8] = b"<!-- draftsman:governance-template v1 -->\n\nGovernance.\n";

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, bytes).unwrap();
}

/// Stages the two inputs under the §12.5 staging convention and returns
/// their paths.
fn stage(root: &Path, glossary: &[u8], governance: &[u8]) -> (PathBuf, PathBuf) {
    let dir = root.join(".draftsman-staging/agent");
    std::fs::create_dir_all(&dir).unwrap();
    let glossary_path = dir.join("glossary.md");
    let governance_path = dir.join("governance.md");
    std::fs::write(&glossary_path, glossary).unwrap();
    std::fs::write(&governance_path, governance).unwrap();
    (glossary_path, governance_path)
}

fn staged_defaults(root: &Path) -> (PathBuf, PathBuf) {
    stage(root, GLOSSARY, GOVERNANCE)
}

const GLOSSARY_RELATIVE: &str = ".draftsman/glossary.md";
const GOVERNANCE_RELATIVE: &str = ".draftsman/governance.md";
const MANIFEST_RELATIVE: &str = ".draftsman/manifest.json";

const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// A valid manifest that claims initialisation.
fn valid_manifest_json() -> String {
    serde_json::json!({
        "initialised": {"state": true},
        "glossary_hash": HASH_A
    })
    .to_string()
}

/// A valid manifest carrying every legacy field: still valid, so `init`
/// refuses it as already initialised.
fn legacy_manifest_json() -> String {
    serde_json::json!({
        "schema_version": 2,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 7,
        "glossary_hash": HASH_A,
        "artefacts": []
    })
    .to_string()
}

fn finding_by_code<'a>(envelope: &'a Value, code: &str) -> &'a Value {
    envelope["findings"]
        .as_array()
        .expect("findings array")
        .iter()
        .find(|finding| finding["code"] == code)
        .unwrap_or_else(|| panic!("finding {code} not in {}", envelope["findings"]))
}

// --- AC 1: staged-file handoff, happy path -------------------------------

#[test]
fn init_happy_path_writes_canonical_files_and_manifest() {
    let fixture = unique_dir("happy");
    let (glossary, governance) = staged_defaults(&fixture);
    let (code, envelope) = run_init(&fixture, &glossary, &governance, &[]);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["command"], "init");
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(envelope["findings"], serde_json::json!([]));
    // Presence table: compatibility present, generation absent.
    assert!(envelope["compatibility"].is_object());
    assert!(envelope.get("generation").is_none());
    // The written files are exactly the staged inputs.
    assert_eq!(
        std::fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(),
        GLOSSARY
    );
    assert_eq!(
        std::fs::read(fixture.join(GOVERNANCE_RELATIVE)).unwrap(),
        GOVERNANCE
    );
    // The manifest records the hash of the committed glossary bytes.
    let manifest = std::fs::read_to_string(fixture.join(MANIFEST_RELATIVE)).unwrap();
    let value: Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(value["glossary_hash"], sha256_hex(GLOSSARY));
    cleanup(&fixture);
}

#[test]
fn init_manifest_content_exact() {
    let fixture = unique_dir("manifest-exact");
    let (glossary, governance) = staged_defaults(&fixture);
    let (_, envelope) = run_init(&fixture, &glossary, &governance, &[]);
    assert_eq!(envelope["outcome"], "success");
    let manifest = std::fs::read_to_string(fixture.join(MANIFEST_RELATIVE)).unwrap();
    // Exactly the two fields, pretty JSON with one trailing LF,
    // deterministic bytes.
    let expected_text = format!(
        "{{\n  \"glossary_hash\": \"{}\",\n  \"initialised\": {{\n    \"state\": true\n  }}\n}}\n",
        sha256_hex(GLOSSARY)
    );
    assert_eq!(manifest, expected_text);
    let value: Value = serde_json::from_str(&manifest).unwrap();
    let keys: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["glossary_hash", "initialised"], "{value}");
    assert!(value.get("artefacts").is_none());
    cleanup(&fixture);
}

#[test]
fn init_swapped_files_fail_the_marker_check() {
    // The governance input carries the glossary bytes: the marker check
    // enforces the content contract at the file level.
    let fixture = unique_dir("swapped");
    let (glossary, governance) = stage(&fixture, GOVERNANCE, GLOSSARY);
    let (code, envelope) = run_init(&fixture, &glossary, &governance, &[]);
    assert_eq!(code, Some(3));
    assert_eq!(
        finding_by_code(&envelope, "GOVERNANCE_MARKER_MISSING")["domain"],
        "invocation"
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

#[test]
fn an_empty_draftsman_directory_alone_does_not_refuse() {
    let fixture = unique_dir("empty-dir");
    std::fs::create_dir_all(fixture.join(".draftsman")).unwrap();
    let (glossary, governance) = staged_defaults(&fixture);
    let (code, envelope) = run_init(&fixture, &glossary, &governance, &[]);
    assert_eq!(code, Some(0), "{envelope}");
    cleanup(&fixture);
}

// --- AC 2: refusals and override behaviour --------------------------------

#[test]
fn init_refuses_valid_initialised_manifest() {
    let fixture = unique_dir("refusal-valid");
    write_file(
        &fixture.join(MANIFEST_RELATIVE),
        valid_manifest_json().as_bytes(),
    );
    // The input paths do not exist: the refusal is reported without
    // resolving or reading either input.
    let missing_glossary = fixture.join("absent-glossary.md");
    let missing_governance = fixture.join("absent-governance.md");
    let (code, envelope) = run_init(&fixture, &missing_glossary, &missing_governance, &[]);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["exit_category"], "invocation_failure");
    let finding = finding_by_code(&envelope, "ALREADY_INITIALISED");
    assert_eq!(finding["domain"], "invocation");
    assert_eq!(finding["severity"], "error");
    assert!(!fixture.join(GLOSSARY_RELATIVE).exists());
    cleanup(&fixture);
}

#[test]
fn init_refuses_a_legacy_field_manifest_as_already_initialised() {
    // A valid manifest carrying legacy version fields is simply valid: it
    // refuses initialisation with the single unit refusal, whose message
    // names no version.
    let fixture = unique_dir("refusal-legacy-fields");
    write_file(
        &fixture.join(MANIFEST_RELATIVE),
        legacy_manifest_json().as_bytes(),
    );
    let missing_glossary = fixture.join("absent-glossary.md");
    let missing_governance = fixture.join("absent-governance.md");
    for extra in [&[][..], &["--override"][..]] {
        let (code, envelope) = run_init(&fixture, &missing_glossary, &missing_governance, extra);
        assert_eq!(code, Some(2), "{envelope}");
        let findings = envelope["findings"].as_array().unwrap();
        assert_eq!(findings.len(), 1, "a single refusal: {envelope}");
        let finding = finding_by_code(&envelope, "ALREADY_INITIALISED");
        assert_eq!(finding["message"], "the project is already initialised");
    }
    // The manifest was not overwritten.
    assert_eq!(
        std::fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap(),
        legacy_manifest_json().into_bytes()
    );
    cleanup(&fixture);
}

#[test]
fn init_refuses_existing_canonical_files_without_override() {
    // Each canonical file alone and in combination: one finding naming
    // every pre-existing path in the fixed order glossary, governance,
    // manifest.
    let cases: &[(&[&str], Vec<&str>)] = &[
        (&[GLOSSARY_RELATIVE], vec![GLOSSARY_RELATIVE]),
        (&[GOVERNANCE_RELATIVE], vec![GOVERNANCE_RELATIVE]),
        (&[MANIFEST_RELATIVE], vec![MANIFEST_RELATIVE]),
        (
            &[GLOSSARY_RELATIVE, GOVERNANCE_RELATIVE, MANIFEST_RELATIVE],
            vec![GLOSSARY_RELATIVE, GOVERNANCE_RELATIVE, MANIFEST_RELATIVE],
        ),
    ];
    for (index, (files, expected_paths)) in cases.iter().enumerate() {
        let fixture = unique_dir(&format!("refusal-exists-{index}"));
        for file in *files {
            write_file(&fixture.join(file), b"pre-existing");
        }
        let missing_glossary = fixture.join("absent-glossary.md");
        let missing_governance = fixture.join("absent-governance.md");
        let (code, envelope) = run_init(&fixture, &missing_glossary, &missing_governance, &[]);
        assert_eq!(code, Some(2), "{envelope}");
        assert_eq!(envelope["exit_category"], "invocation_failure");
        let exists = envelope["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|finding| finding["code"] == "ALREADY_EXISTS")
            .count();
        assert_eq!(exists, 1, "one finding names every path: {envelope}");
        let message = finding_by_code(&envelope, "ALREADY_EXISTS")["message"]
            .as_str()
            .unwrap()
            .to_string();
        for path in expected_paths {
            assert!(message.contains(path), "{message} must name {path}");
        }
        // The report order keeps the pre-existing paths in fixed order.
        let positions: Vec<usize> = expected_paths
            .iter()
            .map(|path| message.find(path).expect("path named"))
            .collect();
        let mut sorted = positions.clone();
        sorted.sort();
        assert_eq!(positions, sorted, "fixed order: {message}");
        // Nothing was overwritten.
        for file in *files {
            assert_eq!(std::fs::read(fixture.join(file)).unwrap(), b"pre-existing");
        }
        cleanup(&fixture);
    }
}

#[test]
fn init_refusals_precede_the_input_reads() {
    // A pre-existing canonical file refuses against nonexistent input
    // paths: no input is resolved or read before the refusal.
    let fixture = unique_dir("refusal-first");
    write_file(&fixture.join(GLOSSARY_RELATIVE), b"pre-existing");
    let missing_glossary = fixture.join("absent-glossary.md");
    let missing_governance = fixture.join("absent-governance.md");
    let (code, envelope) = run_init(&fixture, &missing_glossary, &missing_governance, &[]);
    assert_eq!(code, Some(2));
    assert_eq!(
        finding_by_code(&envelope, "ALREADY_EXISTS")["domain"],
        "invocation"
    );
    assert!(envelope["findings"].as_array().unwrap().len() == 1);
    cleanup(&fixture);
}

#[test]
fn init_override_overwrites_preexisting_files() {
    let fixture = unique_dir("override");
    write_file(&fixture.join(GLOSSARY_RELATIVE), b"old glossary");
    write_file(&fixture.join(GOVERNANCE_RELATIVE), b"old governance");
    write_file(&fixture.join(MANIFEST_RELATIVE), b"not json");
    let (glossary, governance) = staged_defaults(&fixture);
    let (code, envelope) = run_init(&fixture, &glossary, &governance, &["--override"]);
    assert_eq!(code, Some(0), "{envelope}");
    assert_eq!(
        std::fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(),
        GLOSSARY
    );
    assert_eq!(
        std::fs::read(fixture.join(GOVERNANCE_RELATIVE)).unwrap(),
        GOVERNANCE
    );
    let manifest = std::fs::read_to_string(fixture.join(MANIFEST_RELATIVE)).unwrap();
    let value: Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(value["glossary_hash"], sha256_hex(GLOSSARY));
    // The core's own restore staging entries are cleaned on success.
    assert!(
        std::fs::read_dir(fixture.join(".draftsman-staging/core"))
            .map(|entries| entries.count())
            .unwrap_or(0)
            == 0
    );
    cleanup(&fixture);
}

#[test]
fn init_override_never_lifts_valid_manifest_refusal() {
    let fixture = unique_dir("override-refused");
    write_file(
        &fixture.join(MANIFEST_RELATIVE),
        valid_manifest_json().as_bytes(),
    );
    let (glossary, governance) = staged_defaults(&fixture);
    let (code, envelope) = run_init(&fixture, &glossary, &governance, &["--override"]);
    assert_eq!(code, Some(2));
    assert_eq!(
        finding_by_code(&envelope, "ALREADY_INITIALISED")["domain"],
        "invocation"
    );
    // The manifest was not overwritten.
    assert_eq!(
        std::fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap(),
        valid_manifest_json().into_bytes()
    );
    cleanup(&fixture);
}

#[test]
fn init_retention_requires_override() {
    let fixture = unique_dir("retention-needs-override");
    let (glossary, governance) = staged_defaults(&fixture);
    let (code, envelope) = run_init(&fixture, &glossary, &governance, &["--retain-governance"]);
    assert_eq!(code, Some(2));
    assert_eq!(
        finding_by_code(&envelope, "RETENTION_REQUIRES_OVERRIDE")["domain"],
        "invocation"
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

#[test]
fn init_retention_requires_existing_governance() {
    let fixture = unique_dir("retention-needs-governance");
    let (glossary, governance) = staged_defaults(&fixture);
    let (code, envelope) = run_init(
        &fixture,
        &glossary,
        &governance,
        &["--override", "--retain-governance"],
    );
    assert_eq!(code, Some(2));
    assert_eq!(
        finding_by_code(&envelope, "RETENTION_WITHOUT_EXISTING_GOVERNANCE")["domain"],
        "invocation"
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

// --- AC 3: the governance marker check and the retention exception --------

#[test]
fn init_governance_file_without_marker_fails_before_any_write() {
    for (index, governance_content) in [
        b"<!-- draftsman:governance-templatX".as_slice(),
        b"  <!-- draftsman:governance-template v1 -->",
        b"".as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let fixture = unique_dir(&format!("wrong-marker-{index}"));
        let (glossary, governance) = stage(&fixture, GLOSSARY, governance_content);
        let (code, envelope) = run_init(&fixture, &glossary, &governance, &[]);
        assert_eq!(code, Some(3), "{envelope}");
        assert_eq!(envelope["exit_category"], "validation_failure");
        assert_eq!(
            finding_by_code(&envelope, "GOVERNANCE_MARKER_MISSING")["domain"],
            "invocation"
        );
        // Nothing was written.
        assert!(!fixture.join(".draftsman").exists());
        cleanup(&fixture);
    }
}

#[test]
fn init_retention_accepts_markerless_nonempty_governance() {
    let fixture = unique_dir("retention-happy");
    write_file(&fixture.join(GOVERNANCE_RELATIVE), b"prior governance");
    let (glossary, governance) = stage(&fixture, GLOSSARY, b"the user-approved retained content");
    let (code, envelope) = run_init(
        &fixture,
        &glossary,
        &governance,
        &["--override", "--retain-governance"],
    );
    assert_eq!(code, Some(0), "{envelope}");
    // The retained content is written verbatim.
    assert_eq!(
        std::fs::read(fixture.join(GOVERNANCE_RELATIVE)).unwrap(),
        b"the user-approved retained content"
    );
    assert!(fixture.join(MANIFEST_RELATIVE).exists());
    cleanup(&fixture);
}

#[test]
fn init_retention_rejects_empty_governance() {
    let fixture = unique_dir("retention-empty");
    write_file(&fixture.join(GOVERNANCE_RELATIVE), b"prior governance");
    let (glossary, governance) = stage(&fixture, GLOSSARY, b"");
    let (code, envelope) = run_init(
        &fixture,
        &glossary,
        &governance,
        &["--override", "--retain-governance"],
    );
    assert_eq!(code, Some(3));
    assert_eq!(
        finding_by_code(&envelope, "EMPTY_GOVERNANCE_STREAM")["domain"],
        "invocation"
    );
    // Nothing else was written.
    assert!(!fixture.join(GLOSSARY_RELATIVE).exists());
    assert!(!fixture.join(MANIFEST_RELATIVE).exists());
    cleanup(&fixture);
}

// --- AC 5: input path and regular-file defects ---------------------------

#[test]
fn init_missing_input_is_unreadable() {
    let fixture = unique_dir("missing-input");
    let (glossary, _governance) = stage(&fixture, GLOSSARY, GOVERNANCE);
    let missing = fixture.join(".draftsman-staging/agent/absent-governance.md");
    let (code, envelope) = run_init(&fixture, &glossary, &missing, &[]);
    assert_eq!(code, Some(4), "{envelope}");
    assert_eq!(envelope["exit_category"], "operational_failure");
    let finding = finding_by_code(&envelope, "INIT_INPUT_UNREADABLE");
    assert_eq!(finding["domain"], "filesystem");
    assert!(
        finding["message"]
            .as_str()
            .unwrap()
            .contains("--governance-file"),
        "{}",
        finding["message"]
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

#[test]
fn init_non_regular_input_is_rejected() {
    // A final symlink (inside the root), a final symlink that escapes the
    // root, and a directory are all non-regular.
    let fixture = unique_dir("non-regular-input");
    let (_, governance) = staged_defaults(&fixture);
    std::fs::write(fixture.join("target.md"), GLOSSARY).unwrap();
    std::os::unix::fs::symlink("target.md", fixture.join("link.md")).unwrap();
    let outside = unique_dir("non-regular-input-outside");
    std::fs::write(outside.join("secret.md"), GOVERNANCE).unwrap();
    std::os::unix::fs::symlink(outside.join("secret.md"), fixture.join("escape.md")).unwrap();
    std::fs::create_dir_all(fixture.join("directory-input")).unwrap();

    for bad in ["link.md", "escape.md", "directory-input"] {
        let (code, envelope) = run_init(&fixture, &fixture.join(bad), &governance, &[]);
        assert_eq!(code, Some(4), "{bad}: {envelope}");
        assert_eq!(envelope["exit_category"], "operational_failure", "{bad}");
        let finding = finding_by_code(&envelope, "INIT_INPUT_NOT_REGULAR");
        assert_eq!(finding["domain"], "filesystem", "{bad}");
        assert!(
            finding["message"]
                .as_str()
                .unwrap()
                .contains("--glossary-file"),
            "{bad}: {}",
            finding["message"]
        );
        // The escaping symlink's target was never read or written.
        assert_eq!(
            std::fs::read(outside.join("secret.md")).unwrap(),
            GOVERNANCE
        );
        assert!(!fixture.join(".draftsman").exists(), "{bad}");
    }
    cleanup(&fixture);
    cleanup(&outside);
}

#[test]
fn init_input_under_draftsman_is_path_invalid() {
    let fixture = unique_dir("input-under-draftsman");
    std::fs::create_dir_all(fixture.join(".draftsman")).unwrap();
    std::fs::write(fixture.join(".draftsman/input.md"), GLOSSARY).unwrap();
    let (_, governance) = stage(&fixture, b"unused", GOVERNANCE);
    let (code, envelope) = run_init(
        &fixture,
        &fixture.join(".draftsman/input.md"),
        &governance,
        &[],
    );
    assert_eq!(code, Some(2), "{envelope}");
    assert_eq!(envelope["exit_category"], "invocation_failure");
    let finding = finding_by_code(&envelope, "INIT_INPUT_PATH_INVALID");
    assert_eq!(finding["domain"], "invocation");
    assert!(
        finding["message"]
            .as_str()
            .unwrap()
            .contains("--glossary-file"),
        "{}",
        finding["message"]
    );
    assert!(!fixture.join(MANIFEST_RELATIVE).exists());
    cleanup(&fixture);
}

#[test]
fn init_input_outside_the_root_is_path_invalid() {
    let fixture = unique_dir("input-outside");
    let outside = unique_dir("input-outside-other");
    std::fs::write(outside.join("glossary.md"), GLOSSARY).unwrap();
    let (_, governance) = stage(&fixture, b"unused", GOVERNANCE);
    let (code, envelope) = run_init(&fixture, &outside.join("glossary.md"), &governance, &[]);
    assert_eq!(code, Some(2), "{envelope}");
    assert_eq!(
        finding_by_code(&envelope, "INIT_INPUT_PATH_INVALID")["domain"],
        "invocation"
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
    cleanup(&outside);
}

#[test]
fn init_missing_parent_then_dotdot_escape_is_refused_without_reading_outside() {
    // The lexical form of `absent/../../<outside>/glossary.md` would name a
    // file outside the root, but the missing `absent` prefix must stop
    // canonicalisation first: the input is unreadable and the outside file is
    // never read.
    let fixture = unique_dir("escape-missing-prefix");
    let outside = unique_dir("escape-missing-prefix-outside");
    std::fs::write(outside.join("glossary.md"), GLOSSARY).unwrap();
    let outside_name = outside.file_name().unwrap().to_str().unwrap();
    let relative = format!("absent/../../{outside_name}/glossary.md");
    let (_, governance) = stage(&fixture, b"unused", GOVERNANCE);
    let (code, envelope) = run_init(&fixture, Path::new(&relative), &governance, &[]);
    assert_eq!(code, Some(4), "{envelope}");
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(
        finding_by_code(&envelope, "INIT_INPUT_UNREADABLE")["domain"],
        "filesystem"
    );
    // Nothing was written into the root or the outside directory, and the
    // outside file was not consumed.
    assert!(!fixture.join(".draftsman").exists());
    assert!(!outside.join(".draftsman").exists());
    assert_eq!(
        std::fs::read(outside.join("glossary.md")).unwrap(),
        GLOSSARY
    );
    cleanup(&fixture);
    cleanup(&outside);
}

#[test]
fn init_existing_directory_then_excess_dotdot_is_path_invalid() {
    // The prefix exists, so resolution applies `..` physically and detects
    // the escape.
    let fixture = unique_dir("escape-existing-dir");
    std::fs::create_dir_all(fixture.join("existing-dir")).unwrap();
    let (_, governance) = stage(&fixture, b"unused", GOVERNANCE);
    let (code, envelope) = run_init(
        &fixture,
        Path::new("existing-dir/../../escape.md"),
        &governance,
        &[],
    );
    assert_eq!(code, Some(2), "{envelope}");
    assert_eq!(
        finding_by_code(&envelope, "INIT_INPUT_PATH_INVALID")["domain"],
        "invocation"
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

#[test]
fn init_missing_prefix_before_a_symlink_is_refused_without_following() {
    // A missing component followed by `..` and a symlink whose target is
    // outside the root, or into `.draftsman/`: the missing prefix short-
    // circuits canonicalisation, so the symlink is never followed.
    let fixture = unique_dir("escape-missing-symlink");
    let outside = unique_dir("escape-missing-symlink-outside");
    std::fs::write(outside.join("glossary.md"), GLOSSARY).unwrap();
    std::os::unix::fs::symlink(&outside, fixture.join("outside-link")).unwrap();
    std::fs::create_dir_all(fixture.join(".draftsman")).unwrap();
    std::os::unix::fs::symlink(fixture.join(".draftsman"), fixture.join("dot-link")).unwrap();
    let (_, governance) = stage(&fixture, b"unused", GOVERNANCE);
    for relative in [
        "absent/../outside-link/glossary.md",
        "absent/../dot-link/glossary.md",
    ] {
        let (code, envelope) = run_init(&fixture, Path::new(relative), &governance, &[]);
        assert_eq!(code, Some(4), "{relative}: {envelope}");
        assert_eq!(
            envelope["exit_category"], "operational_failure",
            "{relative}"
        );
        assert_eq!(
            finding_by_code(&envelope, "INIT_INPUT_UNREADABLE")["code"],
            "INIT_INPUT_UNREADABLE",
            "{relative}"
        );
        assert!(
            !fixture.join(".draftsman/manifest.json").exists(),
            "{relative}"
        );
        assert!(!outside.join(".draftsman").exists(), "{relative}");
    }
    assert_eq!(
        std::fs::read(outside.join("glossary.md")).unwrap(),
        GLOSSARY
    );
    cleanup(&fixture);
    cleanup(&outside);
}

// --- AC 6: candidate validation ------------------------------------------

#[test]
fn init_invalid_candidate_glossary_writes_nothing() {
    for (index, (candidate, code)) in [
        (&b"\xFF\xFE"[..], "INVALID_ENCODING"),
        (
            &b"## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n"[..],
            "ALIAS_COLLIDES_CANONICAL",
        ),
        (&b"## Term\n\n### Definition\n"[..], "MISSING_DEFINITION"),
    ]
    .into_iter()
    .enumerate()
    {
        let fixture = unique_dir(&format!("invalid-candidate-{index}"));
        let (glossary, governance) = stage(&fixture, candidate, GOVERNANCE);
        let (exit, envelope) = run_init(&fixture, &glossary, &governance, &[]);
        assert_eq!(exit, Some(3), "{envelope}");
        assert_eq!(envelope["exit_category"], "validation_failure");
        let finding = finding_by_code(&envelope, code);
        assert_eq!(finding["domain"], "glossary");
        // Locations per the finding-location convention.
        assert!(
            finding["location"]
                .as_str()
                .unwrap()
                .starts_with(".draftsman/glossary.md:"),
            "{}",
            finding["location"]
        );
        // No file was written.
        assert!(!fixture.join(".draftsman").exists());
        cleanup(&fixture);
    }
}

#[test]
fn init_glossary_warnings_and_infos_pass() {
    // The declared-empty packaged skeleton: a zero-entry glossary succeeds
    // and is reported informationally.
    let fixture = unique_dir("empty-glossary");
    let (glossary, governance) = stage(&fixture, b"", GOVERNANCE);
    let (code, envelope) = run_init(&fixture, &glossary, &governance, &[]);
    assert_eq!(code, Some(0), "{envelope}");
    let finding = finding_by_code(&envelope, "EMPTY_GLOSSARY");
    assert_eq!(finding["severity"], "info");
    assert!(fixture.join(MANIFEST_RELATIVE).exists());
    cleanup(&fixture);
}

// --- AC 11: hidden from help; required arguments -------------------------

#[test]
fn init_absent_from_all_help_output() {
    let run_help = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_draftsman"))
            .args(args)
            .output()
            .expect("the binary can be spawned");
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let top_level = run_help(&["--help"]);
    assert!(
        !top_level
            .lines()
            .any(|line| line.trim_start().starts_with("init")),
        "init is not listed in the top-level help"
    );
    for name in ["validate", "generate", "status", "version"] {
        let help = run_help(&[name, "--help"]);
        assert!(
            !help
                .lines()
                .any(|line| line.trim_start().starts_with("init")),
            "init is not listed in the {name} help"
        );
    }
}

#[test]
fn init_missing_argument_is_a_parse_failure_without_an_envelope() {
    let fixture = unique_dir("missing-argument");
    let (glossary, _governance) = stage(&fixture, GLOSSARY, GOVERNANCE);
    let output = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .arg("init")
        .arg("--project-root")
        .arg(&fixture)
        .arg("--glossary-file")
        .arg(&glossary)
        .output()
        .expect("the binary can be spawned");
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stdout).is_empty(),
        "no envelope exists"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("error"), "{stderr}");
    cleanup(&fixture);
}

// --- Pinned edges ---------------------------------------------------------

#[test]
fn init_root_edge_unchanged() {
    // A canonicalisation failure produces the envelope without
    // `project_root`.
    let missing = unique_dir("unresolvable");
    let _ = std::fs::remove_dir_all(&missing);
    let missing_glossary = missing.join("absent-glossary.md");
    let missing_governance = missing.join("absent-governance.md");
    let (code, envelope) = run_init(&missing, &missing_glossary, &missing_governance, &[]);
    assert_eq!(code, Some(2));
    assert!(envelope.get("project_root").is_none());
    assert_eq!(envelope["findings"][0]["code"], "PROJECT_ROOT_UNRESOLVABLE");
    cleanup(&missing);
}

#[test]
fn init_non_regular_paths_fail_operational() {
    // A symlink at `.draftsman/`: nothing is written through the link.
    let fixture = unique_dir("symlink-dir");
    let target = unique_dir("symlink-target-dir");
    std::os::unix::fs::symlink(&target, fixture.join(".draftsman")).unwrap();
    let (glossary, governance) = staged_defaults(&fixture);
    let (code, envelope) = run_init(&fixture, &glossary, &governance, &[]);
    assert_eq!(code, Some(4));
    assert_eq!(envelope["exit_category"], "operational_failure");
    let finding = finding_by_code(&envelope, "NON_REGULAR_CANONICAL_PATH");
    assert_eq!(finding["domain"], "filesystem");
    assert!(
        finding["message"].as_str().unwrap().contains(".draftsman"),
        "{}",
        finding["message"]
    );
    assert!(!target.join("glossary.md").exists());
    cleanup(&fixture);
    cleanup(&target);

    // A symlink at each canonical path.
    for (index, relative) in [GLOSSARY_RELATIVE, GOVERNANCE_RELATIVE, MANIFEST_RELATIVE]
        .iter()
        .enumerate()
    {
        let fixture = unique_dir(&format!("symlink-file-{index}"));
        write_file(&fixture.join("target.md"), b"content");
        std::fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        std::os::unix::fs::symlink(fixture.join("target.md"), fixture.join(relative)).unwrap();
        let (glossary, governance) = staged_defaults(&fixture);
        let (code, envelope) = run_init(&fixture, &glossary, &governance, &[]);
        assert_eq!(code, Some(4), "{envelope}");
        let finding = finding_by_code(&envelope, "NON_REGULAR_CANONICAL_PATH");
        assert!(
            finding["message"].as_str().unwrap().contains(relative),
            "{} must name {relative}",
            finding["message"]
        );
        // The link target was never written through.
        assert_eq!(
            std::fs::read(fixture.join("target.md")).unwrap(),
            b"content"
        );
        cleanup(&fixture);
    }
}

#[test]
fn init_a_non_utf8_root_path_round_trips() {
    // A non-UTF-8 project-root path resolves and the envelope carries the
    // project root.
    let fixture = unique_dir("non-utf8-root");
    let root = fixture.join(std::ffi::OsStr::from_bytes(b"pr\xFFoj"));
    std::fs::create_dir_all(&root).unwrap();
    let (glossary, governance) = staged_defaults(&root);
    let (code, envelope) = run_init(&root, &glossary, &governance, &[]);
    assert_eq!(code, Some(0), "{envelope}");
    assert!(envelope["project_root"].is_string());
    assert!(root.join(MANIFEST_RELATIVE).exists());
    cleanup(&fixture);
}

#[test]
fn init_refusal_envelope_goes_to_stdout() {
    // The refusal case puts one envelope on stdout and nothing on stderr.
    let fixture = unique_dir("refusal-envelope");
    write_file(&fixture.join(GLOSSARY_RELATIVE), b"pre-existing");
    let missing_glossary = fixture.join("absent-glossary.md");
    let missing_governance = fixture.join("absent-governance.md");
    let output = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .arg("init")
        .arg("--project-root")
        .arg(&fixture)
        .arg("--glossary-file")
        .arg(&missing_glossary)
        .arg("--governance-file")
        .arg(&missing_governance)
        .output()
        .expect("the binary can be spawned");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(stderr.is_empty(), "the envelope is the only output");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(stdout.ends_with("}\n"), "{stdout}");
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    let envelope: Value = serde_json::from_str(&stdout).expect("one envelope object");
    assert_eq!(envelope["command"], "init");
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert_eq!(envelope["findings"][0]["code"], "ALREADY_EXISTS");
    cleanup(&fixture);
}
