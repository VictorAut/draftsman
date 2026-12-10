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

/// Asserts the one-format stream discipline: exactly one compact envelope
/// object, terminated by a single newline, with nothing else on the stream.
fn assert_one_envelope_line(stdout: &str) -> Value {
    assert!(
        stdout.ends_with("}\n"),
        "the output ends with one newline: {stdout:?}"
    );
    assert!(
        !stdout.ends_with("\n\n"),
        "there is no blank second line: {stdout:?}"
    );
    assert_eq!(
        stdout.lines().count(),
        1,
        "the envelope is one line of compact JSON: {stdout:?}"
    );
    parse_json(stdout)
}

/// Asserts the envelope's top-level keys are exactly `expected`, in the
/// given declaration order, using the raw serialised text (parsed JSON maps
/// are sorted).
fn assert_envelope_keys(text: &str, expected: &[&str]) {
    let mut positions = Vec::new();
    let mut parsed_keys: Vec<String> = parse_json(text)
        .as_object()
        .expect("an envelope object")
        .keys()
        .cloned()
        .collect();
    parsed_keys.sort();
    let mut expected_sorted: Vec<String> = expected.iter().map(|key| key.to_string()).collect();
    expected_sorted.sort();
    assert_eq!(parsed_keys, expected_sorted, "exact key set: {text}");
    for key in expected {
        let needle = format!("\"{key}\"");
        let position = text
            .find(&needle)
            .unwrap_or_else(|| panic!("key {key} present in {text}"));
        positions.push(position);
    }
    let mut sorted = positions.clone();
    sorted.sort();
    assert_eq!(positions, sorted, "keys in declaration order: {text}");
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
fn version_command_reports_the_version_envelope() {
    let (code, stdout, stderr) = run(&["version"]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty());
    let envelope = assert_one_envelope_line(&stdout);
    assert_eq!(envelope["command"], "version");
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(
        envelope["compatibility"]["core_version"],
        env!("CARGO_PKG_VERSION")
    );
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
        "init",
        "--project-root",
        fixture.to_str().unwrap(),
        "--glossary-file",
        "/some/glossary.md",
    ]);
    assert_eq!(code, Some(2));
    assert!(stdout.is_empty(), "no envelope exists");
    assert!(stderr.contains("error"));
    cleanup(&fixture);
}

// --- Criterion 3: project-root handling ----------------------------------

#[test]
fn missing_directory_fails_with_invocation_failure_and_no_project_root() {
    let missing = std::env::temp_dir().join("draftsman-cli-missing-root");
    cleanup(&missing);
    let (code, stdout, _) = run(&["validate", "--project-root", missing.to_str().unwrap()]);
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
    let (code, stdout, _) = run_in_cwd(&["validate", "--project-root", "./the project"], &fixture);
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
    let (code, stdout, _) = run(&["validate", "--project-root", link.to_str().unwrap()]);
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
    let (code, stdout, _) = run(&["validate", "--project-root", spaced.to_str().unwrap()]);
    assert_eq!(code, Some(0));
    let envelope = parse_json(&stdout);
    assert_eq!(envelope["project_root"], spaced.to_str().unwrap());
    cleanup(&fixture);
}

// --- Criterion 4: envelope shapes ----------------------------------------

