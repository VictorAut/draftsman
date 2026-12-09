//! The `generate` command body (architecture §11.8, §11.5, §16.4): the
//! regular-file checks, the manifest ladder with the precondition gates, the
//! glossary validation, and the manifest generation-record refresh, with the
//! findings assembled into the Appendix B envelope. The run produces no
//! artefacts and writes no file other than the manifest.

use std::path::Path;

use draftsman_core::glossary::{GlossaryFinding, codes, validate_glossary};
use draftsman_core::manifest::{Assessment, ManifestState, MutationGate};

use crate::commands::codes as commands_codes;
use crate::commands::{
    Context, ManifestProbe, Run, failure_envelope, human, non_regular_canonical_path_finding,
    non_regular_manifest_finding, not_initialised_finding, prelude, unreadable_manifest_finding,
};
use crate::envelope::{Envelope, Finding, Generation, domain, severity};
use crate::exit::ExitCategory;
use crate::generate::manifest_write::{build_updated_manifest, write_if_changed};

pub fn run(raw_root: &std::ffi::OsStr) -> Run {
    let context = match prelude("generate", raw_root) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    human(&body(context))
}

/// The three-way lstat classification of one canonical file path (§11.5
/// edge 7: only regular files count).
enum PathState {
    Absent,
    NotRegular,
    /// The lstat itself failed for another I/O reason.
    Error,
    Ok,
}

fn probe_path(path: &Path) -> PathState {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => PathState::Ok,
        Ok(_) => PathState::NotRegular,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => PathState::Absent,
        Err(_) => PathState::Error,
    }
}

fn body(context: Context) -> Envelope {
    let root = context.root.clone();
    let draftsman = root.join(".draftsman");
    let manifest_path = draftsman.join("manifest.json");
    let glossary_path = draftsman.join("glossary.md");

    // The `.draftsman/` directory itself must be a real directory (§11.5
    // edge 7): the manifest write is a rename over a path inside it, so it
    // must never be followed through a symlink. When it is absent the
    // manifest probe reports the not-initialised edge.
    match std::fs::symlink_metadata(&draftsman) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                vec![Finding::new(
                    domain::FILESYSTEM,
                    severity::ERROR,
                    codes::MANIFEST_UNREADABLE,
                    format!(
                        "the `.draftsman` directory cannot be accessed, so the manifest cannot be read: {}",
                        draftsman.display()
                    ),
                )],
            );
        }
        Ok(metadata) if !metadata.is_dir() => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                vec![non_regular_canonical_path_finding(&draftsman)],
            );
        }
        Ok(_) => {}
    }

    // The manifest probe classification, fully consumed (§11.5 edges 2, 6,
    // 7).
    let manifest_bytes = match context.probe {
        ManifestProbe::Absent => {
            let finding = not_initialised_finding();
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                vec![finding],
            );
        }
        ManifestProbe::NotRegular => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                vec![non_regular_manifest_finding(&manifest_path)],
            );
        }
        ManifestProbe::Unreadable => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                vec![unreadable_manifest_finding(&manifest_path)],
            );
        }
        ManifestProbe::Present => match std::fs::read(&manifest_path) {
            Err(_) => {
                return failure_envelope(
                    "generate",
                    Some(root),
                    ExitCategory::OperationalFailure,
                    vec![unreadable_manifest_finding(&manifest_path)],
                );
            }
            Ok(bytes) => bytes,
        },
    };

    // The glossary path must be a regular file when it is present (§11.5
    // edge 7); its absence is the missing-glossary edge (edge 4), decided
    // after the manifest ladder.
    match probe_path(&glossary_path) {
        PathState::NotRegular => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                vec![non_regular_canonical_path_finding(&glossary_path)],
            );
        }
        PathState::Error => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                vec![Finding::new(
                    domain::FILESYSTEM,
                    severity::ERROR,
                    codes::GLOSSARY_UNREADABLE,
                    format!("the glossary cannot be read: {}", glossary_path.display()),
                )],
            );
        }
        PathState::Absent | PathState::Ok => {}
    }

    let assessment = draftsman_core::manifest::assess(&manifest_bytes);
    body_with_assessment(context, &assessment, &manifest_bytes, &manifest_path)
}

