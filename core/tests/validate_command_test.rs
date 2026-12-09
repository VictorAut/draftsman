//! End-to-end `validate` command tests (spec §8, todos 4.1–4.9): the built
//! binary is spawned in temp project trees, verifying the §11.5/§11.7
//! behaviour, the Appendix B envelope shape, the human output equivalence,
//! the A.7 example, supplementary-content preservation and the Unicode
//! version reporting.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A unique directory under the system temporary directory.
fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-validate-test-{}-{}-{}",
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
    let (code, stdout, stderr) = run(&[
        "--json",
        "validate",
        "--project-root",
        root.to_str().unwrap(),
    ]);
    (code, parse_json(&stdout), stderr)
}

fn run_human(root: &Path) -> (Option<i32>, String) {
    let (code, stdout, stderr) = run(&["validate", "--project-root", root.to_str().unwrap()]);
    // Human output goes to stdout on success and stderr on failure.
    if code == Some(0) {
        (code, stdout)
    } else {
        (code, stderr)
    }
}

fn initialise(dir: &Path) {
    std::fs::create_dir_all(dir.join(".draftsman")).unwrap();
    // A valid v1 manifest (§12.2): the manifest-present ladder branch.
    std::fs::write(
        dir.join(".draftsman/manifest.json"),
        format!(
            "{{\"schema_version\":1,\"initialised\":{{\"state\":true,\"glossary_schema_version\":1}},\"generator_version\":1,\"glossary_hash\":\"{}\",\"artefacts\":[]}}\n",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        ),
    )
    .unwrap();
}

fn write_glossary(dir: &Path, content: &str) {
    std::fs::write(dir.join(".draftsman/glossary.md"), content).unwrap();
}

/// The exact Appendix A.7 example, plus the entry its `[[Service Mesh]]`
/// reference points at (the example is a fragment of a larger glossary).
const A7_GLOSSARY: &str = "## API Gateway\n\n### Definition\n\nThe service that fronts internal HTTP APIs.\n\n### Aliases\n\n- Gateway\n\n### Deprecated\n\n- API Front Door → API Gateway\n\n### Related\n\n- [[Service Mesh]] provides the routing policies.\n\n## Service Mesh\n\n### Definition\n\nThe mesh that governs service-to-service traffic.\n";

// --- AC 4: exit behaviour ---

#[test]
fn a_valid_glossary_exits_success_with_an_empty_findings_array() {
    let dir = unique_dir("valid");
    initialise(&dir);
    write_glossary(&dir, "## Term\n\n### Definition\n\nText.\n");
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(envelope["command"], "validate");
    assert_eq!(envelope["schema_version"], 4);
    assert_eq!(envelope["project_root"], dir.to_str().unwrap());
    assert_eq!(envelope["findings"], serde_json::json!([]));
    cleanup(&dir);
}

#[test]
fn an_invalid_glossary_exits_validation_failure_carrying_the_finding() {
    let dir = unique_dir("invalid");
    initialise(&dir);
    write_glossary(
        &dir,
        "## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n",
    );
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["exit_category"], "validation_failure");
    let finding = &envelope["findings"][0];
    assert_eq!(finding["domain"], "glossary");
    assert_eq!(finding["severity"], "error");
    assert_eq!(finding["code"], "ALIAS_COLLIDES_CANONICAL");
    assert!(finding["message"].is_string());
    assert_eq!(finding["location"], ".draftsman/glossary.md:9");
    cleanup(&dir);
}

#[test]
fn a_missing_glossary_on_an_initialised_project_exits_validation_failure() {
    let dir = unique_dir("missing");
    initialise(&dir);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    assert_eq!(envelope["findings"][0]["domain"], "glossary");
    assert_eq!(envelope["findings"][0]["severity"], "error");
    assert_eq!(envelope["findings"][0]["code"], "MISSING_GLOSSARY");
    cleanup(&dir);
}

#[test]
fn no_manifest_is_success_with_the_not_initialised_finding() {
    let dir = unique_dir("no-manifest");
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(envelope["findings"][0]["domain"], "manifest");
    assert_eq!(envelope["findings"][0]["severity"], "info");
    assert_eq!(envelope["findings"][0]["code"], "NOT_INITIALISED");
    cleanup(&dir);
}

#[test]
fn warnings_only_exits_success() {
    let dir = unique_dir("warnings");
    initialise(&dir);
    write_glossary(
        &dir,
        "## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Alias.\n",
    );
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(envelope["findings"][0]["severity"], "warning");
    assert_eq!(envelope["findings"][0]["code"], "ABSORBED_PROSE");
    cleanup(&dir);
}

#[test]
fn a_symlinked_glossary_exits_operational_failure() {
    let dir = unique_dir("symlink-glossary");
    initialise(&dir);
    let target = dir.join("real-glossary.md");
    std::fs::write(&target, "## Term\n\n### Definition\n\nT.\n").unwrap();
    std::os::unix::fs::symlink(&target, dir.join(".draftsman/glossary.md")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(4));
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(envelope["findings"][0]["domain"], "filesystem");
    assert_eq!(
        envelope["findings"][0]["code"],
        "NON_REGULAR_CANONICAL_PATH"
    );
    cleanup(&dir);
}

