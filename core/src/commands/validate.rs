//! The `validate` command body (architecture §11.5, §11.7): the
//! regular-file checks, the manifest-presence ladder and the glossary
//! engine, with findings converted into the Appendix B envelope.
//!
//! Read-only: nothing is written. All practical independent findings are
//! reported in one run.

use std::path::Path;

use draftsman_core::glossary::{GlossaryFinding, codes, validate_glossary};

use crate::commands::codes as commands_codes;
use crate::commands::{
    Context, ManifestProbe, Run, failure_envelope, human, non_regular_canonical_path_finding,
    non_regular_manifest_finding, not_initialised_finding, prelude, unreadable_manifest_finding,
};
use crate::envelope::{Envelope, Finding, domain, severity};
use crate::exit::ExitCategory;
use crate::handshake::ContractRange;

pub fn run(raw_root: &std::ffi::OsStr, range: Option<ContractRange>) -> Run {
    let context = match prelude("validate", raw_root, range) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    human(&body(context))
}

/// The three-way lstat classification of one canonical file path (§11.5
/// edge 7: only regular files count; a directory at a canonical file path
/// is non-regular).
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
    let root_text = context.root.to_string_lossy().into_owned();
    let draftsman = context.root.join(".draftsman");
    let manifest = draftsman.join("manifest.json");

    // First, the `.draftsman/` directory itself must be a regular
    // directory (§11.5 edge 7); when it is absent the project is not
    // initialised and validate stops there, informationally (§11.5 edge 2).
    match std::fs::symlink_metadata(&draftsman) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Envelope::success("validate", Some(root_text), vec![not_initialised_finding()]);
        }
        Err(_) => {
            // A directory-level lstat failure: the `.draftsman/` directory
            // check itself failed, so nothing beneath it can be read. The
            // nearest stable code is the unreadable-manifest classification
            // (§11.5 edge 6); the message names the directory check.
            return failure_envelope(
                "validate",
                Some(context.root),
                ExitCategory::OperationalFailure,
                true,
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
                "validate",
                Some(context.root),
                ExitCategory::OperationalFailure,
                true,
                vec![non_regular_canonical_path_finding(&draftsman)],
            );
        }
        Ok(_) => {}
    }

    match context.probe {
        ManifestProbe::Absent => {
            // The directory exists but no manifest: not initialised.
            Envelope::success("validate", Some(root_text), vec![not_initialised_finding()])
        }
        ManifestProbe::NotRegular => failure_envelope(
            "validate",
            Some(context.root),
            ExitCategory::OperationalFailure,
            true,
            vec![non_regular_manifest_finding(&manifest)],
        ),
        ManifestProbe::Unreadable => failure_envelope(
            "validate",
            Some(context.root),
            ExitCategory::OperationalFailure,
            true,
            vec![unreadable_manifest_finding(&manifest)],
        ),
        ManifestProbe::Present => {
            // The manifest bytes are assessed (§12.2's parse-and-schema
            // property: no filesystem access in validity) and the findings
            // emitted per §11.7; the glossary ladder then runs with the
            // initialisation claim the assessment yields.
            let bytes = match std::fs::read(&manifest) {
                Err(_) => {
                    return failure_envelope(
                        "validate",
                        Some(context.root),
                        ExitCategory::OperationalFailure,
                        true,
                        vec![unreadable_manifest_finding(&manifest)],
                    );
                }
                Ok(bytes) => bytes,
            };
            let assessment = draftsman_core::manifest::assess(&bytes);
            body_with_assessment(context, &assessment)
        }
    }
}