/// The manifest-present body, driven by an assessment. The caller supplies
/// the assessment.
fn body_with_assessment(
    context: Context,
    assessment: &Assessment,
    manifest_bytes: &[u8],
    manifest_path: &Path,
) -> Envelope {
    let root = context.root.clone();
    let glossary_path = root.join(".draftsman").join("glossary.md");

    // The manifest ladder (§11.5 edge 3's precondition gates take
    // precedence over the no-manifest mapping; the invalidity states are
    // validation failures, not gates).
    match &assessment.state {
        ManifestState::NewerSchema {
            recorded,
            supported,
        } => {
            return gate_envelope(
                &root,
                commands_codes::SCHEMA_VERSION_NEWER,
                format!(
                    "the manifest's schema version {recorded} is newer than this core's supported version {supported}; generation is refused"
                ),
            );
        }
        ManifestState::Valid { .. } => {
            if assessment.mutation_gate() == Some(MutationGate::GeneratorGated) {
                let recorded = assessment
                    .document()
                    .map(|document| document.generator_version)
                    .unwrap_or_default();
                return gate_envelope(
                    &root,
                    commands_codes::GENERATOR_VERSION_MISMATCH,
                    format!(
                        "the manifest was last generated by core contract version {recorded}, newer than this core's contract version {}; an older core must not regenerate a newer project",
                        draftsman_core::manifest::CORE_CONTRACT_VERSION
                    ),
                );
            }
        }
        ManifestState::NotAnObject => {
            return invalid_manifest_envelope(
                &root,
                "the manifest is present but is not a parseable JSON object".to_string(),
            );
        }
        ManifestState::ShapeInvalid { problems } => {
            let named = problems
                .iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ");
            return invalid_manifest_envelope(&root, format!("the manifest is not valid: {named}"));
        }
        ManifestState::UnknownOlder { recorded } => {
            return invalid_manifest_envelope(
                &root,
                format!(
                    "the manifest's schema version {recorded} is older than the oldest version this core can assess; the project is not initialised for this core and needs recovery"
                ),
            );
        }
        // The probe classified the manifest as present; the ladder handles
        // the absent and I/O states before the assessment.
        ManifestState::Absent | ManifestState::Unreadable => unreachable!("probe handled above"),
    }

    // The glossary (§11.8 step 3, §16.4): the run has written nothing at
    // this point; an invalid glossary stops before any write.
    let glossary_bytes = match std::fs::read(&glossary_path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::ValidationFailure,
                vec![Finding::new(
                    domain::GLOSSARY,
                    severity::ERROR,
                    codes::MISSING_GLOSSARY,
                    format!(
                        "the canonical glossary is missing: {}",
                        glossary_path.display()
                    ),
                )],
            );
        }
        Err(_) => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                vec![Finding::new(
                    domain::FILESYSTEM,
                    severity::ERROR,
                    codes::GLOSSARY_UNREADABLE,
                    format!("the glossary cannot be read: {}", glossary_path.display()),
                )],
            );
        }
        Ok(bytes) => bytes,
    };
    let (glossary, glossary_findings) = validate_glossary(&glossary_bytes);
    let findings: Vec<Finding> = glossary_findings.iter().map(convert_finding).collect();
    if glossary.is_none()
        || findings
            .iter()
            .any(|finding| finding.severity() == severity::ERROR)
    {
        // Invalid glossary: nothing is written (§16.4).
        return failure_envelope(
            "generate",
            Some(root),
            ExitCategory::ValidationFailure,
            findings,
        );
    }

    // The generation-record refresh (§11.8 steps 4–5): clone the original
    // manifest and update only `glossary_hash` and `generator_version`.
    let manifest_value: serde_json::Value =
        serde_json::from_slice(manifest_bytes).expect("a valid manifest parses");
    let updated = build_updated_manifest(
        &manifest_value,
        &draftsman_core::manifest::sha256_hex(&glossary_bytes),
        draftsman_core::manifest::CORE_CONTRACT_VERSION,
    );
    if let Err(error) = write_if_changed(manifest_path, manifest_bytes, &updated) {
        return failure_envelope(
            "generate",
            Some(root),
            ExitCategory::OperationalFailure,
            vec![Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                commands_codes::FILESYSTEM_ERROR,
                format!(
                    "the manifest cannot be written: {}: {error}",
                    manifest_path.display()
                ),
            )],
        );
    }

    // §11.8 step 6: no artefacts; the generation record carries the
    // contract version only.
    Envelope::success(
        "generate",
        Some(root.to_string_lossy().into_owned()),
        findings,
    )
    .with_artefacts(Vec::new())
    .with_generation(Generation::new(
        draftsman_core::manifest::CORE_CONTRACT_VERSION as u64,
    ))
}

