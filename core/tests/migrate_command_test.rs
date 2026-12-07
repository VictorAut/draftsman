//! End-to-end integration tests for the hidden approved-migration
//! subcommand (§15.3): the refusal matrix reachable with the shipped
//! registry, the positional-input contract, the Appendix B envelope shape,
//! the hidden-subcommand discipline and the never-follow-through-symlink
//! rule. The migration mechanics themselves (the injected test migration,
//! rollback injection, candidate validation) are engine-level unit tests
//! beside the migrate engine: the shipped migration table is empty, so the
//! shipped binary can only refuse.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use draftsman_core::manifest::sha256_hex;
use serde_json::Value;

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A unique directory under the system temporary directory.
fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-migrate-test-{}-{}-{}",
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

const GLOSSARY: &[u8] = b"## Term\n\n### Definition\n\nText.\n";
const GOVERNANCE: &[u8] = b"<!-- draftsman:governance-template v1 -->\n\nGovernance.\n";

const MANIFEST_RELATIVE: &str = ".draftsman/manifest.json";
const GLOSSARY_RELATIVE: &str = ".draftsman/glossary.md";
const GOVERNANCE_RELATIVE: &str = ".draftsman/governance.md";

/// A valid v1 manifest (§12.2), with the schema version available for the
/// version-state fixtures.
fn manifest_value(schema_version: i64, generator_version: i64) -> String {
    serde_json::json!({
        "schema_version": schema_version,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": generator_version,
        "glossary_hash": sha256_hex(GLOSSARY),
        "artefacts": [],
    })
    .to_string()
}

fn valid_manifest(generator_version: i64) -> String {
    manifest_value(1, generator_version)
}

/// Writes a full project fixture: the three canonical files and a valid
/// manifest, unless a custom manifest is given.
fn write_project(root: &Path, manifest: &str) {
    fs::create_dir_all(root.join(".draftsman")).unwrap();
    fs::write(root.join(GLOSSARY_RELATIVE), GLOSSARY).unwrap();
    fs::write(root.join(GOVERNANCE_RELATIVE), GOVERNANCE).unwrap();
    fs::write(root.join(MANIFEST_RELATIVE), manifest).unwrap();
}

/// Runs `draftsman --json migrate` against `root` with the given inputs and
/// extra arguments. Returns the exit code and the parsed JSON envelope.
fn run_migrate(root: &Path, inputs: &[&str], extra: &[&str]) -> (i32, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .arg("--json")
        .arg("migrate")
        .arg("--project-root")
        .arg(root)
        .args(extra)
        .args(inputs)
        .output()
        .expect("the binary can be spawned");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let envelope: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|error| panic!("the envelope is JSON: {error}; stdout: {stdout}"));
    (output.status.code().expect("an exit code"), envelope)
}

/// Runs `draftsman --json migrate` expecting human output on stderr (used
/// where only the exit code matters).
fn run_migrate_code(root: &Path, inputs: &[&str]) -> i32 {
    let output = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .arg("migrate")
        .arg("--project-root")
        .arg(root)
        .args(inputs)
        .output()
        .expect("the binary can be spawned");
    output.status.code().expect("an exit code")
}

