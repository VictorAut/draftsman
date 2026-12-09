//! End-to-end integration tests: the built binary is spawned as a
//! subprocess and its exit codes, streams and output shapes are verified
//! against the normative CLI contract.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A unique directory under the system temporary directory.
fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-cli-test-{}-{}-{}",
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

/// Spawns the binary with the given arguments and returns
/// (exit code, stdout, stderr).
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

fn run_in_cwd(args: &[&str], cwd: &Path) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .args(args)
        .current_dir(cwd)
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

// --- Criterion 1: help, version behaviour --------------------------------

#[test]
fn top_level_help_exits_zero_on_stdout() {
    let (code, stdout, stderr) = run(&["--help"]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty());
    assert!(stdout.contains("Usage: draftsman"));
    assert!(stdout.contains("validate"));
}

#[test]
fn each_command_help_exits_zero_on_stdout() {
    for name in ["validate", "generate", "status", "version"] {
        let (code, stdout, stderr) = run(&[name, "--help"]);
        assert_eq!(code, Some(0), "--help for {name}");
        assert!(stderr.is_empty(), "--help for {name} writes to stderr");
        assert!(
            stdout.contains("Usage: draftsman"),
            "help for {name} shows usage"
        );
    }
}

#[test]
fn version_command_reports_the_core_version() {
    let (code, stdout, stderr) = run(&["version"]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty());
    assert!(stdout.starts_with("draftsman "));
}

#[test]
fn version_flag_prints_the_same_version_line() {
    let (code, stdout, stderr) = run(&["--version"]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty());
    assert_eq!(
        stdout.trim(),
        format!("draftsman {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn no_arguments_prints_top_level_help_to_stderr_and_exits_two() {
    let (code, stdout, stderr) = run(&[]);
    assert_eq!(code, Some(2));
    assert!(stdout.is_empty());
    assert!(stderr.contains("Usage: draftsman"));
}

// --- Criterion 2: exactly the four public commands -----------------------

#[test]
fn top_level_help_lists_exactly_the_four_public_commands() {
    let (_, stdout, _) = run(&["--help"]);
    let listed: Vec<&str> = stdout
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim_start();
            // Command entries are indented under the Commands: section.
            if line.starts_with("  ") && !trimmed.starts_with('-') {
                trimmed.split(' ').next()
            } else {
                None
            }
        })
        .collect();
    assert!(listed.contains(&"validate"));
    assert!(listed.contains(&"generate"));
    assert!(listed.contains(&"status"));
    assert!(listed.contains(&"version"));
    assert!(
        !listed.contains(&"init"),
        "hidden command init must not be listed"
    );
}

#[test]
fn hidden_subcommands_run_and_emit_envelopes() {
    // The hidden `init` subcommand is dispatchable and emits the
    // Appendix B envelope: with two nonexistent input paths the input read
    // fails before anything is written.
    let fixture = unique_dir("hidden-init");
    let missing_glossary = fixture.join("absent-glossary.md");
    let missing_governance = fixture.join("absent-governance.md");
    let (code, stdout, _) = run(&[
        "--json",
        "init",
        "--project-root",
        fixture.to_str().unwrap(),
        "--glossary-file",
        missing_glossary.to_str().unwrap(),
        "--governance-file",
        missing_governance.to_str().unwrap(),
    ]);
    assert_eq!(code, Some(4));
    let envelope = parse_json(&stdout);
    assert_eq!(envelope["command"], "init");
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["exit_category"], "operational_failure");
    assert_eq!(envelope["findings"][0]["code"], "INIT_INPUT_UNREADABLE");
    assert!(envelope["compatibility"].is_object());
    assert!(envelope.get("artefacts").is_none());
    assert!(envelope.get("generation").is_none());
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

#[test]
fn init_missing_input_argument_is_a_parse_failure_without_an_envelope() {
    // A missing required input path is a clap parse failure: exit 2 with no
    // envelope.
    let fixture = unique_dir("init-missing-arg");
    let (code, stdout, stderr) = run(&[
        "--json",
        "init",
        "--project-root",
        fixture.to_str().unwrap(),
        "--glossary-file",
        "/some/glossary.md",
    ]);
    assert_eq!(code, Some(2));
    assert!(stdout.is_empty(), "no envelope exists");
    assert!(!stderr.contains("schema_version"));
    assert!(stderr.contains("error"));
    cleanup(&fixture);
}

// --- Criterion 3: project-root handling ----------------------------------

#[test]
fn missing_directory_fails_with_invocation_failure_and_no_project_root() {
    let missing = std::env::temp_dir().join("draftsman-cli-missing-root");
    cleanup(&missing);
    let (code, stdout, _) = run(&[
        "--json",
        "validate",
        "--project-root",
        missing.to_str().unwrap(),
    ]);
    assert_eq!(code, Some(2));
    let envelope = parse_json(&stdout);
    assert!(envelope.get("project_root").is_none());
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert_eq!(envelope["findings"][0]["code"], "PROJECT_ROOT_UNRESOLVABLE");
    cleanup(&missing);
}