#[test]
fn version_envelope_matches_the_appendix_b_shape() {
    let (_, stdout, _) = run(&["version"]);
    let envelope = parse_json(&stdout);

    // Field declaration order follows Appendix B's example; assert it on
    // the raw text (parsed JSON maps are sorted).
    let positions = [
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

    assert_eq!(envelope["command"], "version");
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(envelope["findings"], serde_json::json!([]));

    let compatibility = &envelope["compatibility"];
    assert_eq!(compatibility["core_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(compatibility["compatible"], true);
    assert_eq!(compatibility["unicode_version"], "15.0.0");
    let keys: Vec<&str> = compatibility
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["compatible", "core_version", "unicode_version"]);
}

#[test]
fn canonicalisation_failure_envelope_omits_project_root() {
    let missing = std::env::temp_dir().join("draftsman-cli-shape-missing");
    cleanup(&missing);
    let (_, stdout, _) = run(&["validate", "--project-root", missing.to_str().unwrap()]);
    let envelope = parse_json(&stdout);

    // Field declaration order follows Appendix B's example; assert it on
    // the raw text (parsed JSON maps are sorted). The canonicalisation
    // failure edge omits `project_root`.
    let positions = [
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

#[test]
fn version_reports_compatible_always() {
    let (code, stdout, _) = run(&["version"]);
    assert_eq!(code, Some(0));
    let envelope = parse_json(&stdout);
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["compatibility"]["compatible"], true);
}

// --- Criterion 5 support: one envelope on stdout, success and failure ----

#[test]
fn success_envelope_goes_to_stdout_and_nothing_to_stderr() {
    let fixture = unique_dir("success-stream");
    let (code, stdout, stderr) = run(&["validate", "--project-root", fixture.to_str().unwrap()]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty(), "the envelope is the only output");
    let envelope = assert_one_envelope_line(&stdout);
    assert_eq!(envelope["command"], "validate");
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["project_root"], fixture.to_str().unwrap());
    assert_eq!(envelope["findings"][0]["code"], "NOT_INITIALISED");
    cleanup(&fixture);
}

#[test]
fn failure_envelope_goes_to_stdout_and_nothing_to_stderr() {
    let missing = std::env::temp_dir().join("draftsman-cli-failure-stream");
    cleanup(&missing);
    let (code, stdout, stderr) = run(&["validate", "--project-root", missing.to_str().unwrap()]);
    assert_eq!(code, Some(2));
    assert!(stderr.is_empty(), "envelopes never go to stderr");
    let envelope = assert_one_envelope_line(&stdout);
    assert_eq!(envelope["command"], "validate");
    assert_eq!(envelope["outcome"], "failure");
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert_eq!(envelope["findings"][0]["code"], "PROJECT_ROOT_UNRESOLVABLE");
    cleanup(&missing);
}

/// Asserts one command execution obeys the stream discipline: the expected
/// exit code, one envelope line on stdout, nothing on stderr.
fn assert_stream(code: Option<i32>, stdout: &str, stderr: &str, expected_exit: i32) {
    assert_eq!(
        code,
        Some(expected_exit),
        "stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.is_empty(),
        "the envelope is the only output: {stderr}"
    );
    assert_one_envelope_line(stdout);
}

#[test]
fn every_command_keeps_the_one_envelope_stream_discipline() {
    let fixture = unique_dir("every-command-stream");
    let staging = fixture.join(".draftsman-staging/agent");
    std::fs::create_dir_all(&staging).unwrap();
    let glossary = staging.join("glossary.md");
    let governance = staging.join("governance.md");
    std::fs::write(&glossary, "## Term\n\n### Definition\n\nText.\n").unwrap();
    std::fs::write(
        &governance,
        "<!-- draftsman:governance-template v1 -->\n\nGovernance.\n",
    )
    .unwrap();
    let root = fixture.to_str().unwrap();

    // Success: `init` writes the project; the scoped commands and `version`
    // then read it.
    let (code, stdout, stderr) = run(&[
        "init",
        "--project-root",
        root,
        "--glossary-file",
        glossary.to_str().unwrap(),
        "--governance-file",
        governance.to_str().unwrap(),
    ]);
    assert_stream(code, &stdout, &stderr, 0);
    for args in [
        vec!["validate", "--project-root", root],
        vec!["generate", "--project-root", root],
        vec!["status", "--project-root", root],
        vec!["version"],
    ] {
        let (code, stdout, stderr) = run(&args);
        assert_stream(code, &stdout, &stderr, 0);
    }

    // Failure: an unresolvable root yields one envelope for each scoped
    // command, and a second `init` on the initialised project refuses.
    let missing = std::env::temp_dir().join("draftsman-cli-stream-missing-root");
    cleanup(&missing);
    let missing_root = missing.to_str().unwrap();
    for command in ["validate", "generate", "status"] {
        let (code, stdout, stderr) = run(&[command, "--project-root", missing_root]);
        assert_stream(code, &stdout, &stderr, 2);
    }
    let (code, stdout, stderr) = run(&[
        "init",
        "--project-root",
        root,
        "--glossary-file",
        glossary.to_str().unwrap(),
        "--governance-file",
        governance.to_str().unwrap(),
    ]);
    assert_stream(code, &stdout, &stderr, 2);

    cleanup(&missing);
    cleanup(&fixture);
}

// --- Criterion 7 support: parse-level failures produce no envelope -------
#[test]
fn unknown_command_is_a_parse_level_failure_without_an_envelope() {
    let (code, stdout, stderr) = run(&["frobnicate"]);
    assert_eq!(code, Some(2));
    assert!(stdout.is_empty(), "no envelope exists");
    assert!(stderr.contains("error"));
}

#[test]
fn contract_range_is_a_parse_level_failure_without_an_envelope() {
    let fixture = unique_dir("parse-contract-range");
    let (code, stdout, stderr) = run(&[
        "validate",
        "--project-root",
        fixture.to_str().unwrap(),
        "--contract-range",
        "3..2",
    ]);
    assert_eq!(code, Some(2));
    assert!(stdout.is_empty(), "no envelope exists");
    assert!(stderr.contains("error"));
    cleanup(&fixture);
}

// --- Criterion 4b: the per-command key sets and declaration order (§2) ---

#[test]
fn every_command_emits_exactly_its_presence_table_keys_in_order() {
    let fixture = unique_dir("presence-table");
    let staging = fixture.join(".draftsman-staging/agent");
    std::fs::create_dir_all(&staging).unwrap();
    let glossary = staging.join("glossary.md");
    let governance = staging.join("governance.md");
    std::fs::write(&glossary, "## Term\n\n### Definition\n\nText.\n").unwrap();
    std::fs::write(
        &governance,
        "<!-- draftsman:governance-template v1 -->\n\nGovernance.\n",
    )
    .unwrap();

    let root = fixture.to_str().unwrap();
    let (code, stdout, _) = run(&[
        "init",
        "--project-root",
        root,
        "--glossary-file",
        glossary.to_str().unwrap(),
        "--governance-file",
        governance.to_str().unwrap(),
    ]);
    assert_eq!(code, Some(0), "{stdout}");
    assert_envelope_keys(
        &stdout,
        &[
            "command",
            "project_root",
            "outcome",
            "exit_category",
            "findings",
            "compatibility",
        ],
    );

    let (code, stdout, _) = run(&["status", "--project-root", root]);
    assert_eq!(code, Some(0), "{stdout}");
    assert_envelope_keys(
        &stdout,
        &[
            "command",
            "project_root",
            "outcome",
            "exit_category",
            "findings",
            "compatibility",
        ],
    );

    let (code, stdout, _) = run(&["validate", "--project-root", root]);
    assert_eq!(code, Some(0), "{stdout}");
    assert_envelope_keys(
        &stdout,
        &[
            "command",
            "project_root",
            "outcome",
            "exit_category",
            "findings",
        ],
    );

    let (code, stdout, _) = run(&["generate", "--project-root", root]);
    assert_eq!(code, Some(0), "{stdout}");
    assert_envelope_keys(
        &stdout,
        &[
            "command",
            "project_root",
            "outcome",
            "exit_category",
            "findings",
        ],
    );

    let (code, stdout, _) = run(&["version"]);
    assert_eq!(code, Some(0), "{stdout}");
    assert_envelope_keys(
        &stdout,
        &[
            "command",
            "outcome",
            "exit_category",
            "findings",
            "compatibility",
        ],
    );

    cleanup(&fixture);
}