/// The manifest-present body, driven by an assessment. This is the seam
/// the version-gate mappings are tested through: the caller supplies the
/// assessment, so states the shipped registry cannot produce
/// (migration-gated) are reachable in tests.
fn body_with_assessment(
    context: Context,
    assessment: &draftsman_core::manifest::Assessment,
) -> Envelope {
    let draftsman = context.root.join(".draftsman");
    let glossary = draftsman.join("glossary.md");
    let mut findings = Vec::new();

    // The manifest-assessment findings (§11.7): manifest problems are
    // warnings, the version-gated states informational — validate never
    // fails on them. Returns whether the project counts as initialised.
    let initialised = match &assessment.state {
        draftsman_core::manifest::ManifestState::NotAnObject => {
            findings.push(Finding::new(
                domain::MANIFEST,
                severity::WARNING,
                codes::INVALID_MANIFEST,
                "the manifest is present but is not a parseable JSON object",
            ));
            false
        }
        draftsman_core::manifest::ManifestState::ShapeInvalid { problems } => {
            let named = problems
                .iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ");
            findings.push(Finding::new(
                domain::MANIFEST,
                severity::WARNING,
                codes::INVALID_MANIFEST,
                format!("the manifest is not valid: {named}"),
            ));
            false
        }
        draftsman_core::manifest::ManifestState::UnknownOlder { recorded } => {
            findings.push(Finding::new(
                domain::MANIFEST,
                severity::WARNING,
                commands_codes::UNKNOWN_SCHEMA_VERSION,
                format!(
                    "the manifest's schema version {recorded} is older than the oldest version this core can assess; the project is not initialised for this core and needs recovery"
                ),
            ));
            false
        }
        draftsman_core::manifest::ManifestState::MigrationGated {
            recorded,
            supported,
        } => {
            findings.push(Finding::new(
                domain::MANIFEST,
                severity::INFO,
                commands_codes::MIGRATION_GATED,
                format!(
                    "the manifest's schema version {recorded} is older than this core's supported version {supported}; mutations are gated behind the approved migration"
                ),
            ));
            true
        }
        state @ draftsman_core::manifest::ManifestState::NewerSchema { .. } => {
            let draftsman_core::manifest::ManifestState::NewerSchema {
                recorded,
                supported,
            } = state
            else {
                unreachable!("matched above");
            };
            findings.push(Finding::new(
                domain::MANIFEST,
                severity::INFO,
                commands_codes::SCHEMA_VERSION_NEWER,
                format!(
                    "the manifest's schema version {recorded} is newer than this core's supported version {supported}"
                ),
            ));
            let initialised = assessment.is_initialised();
            if !initialised {
                findings.push(Finding::new(
                    domain::MANIFEST,
                    severity::WARNING,
                    codes::INVALID_MANIFEST,
                    "the newer-schema manifest does not have the shape of an initialised project",
                ));
            }
            initialised
        }
        draftsman_core::manifest::ManifestState::Valid { .. } => true,
        // The probe classified the manifest as present; the ladder handles
        // the absent and I/O states before the assessment.
        draftsman_core::manifest::ManifestState::Absent
        | draftsman_core::manifest::ManifestState::Unreadable => false,
    };

    // Then the glossary. The missing-glossary condition (§11.5 edge 4) is
    // "the manifest assesses as initialised": a shape-invalid,
    // not-an-object or unknown-older manifest is not an initialised
    // project, so its manifest finding is the sole carrier.
    match probe_path(&glossary) {
        PathState::Absent => {
            if initialised {
                findings.push(Finding::new(
                    domain::GLOSSARY,
                    severity::ERROR,
                    codes::MISSING_GLOSSARY,
                    format!("the canonical glossary is missing: {}", glossary.display()),
                ));
            }
        }
        PathState::NotRegular => {
            findings.push(non_regular_canonical_path_finding(&glossary));
        }
        PathState::Error => {
            findings.push(Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::GLOSSARY_UNREADABLE,
                format!("the glossary cannot be read: {}", glossary.display()),
            ));
        }
        PathState::Ok => match std::fs::read(&glossary) {
            Err(_) => findings.push(Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::GLOSSARY_UNREADABLE,
                format!("the glossary cannot be read: {}", glossary.display()),
            )),
            Ok(bytes) => {
                let (_, engine_findings) = validate_glossary(&bytes);
                findings.extend(engine_findings.iter().map(convert_finding));
            }
        },
    }

    // Finally, the exit category (§11.5's fixed precedence).
    envelope_for("validate", Some(context.root), findings)
}

/// Converts a glossary-engine finding into the Appendix B envelope type
/// (Appendix B.2): all glossary findings are `glossary`-domain and carry the
/// `.draftsman/glossary.md:<line>` location.
fn convert_finding(finding: &GlossaryFinding) -> Finding {
    Finding::new(
        domain::GLOSSARY,
        finding.severity.as_str(),
        finding.code,
        finding.message.clone(),
    )
    .with_location(finding.location_text())
}