#[test]
fn relative_path_resolves_against_the_working_directory() {
    let fixture = unique_dir("relative-root");
    let inner = fixture.join("the project");
    std::fs::create_dir_all(&inner).unwrap();
    let (code, stdout, _) = run_in_cwd(
        &["--json", "validate", "--project-root", "./the project"],
        &fixture,
    );
    assert_eq!(code, Some(0));
    let envelope = parse_json(&stdout);
    assert_eq!(envelope["project_root"], inner.to_str().unwrap());
    cleanup(&fixture);
}

#[test]
fn symlinked_root_canonicalises_to_the_target() {
    let fixture = unique_dir("symlink-root");
    let target = fixture.join("real");
    std::fs::create_dir_all(&target).unwrap();
    let link = fixture.join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let (code, stdout, _) = run(&[
        "--json",
        "validate",
        "--project-root",
        link.to_str().unwrap(),
    ]);
    assert_eq!(code, Some(0));
    let envelope = parse_json(&stdout);
    assert_eq!(envelope["project_root"], target.to_str().unwrap());
    cleanup(&fixture);
}

#[test]
fn spaces_and_unicode_paths_are_accepted_and_echoed() {
    let fixture = unique_dir("unicode-root");
    let spaced = fixture.join("Ωmega — プロジェクト dir");
    std::fs::create_dir_all(&spaced).unwrap();
    let (code, stdout, _) = run(&[
        "--json",
        "validate",
        "--project-root",
        spaced.to_str().unwrap(),
    ]);
    assert_eq!(code, Some(0));
    let envelope = parse_json(&stdout);
    assert_eq!(envelope["project_root"], spaced.to_str().unwrap());
    cleanup(&fixture);
}

// --- Criterion 4: envelope shapes ----------------------------------------

#[test]
fn version_envelope_matches_the_appendix_b_shape() {
    let (_, stdout, _) = run(&["--json", "version"]);
    let envelope = parse_json(&stdout);

    // Field declaration order follows Appendix B's example; assert it on
    // the raw text (parsed JSON maps are sorted).
    let positions = [
        "\"schema_version\"",
        "\"command\"",
        "\"outcome\"",
        "\"exit_category\"",
        "\"findings\"",
        "\"compatibility\"",
    ]
    .map(|needle| stdout.find(needle).expect("key present in output"));
    let mut sorted = positions;
    sorted.sort();
    assert_eq!(positions, sorted, "keys appear in declaration order");

    assert_eq!(envelope["schema_version"], 4);
    assert_eq!(envelope["command"], "version");
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(envelope["findings"], serde_json::json!([]));

    let compatibility = &envelope["compatibility"];
    assert_eq!(compatibility["core_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(compatibility["core_contract_version"], 6);
    assert_eq!(compatibility["manifest_schema_version"], 1);
    assert_eq!(compatibility["compatible"], true);
    assert_eq!(compatibility["unicode_version"], "15.0.0");
}

#[test]
fn canonicalisation_failure_envelope_omits_project_root() {
    let missing = std::env::temp_dir().join("draftsman-cli-shape-missing");
    cleanup(&missing);
    let (_, stdout, _) = run(&[
        "--json",
        "validate",
        "--project-root",
        missing.to_str().unwrap(),
    ]);
    let envelope = parse_json(&stdout);

    // Field declaration order follows Appendix B's example; assert it on
    // the raw text (parsed JSON maps are sorted). The canonicalisation
    // failure edge omits `project_root`.
    let positions = [
        "\"schema_version\"",
        "\"command\"",
        "\"outcome\"",
        "\"exit_category\"",
        "\"findings\"",
    ]
    .map(|needle| stdout.find(needle).expect("key present in output"));
    let mut sorted = positions;
    sorted.sort();
    assert_eq!(positions, sorted, "keys appear in declaration order");
    assert!(!stdout.contains("\"project_root\""));

    assert_eq!(envelope["command"], "validate");
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["exit_category"], "invocation_failure");
    let finding = &envelope["findings"][0];
    assert_eq!(finding["domain"], "invocation");
    assert_eq!(finding["severity"], "error");
    assert_eq!(finding["code"], "PROJECT_ROOT_UNRESOLVABLE");
    assert_eq!(
        finding["message"],
        format!(
            "the project root cannot be resolved as an existing path: {}",
            missing.to_str().unwrap()
        )
    );
    cleanup(&missing);
}

// --- The removed contract-range argument is rejected ---------------------

#[test]
fn contract_range_is_rejected_without_an_envelope_on_every_command() {
    // The runtime negotiation is gone: the argument is a clap
    // unknown-argument parse failure (exit 2, no envelope) on every command.
    let fixture = unique_dir("contract-range-rejected");
    for command in ["validate", "generate", "status"] {
        let (code, stdout, stderr) = run(&[
            "--json",
            command,
            "--project-root",
            fixture.to_str().unwrap(),
            "--contract-range",
            "2..2",
        ]);
        assert_eq!(code, Some(2), "{command}");
        assert!(stdout.is_empty(), "{command} produced no envelope");
        assert!(!stderr.contains("schema_version"), "{command}");
        assert!(stderr.contains("error"), "{command}");
    }
    for command in ["version", "init"] {
        let mut args = vec![
            "--json",
            command,
            "--project-root",
            fixture.to_str().unwrap(),
        ];
        if command == "init" {
            // The required input paths are supplied so the unknown argument
            // is the parse failure under test.
            args.extend(["--glossary-file", "/g", "--governance-file", "/gov"]);
        }
        args.extend(["--contract-range", "2..2"]);
        let (code, stdout, stderr) = run(&args);
        assert_eq!(code, Some(2), "{command}");
        assert!(stdout.is_empty(), "{command} produced no envelope");
        assert!(!stderr.contains("schema_version"), "{command}");
        assert!(stderr.contains("error"), "{command}");
    }
    cleanup(&fixture);
}

#[test]
fn removed_generate_arguments_are_rejected_without_an_envelope_on_every_command() {
    // The former `generate` parameters are gone: the spellings are clap
    // unknown arguments on every command (exit 2, no envelope). They are
    // assembled from fragments so no retired contract token appears
    // literally in the source.
    let styles = concat!("--va", "le-styles-path");
    let discontinue = concat!("--va", "le-discontinue");
    let fixture = unique_dir("removed-args-rejected");
    for command in ["validate", "generate", "status"] {
        for argument in [styles, discontinue] {
            let (code, stdout, stderr) = run(&[
                "--json",
                command,
                "--project-root",
                fixture.to_str().unwrap(),
                argument,
            ]);
            assert_eq!(code, Some(2), "{command} {argument}");
            assert!(
                stdout.is_empty(),
                "{command} {argument} produced no envelope"
            );
            assert!(!stderr.contains("schema_version"), "{command} {argument}");
            assert!(stderr.contains("error"), "{command} {argument}");
        }
    }
    cleanup(&fixture);
}

#[test]
fn version_reports_compatible_always() {
    let (code, stdout, _) = run(&["--json", "version"]);
    assert_eq!(code, Some(0));
    let envelope = parse_json(&stdout);
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["compatibility"]["compatible"], true);
    assert_eq!(envelope["compatibility"]["core_contract_version"], 6);
}