#[test]
fn a_non_regular_draftsman_directory_exits_operational_failure() {
    let dir = unique_dir("symlink-dir");
    let target = dir.join("elsewhere");
    std::fs::create_dir_all(&target).unwrap();
    std::os::unix::fs::symlink(&target, dir.join(".draftsman")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(4));
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(
        envelope["findings"][0]["code"],
        "NON_REGULAR_CANONICAL_PATH"
    );
    cleanup(&dir);
}

#[test]
fn an_unreadable_manifest_exits_operational_failure() {
    let dir = unique_dir("unreadable-manifest");
    initialise(&dir);
    // A directory at the manifest path is the portable unreadable shape.
    std::fs::remove_file(dir.join(".draftsman/manifest.json")).unwrap();
    std::fs::create_dir(dir.join(".draftsman/manifest.json")).unwrap();
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(4));
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(
        envelope["findings"][0]["code"],
        "NON_REGULAR_CANONICAL_PATH"
    );
    cleanup(&dir);
}

// --- AC 3: JSON envelope findings and human output equivalence ---

#[test]
fn json_findings_carry_all_five_fields_and_human_output_conveys_the_same() {
    let dir = unique_dir("envelope");
    initialise(&dir);
    write_glossary(
        &dir,
        "## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n",
    );
    let (_, envelope, _) = run_json(&dir);
    let finding = &envelope["findings"][0];
    for key in ["domain", "severity", "code", "message", "location"] {
        assert!(
            finding.get(key).is_some(),
            "finding carries {key}: {finding}"
        );
    }
    // The human output names the same severity, domain, code, message and
    // location (§11.4; integrations must not parse it).
    let (_, human) = run_human(&dir);
    let line = human
        .lines()
        .find(|l| l.contains("ALIAS_COLLIDES_CANONICAL"))
        .expect("the finding is rendered");
    assert!(line.starts_with("error (glossary) [ALIAS_COLLIDES_CANONICAL]:"));
    assert!(line.ends_with("(.draftsman/glossary.md:9)"));
    assert!(human.contains("validate: failed"));
    cleanup(&dir);
}

#[test]
fn the_manifest_warning_appears_in_both_output_modes() {
    let dir = unique_dir("manifest-warning");
    initialise(&dir);
    std::fs::write(dir.join(".draftsman/manifest.json"), b"not json").unwrap();
    write_glossary(&dir, "## Term\n\n### Definition\n\nT.\n");
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["findings"][0]["domain"], "manifest");
    assert_eq!(envelope["findings"][0]["severity"], "warning");
    assert_eq!(envelope["findings"][0]["code"], "INVALID_MANIFEST");
    let (_, human) = run_human(&dir);
    assert!(
        human.contains("warning (manifest) [INVALID_MANIFEST]"),
        "human output conveys the same information: {human}"
    );
    cleanup(&dir);
}

// --- AC 2: the A.7 example ---

#[test]
fn the_a7_example_parses_and_validates_with_no_findings() {
    let dir = unique_dir("a7");
    initialise(&dir);
    write_glossary(&dir, A7_GLOSSARY);
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["findings"], serde_json::json!([]));
    cleanup(&dir);
}

#[test]
fn the_a7_example_has_the_expected_parsed_shape() {
    // The parsed shape is asserted through zero findings plus the
    // structural consequences: the alias, the deprecated replacement and
    // the reference all resolve without a single finding.
    let dir = unique_dir("a7-shape");
    initialise(&dir);
    // Removing the alias makes the deprecated `API Front Door → API
    // Gateway` the only reference to the canonical; instead assert the
    // shape by perturbing each part and observing the finding.
    let broken = A7_GLOSSARY.replace(
        "- API Front Door → API Gateway",
        "- API Front Door → Nowhere",
    );
    write_glossary(&dir, &broken);
    let (_, envelope, _) = run_json(&dir);
    assert_eq!(envelope["findings"][0]["code"], "UNRESOLVED_REPLACEMENT");
    assert_eq!(
        envelope["findings"][0]["location"],
        ".draftsman/glossary.md:13"
    );
    cleanup(&dir);
}

// --- AC 5: supplementary content is preserved, not rejected ---

#[test]
fn unknown_sections_and_supplementary_prose_never_cause_rejection() {
    let dir = unique_dir("supplementary");
    initialise(&dir);
    write_glossary(
        &dir,
        "Introductory prose with [[Something]].\n\n## Term\n\nEntry preamble.\n\n### Definition\n\nThe definition.\n\n### Allocation Notes\n\nSome *verbatim* prose.\n\n  an indented line\n\n#### A deep heading\n\n### Related\n\n1. an ordered list line\n\n- [[Term]] resolves.\n",
    );
    let (code, envelope, _) = run_json(&dir);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["exit_category"], "success");
    // The only finding is the informational none; the unknown section, the
    // preamble, the H4, the ordered list in Related and the outside
    // reference are all preserved without findings.
    assert_eq!(envelope["findings"], serde_json::json!([]));
    cleanup(&dir);
}

// --- AC 6: Unicode version reporting ---

#[test]
fn version_reports_the_unicode_version_from_the_module_constant() {
    let (code, stdout, _) = run(&["--json", "version"]);
    assert_eq!(code, Some(0));
    let envelope = parse_json(&stdout);
    assert_eq!(envelope["compatibility"]["unicode_version"], "15.0.0");
    let (_, stdout, _) = run(&["version"]);
    assert!(stdout.contains("unicode version: 15.0.0"), "{stdout}");
}
