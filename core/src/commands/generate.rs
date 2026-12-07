//! The `generate` command body (architecture §11.8 steps 1–3, §11.5,
//! §16.4): the regular-file checks, the manifest ladder with the
//! precondition gates, the glossary validation, the Vale scoping and the
//! generation engine, with the findings assembled into the Appendix B
//! envelope.

use std::path::{Path, PathBuf};

use draftsman_core::glossary::{GlossaryFinding, codes, validate_glossary};
use draftsman_core::manifest::{Assessment, ManifestState, MutationGate};

use crate::commands::codes as commands_codes;
use crate::commands::{
    Context, ManifestProbe, Run, failure_envelope, human, non_regular_canonical_path_finding,
    non_regular_manifest_finding, not_initialised_finding, prelude, unreadable_manifest_finding,
};
use crate::envelope::{Envelope, Finding, Generation, domain, severity};
use crate::exit::ExitCategory;
use crate::generate::engine::{EngineInput, EngineReport, GenerateParams};
use crate::generate::rules::ValeRuleProvider;
use crate::generate::write::FailurePoint;
use crate::handshake::ContractRange;

pub fn run(
    raw_root: &std::ffi::OsStr,
    range: Option<ContractRange>,
    vale_styles_path: Option<PathBuf>,
    vale_discontinue: bool,
) -> Run {
    let context = match prelude("generate", raw_root, range) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    human(&body(context, vale_styles_path, vale_discontinue))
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

fn body(context: Context, vale_styles_path: Option<PathBuf>, vale_discontinue: bool) -> Envelope {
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
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                true,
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
                true,
                vec![finding],
            );
        }
        ManifestProbe::NotRegular => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                true,
                vec![non_regular_manifest_finding(&manifest_path)],
            );
        }
        ManifestProbe::Unreadable => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                true,
                vec![unreadable_manifest_finding(&manifest_path)],
            );
        }
        ManifestProbe::Present => match std::fs::read(&manifest_path) {
            Err(_) => {
                return failure_envelope(
                    "generate",
                    Some(root),
                    ExitCategory::OperationalFailure,
                    true,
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
                true,
                vec![non_regular_canonical_path_finding(&glossary_path)],
            );
        }
        PathState::Error => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::OperationalFailure,
                true,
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
    body_with_assessment(
        context,
        &assessment,
        &manifest_bytes,
        vale_styles_path,
        vale_discontinue,
    )
}

