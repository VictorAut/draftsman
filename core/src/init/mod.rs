//! The internal initialisation engine (§8.4, §6.6): the refusal ladder,
//! the standard-input transport, candidate-glossary validation, the staged
//! manifest-last write sequence and the outcome composition.
//!
//! The engine is a library surface: it performs no rendering and no
//! prelude — the command wiring resolves the project root and the
//! compatibility handshake, hands the canonical root and the standard
//! input to [`run`], and maps the returned findings and exit category onto
//! the Appendix B envelope. Nothing is written before every refusal check
//! and every transport and candidate-validation check has passed.
//!
//! Exit mapping (§8.4, §11.5): the refusal findings exit as an invocation
//! failure; the transport and candidate-validation findings exit as a
//! **validation failure** regardless of their invocation domain — an
//! architecture-stated domain-to-category override of the same kind as the
//! §11.5 pinned edges; staged-write and rollback failures exit as an
//! operational failure.

pub mod manifest_init;
pub mod refusals;
pub mod transport;
pub mod write;

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use crate::glossary::{GlossaryFinding, GlossarySeverity, validate_glossary};

use crate::envelope::{Finding, domain, severity};
use crate::exit::ExitCategory;
use crate::init::refusals::{Classification, DirState};
use crate::init::transport::{Stream2Error, TransportError};

pub use write::FailurePoint;

/// The parameters of one initialisation run. The command wiring constructs
/// these from the resolved prelude context; the trailing-read budget is a
/// constant there and injectable here.
pub struct InitParams {
    /// The canonicalised project root.
    pub root: PathBuf,
    /// The standard-input source of the two framed streams.
    pub stdin: Box<dyn io::Read + Send>,
    /// The override parameter (§8.4): permits overwriting pre-existing
    /// canonical files, never the valid-initialised-manifest refusal.
    pub override_: bool,
    /// The retention parameter (§8.4): stream 2 is the retained
    /// governance content.
    pub retention: bool,
    /// The budget of the advisory trailing read.
    pub trailing_budget: Duration,
    /// The injected write-phase failure point (production: none).
    pub failure_point: FailurePoint,
}

/// What one initialisation run produced: the findings in emission order
/// and the exit category the command wiring reports.
#[derive(Debug)]
pub struct InitOutcome {
    pub findings: Vec<Finding>,
    pub exit: ExitCategory,
}

