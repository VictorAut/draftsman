//! The internal initialisation engine (§8.4, §6.6): the refusal ladder,
//! the staged input files, candidate-glossary validation, the staged
//! manifest-last write sequence and the outcome composition.
//!
//! The engine is a library surface: it performs no rendering and no
//! prelude — the command wiring resolves the project root, hands the
//! canonical root and the two input paths to [`run`], and maps the returned
//! findings and exit category onto the Appendix B envelope. Nothing is
//! written before every refusal check, every input read and every
//! candidate-validation check has passed.
//!
//! Exit mapping (§8.4, §11.5): the refusal findings and an invalid input
//! path exit as an invocation failure; a non-regular or unreadable input
//! exits as an operational failure; the governance-content and
//! candidate-validation findings exit as a **validation failure** regardless
//! of their invocation domain — an architecture-stated domain-to-category
//! override of the same kind as the §11.5 pinned edges; staged-write and
//! rollback failures exit as an operational failure.

pub mod inputs;
pub mod manifest_init;
pub mod refusals;
pub mod write;

use std::path::PathBuf;

use crate::glossary::{GlossaryFinding, GlossarySeverity, validate_glossary};

use crate::envelope::{Finding, domain};
use crate::exit::ExitCategory;
use crate::init::refusals::{Classification, DirState};

/// The parameters of one initialisation run. The command wiring constructs
/// these from the resolved prelude context.
pub struct InitParams {
    /// The canonicalised project root.
    pub root: PathBuf,
    /// The staged candidate glossary path.
    pub glossary_path: PathBuf,
    /// The staged governance content path.
    pub governance_path: PathBuf,
    /// The override parameter (§8.4): permits overwriting pre-existing
    /// canonical files, never the valid-initialised-manifest refusal.
    pub override_: bool,
    /// The retention parameter (§8.4): the governance input is the retained
    /// governance content.
    pub retention: bool,
}

/// What one initialisation run produced: the findings in emission order
/// and the exit category the command wiring reports.
#[derive(Debug)]
pub struct InitOutcome {
    pub findings: Vec<Finding>,
    pub exit: ExitCategory,
}

/// Runs the initialisation ladder (§8.4): the refusal checks, the two input
/// reads, the governance-content check, candidate validation and the staged
/// writes — aborting at the first failing step, with nothing written before
/// the write phase.
pub fn run(params: InitParams) -> InitOutcome {
    let InitParams {
        root,
        glossary_path,
        governance_path,
        override_,
        retention,
    } = params;

    // The refusal ladder: parameter validation, the regular-file probe,
    // the manifest assessment and the exists classification. No input file
    // is resolved or read before every refusal has been classified.
    let probe = match refusals::classify(&root, override_, retention) {
        Err(findings) => {
            return InitOutcome {
                findings,
                exit: ExitCategory::OperationalFailure,
            };
        }
        Ok(Classification::Refused(refusal)) => {
            return InitOutcome {
                findings: vec![refusal.into_finding()],
                exit: ExitCategory::InvocationFailure,
            };
        }
        Ok(Classification::Proceed(probe)) => probe,
    };
    let pre_existing = probe.pre_existing();

    // The input files: resolve, validate and read the candidate glossary,
    // then the governance content. The first failure wins.
    let glossary_bytes = match inputs::read_input(&root, &glossary_path, "--glossary-file") {
        Ok(bytes) => bytes,
        Err(error) => {
            let exit = error.exit_category();
            return InitOutcome {
                findings: vec![error.into_finding()],
                exit,
            };
        }
    };
    let governance_bytes = match inputs::read_input(&root, &governance_path, "--governance-file") {
        Ok(bytes) => bytes,
        Err(error) => {
            let exit = error.exit_category();
            return InitOutcome {
                findings: vec![error.into_finding()],
                exit,
            };
        }
    };

    // The governance-content check (§8.4): the marker prefix on the
    // replacement path, the non-empty check on the retention path. A content
    // defect is an invocation-domain finding exiting as a validation
    // failure.
    if let Err(error) = inputs::check_governance(&governance_bytes, retention) {
        return InitOutcome {
            findings: vec![inputs::governance_finding(error)],
            exit: ExitCategory::ValidationFailure,
        };
    }

    // Candidate validation (§12.1): the candidate glossary is validated
    // exactly as `validate` would validate a glossary file; error-severity
    // findings fail the operation before anything is written. Warnings and
    // informational findings do not block and are reported in the final
    // envelope.
    let (_, glossary_findings) = validate_glossary(&glossary_bytes);
    let mut findings: Vec<Finding> = glossary_findings
        .iter()
        .map(convert_glossary_finding)
        .collect();
    if glossary_findings
        .iter()
        .any(|finding| finding.severity == GlossarySeverity::Error)
    {
        return InitOutcome {
            findings,
            exit: ExitCategory::ValidationFailure,
        };
    }

    // The staged writes: the manifest last, the single commit point.
    let draftsman_dir_present = probe.draftsman_dir == DirState::Directory;
    let report = write::write_sequence(
        &root,
        &glossary_bytes,
        &governance_bytes,
        pre_existing,
        override_,
        draftsman_dir_present,
    );
    findings.extend(report.findings);
    let exit = if report.committed {
        ExitCategory::Success
    } else {
        ExitCategory::OperationalFailure
    };
    InitOutcome { findings, exit }
}