/// Assembles the envelope with the exit category from the findings (§11.5's
/// domain mapping with the fixed precedence): filesystem/internal errors
/// dominate, then glossary errors;
/// warnings and infos never affect the category.
fn envelope_for(
    command: &'static str,
    root: Option<std::path::PathBuf>,
    findings: Vec<Finding>,
) -> Envelope {
    let operational = findings.iter().any(|f| {
        f.severity() == severity::ERROR
            && (f.domain() == domain::FILESYSTEM || f.domain() == domain::INTERNAL)
    });
    let validation = findings
        .iter()
        .any(|f| f.severity() == severity::ERROR && f.domain() == domain::GLOSSARY);
    let category = if operational {
        ExitCategory::OperationalFailure
    } else if validation {
        ExitCategory::ValidationFailure
    } else {
        ExitCategory::Success
    };
    if category == ExitCategory::Success {
        Envelope::success(
            command,
            root.map(|p| p.to_string_lossy().into_owned()),
            findings,
        )
    } else {
        failure_envelope(command, root, category, true, findings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::unique_dir;
    use std::fs;
    use std::path::Path;

    const GLOSSARY_HASH: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn fixture(label: &str) -> std::path::PathBuf {
        let dir = unique_dir(label);
        fs::create_dir_all(dir.join(".draftsman")).unwrap();
        // A valid v1 manifest: the ladder's manifest-present branch.
        fs::write(
            dir.join(".draftsman/manifest.json"),
            valid_manifest_json().as_bytes(),
        )
        .unwrap();
        dir
    }

    /// A valid v1 manifest (§12.2): the fixture the manifest-present
    /// branch starts from.
    fn valid_manifest_json() -> String {
        serde_json::json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": GLOSSARY_HASH,
            "artefacts": []
        })
        .to_string()
    }

    fn write_glossary(dir: &std::path::Path, content: &str) {
        fs::write(dir.join(".draftsman/glossary.md"), content).unwrap();
    }

    /// Sets a file's mode to 000 and reports whether the permission edge
    /// can be exercised: a still-readable result means the process is
    /// privileged (e.g. running as root), so the calling test skips its
    /// assertions. The mode is restored in the privileged case only; the
    /// test restores it after its run (fixture cleanup does not depend on
    /// file readability).
    #[cfg(unix)]
    enum UnreadableOutcome {
        /// The mode is set and the file is unreadable.
        Applied,
        /// The file remained readable: the process is privileged.
        Privileged,
    }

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

    /// Restores a normal readable mode after a permission test.
    #[cfg(unix)]
    fn restore_readable(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    #[test]
    fn no_manifest_is_success_with_the_informational_finding() {
        let fixture = unique_dir("validate-absent");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert_eq!(run.envelope.project_root(), fixture.to_str());
        assert_eq!(run.envelope.findings().len(), 1);
        assert_eq!(run.envelope.findings()[0].code(), "NOT_INITIALISED");
        assert_eq!(run.envelope.findings()[0].severity(), "info");
    }

    #[test]
    fn a_manifest_absent_inside_an_existing_directory_is_still_not_initialised() {
        let fixture = unique_dir("validate-dir-no-manifest");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.findings()[0].code(), "NOT_INITIALISED");
    }

    #[test]
    fn non_regular_manifest_fails_operationally() {
        let fixture = unique_dir("validate-nonregular");
        fs::create_dir_all(fixture.join(".draftsman/manifest.json")).unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings()[0].domain(), "filesystem");
        assert_eq!(
            run.envelope.findings()[0].code(),
            "NON_REGULAR_CANONICAL_PATH"
        );
    }

    #[test]
    fn a_non_regular_draftsman_directory_fails_operationally() {
        // A symlink at `.draftsman/` is not a regular directory (§11.5
        // edge 7), even before any manifest is considered.
        let fixture = unique_dir("validate-nonregular-dir");
        let target = fixture.join("elsewhere");
        fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&target, fixture.join(".draftsman")).unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(
            run.envelope.findings()[0].code(),
            "NON_REGULAR_CANONICAL_PATH"
        );
        assert!(
            run.envelope.findings()[0].message().contains(".draftsman"),
            "the message names the path"
        );
    }

    #[test]
    fn a_valid_glossary_with_a_manifest_is_a_success() {
        let fixture = fixture("validate-valid");
        write_glossary(&fixture, "## Term\n\n### Definition\n\nText.\n");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert!(run.envelope.findings().is_empty());
    }

    #[test]
    fn an_invalid_glossary_is_a_validation_failure_with_a_location() {
        let fixture = fixture("validate-invalid");
        write_glossary(
            &fixture,
            "## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n",
        );
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::ValidationFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "glossary");
        assert_eq!(finding.severity(), "error");
        assert_eq!(finding.code(), "ALIAS_COLLIDES_CANONICAL");
        assert_eq!(finding.location(), Some(".draftsman/glossary.md:9"));
    }

    #[test]
    fn warnings_only_is_a_success() {
        let fixture = fixture("validate-warning");
        write_glossary(
            &fixture,
            "## Term\n\n### Definition\n\nText.\n\n### Aliases\n\n- Alias.\n",
        );
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert_eq!(run.envelope.findings()[0].severity(), "warning");
    }

    #[test]
    fn a_missing_glossary_with_a_manifest_is_a_validation_failure() {
        let fixture = fixture("validate-missing-glossary");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::ValidationFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "glossary");
        assert_eq!(finding.code(), "MISSING_GLOSSARY");
    }

    #[test]
    fn a_missing_glossary_without_a_manifest_is_the_not_initialised_case() {
        let fixture = unique_dir("validate-missing-no-manifest");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.findings().len(), 1);
        assert_eq!(run.envelope.findings()[0].code(), "NOT_INITIALISED");
    }

    #[test]
    #[cfg(unix)]
    fn an_unreadable_manifest_fails_operationally_with_the_manifest_unreadable_finding() {
        // §11.5 edge 6: a manifest that exists as a regular file but cannot
        // be read for I/O reasons is a filesystem error exiting
        // `operational_failure`.
        let fixture = fixture("validate-unreadable-manifest");
        let manifest = fixture.join(".draftsman/manifest.json");
        write_glossary(&fixture, "## Term\n\n### Definition\n\nT.\n");
        if matches!(make_unreadable(&manifest), UnreadableOutcome::Privileged) {
            // Running privileged: the permission edge cannot be exercised.
            return;
        }
        let run = run(fixture.as_os_str(), None);
        restore_readable(&manifest);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "filesystem");
        assert_eq!(finding.severity(), "error");
        assert_eq!(finding.code(), "MANIFEST_UNREADABLE");
        assert!(
            finding.message().contains("manifest.json"),
            "the message names the manifest path"
        );
    }

    #[test]
    #[cfg(unix)]
    fn an_unreadable_glossary_fails_operationally_with_the_glossary_unreadable_finding() {
        // A regular glossary file that cannot be read is a filesystem error
        // (§11.5's operational classification for unreadable inputs).
        let fixture = fixture("validate-unreadable-glossary");
        write_glossary(&fixture, "## Term\n\n### Definition\n\nT.\n");
        let glossary = fixture.join(".draftsman/glossary.md");
        if matches!(make_unreadable(&glossary), UnreadableOutcome::Privileged) {
            // Running privileged: the permission edge cannot be exercised.
            return;
        }
        let run = run(fixture.as_os_str(), None);
        restore_readable(&glossary);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "filesystem");
        assert_eq!(finding.severity(), "error");
        assert_eq!(finding.code(), "GLOSSARY_UNREADABLE");
        assert!(
            finding.message().contains("glossary.md"),
            "the message names the glossary path"
        );
    }

    #[test]
    fn a_directory_at_the_glossary_path_is_a_non_regular_canonical_path() {
        // §11.5 edge 7: a directory at a canonical file path is non-regular,
        // not merely unreadable.
        let fixture = fixture("validate-dir-glossary");
        fs::create_dir_all(fixture.join(".draftsman/glossary.md")).unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "filesystem");
        assert_eq!(finding.code(), "NON_REGULAR_CANONICAL_PATH");
        assert!(
            finding.message().contains("glossary.md"),
            "the message names the glossary path"
        );
    }

    #[test]
    fn a_symlinked_glossary_fails_operationally() {
        let fixture = fixture("validate-symlink-glossary");
        let target = fixture.join("real-glossary.md");
        fs::write(&target, "## Term\n\n### Definition\n\nText.\n").unwrap();
        std::os::unix::fs::symlink(&target, fixture.join(".draftsman/glossary.md")).unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(
            run.envelope.findings()[0].code(),
            "NON_REGULAR_CANONICAL_PATH"
        );
        assert!(
            run.envelope.findings()[0].message().contains("glossary.md"),
            "the message names the glossary path"
        );
    }

    #[test]
    fn an_unparseable_manifest_is_a_warning_and_the_glossary_still_validates() {
        let fixture = fixture("validate-invalid-manifest");
        fs::write(fixture.join(".draftsman/manifest.json"), b"not json").unwrap();
        write_glossary(&fixture, "## Term\n\n### Definition\n\nText.\n");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert_eq!(run.envelope.findings().len(), 1);
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "manifest");
        assert_eq!(finding.severity(), "warning");
        assert_eq!(finding.code(), "INVALID_MANIFEST");
    }

    #[test]
    fn an_unparseable_manifest_does_not_hide_glossary_errors() {
        let fixture = fixture("validate-invalid-manifest-bad-glossary");
        fs::write(fixture.join(".draftsman/manifest.json"), b"not json").unwrap();
        write_glossary(
            &fixture,
            "## Term\n\n### Definition\n\nText.\n\n## Term\n\n### Definition\n\nText.\n",
        );
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::ValidationFailure
        );
        assert_eq!(run.envelope.findings().len(), 2);
        assert_eq!(run.envelope.findings()[0].code(), "INVALID_MANIFEST");
        assert_eq!(run.envelope.findings()[1].code(), "DUPLICATE_CANONICAL");
    }

    #[test]
    fn a_non_json_manifest_value_is_also_invalid() {
        let fixture = fixture("validate-manifest-array");
        fs::write(fixture.join(".draftsman/manifest.json"), b"[]").unwrap();
        write_glossary(&fixture, "## Term\n\n### Definition\n\nText.\n");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.findings()[0].code(), "INVALID_MANIFEST");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
    }

    #[test]
    fn filesystem_errors_dominate_glossary_errors_in_the_exit_category() {
        // §11.5's precedence: an operational failure dominates a validation
        // failure when
        // both kinds of error finding coexist.
        let fixture = fixture("validate-precedence");
        let target = fixture.join("elsewhere.md");
        fs::write(&target, "not a glossary").unwrap();
        std::os::unix::fs::symlink(&target, fixture.join(".draftsman/glossary.md")).unwrap();
        // The manifest is unparseable too, so both finding kinds coexist.
        fs::write(fixture.join(".draftsman/manifest.json"), b"not json").unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings().len(), 2);
    }

    #[test]
    fn the_zero_entry_glossary_is_a_success_with_the_informational_finding() {
        let fixture = fixture("validate-empty");
        write_glossary(&fixture, "");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.findings().len(), 1);
        assert_eq!(run.envelope.findings()[0].code(), "EMPTY_GLOSSARY");
        assert_eq!(run.envelope.findings()[0].severity(), "info");
        assert_eq!(
            run.envelope.findings()[0].location(),
            Some(".draftsman/glossary.md:1")
        );
    }

    #[test]
    fn the_a7_example_validates_with_no_findings() {
        let fixture = fixture("validate-a7");
        write_glossary(
            &fixture,
            "## API Gateway\n\n### Definition\n\nThe service that fronts internal HTTP APIs.\n\n### Aliases\n\n- Gateway\n\n### Deprecated\n\n- API Front Door → API Gateway\n\n### Related\n\n- [[Service Mesh]] provides the routing policies.\n\n## Service Mesh\n\n### Definition\n\nThe mesh that governs service-to-service traffic.\n",
        );
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert!(run.envelope.findings().is_empty());
    }

    #[test]
    fn invalid_encoding_is_a_glossary_error() {
        let fixture = fixture("validate-bad-utf8");
        fs::write(fixture.join(".draftsman/glossary.md"), [0xFF, 0xFE]).unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::ValidationFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.domain(), "glossary");
        assert_eq!(finding.code(), "INVALID_ENCODING");
    }

    // --- Version-gate mappings (§12.2 rules 3–5, §11.7) ---

    /// A stub v0 predecessor validator for the injected registry: the
    /// shipped v1 registry has no migration-gated versions, so the state's
    /// command mapping is exercised through registry injection.
    fn stub_v0_accept(
        _value: &serde_json::Value,
    ) -> Result<(), Vec<draftsman_core::manifest::ManifestProblem>> {
        Ok(())
    }

    static TEST_REGISTRY: draftsman_core::manifest::ValidatorRegistry =
        draftsman_core::manifest::ValidatorRegistry {
            validators: &[(0, stub_v0_accept)],
        };

    /// Drives the manifest-present body directly with an assessment, so
    /// states the shipped registry cannot produce are reachable.
    fn validated_with(
        fixture: &std::path::Path,
        assessment: &draftsman_core::manifest::Assessment,
    ) -> Envelope {
        body_with_assessment(
            Context {
                root: fixture.to_path_buf(),
                probe: ManifestProbe::Present,
            },
            assessment,
        )
    }

    fn write_manifest_content(fixture: &std::path::Path, content: &str) {
        fs::write(fixture.join(".draftsman/manifest.json"), content).unwrap();
    }

    #[test]
    fn validate_ladder_migration_gated_informational() {
        let fixture = fixture("validate-migration-gated");
        write_manifest_content(
            &fixture,
            serde_json::json!({
                "schema_version": 0,
                "initialised": {"state": true, "glossary_schema_version": 1},
                "generator_version": 1,
                "glossary_hash": GLOSSARY_HASH,
                "artefacts": []
            })
            .to_string()
            .as_str(),
        );
        let bytes = fs::read(fixture.join(".draftsman/manifest.json")).unwrap();
        let assessment = draftsman_core::manifest::assess_with_registry(&bytes, &TEST_REGISTRY);
        assert_eq!(
            assessment.state,
            draftsman_core::manifest::ManifestState::MigrationGated {
                recorded: 0,
                supported: 1
            }
        );
        // Informational finding; the glossary proceeds: with no glossary
        // file, the missing-glossary error still applies (the project is
        // initialised).
        let envelope = validated_with(&fixture, &assessment);
        let findings = envelope.findings();
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0].severity(), "info");
        assert_eq!(findings[0].code(), "MIGRATION_GATED");
        assert_eq!(findings[1].code(), "MISSING_GLOSSARY");
        assert_eq!(envelope.exit_category(), ExitCategory::ValidationFailure);
    }

    #[test]
    fn validate_ladder_generator_gated_no_finding_succeeds() {
        // Staleness is not validity: a manifest recorded by a newer core
        // yields no manifest finding and validate succeeds (the mutation
        // refusal is the mutating commands' precondition mapping).
        let fixture = fixture("validate-generator-gated");
        write_manifest_content(
            &fixture,
            serde_json::json!({
                "schema_version": 1,
                "initialised": {"state": true, "glossary_schema_version": 1},
                "generator_version": 2,
                "glossary_hash": GLOSSARY_HASH,
                "artefacts": []
            })
            .to_string()
            .as_str(),
        );
        write_glossary(&fixture, "## Term\n\n### Definition\n\nText.\n");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert!(run.envelope.findings().is_empty());
    }

    #[test]
    fn validate_newer_schema_informational_never_fails() {
        let fixture = fixture("validate-newer");
        write_manifest_content(
            &fixture,
            serde_json::json!({
                "schema_version": 2,
                "initialised": {"state": true, "glossary_schema_version": 1},
                "generator_version": 1,
                "glossary_hash": GLOSSARY_HASH,
                "artefacts": []
            })
            .to_string()
            .as_str(),
        );
        write_glossary(&fixture, "## Term\n\n### Definition\n\nText.\n");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].severity(), "info");
        assert_eq!(findings[0].code(), "SCHEMA_VERSION_NEWER");
    }

    #[test]
    fn validate_unknown_older_schema_warning_never_fails() {
        let fixture = fixture("validate-unknown-older");
        write_manifest_content(
            &fixture,
            serde_json::json!({
                "schema_version": 0,
                "initialised": {"state": true},
                "generator_version": 1,
                "glossary_hash": GLOSSARY_HASH,
                "artefacts": []
            })
            .to_string()
            .as_str(),
        );
        write_glossary(&fixture, "## Term\n\n### Definition\n\nText.\n");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].severity(), "warning");
        assert_eq!(findings[0].code(), "UNKNOWN_SCHEMA_VERSION");
    }

    #[test]
    fn a_shape_invalid_manifest_does_not_claim_initialisation() {
        // §11.5 edge 4's scope is an initialised project: with a
        // shape-invalid manifest the manifest finding is the sole carrier
        // and `MISSING_GLOSSARY` is not emitted, even when the glossary is
        // missing.
        let fixture = unique_dir("validate-invalid-no-glossary");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(fixture.join(".draftsman/manifest.json"), b"{}\n").unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let findings = run.envelope.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code(), "INVALID_MANIFEST");
        assert_eq!(findings[0].severity(), "warning");
        assert!(
            !findings
                .iter()
                .any(|finding| finding.code() == "MISSING_GLOSSARY"),
            "the project is not initialised, so edge 4 does not apply"
        );
    }
}
