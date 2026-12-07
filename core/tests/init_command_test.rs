//! End-to-end integration tests for the hidden internal initialisation
//! subcommand (§8.4, §6.6): the transport framing over piped stdin, the
//! refusal ladder and override behaviour, the marker and retention rules,
//! the size cap and malformed frames, the manifest content and the
//! non-regular-path edges. The engine-level cases (failure injection,
//! rollback, the advisory trailing read) are unit tests beside their
//! modules.

use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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

/// What the child's standard input carries.
enum Stdin {
    /// No stdin at all: a child that reads stdin would see end-of-stream
    /// immediately, so a refusal outcome proves the refusal checks
    /// precede frame parsing.
    Null,
    /// The payload is written and the pipe is closed.
    Payload(Vec<u8>),
}

/// Runs `draftsman --json init` against `root` with the given stdin.
fn run_init(root: &Path, extra_args: &[&str], stdin: Stdin) -> (Option<i32>, Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .arg("--json")
        .arg("init")
        .arg("--project-root")
        .arg(root)
        .args(extra_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary can be spawned");
    match stdin {
        Stdin::Null => {
            drop(child.stdin.take());
        }
        Stdin::Payload(payload) => {
            let mut pipe = child.stdin.take().expect("stdin is piped");
            let written = pipe.write_all(&payload);
            drop(pipe);
            // A child that exits without reading stdin — a refusal path —
            // closes the pipe first; the resulting BrokenPipe is the
            // expected race, not a test failure.
            if let Err(error) = written {
                assert_eq!(
                    error.kind(),
                    std::io::ErrorKind::BrokenPipe,
                    "the stdin payload is written: {error}"
                );
            }
        }
    }
    let output = child.wait_with_output().expect("the child finishes");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let envelope: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|error| panic!("the envelope is JSON: {error}: {stdout}"));
    (output.status.code(), envelope)
}

const GLOSSARY: &[u8] = b"## Term\n\n### Definition\n\nText.\n";
const GOVERNANCE: &[u8] = b"<!-- draftsman:governance-template v1 -->\n\nGovernance.\n";

fn framed(bytes: &[u8]) -> Vec<u8> {
    let mut framed = format!("{}\n", bytes.len()).into_bytes();
    framed.extend_from_slice(bytes);
    framed
}

fn happy_payload() -> Vec<u8> {
    let mut payload = framed(GLOSSARY);
    payload.extend_from_slice(&framed(GOVERNANCE));
    payload
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, bytes).unwrap();
}

const GLOSSARY_RELATIVE: &str = ".draftsman/glossary.md";
const GOVERNANCE_RELATIVE: &str = ".draftsman/governance.md";
const MANIFEST_RELATIVE: &str = ".draftsman/manifest.json";

const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// A valid v1 manifest (§12.2) that claims initialisation.
fn valid_manifest_json() -> String {
    serde_json::json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 1,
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

// --- AC 1: transport framing, happy path ---------------------------------

#[test]
fn init_happy_path_writes_canonical_files_and_manifest() {
    let fixture = unique_dir("happy");
    let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(happy_payload()));
    assert_eq!(code, Some(0));
    assert_eq!(envelope["command"], "init");
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(envelope["findings"], serde_json::json!([]));
    // Presence table: compatibility present, artefacts and generation absent.
    assert!(envelope["compatibility"].is_object());
    assert!(envelope.get("artefacts").is_none());
    assert!(envelope.get("generation").is_none());
    // The written files are exactly the stream payloads.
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
    let (_, envelope) = run_init(&fixture, &[], Stdin::Payload(happy_payload()));
    assert_eq!(envelope["outcome"], "success");
    let manifest = std::fs::read_to_string(fixture.join(MANIFEST_RELATIVE)).unwrap();
    // Exactly the five normative fields (§12.2), no `vale` section,
    // pretty JSON with one trailing LF, deterministic bytes.
    let expected = serde_json::json!({
        "schema_version": 1,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 1,
        "glossary_hash": sha256_hex(GLOSSARY),
        "artefacts": []
    });
    let expected_text = serde_json::to_string_pretty(&expected).unwrap() + "\n";
    assert_eq!(manifest, expected_text);
    let value: Value = serde_json::from_str(&manifest).unwrap();
    assert!(value.as_object().unwrap().len() == 5, "{value}");
    assert!(value.get("vale").is_none());
    cleanup(&fixture);
}