/// Converts a glossary-engine finding into the Appendix B envelope type
/// (§11.7, AD-004): the `.draftsman/glossary.md:<line>` location.
pub fn convert_glossary_finding(finding: &GlossaryFinding) -> Finding {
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
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::{AtomicU32, Ordering as StdOrdering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-init-engine-test-{}-{}-{}",
            label,
            std::process::id(),
            COUNTER.fetch_add(1, StdOrdering::Relaxed)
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

    /// Stages the two inputs under the §12.5 staging convention and returns
    /// their paths.
    fn stage(root: &Path, glossary: &[u8], governance: &[u8]) -> (PathBuf, PathBuf) {
        let dir = root.join(".draftsman-staging/agent");
        fs::create_dir_all(&dir).unwrap();
        let glossary_path = dir.join("glossary.md");
        let governance_path = dir.join("governance.md");
        fs::write(&glossary_path, glossary).unwrap();
        fs::write(&governance_path, governance).unwrap();
        (glossary_path, governance_path)
    }

    fn params(root: &Path, glossary_path: PathBuf, governance_path: PathBuf) -> InitParams {
        InitParams {
            root: root.to_path_buf(),
            glossary_path,
            governance_path,
            override_: false,
            retention: false,
        }
    }

    fn staged_params(root: &Path) -> InitParams {
        let (glossary_path, governance_path) = stage(root, GLOSSARY, GOVERNANCE);
        params(root, glossary_path, governance_path)
    }

    #[test]
    fn a_fresh_project_initialises_with_the_handed_content() {
        let fixture = unique_dir("fresh");
        let outcome = run(staged_params(&fixture));
        assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
        assert!(outcome.findings.is_empty(), "{outcome:?}");
        assert_eq!(
            fs::read(fixture.join(refusals::GLOSSARY_RELATIVE)).unwrap(),
            GLOSSARY
        );
        assert_eq!(
            fs::read(fixture.join(refusals::GOVERNANCE_RELATIVE)).unwrap(),
            GOVERNANCE
        );
        let manifest = fs::read_to_string(fixture.join(refusals::MANIFEST_RELATIVE)).unwrap();
        let value: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        let expected = crate::manifest::sha256_hex(GLOSSARY);
        assert_eq!(value["glossary_hash"], expected);
        cleanup(&fixture);
    }

    #[test]
    fn governance_content_findings_exit_validation_failure() {
        // The pinned §8.4 mapping: the invocation-domain governance-content
        // finding exits as a validation failure, not the default invocation
        // mapping.
        let fixture = unique_dir("pinned-mapping");
        let (glossary_path, governance_path) = stage(&fixture, GLOSSARY, b"no marker here");
        let outcome = run(params(&fixture, glossary_path, governance_path));
        assert_eq!(outcome.exit, ExitCategory::ValidationFailure);
        assert_eq!(outcome.findings[0].domain(), "invocation");
        assert_eq!(outcome.findings[0].code(), "GOVERNANCE_MARKER_MISSING");
        // Nothing was written.
        assert!(!fixture.join(".draftsman").exists());
        cleanup(&fixture);
    }

    #[test]
    fn an_input_defect_precedes_candidate_validation() {
        // A missing governance input with an also invalid candidate glossary:
        // the input defect dominates the report.
        let fixture = unique_dir("precedence");
        let invalid = fixture.join("invalid-glossary.md");
        fs::write(&invalid, [0xFF, 0xFE]).unwrap();
        let missing = fixture.join("absent-governance.md");
        let outcome = run(params(&fixture, invalid, missing));
        assert_eq!(outcome.exit, ExitCategory::OperationalFailure);
        assert_eq!(outcome.findings.len(), 1);
        assert_eq!(outcome.findings[0].code(), "INIT_INPUT_UNREADABLE");
        cleanup(&fixture);
    }

    #[test]
    fn an_invalid_candidate_glossary_writes_nothing() {
        for (candidate, code) in [
            (&b"\xFF\xFE"[..], "INVALID_ENCODING"),
            (
                &b"## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n"[..],
                "ALIAS_COLLIDES_CANONICAL",
            ),
        ] {
            let fixture = unique_dir("invalid-candidate");
            let (glossary_path, governance_path) = stage(&fixture, candidate, GOVERNANCE);
            let outcome = run(params(&fixture, glossary_path, governance_path));
            assert_eq!(outcome.exit, ExitCategory::ValidationFailure, "{code}");
            assert!(
                outcome
                    .findings
                    .iter()
                    .any(|finding| finding.code() == code),
                "{outcome:?}"
            );
            // Nothing was written and nothing will be.
            assert!(!fixture.join(".draftsman").exists());
            cleanup(&fixture);
        }
    }

    #[test]
    fn glossary_warnings_and_infos_pass_and_are_reported() {
        // The declared-empty packaged skeleton: a zero-entry glossary is
        // the informational `EMPTY_GLOSSARY` case, never a failure.
        let fixture = unique_dir("empty-glossary");
        let (glossary_path, governance_path) = stage(&fixture, b"", GOVERNANCE);
        let outcome = run(params(&fixture, glossary_path, governance_path));
        assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
        assert!(
            outcome
                .findings
                .iter()
                .any(|finding| finding.code() == "EMPTY_GLOSSARY" && finding.severity() == "info")
        );
        assert!(fixture.join(refusals::MANIFEST_RELATIVE).exists());
        cleanup(&fixture);
    }

    #[test]
    fn retention_writes_the_retained_governance_content_verbatim() {
        let fixture = unique_dir("retention");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(
            fixture.join(refusals::GOVERNANCE_RELATIVE),
            b"user-approved governance content",
        )
        .unwrap();
        let (glossary_path, governance_path) =
            stage(&fixture, GLOSSARY, b"retained governance bytes");
        let mut init_params = params(&fixture, glossary_path, governance_path);
        init_params.override_ = true;
        init_params.retention = true;
        let outcome = run(init_params);
        assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
        assert_eq!(
            fs::read(fixture.join(refusals::GOVERNANCE_RELATIVE)).unwrap(),
            b"retained governance bytes"
        );
        cleanup(&fixture);
    }

    #[test]
    fn override_on_a_fresh_project_behaves_like_plain_initialisation() {
        let fixture = unique_dir("override-fresh");
        let mut init_params = staged_params(&fixture);
        init_params.override_ = true;
        let outcome = run(init_params);
        assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
        assert!(outcome.findings.is_empty(), "{outcome:?}");
        assert!(fixture.join(refusals::MANIFEST_RELATIVE).exists());
        // No staging was engaged: nothing pre-existed.
        assert!(!fixture.join(".draftsman-staging/core").exists());
        cleanup(&fixture);
    }

    #[test]
    fn refusal_findings_exit_invocation_failure() {
        let fixture = unique_dir("refusal-exit");
        let mut init_params = staged_params(&fixture);
        init_params.retention = true;
        let outcome = run(init_params);
        assert_eq!(outcome.exit, ExitCategory::InvocationFailure);
        assert_eq!(outcome.findings[0].code(), "RETENTION_REQUIRES_OVERRIDE");
        cleanup(&fixture);
    }

    #[test]
    fn refusals_precede_the_input_reads() {
        // A pre-existing canonical file refuses without resolving or
        // reading either input path: the input paths do not exist.
        let fixture = unique_dir("refusals-first");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(fixture.join(refusals::GLOSSARY_RELATIVE), b"pre-existing").unwrap();
        let missing_glossary = fixture.join("absent-glossary.md");
        let missing_governance = fixture.join("absent-governance.md");
        let outcome = run(params(&fixture, missing_glossary, missing_governance));
        assert_eq!(outcome.exit, ExitCategory::InvocationFailure);
        assert_eq!(outcome.findings.len(), 1);
        assert_eq!(outcome.findings[0].code(), "ALREADY_EXISTS");
        cleanup(&fixture);
    }

    #[test]
    fn input_path_violations_exit_invocation_failure() {
        let fixture = unique_dir("input-path");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(fixture.join(".draftsman/input.md"), GLOSSARY).unwrap();
        let governance_path = stage_governance(&fixture, GOVERNANCE);
        let glossary_path = fixture.join(".draftsman/input.md");
        let outcome = run(params(&fixture, glossary_path, governance_path));
        assert_eq!(outcome.exit, ExitCategory::InvocationFailure);
        assert_eq!(outcome.findings[0].code(), "INIT_INPUT_PATH_INVALID");
        cleanup(&fixture);
    }

    fn stage_governance(root: &Path, governance: &[u8]) -> PathBuf {
        let dir = root.join(".draftsman-staging/agent");
        fs::create_dir_all(&dir).unwrap();
        let governance_path = dir.join("governance.md");
        fs::write(&governance_path, governance).unwrap();
        governance_path
    }

    #[test]
    fn filesystem_findings_of_the_refusal_ladder_exit_operational_failure() {
        let fixture = unique_dir("probe-failure");
        fs::create_dir_all(fixture.join(refusals::GLOSSARY_RELATIVE)).unwrap();
        let outcome = run(staged_params(&fixture));
        assert_eq!(outcome.exit, ExitCategory::OperationalFailure);
        assert_eq!(outcome.findings[0].code(), "NON_REGULAR_CANONICAL_PATH");
        assert!(!fixture.join(refusals::MANIFEST_RELATIVE).exists());
        cleanup(&fixture);
    }
}