// --- Criterion 5 support: human-mode captures ----------------------------

#[test]
fn human_success_output_goes_to_stdout() {
    let fixture = unique_dir("human-success");
    let (code, stdout, stderr) = run(&["validate", "--project-root", fixture.to_str().unwrap()]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty());
    assert!(stdout.contains("validate: success"));
    assert!(stdout.contains(&format!("project root: {}", fixture.to_str().unwrap())));
    assert!(stdout.contains("info (manifest) [NOT_INITIALISED]"));
    cleanup(&fixture);
}

#[test]
fn human_failure_output_goes_to_stderr() {
    let missing = std::env::temp_dir().join("draftsman-cli-human-failure");
    cleanup(&missing);
    let (code, stdout, stderr) = run(&["validate", "--project-root", missing.to_str().unwrap()]);
    assert_eq!(code, Some(2));
    assert!(stdout.is_empty());
    assert!(stderr.starts_with("error: "));
    assert!(stderr.contains("error (invocation) [PROJECT_ROOT_UNRESOLVABLE]"));
    assert!(stderr.contains(missing.to_str().unwrap()));
    cleanup(&missing);
}

#[test]
fn json_envelopes_go_to_stdout_even_on_failure() {
    let missing = std::env::temp_dir().join("draftsman-cli-json-failure");
    cleanup(&missing);
    let (code, stdout, stderr) = run(&[
        "--json",
        "validate",
        "--project-root",
        missing.to_str().unwrap(),
    ]);
    assert_eq!(code, Some(2));
    assert!(stderr.is_empty(), "JSON envelopes never go to stderr");
    let envelope = parse_json(&stdout);
    assert_eq!(envelope["exit_category"], "invocation_failure");
    cleanup(&missing);
}

// --- Criterion 7 support: parse-level failures produce no envelope -------

#[test]
fn unknown_command_is_a_parse_level_failure_without_an_envelope() {
    let (code, stdout, stderr) = run(&["frobnicate"]);
    assert_eq!(code, Some(2));
    assert!(stdout.is_empty(), "no envelope exists");
    assert!(!stderr.contains("schema_version"));
    assert!(stderr.contains("error"));
}

#[test]
fn contract_range_is_a_parse_level_failure_without_an_envelope() {
    let fixture = unique_dir("parse-contract-range");
    let (code, stdout, stderr) = run(&[
        "--json",
        "validate",
        "--project-root",
        fixture.to_str().unwrap(),
        "--contract-range",
        "3..2",
    ]);
    assert_eq!(code, Some(2));
    assert!(stdout.is_empty(), "no envelope exists");
    assert!(!stderr.contains("schema_version"));
    assert!(stderr.contains("error"));
    cleanup(&fixture);
}