/// A byte snapshot of the project tree (relative path, bytes), for the
/// no-touch proof on every refusal.
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, out);
            } else if let Ok(bytes) = fs::read(&path) {
                out.push((path.strip_prefix(base).unwrap().to_path_buf(), bytes));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn assert_no_touch(root: &Path, before: &[(PathBuf, Vec<u8>)]) {
    assert_eq!(
        snapshot(root),
        before,
        "a refusing migration leaves the project tree byte-identical"
    );
}

fn first_finding(envelope: &Value) -> &Value {
    envelope
        .get("findings")
        .and_then(|findings| findings.as_array())
        .and_then(|findings| findings.first())
        .expect("a refusal carries at least one finding")
}

// --- AC 1: the refusal matrix -------------------------------------------

#[test]
fn migrate_refuses_an_up_to_date_manifest() {
    let fixture = unique_dir("up-to-date");
    write_project(&fixture, &valid_manifest(1));
    let before = snapshot(&fixture);
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
    assert_eq!(code, 2, "{envelope}");
    assert_eq!(envelope["exit_category"], "invocation_failure");
    let refusal = first_finding(&envelope);
    assert_eq!(refusal["domain"], "manifest");
    assert_eq!(refusal["severity"], "error");
    assert_eq!(refusal["code"], "MIGRATION_NOT_NEEDED");
    assert!(
        refusal["message"]
            .as_str()
            .unwrap()
            .contains("no migration is needed"),
        "{}",
        refusal["message"]
    );
    assert_no_touch(&fixture, &before);
    cleanup(&fixture);
}

#[test]
fn migrate_refuses_a_newer_schema_manifest_per_its_own_matrix() {
    // §11.5 edge 3's schema-version gate is migrate's own §15.3 refusal
    // row: the same code generate would emit, via migrate's matrix and
    // with migrate's message discipline.
    let fixture = unique_dir("newer-schema");
    write_project(&fixture, &manifest_value(2, 1));
    let before = snapshot(&fixture);
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
    assert_eq!(code, 2, "{envelope}");
    assert_eq!(envelope["exit_category"], "invocation_failure");
    let refusal = first_finding(&envelope);
    assert_eq!(refusal["domain"], "manifest");
    assert_eq!(refusal["severity"], "error");
    assert_eq!(refusal["code"], "SCHEMA_VERSION_NEWER");
    let message = refusal["message"].as_str().unwrap();
    assert!(message.contains("2") && message.contains("1"), "{message}");
    assert!(
        message.contains("no migration exists in that direction"),
        "{message}"
    );
    assert_no_touch(&fixture, &before);
    cleanup(&fixture);
}

#[test]
fn migrate_refuses_a_manifest_older_than_the_predecessor() {
    // Any recorded version below the supported version has no migration
    // path in this core (the shipped migration table is empty): the report
    // directs the user to the §16.5 recovery routing. This is also the
    // proof that the shipped binary performs no migration.
    for recorded in ["0", "-1"] {
        let fixture = unique_dir("older-than-predecessor");
        let manifest = manifest_value(recorded.parse().unwrap(), 1);
        write_project(&fixture, &manifest);
        let before = snapshot(&fixture);
        let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
        assert_eq!(code, 2, "{envelope}");
        assert_eq!(envelope["exit_category"], "invocation_failure");
        let refusal = first_finding(&envelope);
        assert_eq!(refusal["domain"], "manifest");
        assert_eq!(refusal["severity"], "error");
        assert_eq!(refusal["code"], "UNKNOWN_SCHEMA_VERSION");
        let message = refusal["message"].as_str().unwrap();
        assert!(message.contains(recorded), "{message}");
        assert!(message.contains("recovery"), "{message}");
        assert_no_touch(&fixture, &before);
        cleanup(&fixture);
    }
}

#[test]
fn migrate_refuses_a_missing_named_canonical_path() {
    let fixture = unique_dir("missing-input");
    write_project(&fixture, &valid_manifest(1));
    fs::remove_file(fixture.join(GLOSSARY_RELATIVE)).unwrap();
    let before = snapshot(&fixture);
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE], &[]);
    assert_eq!(code, 2, "{envelope}");
    let refusal = first_finding(&envelope);
    assert_eq!(refusal["domain"], "manifest");
    assert_eq!(refusal["severity"], "error");
    assert_eq!(refusal["code"], "MIGRATION_INPUT_MISSING");
    assert!(
        refusal["message"]
            .as_str()
            .unwrap()
            .contains(GLOSSARY_RELATIVE)
    );
    assert_no_touch(&fixture, &before);
    cleanup(&fixture);
}