#[test]
fn init_stream_order_glossary_first_governance_second() {
    // Swapped payloads fail the marker check: the fixed order is enforced.
    let fixture = unique_dir("swapped");
    let mut payload = framed(GOVERNANCE);
    payload.extend_from_slice(&framed(GLOSSARY));
    let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(payload));
    assert_eq!(code, Some(3));
    assert_eq!(
        finding_by_code(&envelope, "GOVERNANCE_MARKER_MISSING")["domain"],
        "invocation"
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

#[test]
fn init_conforming_close_after_second_stream_passes() {
    // Standard input closed exactly after the second stream: the expected
    // conforming-adapter behaviour.
    let fixture = unique_dir("conforming-close");
    let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(happy_payload()));
    assert_eq!(code, Some(0), "{envelope}");
    cleanup(&fixture);
}

#[test]
fn an_empty_draftsman_directory_alone_does_not_refuse() {
    let fixture = unique_dir("empty-dir");
    std::fs::create_dir_all(fixture.join(".draftsman")).unwrap();
    let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(happy_payload()));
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
    // Stdin is null: a child that read stdin would report a transport
    // defect instead of the refusal.
    let (code, envelope) = run_init(&fixture, &[], Stdin::Null);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["exit_category"], "invocation_failure");
    let finding = finding_by_code(&envelope, "ALREADY_INITIALISED");
    assert_eq!(finding["domain"], "invocation");
    assert_eq!(finding["severity"], "error");
    assert!(!fixture.join(GLOSSARY_RELATIVE).exists());
    cleanup(&fixture);
}