/// Runs the initialisation ladder (§8.4): the refusal checks, the
/// transport, the candidate validation, the staged writes — aborting at
/// the first failing step, with nothing written before the write phase.
pub fn run(params: InitParams) -> InitOutcome {
    let InitParams {
        root,
        stdin,
        override_,
        retention,
        trailing_budget,
        failure_point,
    } = params;

    // The refusal ladder: parameter validation, the regular-file probe,
    // the manifest assessment and the exists classification.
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

    // The transport: frames, size cap and the stream-2 marker (or
    // retention non-empty) check — completed before candidate validation
    // begins and before any file is written.
    let (glossary_bytes, governance_bytes) =
        match transport::read_framed_pair(stdin, trailing_budget) {
            Ok((glossary, governance)) => (glossary, governance),
            Err(error) => {
                return InitOutcome {
                    findings: vec![transport_finding(&error)],
                    exit: ExitCategory::ValidationFailure,
                };
            }
        };
    if let Err(error) = transport::check_stream2(&governance_bytes, retention) {
        return InitOutcome {
            findings: vec![stream2_finding(&error)],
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
        failure_point,
    );
    findings.extend(report.findings);
    let exit = if report.committed {
        ExitCategory::Success
    } else {
        ExitCategory::OperationalFailure
    };
    InitOutcome { findings, exit }
}

/// The finding for a transport defect (§8.4): an `invocation`-domain error
/// naming the stream and the defect, exiting as a validation failure.
fn transport_finding(error: &TransportError) -> Finding {
    let (code, message) = match error {
        TransportError::PrematureEnd { stream } => (
            crate::codes::MALFORMED_FRAME,
            format!("{}: premature end of stream", stream.description()),
        ),
        TransportError::CountLine { stream } => (
            crate::codes::MALFORMED_FRAME,
            format!(
                "{}: the count line is not a decimal digit run terminated by a newline",
                stream.description()
            ),
        ),
        TransportError::SizeExceeded { stream } => (
            crate::codes::TRANSPORT_SIZE_EXCEEDED,
            format!(
                "{}: the declared byte count exceeds the transport cap",
                stream.description()
            ),
        ),
        TransportError::TrailingData => (
            crate::codes::MALFORMED_FRAME,
            "data was immediately available after the second stream's declared bytes".to_string(),
        ),
    };
    Finding::new(domain::INVOCATION, severity::ERROR, code, message)
}

/// The finding for a stream-2 content defect (§8.4): the marker check on
/// the replacement path, the non-empty check on the retention path.
fn stream2_finding(error: &Stream2Error) -> Finding {
    let (code, message) = match error {
        Stream2Error::MarkerMissing => (
            crate::codes::GOVERNANCE_MARKER_MISSING,
            "the governance content does not begin with the governance-template marker",
        ),
        Stream2Error::EmptyStream => (
            crate::codes::EMPTY_GOVERNANCE_STREAM,
            "the governance content stream is empty on the retention path",
        ),
    };
    Finding::new(domain::INVOCATION, severity::ERROR, code, message)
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

    fn framed(bytes: &[u8]) -> Vec<u8> {
        let mut framed = format!("{}\n", bytes.len()).into_bytes();
        framed.extend_from_slice(bytes);
        framed
    }

    fn params(root: &Path, payload: Vec<u8>) -> InitParams {
        InitParams {
            root: root.to_path_buf(),
            stdin: Box::new(io::Cursor::new(payload)),
            override_: false,
            retention: false,
            trailing_budget: Duration::from_millis(50),
            failure_point: FailurePoint::None,
        }
    }

    fn happy_payload() -> Vec<u8> {
        let mut payload = framed(GLOSSARY);
        payload.extend_from_slice(&framed(GOVERNANCE));
        payload
    }

    #[test]
    fn a_fresh_project_initialises_with_the_handed_content() {
        let fixture = unique_dir("fresh");
        let outcome = run(params(&fixture, happy_payload()));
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
    fn transport_invocation_findings_exit_validation_failure() {
        // The pinned §8.4 mapping: the invocation-domain transport findings
        // exit as a validation failure, not the default invocation
        // mapping.
        let fixture = unique_dir("pinned-mapping");
        let outcome = run(params(&fixture, b"no framing".to_vec()));
        assert_eq!(outcome.exit, ExitCategory::ValidationFailure);
        assert_eq!(outcome.findings[0].domain(), "invocation");
        assert_eq!(outcome.findings[0].code(), "MALFORMED_FRAME");
        // Nothing was written.
        assert!(!fixture.join(".draftsman").exists());
        cleanup(&fixture);
    }

    #[test]
    fn transport_checks_precede_candidate_validation() {
        // A malformed frame on stream 2 with an also invalid glossary: the
        // transport defect dominates the report.
        let fixture = unique_dir("precedence");
        let mut payload = framed(&[0xFF, 0xFE]); // invalid encoding, would fail validation
        payload.extend_from_slice(b"x\n"); // malformed count line on stream 2
        let outcome = run(params(&fixture, payload));
        assert_eq!(outcome.exit, ExitCategory::ValidationFailure);
        assert_eq!(outcome.findings.len(), 1);
        assert_eq!(outcome.findings[0].code(), "MALFORMED_FRAME");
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
            let mut payload = framed(candidate);
            payload.extend_from_slice(&framed(GOVERNANCE));
            let outcome = run(params(&fixture, payload));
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
        let mut payload = framed(b"");
        payload.extend_from_slice(&framed(GOVERNANCE));
        let outcome = run(params(&fixture, payload));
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
        let mut payload = framed(GLOSSARY);
        payload.extend_from_slice(&framed(b"retained governance bytes"));
        let mut init_params = params(&fixture, payload);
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
        let mut init_params = params(&fixture, happy_payload());
        init_params.override_ = true;
        let outcome = run(init_params);
        assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
        assert!(outcome.findings.is_empty(), "{outcome:?}");
        assert!(fixture.join(refusals::MANIFEST_RELATIVE).exists());
        // No staging was engaged: nothing pre-existed.
        assert!(!fixture.join(".draftsman-staging").exists());
        cleanup(&fixture);
    }

    #[test]
    fn the_manifest_is_the_last_write() {
        // A failure after the governance write leaves no manifest: the
        // canonical files are rolled back and the commit point was never
        // reached.
        let fixture = unique_dir("manifest-last");
        let mut init_params = params(&fixture, happy_payload());
        init_params.failure_point = FailurePoint::AfterGovernanceWrite;
        let outcome = run(init_params);
        assert_eq!(outcome.exit, ExitCategory::OperationalFailure);
        assert!(!fixture.join(refusals::MANIFEST_RELATIVE).exists());
        assert!(!fixture.join(refusals::GOVERNANCE_RELATIVE).exists());
        assert!(!fixture.join(refusals::GLOSSARY_RELATIVE).exists());
        cleanup(&fixture);
    }

    #[test]
    fn refusal_findings_exit_invocation_failure() {
        let fixture = unique_dir("refusal-exit");
        let mut init_params = params(&fixture, happy_payload());
        init_params.retention = true;
        let outcome = run(init_params);
        assert_eq!(outcome.exit, ExitCategory::InvocationFailure);
        assert_eq!(outcome.findings[0].code(), "RETENTION_REQUIRES_OVERRIDE");
        cleanup(&fixture);
    }

    #[test]
    fn filesystem_findings_of_the_refusal_ladder_exit_operational_failure() {
        let fixture = unique_dir("probe-failure");
        fs::create_dir_all(fixture.join(refusals::GLOSSARY_RELATIVE)).unwrap();
        let outcome = run(params(&fixture, happy_payload()));
        assert_eq!(outcome.exit, ExitCategory::OperationalFailure);
        assert_eq!(outcome.findings[0].code(), "NON_REGULAR_CANONICAL_PATH");
        assert!(!fixture.join(refusals::MANIFEST_RELATIVE).exists());
        cleanup(&fixture);
    }
}