/// The precondition-gate envelope (§11.5 edge 3): an `invocation_failure`
/// carrying the error-severity manifest finding; `artefacts` is empty and
/// `generation` carries the generator version only.
fn gate_envelope(root: &Path, code: &str, message: String) -> Envelope {
    failure_envelope(
        "generate",
        Some(root.to_path_buf()),
        ExitCategory::InvocationFailure,
        vec![Finding::new(
            domain::MANIFEST,
            severity::ERROR,
            code,
            message,
        )],
    )
}

/// The invalid-manifest envelope (§11.5's domain mapping: a manifest
/// validation error exits `validation_failure`).
fn invalid_manifest_envelope(root: &Path, message: String) -> Envelope {
    failure_envelope(
        "generate",
        Some(root.to_path_buf()),
        ExitCategory::ValidationFailure,
        vec![Finding::new(
            domain::MANIFEST,
            severity::ERROR,
            codes::INVALID_MANIFEST,
            message,
        )],
    )
}

/// Converts a glossary-engine finding into the Appendix B envelope type
/// (Appendix B.2): all glossary findings are `glossary`-domain and carry
/// the `.draftsman/glossary.md:<line>` location.
fn convert_finding(finding: &GlossaryFinding) -> Finding {
    Finding::new(
        domain::GLOSSARY,
        finding.severity.as_str(),
        finding.code,
        finding.message.clone(),
    )
    .with_location(finding.location_text())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::unique_dir;
    use serde_json::json;
    use std::fs;
    use std::path::PathBuf;

    const GLOSSARY: &str = "## Term\n\n### Definition\n\nText.\n";

    fn fixture(label: &str) -> PathBuf {
        let dir = unique_dir(label);
        fs::create_dir_all(dir.join(".draftsman")).unwrap();
        fs::write(dir.join(".draftsman/glossary.md"), GLOSSARY).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": draftsman_core::manifest::sha256_hex(GLOSSARY.as_bytes()),
            "artefacts": [],
        });
        fs::write(dir.join(".draftsman/manifest.json"), manifest.to_string()).unwrap();
        dir
    }

    fn run_with(root: &std::path::Path) -> Run {
        run(root.as_os_str())
    }

    #[test]
    fn ladder_no_manifest_operational_failure_not_initialised() {
        // §11.5 pinned edge 2: `generate` maps the no-manifest condition to
        // an operational failure carrying the informational finding.
        let fixture = unique_dir("generate-absent");
        let run = run_with(&fixture);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings().len(), 1);
        assert_eq!(run.envelope.findings()[0].code(), "NOT_INITIALISED");
        assert_eq!(run.envelope.findings()[0].severity(), "info");
        assert_eq!(run.envelope.project_root(), fixture.to_str());
        // The aborting failure carries empty artefacts and the generation
        // object with the generator version only.
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["artefacts"], serde_json::json!([]));
        assert_eq!(value["generation"]["generator_version"], 6);
        assert!(value["generation"].get("styles_path").is_none());
        cleanup(&fixture);
    }

    #[test]
    fn ladder_newer_schema_invocation_failure() {
        // §11.5 edge 3: the precondition gates exit `invocation_failure`
        // regardless of the finding's domain.
        let fixture = fixture("generate-newer");
        let manifest = json!({
            "schema_version": 2,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": draftsman_core::manifest::sha256_hex(GLOSSARY.as_bytes()),
            "artefacts": [],
        });
        fs::write(
            fixture.join(".draftsman/manifest.json"),
            manifest.to_string(),
        )
        .unwrap();
        let run = run_with(&fixture);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::InvocationFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "manifest");
        assert_eq!(finding.severity(), "error");
        assert_eq!(finding.code(), "SCHEMA_VERSION_NEWER");
        assert_eq!(run.exit_code(), 2);
        cleanup(&fixture);
    }

    #[test]
    fn ladder_generator_gated_invocation_failure() {
        let fixture = fixture("generate-gated");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 7,
            "glossary_hash": draftsman_core::manifest::sha256_hex(GLOSSARY.as_bytes()),
            "artefacts": [],
        });
        fs::write(
            fixture.join(".draftsman/manifest.json"),
            manifest.to_string(),
        )
        .unwrap();
        let run = run_with(&fixture);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::InvocationFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.code(), "GENERATOR_VERSION_MISMATCH");
        assert_eq!(finding.severity(), "error");
        cleanup(&fixture);
    }

    #[test]
    fn ladder_invalid_manifest_validation_failure() {
        let fixture = fixture("generate-invalid-manifest");
        fs::write(fixture.join(".draftsman/manifest.json"), b"not json").unwrap();
        let run = run_with(&fixture);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::ValidationFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "manifest");
        assert_eq!(finding.severity(), "error");
        assert_eq!(finding.code(), "INVALID_MANIFEST");
        assert_eq!(run.exit_code(), 3);
        cleanup(&fixture);
    }

    #[test]
    #[cfg(unix)]
    fn ladder_manifest_unreadable_operational_failure() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = fixture("generate-unreadable-manifest");
        let manifest = fixture.join(".draftsman/manifest.json");
        fs::set_permissions(&manifest, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&manifest).is_ok() {
            fs::set_permissions(&manifest, fs::Permissions::from_mode(0o644)).unwrap();
            return; // running privileged: the edge cannot be exercised
        }
        let run = run_with(&fixture);
        fs::set_permissions(&manifest, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings()[0].code(), "MANIFEST_UNREADABLE");
        cleanup(&fixture);
    }

    #[test]
    fn ladder_manifest_non_regular_operational_failure() {
        let fixture = fixture("generate-nonregular-manifest");
        fs::remove_file(fixture.join(".draftsman/manifest.json")).unwrap();
        fs::create_dir(fixture.join(".draftsman/manifest.json")).unwrap();
        let run = run_with(&fixture);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.code(), "NON_REGULAR_CANONICAL_PATH");
        assert!(finding.message().contains("manifest"));
        cleanup(&fixture);
    }

    #[test]
    fn ladder_glossary_non_regular_operational_failure() {
        let fixture = fixture("generate-nonregular-glossary");
        fs::remove_file(fixture.join(".draftsman/glossary.md")).unwrap();
        fs::create_dir(fixture.join(".draftsman/glossary.md")).unwrap();
        let run = run_with(&fixture);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.code(), "NON_REGULAR_CANONICAL_PATH");
        assert!(finding.message().contains("glossary"));
        cleanup(&fixture);
    }

    #[test]
    fn ladder_draftsman_dir_symlink_operational_failure() {
        // The `.draftsman/` directory is in generate's regular-file check
        // set: the manifest write must never go through a symlinked
        // directory.
        let fixture = unique_dir("generate-symlink-dir");
        let target = fixture.join("elsewhere");
        fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&target, fixture.join(".draftsman")).unwrap();
        let run = run_with(&fixture);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.code(), "NON_REGULAR_CANONICAL_PATH");
        assert!(finding.message().contains(".draftsman"));
        cleanup(&fixture);
    }

    #[test]
    fn ladder_missing_glossary_validation_failure() {
        // §11.5 pinned edge 4.
        let fixture = fixture("generate-missing-glossary");
        fs::remove_file(fixture.join(".draftsman/glossary.md")).unwrap();
        let run = run_with(&fixture);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::ValidationFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "glossary");
        assert_eq!(finding.code(), "MISSING_GLOSSARY");
        cleanup(&fixture);
    }

    #[test]
    fn invalid_glossary_stops_before_any_write() {
        // §16.4: an invalid glossary leaves every file untouched.
        let fixture = fixture("generate-invalid-glossary");
        fs::write(
            fixture.join(".draftsman/glossary.md"),
            "## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n",
        )
        .unwrap();
        let artefact = fixture.join("preserved/artefact.txt");
        fs::create_dir_all(fixture.join("preserved")).unwrap();
        fs::write(&artefact, b"existing content").unwrap();
        let before = fs::read(fixture.join(".draftsman/manifest.json")).unwrap();
        let run = run_with(&fixture);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::ValidationFailure
        );
        assert!(
            run.envelope
                .findings()
                .iter()
                .any(|f| f.domain() == "glossary")
        );
        assert_eq!(
            fs::read(fixture.join(".draftsman/manifest.json")).unwrap(),
            before
        );
        assert_eq!(fs::read(&artefact).unwrap(), b"existing content");
        cleanup(&fixture);
    }

    #[test]
    fn success_refreshes_the_generation_record_with_no_artefacts() {
        let fixture = fixture("generate-success");
        // Age the recorded generation record so the refresh is observable.
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": "0000000000000000000000000000000000000000000000000000000000000000",
            "artefacts": [],
        });
        fs::write(
            fixture.join(".draftsman/manifest.json"),
            manifest.to_string(),
        )
        .unwrap();
        let run = run_with(&fixture);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["artefacts"], serde_json::json!([]));
        assert_eq!(value["generation"]["generator_version"], 6);
        assert!(value["generation"].get("styles_path").is_none());
        assert!(run.envelope.findings().is_empty());
        let written: serde_json::Value =
            serde_json::from_slice(&fs::read(fixture.join(".draftsman/manifest.json")).unwrap())
                .unwrap();
        assert_eq!(written["generator_version"], 6);
        assert_eq!(
            written["glossary_hash"],
            draftsman_core::manifest::sha256_hex(GLOSSARY.as_bytes())
        );
        assert_eq!(written["artefacts"], serde_json::json!([]));
        cleanup(&fixture);
    }

    #[test]
    fn unknown_kind_record_is_not_observed_by_generate() {
        // `generate` does not inspect preserved records: they stay in the
        // manifest, no file is touched, and the report carries no entries.
        let fixture = fixture("generate-preserved-record");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": draftsman_core::manifest::sha256_hex(GLOSSARY.as_bytes()),
            "artefacts": [
                {"path": "preserved/artefact.txt", "expected_hash": draftsman_core::manifest::sha256_hex(b"existing content"), "kind": "future-kind", "future_field": 42}
            ],
        });
        fs::write(
            fixture.join(".draftsman/manifest.json"),
            manifest.to_string(),
        )
        .unwrap();
        fs::create_dir_all(fixture.join("preserved")).unwrap();
        fs::write(fixture.join("preserved/artefact.txt"), b"existing content").unwrap();
        let run = run_with(&fixture);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["artefacts"], serde_json::json!([]));
        let written: serde_json::Value =
            serde_json::from_slice(&fs::read(fixture.join(".draftsman/manifest.json")).unwrap())
                .unwrap();
        assert_eq!(written["artefacts"].as_array().unwrap().len(), 1);
        assert_eq!(written["artefacts"][0]["kind"], "future-kind");
        assert_eq!(written["artefacts"][0]["future_field"], 42);
        assert_eq!(
            fs::read(fixture.join("preserved/artefact.txt")).unwrap(),
            b"existing content"
        );
        cleanup(&fixture);
    }

    #[test]
    #[cfg(unix)]
    fn manifest_write_failure_is_operational_failure() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = fixture("generate-write-failure");
        // Age the generation record so a write is attempted.
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": "0000000000000000000000000000000000000000000000000000000000000000",
            "artefacts": [],
        });
        fs::write(
            fixture.join(".draftsman/manifest.json"),
            manifest.to_string(),
        )
        .unwrap();
        let dir = fixture.join(".draftsman");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        // A privileged process ignores the directory mode; skip the edge.
        if fs::write(dir.join("probe"), b"x").is_ok() {
            let _ = fs::remove_file(dir.join("probe"));
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }
        let run = run_with(&fixture);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "filesystem");
        assert_eq!(finding.severity(), "error");
        assert_eq!(finding.code(), "FILESYSTEM_ERROR");
        cleanup(&fixture);
    }

    fn cleanup(path: &std::path::Path) {
        let _ = fs::remove_dir_all(path);
        let _ = fs::remove_file(path);
    }
}
