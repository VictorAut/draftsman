//! End-to-end `verify` command tests (architecture §9.3, §11.5 edges 4/7,
//! §12.5): the built binary is spawned in temp project trees, verifying the
//! refusal ladder, the authoritative-glossary error classifications, the
//! parse gate and the term-multiset comparison, with the Appendix B envelope
//! shape (the presence table assigns `compatibility` and neither `artefacts`
//! nor `generation`).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A unique directory under the system temporary directory.
fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-verify-test-{}-{}-{}",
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

/// Runs `verify` in JSON mode with the given staged-copy argument.
fn run_verify(root: &Path, staged_argument: &str) -> (Option<i32>, Value) {
    let (code, stdout, _) = run(&[
        "--json",
        "verify",
        staged_argument,
        "--project-root",
        root.to_str().unwrap(),
    ]);
    (code, parse_json(&stdout))
}

/// The staged pre-edit copy's fixed fixture path (§12.5 agent namespace).
const STAGED: &str = ".draftsman-staging/agent/pre-edit";

/// The base glossary: one entry with one position of every role.
const BASE: &str = "\
## API Gateway

### Definition

The service that fronts internal HTTP APIs.

### Aliases

- Gateway

### Deprecated

- API Front Door → API Gateway

### Historical

- API Frontdoor
";

/// A second entry for cross-entry tests.
const SECOND: &str = "\
## Service Mesh

### Definition

The mesh that governs service-to-service traffic.

### Aliases

- Mesh
";

/// A project tree with the authoritative glossary and the staged pre-edit
/// copy, plus the manifest (verify itself reads no manifest).
fn fixture(label: &str, authoritative: &str, staged: &str) -> PathBuf {
    let dir = unique_dir(label);
    std::fs::create_dir_all(dir.join(".draftsman")).unwrap();
    std::fs::create_dir_all(dir.join(".draftsman-staging/agent")).unwrap();
    std::fs::write(dir.join(".draftsman/manifest.json"), b"{}\n").unwrap();
    std::fs::write(dir.join(".draftsman/glossary.md"), authoritative).unwrap();
    std::fs::write(dir.join(".draftsman-staging/agent/pre-edit"), staged).unwrap();
    dir
}

fn identical(label: &str) -> PathBuf {
    fixture(label, BASE, BASE)
}

fn codes(envelope: &Value) -> Vec<&str> {
    envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap())
        .collect()
}

// --- AC 1: the multiset comparison ---

#[test]
fn identical_content_passes_with_empty_findings() {
    let dir = identical("identical");
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(envelope["findings"], serde_json::json!([]));
    cleanup(&dir);
}

#[test]
fn canonical_term_edit_detected() {
    // The staged copy renames the entry; its deprecated replacement is
    // renamed with it so the staged document itself stays valid.
    let staged = BASE
        .replace("## API Gateway\n", "## API Endpoint\n")
        .replace("→ API Gateway\n", "→ API Endpoint\n");
    let dir = fixture("canonical-edit", BASE, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    assert_eq!(codes(&envelope), ["IDENTITY_DELTA", "IDENTITY_DELTA"]);
    let messages: Vec<&str> = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["message"].as_str().unwrap())
        .collect();
    assert!(
        messages
            .iter()
            .all(|m| m.contains("API Gateway") || m.contains("API Endpoint"))
    );
    // Delta findings carry the affected entry's authoritative heading line
    // when the entry exists there, else no location.
    cleanup(&dir);
}

#[test]
fn alias_edits_detected_per_position() {
    // Added, removed and changed: each variant is a validation failure
    // naming the alias role.
    let variants = [
        ("- Gateway\n", "- Gateway\n- Gateway Main\n"),
        ("- Gateway\n", ""),
        ("- Gateway\n", "- Gateway Main\n"),
    ];
    for (index, (from, to)) in variants.into_iter().enumerate() {
        let staged = BASE.replace(from, to);
        let dir = fixture(&format!("alias-edit-{index}"), BASE, &staged);
        let (code, envelope) = run_verify(&dir, STAGED);
        assert_eq!(code, Some(3), "variant {index}");
        assert_eq!(envelope["exit_category"], "validation_failure");
        assert_eq!(codes(&envelope), ["IDENTITY_DELTA"]);
        assert!(
            envelope["findings"][0]["message"]
                .as_str()
                .unwrap()
                .contains("alias")
        );
        cleanup(&dir);
    }
}