#[test]
fn migrate_refuses_an_absent_manifest_as_a_missing_named_input() {
    // The manifest is always a named input; its absence is the
    // missing-input refusal, not the no-manifest mapping of §11.5 edge 2.
    let fixture = unique_dir("absent-manifest");
    fs::create_dir_all(fixture.join(".draftsman")).unwrap();
    fs::write(fixture.join(GLOSSARY_RELATIVE), GLOSSARY).unwrap();
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
    assert_eq!(code, 2, "{envelope}");
    let refusal = first_finding(&envelope);
    assert_eq!(refusal["domain"], "manifest");
    assert_eq!(refusal["code"], "MIGRATION_INPUT_MISSING");
    assert!(
        refusal["message"]
            .as_str()
            .unwrap()
            .contains(MANIFEST_RELATIVE)
    );
    cleanup(&fixture);
}

#[test]
fn migrate_rejects_shape_invalid_and_non_object_manifests() {
    // Invalidity is not one of the §15.3 refusal states: it exits as a
    // validation failure like every other invalid manifest.
    for manifest in ["not json", r#"[1, 2]"#] {
        let fixture = unique_dir("non-object-manifest");
        write_project(&fixture, manifest);
        let before = snapshot(&fixture);
        let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
        assert_eq!(code, 3, "{envelope}");
        assert_eq!(envelope["exit_category"], "validation_failure");
        let refusal = first_finding(&envelope);
        assert_eq!(refusal["domain"], "manifest");
        assert_eq!(refusal["severity"], "error");
        assert_eq!(refusal["code"], "INVALID_MANIFEST");
        assert_no_touch(&fixture, &before);
        cleanup(&fixture);
    }
    // A shape-invalid v1 manifest names its violations.
    let fixture = unique_dir("shape-invalid-manifest");
    let manifest = valid_manifest(1).replace("\"state\":true", "\"state\":false");
    write_project(&fixture, &manifest);
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
    assert_eq!(code, 3, "{envelope}");
    let refusal = first_finding(&envelope);
    assert_eq!(refusal["code"], "INVALID_MANIFEST");
    assert!(
        refusal["message"]
            .as_str()
            .unwrap()
            .contains("initialised.state"),
        "{}",
        refusal["message"]
    );
    cleanup(&fixture);
}

#[test]
fn migrate_reports_non_regular_canonical_paths() {
    // A directory at a named input.
    let fixture = unique_dir("non-regular-glossary");
    write_project(&fixture, &valid_manifest(1));
    fs::remove_file(fixture.join(GLOSSARY_RELATIVE)).unwrap();
    fs::create_dir(fixture.join(GLOSSARY_RELATIVE)).unwrap();
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE], &[]);
    assert_eq!(code, 4, "{envelope}");
    assert_eq!(envelope["exit_category"], "operational_failure");
    let refusal = first_finding(&envelope);
    assert_eq!(refusal["domain"], "filesystem");
    assert_eq!(refusal["severity"], "error");
    assert_eq!(refusal["code"], "NON_REGULAR_CANONICAL_PATH");
    assert!(
        refusal["message"]
            .as_str()
            .unwrap()
            .contains(GLOSSARY_RELATIVE)
    );
    cleanup(&fixture);

    // A symlink at the manifest path is refused, never traversed.
    let fixture = unique_dir("non-regular-manifest");
    write_project(&fixture, &valid_manifest(1));
    fs::remove_file(fixture.join(MANIFEST_RELATIVE)).unwrap();
    fs::write(fixture.join("elsewhere.json"), b"{}").unwrap();
    symlink(
        fixture.join("elsewhere.json"),
        fixture.join(MANIFEST_RELATIVE),
    )
    .unwrap();
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
    assert_eq!(code, 4, "{envelope}");
    assert_eq!(
        first_finding(&envelope)["code"],
        "NON_REGULAR_CANONICAL_PATH"
    );
    assert_eq!(fs::read(fixture.join("elsewhere.json")).unwrap(), b"{}");
    cleanup(&fixture);

    // A symlinked `.draftsman/` directory is refused (the manifest write
    // renames inside it): the manifest itself reads fine through the
    // linked directory, so the directory regularity check is what refuses.
    let fixture = unique_dir("non-regular-dir");
    let target = unique_dir("non-regular-dir-target");
    fs::write(target.join("manifest.json"), valid_manifest(1)).unwrap();
    symlink(&target, fixture.join(".draftsman")).unwrap();
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
    assert_eq!(code, 4, "{envelope}");
    let refusal = first_finding(&envelope);
    assert_eq!(refusal["code"], "NON_REGULAR_CANONICAL_PATH");
    assert!(refusal["message"].as_str().unwrap().contains(".draftsman"));
    cleanup(&fixture);
    cleanup(&target);
}