/// The manifest-present body, driven by an assessment. This is the seam
/// the version-gate mappings are tested through: the caller supplies the
/// assessment, so states the shipped registry cannot produce
/// (migration-gated) are reachable in tests.
fn body_with_assessment(
    context: Context,
    assessment: &Assessment,
    manifest_bytes: &[u8],
    vale_styles_path: Option<PathBuf>,
    vale_discontinue: bool,
) -> Envelope {
    let root = context.root.clone();
    let glossary_path = root.join(".draftsman").join("glossary.md");

    // The manifest ladder (§11.5 edge 3's precondition gates take
    // precedence over the no-manifest mapping; the invalidity states are
    // validation failures, not gates).
    let document = match &assessment.state {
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
        ManifestState::MigrationGated {
            recorded,
            supported,
        } => {
            return gate_envelope(
                &root,
                commands_codes::MIGRATION_GATED,
                format!(
                    "the manifest's schema version {recorded} is older than this core's supported version {supported}; mutations are gated behind the approved migration"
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
            assessment.document().expect("valid manifest").clone()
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
    };

    // The glossary (§11.8 step 3, §16.4): the run has written nothing at
    // this point; an invalid glossary stops before any write.
    let glossary_bytes = match std::fs::read(&glossary_path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return failure_envelope(
                "generate",
                Some(root),
                ExitCategory::ValidationFailure,
                true,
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
                true,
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
        // Invalid glossary: no existing artefact is touched (§16.4).
        return failure_envelope(
            "generate",
            Some(root),
            ExitCategory::ValidationFailure,
            true,
            findings,
        );
    }
    let glossary = glossary.expect("the glossary validated");

    // The generation engine (§11.8 steps 4–11).
    let manifest_value: serde_json::Value =
        serde_json::from_slice(manifest_bytes).expect("a valid manifest parses");
    let params = GenerateParams {
        root: root.clone(),
        vale_styles_path,
        vale_discontinue,
    };
    let report = crate::generate::engine::run(EngineInput {
        params: &params,
        provider: &ValeRuleProvider,
        manifest: &manifest_value,
        manifest_bytes,
        document: &document,
        glossary: &glossary,
        glossary_hash: &draftsman_core::manifest::sha256_hex(&glossary_bytes),
        failure: FailurePoint::None,
    });
    envelope_for(&root, report)
}

/// The precondition-gate envelope (§11.5 edge 3): an `invocation_failure`
/// carrying the error-severity manifest finding; `artefacts` is empty and
/// `generation` carries the generator version only.
fn gate_envelope(root: &Path, code: &str, message: String) -> Envelope {
    failure_envelope(
        "generate",
        Some(root.to_path_buf()),
        ExitCategory::InvocationFailure,
        true,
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
        true,
        vec![Finding::new(
            domain::MANIFEST,
            severity::ERROR,
            codes::INVALID_MANIFEST,
            message,
        )],
    )
}

/// Assembles the envelope for a completed engine run (Appendix B.1/B.3):
/// the findings in emission order, the artefact entries sorted by path,
/// and the `generation` object with the `styles_path` presence rule.
fn envelope_for(root: &Path, report: EngineReport) -> Envelope {
    let root_text = root.to_string_lossy().into_owned();
    let failed = report
        .findings
        .iter()
        .any(|finding| finding.severity() == severity::ERROR);
    let mut envelope = if failed {
        Envelope::failure(
            "generate",
            Some(root_text),
            exit_category_for(&report.findings),
            report.findings,
        )
    } else {
        Envelope::success("generate", Some(root_text), report.findings)
    };
    envelope = envelope.with_artefacts(report.artefacts).with_generation(
        Generation::new(crate::handshake::CORE_CONTRACT_VERSION)
            .with_styles_path(report.styles_path),
    );
    envelope
}

/// The exit category from the findings (§11.5's domain mapping for
/// error-severity findings).
fn exit_category_for(findings: &[Finding]) -> ExitCategory {
    let error_with_domain = |domain_name: &str| {
        findings
            .iter()
            .any(|f| f.severity() == severity::ERROR && f.domain() == domain_name)
    };
    if error_with_domain(domain::MANIFEST) || error_with_domain(domain::GLOSSARY) {
        ExitCategory::ValidationFailure
    } else if error_with_domain(domain::INVOCATION) {
        ExitCategory::InvocationFailure
    } else {
        ExitCategory::OperationalFailure
    }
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
    use draftsman_core::manifest::{ValidatorRegistry, assess_with_registry};
    use serde_json::json;
    use std::fs;

    const GLOSSARY: &str = "## Term\n\n### Definition\n\nText.\n";

    fn fixture(label: &str) -> std::path::PathBuf {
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
        run(root.as_os_str(), None, None, false)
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
        assert_eq!(value["generation"]["generator_version"], 1);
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
            "generator_version": 2,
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

    /// A stub v0 predecessor validator for the injected registry: the
    /// shipped v1 registry has no migration-gated versions, so the state's
    /// command mapping is exercised through registry injection.
    fn stub_v0_accept(
        _value: &serde_json::Value,
    ) -> Result<(), Vec<draftsman_core::manifest::ManifestProblem>> {
        Ok(())
    }

    static TEST_REGISTRY: ValidatorRegistry = ValidatorRegistry {
        validators: &[(0, stub_v0_accept)],
    };

    #[test]
    fn ladder_migration_gated_invocation_failure() {
        // The migration-gated row is mapped through the same seam the
        // shipped registry cannot produce: the assessment is injected.
        let fixture = fixture("generate-migration-gated");
        let manifest = json!({
            "schema_version": 0,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": draftsman_core::manifest::sha256_hex(GLOSSARY.as_bytes()),
            "artefacts": [],
        });
        let bytes = manifest.to_string().into_bytes();
        fs::write(fixture.join(".draftsman/manifest.json"), &bytes).unwrap();
        let assessment = assess_with_registry(&bytes, &TEST_REGISTRY);
        assert!(matches!(
            assessment.state,
            ManifestState::MigrationGated { .. }
        ));
        let context = Context {
            root: fixture.clone(),
            probe: ManifestProbe::Present,
        };
        let envelope = body_with_assessment(context, &assessment, &bytes, None, false);
        assert_eq!(envelope.exit_category(), ExitCategory::InvocationFailure);
        let finding = &envelope.findings()[0];
        assert_eq!(finding.code(), "MIGRATION_GATED");
        assert_eq!(finding.severity(), "error");
        cleanup(&fixture);
    }

    /// The two sides of the migration exemption (§11.5 edge 3, §15.3) in
    /// one fixture pair: the same migration-gated manifest is refused by
    /// generate's edge-3 gate and performed by `migrate`, which is the
    /// resolving operation. The migration runs through the engine API's
    /// injection seam with a test registry and step registered test-side
    /// only.
    #[test]
    fn migration_gated_manifest_proceeds_on_migrate_and_is_gated_on_generate() {
        use draftsman_core::migrate::{
            self as migrate_engine, CanonicalFile, MigrateDeps, MigrateParams, MigrationInput,
            MigrationOutput, MigrationStep, TransformError,
        };

        fn migrate_transform(input: &MigrationInput) -> Result<MigrationOutput, TransformError> {
            let files = input
                .files
                .iter()
                .map(|(file, bytes)| {
                    let text = String::from_utf8(bytes.clone())
                        .map_err(|_| TransformError::new("not UTF-8"))?;
                    Ok((*file, text.replace("Text.", "Migrated.").into_bytes()))
                })
                .collect::<Result<Vec<_>, TransformError>>()?;
            Ok(MigrationOutput {
                manifest: input.manifest.clone(),
                files,
            })
        }

        const MIGRATE_REWRITES: &[CanonicalFile] = &[CanonicalFile::Glossary];
        const MIGRATE_STEP: MigrationStep = MigrationStep {
            from_version: 0,
            to_version: 1,
            rewrites: MIGRATE_REWRITES,
            transform: migrate_transform,
        };

        fn stub_v1(
            value: &serde_json::Value,
        ) -> Result<(), Vec<draftsman_core::manifest::ManifestProblem>> {
            draftsman_core::manifest::validity::validate_v1(value)
        }

        static MIGRATE_REGISTRY: ValidatorRegistry = ValidatorRegistry {
            validators: &[(0, stub_v0_accept), (1, stub_v1)],
        };

        let fixture = fixture("exemption-pair");
        let manifest = json!({
            "schema_version": 0,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": draftsman_core::manifest::sha256_hex(GLOSSARY.as_bytes()),
            "artefacts": [],
        });
        let bytes = manifest.to_string().into_bytes();
        fs::write(fixture.join(".draftsman/manifest.json"), &bytes).unwrap();

        // The generate side: the edge-3 gate refuses the migration-gated
        // manifest.
        let assessment = assess_with_registry(&bytes, &TEST_REGISTRY);
        assert!(matches!(
            assessment.state,
            ManifestState::MigrationGated { .. }
        ));
        let context = Context {
            root: fixture.clone(),
            probe: ManifestProbe::Present,
        };
        let envelope = body_with_assessment(context, &assessment, &bytes, None, false);
        assert_eq!(envelope.exit_category(), ExitCategory::InvocationFailure);
        assert_eq!(envelope.findings()[0].code(), "MIGRATION_GATED");

        // The migrate side: the same manifest proceeds through the
        // injected v0→v1 step.
        let params = MigrateParams {
            root: fixture.clone(),
            inputs: vec![
                std::path::PathBuf::from(".draftsman/manifest.json"),
                std::path::PathBuf::from(".draftsman/glossary.md"),
            ],
        };
        let deps = MigrateDeps {
            registry: MIGRATE_REGISTRY,
            steps: &[MIGRATE_STEP],
            failure: migrate_engine::FailurePoint::None,
        };
        let outcome = migrate_engine::run(&params, &deps);
        assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
        assert!(
            outcome
                .findings
                .iter()
                .any(|finding| finding.code() == "MIGRATION_APPLIED")
        );
        assert_eq!(
            fs::read(fixture.join(".draftsman/glossary.md")).unwrap(),
            b"## Term\n\n### Definition\n\nMigrated.\n".as_slice(),
        );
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
        // §16.4: an invalid glossary leaves existing artefacts untouched.
        let fixture = fixture("generate-invalid-glossary");
        fs::write(
            fixture.join(".draftsman/glossary.md"),
            "## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n",
        )
        .unwrap();
        let artefact = fixture.join("styles/Draftsman/A.yml");
        fs::create_dir_all(fixture.join("styles/Draftsman")).unwrap();
        fs::write(&artefact, b"existing artefact").unwrap();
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
        assert_eq!(fs::read(&artefact).unwrap(), b"existing artefact");
        cleanup(&fixture);
    }

    #[test]
    fn happy_path_out_of_scope_run_reports_the_note() {
        let fixture = fixture("generate-happy");
        let run = run_with(&fixture);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["artefacts"], serde_json::json!([]));
        assert_eq!(value["generation"]["generator_version"], 1);
        assert!(value["generation"].get("styles_path").is_none());
        assert!(
            run.envelope
                .findings()
                .iter()
                .any(|finding| finding.code() == "VALE_OUT_OF_SCOPE")
        );
        cleanup(&fixture);
    }

    #[test]
    fn creation_run_records_the_styles_path() {
        // §13.2's creation case with the empty provider: the (possibly
        // empty) style directory is created and the style path recorded.
        let fixture = fixture("generate-creation");
        let run = run(
            fixture.as_os_str(),
            None,
            Some(PathBuf::from("styles")),
            false,
        );
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["generation"]["styles_path"], "styles");
        assert!(
            finding_with_code(&run.envelope, "VALE_ZERO_RULES"),
            "the zero-rules note is reported"
        );
        assert!(fixture.join("styles/Draftsman").is_dir());
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(fixture.join(".draftsman/manifest.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["vale"]["styles_path"], "styles");
        cleanup(&fixture);
    }

    #[test]
    fn conflicting_vale_parameters_invocation_failure() {
        let fixture = fixture("generate-conflicting");
        let run = run(
            fixture.as_os_str(),
            None,
            Some(PathBuf::from("styles")),
            true,
        );
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::InvocationFailure
        );
        let finding = &run.envelope.findings()[0];
        assert_eq!(finding.code(), "CONFLICTING_VALE_PARAMETERS");
        assert_eq!(run.exit_code(), 2);
        cleanup(&fixture);
    }

    #[test]
    fn generation_styles_path_absent_when_out_of_scope() {
        let fixture = fixture("generate-out-of-scope");
        let run = run_with(&fixture);
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert!(value["generation"].get("styles_path").is_none());
        cleanup(&fixture);
    }

    fn finding_with_code(envelope: &Envelope, code: &str) -> bool {
        envelope
            .findings()
            .iter()
            .any(|finding| finding.code() == code)
    }

    fn cleanup(path: &std::path::Path) {
        let _ = fs::remove_dir_all(path);
        let _ = fs::remove_file(path);
    }
}