#[test]
fn deprecated_old_and_replacement_edits_detected() {
    // The old part of the arrow form.
    let staged = BASE.replace(
        "- API Front Door → API Gateway\n",
        "- API Front Gate → API Gateway\n",
    );
    let dir = fixture("deprecated-old", BASE, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert!(
        envelope["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("deprecated term")
    );
    cleanup(&dir);

    // The replacement part, retargeted at another existing canonical term so
    // the staged document itself stays valid.
    let authoritative = format!("{BASE}{SECOND}");
    let staged = format!(
        "{}{}",
        BASE.replace(
            "- API Front Door → API Gateway\n",
            "- API Front Door → Service Mesh\n"
        ),
        SECOND
    );
    let dir = fixture("deprecated-replacement", &authoritative, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert!(
        envelope["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("deprecated replacement")
    );
    cleanup(&dir);

    // A single-form item changed.
    let staged = BASE.replace("- API Front Door → API Gateway\n", "- Legacy Name\n");
    let authoritative = BASE.replace("- API Front Door → API Gateway\n", "- Legacy Renamed\n");
    let dir = fixture("deprecated-single", &authoritative, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert!(
        envelope["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("deprecated term")
    );
    cleanup(&dir);
}

#[test]
fn historical_edit_detected() {
    let staged = BASE.replace("- API Frontdoor\n", "- API Front Door Old\n");
    let dir = fixture("historical-edit", BASE, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(codes(&envelope), ["IDENTITY_DELTA"]);
    assert!(
        envelope["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("historical term")
    );
    cleanup(&dir);
}

#[test]
fn cross_position_move_detected() {
    // The edit moves the alias `Gateway` into the `Deprecated` old part:
    // both role multisets of the entry change (staged = pre-edit).
    let staged = BASE.replace("- Gateway\n", "- Gateway\n- Front Door\n");
    let authoritative = staged
        .replace("- Gateway\n- Front Door\n", "- Front Door\n")
        .replace(
            "- API Front Door → API Gateway\n",
            "- Gateway → API Gateway\n",
        );
    let dir = fixture("cross-position", &authoritative, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(codes(&envelope), ["IDENTITY_DELTA", "IDENTITY_DELTA"]);
    let messages: Vec<&str> = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["message"].as_str().unwrap())
        .collect();
    assert!(messages.iter().any(|m| m.contains("alias")));
    assert!(messages.iter().any(|m| m.contains("deprecated term")));
    cleanup(&dir);
}

#[test]
fn cross_entry_move_detected() {
    // The edit moves the alias `Gateway` from entry 1's `Aliases` list to
    // entry 2's: per-entry keying catches what a global multiset would miss.
    let authoritative = format!(
        "{}{}",
        BASE.replace("- Gateway\n", ""),
        SECOND.replace("- Mesh\n", "- Mesh\n- Gateway\n")
    );
    let staged = BASE;
    let dir = fixture("cross-entry", &authoritative, staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(codes(&envelope), ["IDENTITY_DELTA", "IDENTITY_DELTA"]);
    let messages: Vec<&str> = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["message"].as_str().unwrap())
        .collect();
    assert!(messages.iter().any(|m| m.contains("API Gateway")));
    assert!(messages.iter().any(|m| m.contains("Service Mesh")));
    cleanup(&dir);
}

#[test]
fn duplicate_removal_detected() {
    // The pre-edit copy lists an identical `Historical` item twice and the
    // edit reduces it to once: a count delta (a duplicated alias would be
    // an error-severity parse finding, which the parse gate reports
    // instead). The duplicated Historical item itself is warning-severity,
    // so the comparison still runs.
    let staged = BASE.replace("- API Frontdoor\n", "- API Frontdoor\n- API Frontdoor\n");
    let dir = fixture("duplicate-removal", BASE, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert!(codes(&envelope).contains(&"IDENTITY_DELTA"));
    let finding = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["code"] == "IDENTITY_DELTA")
        .unwrap();
    assert!(
        finding["message"]
            .as_str()
            .unwrap()
            .contains("removed `API Frontdoor` ×1")
    );
    cleanup(&dir);
}

#[test]
fn reordering_within_a_single_list_passes() {
    // Items reordered within the `Aliases` list: the multisets are
    // unchanged, so verify passes (the autonomous list-item formatting
    // permission, §9.3).
    let with_two_aliases = BASE.replace("- Gateway\n", "- Gateway\n- Gateway Main\n");
    let reordered =
        with_two_aliases.replace("- Gateway\n- Gateway Main\n", "- Gateway Main\n- Gateway\n");
    let dir = fixture("reordering", &with_two_aliases, &reordered);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["findings"], serde_json::json!([]));
    cleanup(&dir);
}

#[test]
fn identity_preserving_respelling_passes() {
    // Whitespace-only respellings of the canonical term and an alias are
    // identity-equal (A.4).
    let staged = BASE
        .replace("## API Gateway\n", "## \u{00A0}API  Gateway\t\n")
        .replace("- Gateway\n", "-\t Gateway \n");
    let dir = fixture("respelling", BASE, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["findings"], serde_json::json!([]));
    cleanup(&dir);
}

#[test]
fn case_change_detected() {
    let staged = BASE.replace("- Gateway\n", "- gateway\n");
    let dir = fixture("case-change", BASE, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(codes(&envelope), ["IDENTITY_DELTA"]);
    cleanup(&dir);
}

#[test]
fn entry_addition_and_removal_detected() {
    let with_extra = format!("{BASE}{SECOND}");
    // The edit removed the whole entry.
    let dir = fixture("entry-removed", BASE, &with_extra);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(codes(&envelope), ["IDENTITY_DELTA"]);
    assert!(
        envelope["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("Service Mesh")
    );
    cleanup(&dir);
    // The edit added the whole entry.
    let dir = fixture("entry-added", &with_extra, BASE);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(codes(&envelope), ["IDENTITY_DELTA"]);
    cleanup(&dir);
}

#[test]
fn alias_promoted_to_entry_detected() {
    // The alias `Gateway` is removed from entry 1 and a new entry is created
    // with that canonical term: both effects are deltas.
    let authoritative = format!(
        "{}{}",
        BASE.replace("- Gateway\n", ""),
        "## Gateway\n\n### Definition\n\nThe gateway of the API surface.\n"
    );
    let dir = fixture("alias-promoted", &authoritative, BASE);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(codes(&envelope), ["IDENTITY_DELTA", "IDENTITY_DELTA"]);
    let messages: Vec<&str> = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["message"].as_str().unwrap())
        .collect();
    assert!(messages.iter().any(|m| m.contains("alias")));
    assert!(messages.iter().any(|m| m.contains("canonical term")));
    cleanup(&dir);
}

// --- AC 2: refusals and error classifications ---

#[test]
fn missing_staged_copy_is_an_invocation_refusal() {
    let dir = identical("missing-staged");
    let (code, envelope) = run_verify(&dir, ".draftsman-staging/agent/nope");
    assert_eq!(code, Some(2));
    assert_eq!(envelope["exit_category"], "invocation_failure");
    let finding = &envelope["findings"][0];
    assert_eq!(finding["domain"], "invocation");
    assert_eq!(finding["severity"], "error");
    assert_eq!(finding["code"], "STAGED_COPY_MISSING");
    assert!(envelope["project_root"].is_string());
    cleanup(&dir);
}

#[test]
fn dangling_symlink_staged_copy_is_refused_as_missing() {
    let dir = identical("dangling-staged");
    std::os::unix::fs::symlink(
        dir.join(".draftsman-staging/agent/gone"),
        dir.join(".draftsman-staging/agent/link"),
    )
    .unwrap();
    let (code, envelope) = run_verify(&dir, ".draftsman-staging/agent/link");
    assert_eq!(code, Some(2));
    assert_eq!(envelope["findings"][0]["code"], "STAGED_COPY_MISSING");
    cleanup(&dir);
}

#[test]
fn staged_path_equal_to_canonical_glossary_is_refused() {
    let dir = identical("equal-glossary");
    let (code, envelope) = run_verify(&dir, ".draftsman/glossary.md");
    assert_eq!(code, Some(2));
    assert_eq!(
        envelope["findings"][0]["code"],
        "STAGED_PATH_IS_CANONICAL_GLOSSARY"
    );
    cleanup(&dir);
}

#[test]
fn staged_path_resolving_to_canonical_glossary_is_refused() {
    // A symlink inside staging pointing at the glossary is refused via
    // resolution, whichever way the glossary is spelled.
    let dir = identical("glossary-link");
    std::os::unix::fs::symlink(
        dir.join(".draftsman/glossary.md"),
        dir.join(".draftsman-staging/agent/link"),
    )
    .unwrap();
    let (code, envelope) = run_verify(&dir, ".draftsman-staging/agent/link");
    assert_eq!(code, Some(2));
    assert_eq!(
        envelope["findings"][0]["code"],
        "STAGED_PATH_IS_CANONICAL_GLOSSARY"
    );
    cleanup(&dir);
}

#[test]
fn staged_path_outside_staging_is_refused() {
    let dir = identical("outside-staging");
    // A regular file elsewhere in the project.
    std::fs::write(dir.join("elsewhere.md"), b"content").unwrap();
    let (code, envelope) = run_verify(&dir, "elsewhere.md");
    assert_eq!(code, Some(2));
    assert_eq!(
        envelope["findings"][0]["code"],
        "STAGED_PATH_OUTSIDE_STAGING"
    );
    // A regular file outside the project root.
    let outside = unique_dir("outside-project");
    std::fs::write(outside.join("copy.md"), b"content").unwrap();
    let (code, envelope) = run_verify(&dir, outside.join("copy.md").to_str().unwrap());
    assert_eq!(code, Some(2));
    assert_eq!(
        envelope["findings"][0]["code"],
        "STAGED_PATH_OUTSIDE_STAGING"
    );
    cleanup(&dir);
    cleanup(&outside);
}

#[test]
fn staged_path_relative_resolves_against_project_root() {
    // Positive: the relative path does not exist relative to the working
    // directory, so a pass proves resolution against the project root.
    let dir = identical("relative-staged");
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    // Negative: a relative path whose `..` escape lands outside staging is
    // refused on the resolved form, not by textual inspection.
    std::fs::write(dir.join("elsewhere.md"), b"content").unwrap();
    let (code, envelope) = run_verify(&dir, ".draftsman-staging/../elsewhere.md");
    assert_eq!(code, Some(2));
    assert_eq!(
        envelope["findings"][0]["code"],
        "STAGED_PATH_OUTSIDE_STAGING"
    );
    cleanup(&dir);
}

#[test]
fn staged_path_inside_staging_via_symlink_is_accepted() {
    // A symlink from one staging location to a copy inside staging passes
    // the refusal stage: containment is judged on resolved paths.
    let dir = identical("inside-link");
    std::os::unix::fs::symlink(
        dir.join(".draftsman-staging/agent/pre-edit"),
        dir.join(".draftsman-staging/agent/link"),
    )
    .unwrap();
    let (code, envelope) = run_verify(&dir, ".draftsman-staging/agent/link");
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    cleanup(&dir);
}

#[test]
fn staged_path_is_a_directory_is_refused() {
    let dir = identical("directory-staged");
    std::fs::create_dir_all(dir.join(".draftsman-staging/agent/dir")).unwrap();
    let (code, envelope) = run_verify(&dir, ".draftsman-staging/agent/dir");
    assert_eq!(code, Some(2));
    assert_eq!(envelope["findings"][0]["code"], "STAGED_COPY_NOT_REGULAR");
    cleanup(&dir);
}

#[test]
fn non_regular_canonical_glossary_is_operational_failure() {
    // §11.5 edge 7: a non-regular glossary is a filesystem error exiting
    // `operational_failure`, before any content is read.
    for (index, kind) in ["symlink", "directory"].into_iter().enumerate() {
        let dir = identical(&format!("non-regular-{index}"));
        std::fs::remove_file(dir.join(".draftsman/glossary.md")).unwrap();
        if kind == "symlink" {
            std::os::unix::fs::symlink(
                dir.join("real-glossary.md"),
                dir.join(".draftsman/glossary.md"),
            )
            .unwrap();
            std::fs::write(dir.join("real-glossary.md"), BASE).unwrap();
        } else {
            std::fs::create_dir_all(dir.join(".draftsman/glossary.md")).unwrap();
        }
        let (code, envelope) = run_verify(&dir, STAGED);
        assert_eq!(code, Some(4), "{kind}");
        assert_eq!(envelope["exit_category"], "operational_failure");
        let finding = &envelope["findings"][0];
        assert_eq!(finding["domain"], "filesystem");
        assert_eq!(finding["severity"], "error");
        assert_eq!(finding["code"], "NON_REGULAR_CANONICAL_PATH");
        cleanup(&dir);
    }
}

#[test]
fn missing_authoritative_glossary_is_validation_failure() {
    let dir = identical("missing-glossary");
    std::fs::remove_file(dir.join(".draftsman/glossary.md")).unwrap();
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    let finding = &envelope["findings"][0];
    assert_eq!(finding["domain"], "glossary");
    assert_eq!(finding["severity"], "error");
    assert_eq!(finding["code"], "MISSING_GLOSSARY");
    cleanup(&dir);
}

#[test]
#[cfg(unix)]
fn unreadable_authoritative_glossary_is_validation_failure() {
    // §9.3's verify-specific mapping: an unreadable regular glossary file is
    // a glossary-domain error, not validate's filesystem-domain treatment.
    let dir = identical("unreadable-glossary");
    let glossary = dir.join(".draftsman/glossary.md");
    let outcome = make_unreadable(&glossary);
    if matches!(outcome, UnreadableOutcome::Privileged) {
        return; // the permission edge cannot be exercised when privileged
    }
    let (code, envelope) = run_verify(&dir, STAGED);
    restore_readable(&glossary);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    let finding = &envelope["findings"][0];
    assert_eq!(finding["domain"], "glossary");
    assert_eq!(finding["code"], "AUTHORITATIVE_GLOSSARY_UNREADABLE");
    cleanup(&dir);
}

#[test]
#[cfg(unix)]
fn unresolvable_staged_path_is_operational_failure() {
    // An existing staged path whose canonicalisation is blocked by a parent
    // permission is a filesystem fault, not a refusal.
    let dir = identical("unresolvable-staged");
    let parent = dir.join(".draftsman-staging/agent");
    let probe = parent.join("pre-edit");
    let outcome = make_untraversable(&parent, &probe);
    if matches!(outcome, UnreadableOutcome::Privileged) {
        return; // the permission edge cannot be exercised when privileged
    }
    let (code, envelope) = run_verify(&dir, STAGED);
    restore_readable(&parent);
    assert_eq!(code, Some(4));
    assert_eq!(envelope["exit_category"], "operational_failure");
    let finding = &envelope["findings"][0];
    assert_eq!(finding["domain"], "filesystem");
    assert_eq!(finding["code"], "STAGED_PATH_UNRESOLVABLE");
    cleanup(&dir);
}

#[test]
fn verify_ignores_manifest_absence() {
    // Verify reads no manifest (§9.3): no `NOT_INITIALISED` finding, and the
    // operation runs on the files it is given, initialised or not.
    let dir = unique_dir("no-manifest");
    std::fs::create_dir_all(dir.join(".draftsman")).unwrap();
    std::fs::create_dir_all(dir.join(".draftsman-staging/agent")).unwrap();
    std::fs::write(dir.join(".draftsman/glossary.md"), BASE).unwrap();
    std::fs::write(dir.join(".draftsman-staging/agent/pre-edit"), BASE).unwrap();
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert!(!codes(&envelope).contains(&"NOT_INITIALISED"));
    cleanup(&dir);
}

#[test]
fn handshake_failure_is_invocation_failure() {
    let dir = identical("handshake");
    let (code, stdout, _) = run(&[
        "--json",
        "verify",
        STAGED,
        "--project-root",
        dir.to_str().unwrap(),
        "--contract-range",
        "2..3",
    ]);
    let envelope = parse_json(&stdout);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert_eq!(
        envelope["findings"][0]["code"],
        "UNSUPPORTED_CONTRACT_VERSION"
    );
    assert_eq!(envelope["compatibility"]["compatible"], false);
    cleanup(&dir);
}

#[test]
fn unresolvable_project_root_omits_project_root() {
    let missing = std::env::temp_dir().join("draftsman-verify-missing-root-nowhere");
    cleanup(&missing);
    let (code, envelope) = run_verify(&missing, STAGED);
    assert_eq!(code, Some(2));
    assert_eq!(envelope["exit_category"], "invocation_failure");
    assert!(envelope.get("project_root").is_none());
    assert_eq!(envelope["findings"][0]["code"], "PROJECT_ROOT_UNRESOLVABLE");
}

#[test]
fn verify_envelope_shape() {
    // Success: `command: "verify"`, the canonicalised project root, the
    // compatibility object (compatible without a range), no artefacts or
    // generation (Appendix B.1 presence table).
    let dir = identical("envelope-success");
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(0));
    let canonical = std::fs::canonicalize(&dir).unwrap();
    assert_eq!(envelope["command"], "verify");
    assert_eq!(envelope["project_root"], canonical.to_str().unwrap());
    assert!(envelope["compatibility"].is_object());
    assert_eq!(envelope["compatibility"]["compatible"], true);
    assert!(envelope.get("artefacts").is_none());
    assert!(envelope.get("generation").is_none());
    cleanup(&dir);
    // Failure: the same presence table on an identity delta.
    let staged = BASE.replace("- Gateway\n", "- Gateway Main\n");
    let dir = fixture("envelope-failure", BASE, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["command"], "verify");
    assert_eq!(
        envelope["project_root"],
        std::fs::canonicalize(&dir).unwrap().to_str().unwrap()
    );
    assert!(envelope["compatibility"].is_object());
    assert!(envelope.get("artefacts").is_none());
    assert!(envelope.get("generation").is_none());
    cleanup(&dir);
}

// --- AC 3: parse failure on either input ---

/// A multi-line alias item: the `MULTILINE_TERM_ITEM` error, no term parsed.
const CORRUPTED_ALIAS: &str = "### Aliases\n\n- Gateway\n  continued\n";

#[test]
fn corrupted_authoritative_glossary_is_validation_failure() {
    let authoritative = BASE.replace("### Aliases\n\n- Gateway\n", CORRUPTED_ALIAS);
    let dir = fixture("corrupt-authoritative", &authoritative, BASE);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    assert!(codes(&envelope).contains(&"MULTILINE_TERM_ITEM"));
    let finding = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["code"] == "MULTILINE_TERM_ITEM")
        .unwrap();
    assert_eq!(finding["location"], ".draftsman/glossary.md:9");
    cleanup(&dir);
}

#[test]
fn corrupted_staged_copy_is_validation_failure() {
    let staged = BASE.replace("### Aliases\n\n- Gateway\n", CORRUPTED_ALIAS);
    let dir = fixture("corrupt-staged", BASE, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    assert!(codes(&envelope).contains(&"MULTILINE_TERM_ITEM"));
    let finding = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["code"] == "MULTILINE_TERM_ITEM")
        .unwrap();
    assert_eq!(finding["location"], ".draftsman-staging/agent/pre-edit:9");
    cleanup(&dir);
}

#[test]
fn error_findings_from_both_inputs_are_reported_in_one_run() {
    // The authoritative side carries a multi-line item; the staged side a
    // duplicate alias. All findings from both runs are reported, the
    // authoritative side first (§11.7's report-everything discipline).
    let authoritative = BASE.replace("### Aliases\n\n- Gateway\n", CORRUPTED_ALIAS);
    let staged = BASE.replace("- Gateway\n", "- Gateway\n- Gateway\n");
    let dir = fixture("corrupt-both", &authoritative, &staged);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(3));
    assert_eq!(envelope["exit_category"], "validation_failure");
    let found = codes(&envelope);
    assert!(found.contains(&"MULTILINE_TERM_ITEM"));
    assert!(found.contains(&"DUPLICATE_ALIAS_ENTRY"));
    // Authoritative-side findings come before staged-side findings.
    let locations: Vec<&str> = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["location"].as_str().unwrap())
        .collect();
    assert!(locations[0].starts_with(".draftsman/glossary.md"));
    assert!(
        locations
            .iter()
            .any(|l| l.starts_with(".draftsman-staging/agent/pre-edit"))
    );
    cleanup(&dir);
}

#[test]
fn warnings_on_either_input_do_not_fail_a_matching_comparison() {
    // Warning-severity findings only (absorbed prose on both sides), with
    // identical multisets: a pass, with the warnings reported.
    let warned = BASE.replace("- Gateway\n", "- Gateway.\n");
    let dir = fixture("warnings", &warned, &warned);
    let (code, envelope) = run_verify(&dir, STAGED);
    assert_eq!(code, Some(0));
    assert_eq!(envelope["outcome"], "success");
    assert_eq!(envelope["exit_category"], "success");
    assert_eq!(codes(&envelope), ["ABSORBED_PROSE", "ABSORBED_PROSE"]);
    let locations: Vec<&str> = envelope["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["location"].as_str().unwrap())
        .collect();
    assert!(locations.contains(&".draftsman/glossary.md:9"));
    assert!(locations.contains(&".draftsman-staging/agent/pre-edit:9"));
    cleanup(&dir);
}

// --- AC 4: verify is absent from the rendered top-level help ---

#[test]
fn verify_absent_from_rendered_top_level_help() {
    let (code, stdout, _) = run(&["--help"]);
    assert_eq!(code, Some(0));
    // Command-entry search, not a substring search: the help may mention
    // similar words in prose.
    let listed: Vec<&str> = stdout
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim_start();
            let name = trimmed.split(' ').next()?;
            [
                "validate", "generate", "status", "version", "verify", "init", "migrate",
            ]
            .iter()
            .find(|candidate| name == **candidate)
            .copied()
        })
        .collect();
    assert_eq!(listed, ["validate", "generate", "status", "version"]);
}

// --- permission helpers (the landed validate-command test precedent) ---

#[cfg(unix)]
enum UnreadableOutcome {
    /// The mode is set and the path is unreadable.
    Applied,
    /// The path remained readable: the process is privileged.
    Privileged,
}

/// Sets a file's mode to 000 and reports whether the permission edge can be
/// exercised: a still-readable result means the process is privileged, so
/// the calling test skips its assertions. The mode is restored in the
/// privileged case only; the test restores it after its run.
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

/// Makes a directory untraversable (mode 000), for canonicalisation edges.
/// `probe` is an existing path beneath the directory used to detect a
/// privileged process, which is unaffected by permission bits.
#[cfg(unix)]
fn make_untraversable(directory: &Path, probe: &Path) -> UnreadableOutcome {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::symlink_metadata(probe).is_ok() {
        std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o755)).unwrap();
        UnreadableOutcome::Privileged
    } else {
        UnreadableOutcome::Applied
    }
}

/// Restores a normal readable mode after a permission test.
#[cfg(unix)]
fn restore_readable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        path,
        std::fs::Permissions::from_mode(if path.is_dir() { 0o755 } else { 0o644 }),
    )
    .unwrap();
}