#[test]
fn init_refuses_newer_schema_manifest_as_initialised() {
    let fixture = unique_dir("refusal-newer");
    let manifest = serde_json::json!({
        "schema_version": 2,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 1,
        "glossary_hash": HASH_A,
        "artefacts": []
    })
    .to_string();
    write_file(&fixture.join(MANIFEST_RELATIVE), manifest.as_bytes());
    let (code, envelope) = run_init(&fixture, &[], Stdin::Null);
    assert_eq!(code, Some(2));
    let finding = finding_by_code(&envelope, "ALREADY_INITIALISED");
    assert!(
        finding["message"].as_str().unwrap().contains("2"),
        "the message names the recorded schema version: {finding}"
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
        let (code, envelope) = run_init(&fixture, &[], Stdin::Null);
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
fn init_override_overwrites_preexisting_files() {
    let fixture = unique_dir("override");
    write_file(&fixture.join(GLOSSARY_RELATIVE), b"old glossary");
    write_file(&fixture.join(GOVERNANCE_RELATIVE), b"old governance");
    write_file(&fixture.join(MANIFEST_RELATIVE), b"not json");
    let (code, envelope) = run_init(&fixture, &["--override"], Stdin::Payload(happy_payload()));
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
    // The staging entries of the successful run are cleaned.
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
    let (code, envelope) = run_init(&fixture, &["--override"], Stdin::Payload(happy_payload()));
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
    let (code, envelope) = run_init(&fixture, &["--retain-governance"], Stdin::Null);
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
    let (code, envelope) = run_init(
        &fixture,
        &["--override", "--retain-governance"],
        Stdin::Payload(happy_payload()),
    );
    assert_eq!(code, Some(2));
    assert_eq!(
        finding_by_code(&envelope, "RETENTION_WITHOUT_EXISTING_GOVERNANCE")["domain"],
        "invocation"
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

// --- AC 3: stream-2 marker check and the retention exception --------------

#[test]
fn init_stream2_wrong_marker_fails_before_any_write() {
    for (index, stream2) in [
        b"<!-- draftsman:governance-templatX".as_slice(),
        b"  <!-- draftsman:governance-template v1 -->",
        b"".as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let fixture = unique_dir(&format!("wrong-marker-{index}"));
        let mut payload = framed(GLOSSARY);
        payload.extend_from_slice(&framed(stream2));
        let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(payload));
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
fn init_retention_accepts_markerless_nonempty_stream2() {
    let fixture = unique_dir("retention-happy");
    write_file(&fixture.join(GOVERNANCE_RELATIVE), b"prior governance");
    let mut payload = framed(GLOSSARY);
    payload.extend_from_slice(&framed(b"the user-approved retained content"));
    let (code, envelope) = run_init(
        &fixture,
        &["--override", "--retain-governance"],
        Stdin::Payload(payload),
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
fn init_retention_rejects_empty_stream2() {
    let fixture = unique_dir("retention-empty");
    write_file(&fixture.join(GOVERNANCE_RELATIVE), b"prior governance");
    let mut payload = framed(GLOSSARY);
    payload.extend_from_slice(b"0\n");
    let (code, envelope) = run_init(
        &fixture,
        &["--override", "--retain-governance"],
        Stdin::Payload(payload),
    );
    assert_eq!(code, Some(3));
    assert_eq!(
        finding_by_code(&envelope, "EMPTY_GOVERNANCE_STREAM")["domain"],
        "invocation"
    );
    // Nothing was written.
    assert!(!fixture.join(GLOSSARY_RELATIVE).exists());
    assert!(!fixture.join(MANIFEST_RELATIVE).exists());
    cleanup(&fixture);
}

// --- AC 4: size cap and malformed frames ----------------------------------

#[test]
fn init_declared_count_over_cap_names_the_stream() {
    // Over the cap on stream 1: the finding names the candidate glossary.
    let fixture = unique_dir("over-cap-1");
    let mut payload = b"16777217\n".to_vec();
    payload.extend_from_slice(&framed(GOVERNANCE));
    let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(payload));
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    let finding = finding_by_code(&envelope, "TRANSPORT_SIZE_EXCEEDED");
    assert_eq!(finding["domain"], "invocation");
    assert!(
        finding["message"]
            .as_str()
            .unwrap()
            .contains("the candidate glossary"),
        "{}",
        finding["message"]
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);

    // Over the cap on stream 2: the finding names the governance content.
    let fixture = unique_dir("over-cap-2");
    let mut payload = framed(GLOSSARY);
    payload.extend_from_slice(b"16777217\n");
    let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(payload));
    assert_eq!(code, Some(3));
    let finding = finding_by_code(&envelope, "TRANSPORT_SIZE_EXCEEDED");
    assert!(
        finding["message"]
            .as_str()
            .unwrap()
            .contains("the governance content"),
        "{}",
        finding["message"]
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

#[test]
fn init_premature_end_of_stream_fails() {
    // End-of-stream on the count line of stream 1.
    let cases: Vec<(Vec<u8>, &str)> = vec![
        (Vec::new(), "the candidate glossary"),
        (framed(GLOSSARY), "the governance content"),
        (b"100\n".to_vec(), "the candidate glossary"),
        (
            [framed(GLOSSARY), b"100\nshort".to_vec()].concat(),
            "the governance content",
        ),
    ];
    for (index, (payload, stream)) in cases.into_iter().enumerate() {
        let fixture = unique_dir(&format!("premature-{index}"));
        let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(payload));
        assert_eq!(code, Some(3), "{envelope}");
        let finding = finding_by_code(&envelope, "MALFORMED_FRAME");
        assert_eq!(finding["domain"], "invocation");
        assert!(
            finding["message"].as_str().unwrap().contains(stream),
            "{} must name {stream}",
            finding["message"]
        );
        assert!(!fixture.join(".draftsman").exists());
        cleanup(&fixture);
    }
}

#[test]
fn init_non_digit_count_line_fails() {
    for (index, count_line) in [
        "abc\n".as_bytes(),
        b"-5\n".as_slice(),
        b"+5\n".as_slice(),
        b"1 2\n".as_slice(),
        b"12\r\n".as_slice(),
        b"\n".as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let fixture = unique_dir(&format!("count-line-{index}"));
        let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(count_line.to_vec()));
        assert_eq!(code, Some(3), "{envelope}");
        assert_eq!(
            finding_by_code(&envelope, "MALFORMED_FRAME")["domain"],
            "invocation"
        );
        assert!(!fixture.join(".draftsman").exists());
        cleanup(&fixture);
    }
}

#[test]
fn init_trailing_data_after_second_stream_fails() {
    let fixture = unique_dir("trailing");
    let mut payload = happy_payload();
    payload.extend_from_slice(b"trailing");
    let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(payload));
    assert_eq!(code, Some(3));
    assert_eq!(
        finding_by_code(&envelope, "MALFORMED_FRAME")["domain"],
        "invocation"
    );
    assert!(
        finding_by_code(&envelope, "MALFORMED_FRAME")["message"]
            .as_str()
            .unwrap()
            .contains("after the second stream"),
        "{}",
        finding_by_code(&envelope, "MALFORMED_FRAME")["message"]
    );
    assert!(!fixture.join(".draftsman").exists());
    cleanup(&fixture);
}

#[test]
fn init_refusals_precede_frame_parsing() {
    // With a refusal condition present, the child reports the refusal
    // against a null stdin: no frame parsing ever started.
    let fixture = unique_dir("refusal-first");
    write_file(&fixture.join(GLOSSARY_RELATIVE), b"pre-existing");
    let (code, envelope) = run_init(&fixture, &[], Stdin::Null);
    assert_eq!(code, Some(2));
    assert_eq!(
        finding_by_code(&envelope, "ALREADY_EXISTS")["domain"],
        "invocation"
    );
    assert!(envelope["findings"].as_array().unwrap().len() == 1);
    cleanup(&fixture);
}

// --- AC 6: candidate validation -------------------------------------------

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
        let mut payload = framed(candidate);
        payload.extend_from_slice(&framed(GOVERNANCE));
        let (exit, envelope) = run_init(&fixture, &[], Stdin::Payload(payload));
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
    let mut payload = framed(b"");
    payload.extend_from_slice(&framed(GOVERNANCE));
    let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(payload));
    assert_eq!(code, Some(0), "{envelope}");
    let finding = finding_by_code(&envelope, "EMPTY_GLOSSARY");
    assert_eq!(finding["severity"], "info");
    assert!(fixture.join(MANIFEST_RELATIVE).exists());
    cleanup(&fixture);
}

// --- AC 7: hidden from help ------------------------------------------------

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

// --- Pinned edges ----------------------------------------------------------

#[test]
fn init_handshake_and_root_edges_unchanged() {
    // An incompatible range exits 2 with a compatibility finding.
    let fixture = unique_dir("handshake");
    let (code, envelope) = run_init(
        &fixture,
        &["--contract-range", "2..3"],
        Stdin::Payload(happy_payload()),
    );
    assert_eq!(code, Some(2));
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert_eq!(
        envelope["findings"][0]["code"],
        "UNSUPPORTED_CONTRACT_VERSION"
    );
    assert_eq!(envelope["findings"][0]["domain"], "compatibility");
    cleanup(&fixture);

    // A canonicalisation failure produces the envelope without
    // `project_root`.
    let missing = unique_dir("unresolvable");
    let _ = std::fs::remove_dir_all(&missing);
    let (code, envelope) = run_init(&missing, &[], Stdin::Null);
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
    let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(happy_payload()));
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
        let (code, envelope) = run_init(&fixture, &[], Stdin::Payload(happy_payload()));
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
    let (code, envelope) = run_init(&root, &[], Stdin::Payload(happy_payload()));
    assert_eq!(code, Some(0), "{envelope}");
    assert!(envelope["project_root"].is_string());
    assert!(root.join(MANIFEST_RELATIVE).exists());
    cleanup(&fixture);
}

#[test]
fn init_human_mode_reports_the_findings() {
    // Human output renders the findings (the refusal case).
    let fixture = unique_dir("human-refusal");
    write_file(&fixture.join(GLOSSARY_RELATIVE), b"pre-existing");
    let mut child = Command::new(env!("CARGO_BIN_EXE_draftsman"))
        .arg("init")
        .arg("--project-root")
        .arg(&fixture)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary can be spawned");
    drop(child.stdin.take());
    let output = child.wait_with_output().expect("the child finishes");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(stderr.contains("ALREADY_EXISTS"), "{stderr}");
    assert!(String::from_utf8_lossy(&output.stdout).is_empty());
    cleanup(&fixture);
}