#[test]
fn migrate_reports_an_unreadable_manifest() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = unique_dir("unreadable-manifest");
    write_project(&fixture, &valid_manifest(1));
    let manifest = fixture.join(MANIFEST_RELATIVE);
    fs::set_permissions(&manifest, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&manifest).is_ok() {
        fs::set_permissions(&manifest, fs::Permissions::from_mode(0o644)).unwrap();
        cleanup(&fixture);
        return; // running privileged: the edge cannot be exercised
    }
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
    fs::set_permissions(&manifest, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(code, 4, "{envelope}");
    assert_eq!(envelope["exit_category"], "operational_failure");
    let refusal = first_finding(&envelope);
    assert_eq!(refusal["domain"], "filesystem");
    assert_eq!(refusal["code"], "MANIFEST_UNREADABLE");
    cleanup(&fixture);
}

#[test]
fn migrate_rejects_non_canonical_and_duplicate_inputs() {
    let fixture = unique_dir("input-forms");
    write_project(&fixture, &valid_manifest(1));
    let before = snapshot(&fixture);
    for inputs in [
        vec!["README.md"],
        vec!["../escape"],
        vec![MANIFEST_RELATIVE, MANIFEST_RELATIVE],
        vec![MANIFEST_RELATIVE, GLOSSARY_RELATIVE, GLOSSARY_RELATIVE],
    ] {
        let (code, envelope) = run_migrate(&fixture, &inputs, &[]);
        assert_eq!(code, 2, "{envelope}");
        assert_eq!(envelope["exit_category"], "invocation_failure");
        let refusal = first_finding(&envelope);
        assert_eq!(refusal["domain"], "invocation");
        assert_eq!(refusal["severity"], "error");
        assert_eq!(refusal["code"], "MIGRATION_INPUT_NOT_CANONICAL");
        assert_no_touch(&fixture, &before);
    }
    cleanup(&fixture);
}

// --- AC 3: the migration exemption ---------------------------------------

#[test]
fn migrate_ignores_the_generator_gate() {
    // A manifest at the supported version but recorded by a newer core is
    // generator-gated for the mutating operations; migrate is the
    // resolving operation and refuses per its own matrix instead, with no
    // GENERATOR_VERSION_MISMATCH finding.
    let fixture = unique_dir("generator-gated");
    write_project(&fixture, &valid_manifest(2));
    let before = snapshot(&fixture);
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
    assert_eq!(code, 2, "{envelope}");
    let refusal = first_finding(&envelope);
    assert_eq!(refusal["code"], "MIGRATION_NOT_NEEDED");
    assert!(
        !envelope["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|candidate| candidate["code"] == "GENERATOR_VERSION_MISMATCH"),
        "{envelope}"
    );
    assert_no_touch(&fixture, &before);
    cleanup(&fixture);
}

// --- The envelope contract ----------------------------------------------

#[test]
fn migrate_envelope_matches_the_presence_table() {
    let fixture = unique_dir("envelope-shape");
    write_project(&fixture, &valid_manifest(1));
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE], &[]);
    assert_eq!(code, 2);
    assert_eq!(envelope["schema_version"], 1);
    assert_eq!(envelope["command"], "migrate");
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["project_root"], fixture.to_str().unwrap());
    assert!(envelope["compatibility"].is_object());
    assert_eq!(envelope["compatibility"]["core_contract_version"], 1);
    assert_eq!(envelope["compatibility"]["manifest_schema_version"], 1);
    // B.1 presence table: `artefacts` and `generation` are absent.
    assert!(envelope.get("artefacts").is_none());
    assert!(envelope.get("generation").is_none());
    cleanup(&fixture);
}

#[test]
fn migrate_handshake_and_root_edges() {
    // The prelude is unchanged: an incompatible contract range refuses
    // with the compatibility finding, and an unresolvable root produces an
    // envelope without `project_root`.
    let fixture = unique_dir("handshake");
    write_project(&fixture, &valid_manifest(1));
    let (code, envelope) = run_migrate(
        &fixture,
        &[MANIFEST_RELATIVE],
        &["--contract-range", "2..3"],
    );
    assert_eq!(code, 2, "{envelope}");
    assert_eq!(envelope["exit_category"], "invocation_failure");
    let refusal = first_finding(&envelope);
    assert_eq!(refusal["domain"], "compatibility");
    assert_eq!(refusal["code"], "UNSUPPORTED_CONTRACT_VERSION");
    assert_eq!(envelope["compatibility"]["compatible"], false);
    cleanup(&fixture);

    let missing = unique_dir("unresolvable-root");
    cleanup(&missing);
    let (code, envelope) = run_migrate(&missing, &[MANIFEST_RELATIVE], &[]);
    assert_eq!(code, 2, "{envelope}");
    assert!(envelope.get("project_root").is_none());
    assert_eq!(
        first_finding(&envelope)["code"],
        "PROJECT_ROOT_UNRESOLVABLE"
    );
    cleanup(&missing);
}

#[test]
fn migrate_never_writes_through_a_symlink() {
    // A symlink at a named canonical path is refused and its target is
    // untouched: canonical paths are never followed through symlinks.
    let fixture = unique_dir("symlink-target");
    write_project(&fixture, &valid_manifest(1));
    fs::write(fixture.join("real-glossary.md"), b"real bytes").unwrap();
    fs::remove_file(fixture.join(GLOSSARY_RELATIVE)).unwrap();
    symlink(
        fixture.join("real-glossary.md"),
        fixture.join(GLOSSARY_RELATIVE),
    )
    .unwrap();
    let (code, envelope) = run_migrate(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE], &[]);
    assert_eq!(code, 4, "{envelope}");
    assert_eq!(
        first_finding(&envelope)["code"],
        "NON_REGULAR_CANONICAL_PATH"
    );
    assert_eq!(
        fs::read(fixture.join("real-glossary.md")).unwrap(),
        b"real bytes"
    );
    cleanup(&fixture);
}

// --- AC 4: the hidden-subcommand discipline ------------------------------

#[test]
fn migrate_is_absent_from_top_level_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .arg("--help")
        .output()
        .expect("the binary can be spawned");
    let help = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0));
    for line in help.lines() {
        let name = line.trim_start().split(' ').next().unwrap_or("");
        assert_ne!(name, "migrate", "migrate must not be listed: {help}");
    }
    assert!(!help.contains("canonical-path"), "{help}");
}

#[test]
fn the_human_renderer_still_reports_the_refusal() {
    // The non-JSON invocation reports the finding in human form and exits
    // with the same code.
    let fixture = unique_dir("human-output");
    write_project(&fixture, &valid_manifest(1));
    let code = run_migrate_code(&fixture, &[MANIFEST_RELATIVE]);
    assert_eq!(code, 2);
    cleanup(&fixture);
}
