//! Human-readable default output (architecture §11.4).
//!
//! Machine vocabulary is rendered in plain words so a direct user can act
//! without learning contract tokens.

use crate::envelope::{Compatibility, Envelope, Finding, Outcome};

/// The exit category summarised in plain words (§11.5 meanings).
fn exit_category_words(category: &str) -> &'static str {
    match category {
        "success" => "the operation completed",
        "validation_failure" => "invalid input data",
        "operational_failure" => "filesystem or internal failure",
        "invocation_failure" => "invalid invocation or argument",
        _ => "unknown failure category",
    }
}

/// One finding rendered as a single line:
/// `<severity> (<domain>) [CODE]: <message>` with the location appended
/// when present.
pub fn render_finding(finding: &Finding) -> String {
    let base = format!(
        "{} ({}) [{}]: {}",
        finding.severity(),
        finding.domain(),
        finding.code(),
        finding.message()
    );
    match finding.location() {
        Some(location) => format!("{base} ({location})"),
        None => base,
    }
}

/// Human output for `version` (§11.10): the five substantive lines.
pub fn render_version(compatibility: &Compatibility) -> String {
    [
        format!("draftsman {}", compatibility.core_version()),
        format!(
            "core contract version: {}",
            compatibility.core_contract_version()
        ),
        format!(
            "manifest schema version: {}",
            compatibility.manifest_schema_version()
        ),
        format!("unicode version: {}", compatibility.unicode_version()),
        // Compatibility is guaranteed by release lockstep, so it is always
        // true.
        "compatible: yes".to_string(),
    ]
    .join("\n")
        + "\n"
}

/// Human output for the project-scoped commands (§11.4): the command and
/// outcome, the project root when present, and each finding on one line. A
/// failure run opens with a leading `error:` line summarising the exit
/// category in plain words.
pub fn render_envelope(envelope: &Envelope) -> String {
    let mut lines = Vec::new();
    if envelope.outcome() == Outcome::Failure {
        lines.push(format!(
            "error: {}",
            exit_category_words(envelope.exit_category().as_str())
        ));
    }
    lines.push(format!(
        "{}: {}",
        command_of(envelope),
        match envelope.outcome() {
            Outcome::Success => "success",
            Outcome::Failure => "failed",
        }
    ));
    if let Some(root) = envelope.project_root() {
        lines.push(format!("project root: {root}"));
    }
    for finding in envelope.findings() {
        lines.push(render_finding(finding));
    }
    // A successful `generate` refreshes only the manifest's generation
    // record; state it explicitly rather than leaving a silent no-op.
    if envelope.outcome() == Outcome::Success && envelope.command() == "generate" {
        lines.push("generation: the manifest generation record was refreshed".to_string());
    }
    lines.join("\n") + "\n"
}

fn command_of(envelope: &Envelope) -> &str {
    envelope.command()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::{Compatibility, Envelope, Finding, domain, severity};
    use crate::exit::ExitCategory;

    #[test]
    fn generate_success_names_the_generation_refresh() {
        let envelope = Envelope::success("generate", Some("/p".to_string()), Vec::new())
            .with_generation(crate::envelope::Generation::new(6));
        let text = render_envelope(&envelope);
        assert!(text.contains("generation: the manifest generation record was refreshed"));
        // The line is specific to a successful `generate`.
        let failure = Envelope::failure(
            "generate",
            Some("/p".to_string()),
            ExitCategory::OperationalFailure,
            Vec::new(),
        );
        assert!(!render_envelope(&failure).contains("generation:"));
        // `status` success also renders no generation line.
        let status = Envelope::success("status", Some("/p".to_string()), Vec::new());
        assert!(!render_envelope(&status).contains("generation:"));
    }

    #[test]
    fn version_output_carries_the_compatibility_substance() {
        let compatibility = Compatibility::new(
            "0.1.0".to_string(),
            crate::contract::CORE_CONTRACT_VERSION,
            crate::contract::MANIFEST_SCHEMA_VERSION,
            true,
            crate::contract::unicode_version(),
        );
        let text = render_version(&compatibility);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], "draftsman 0.1.0");
        assert_eq!(lines[1], "core contract version: 6");
        assert_eq!(lines[2], "manifest schema version: 1");
        assert_eq!(lines[3], "unicode version: 15.0.0");
        assert_eq!(lines[4], "compatible: yes");
    }

    #[test]
    fn failure_run_leads_with_an_error_summary_line() {
        let envelope = Envelope::failure(
            "validate",
            None,
            ExitCategory::InvocationFailure,
            vec![crate::root::project_root_unresolvable_finding(
                &crate::root::RootError {
                    raw: "missing-root".into(),
                },
            )],
        );
        let text = render_envelope(&envelope);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "error: invalid invocation or argument");
        assert_eq!(lines[1], "validate: failed");
        // No project_root on the canonicalisation-failure edge.
        assert!(!lines.iter().any(|l| l.starts_with("project root:")));
        assert_eq!(
            lines[2],
            "error (invocation) [PROJECT_ROOT_UNRESOLVABLE]: the project root cannot be resolved as an existing path: missing-root"
        );
    }

    #[test]
    fn success_run_renders_root_and_findings() {
        let envelope = Envelope::success(
            "validate",
            Some("/project".to_string()),
            vec![Finding::new(
                domain::MANIFEST,
                severity::INFO,
                "NOT_INITIALISED",
                "governance is not initialised",
            )],
        );
        let text = render_envelope(&envelope);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "validate: success");
        assert_eq!(lines[1], "project root: /project");
        assert_eq!(
            lines[2],
            "info (manifest) [NOT_INITIALISED]: governance is not initialised"
        );
    }

    #[test]
    fn finding_location_is_appended_when_present() {
        let finding = Finding::new(domain::GLOSSARY, severity::ERROR, "X", "message")
            .with_location("glossary.md:12");
        assert_eq!(
            render_finding(&finding),
            "error (glossary) [X]: message (glossary.md:12)"
        );
    }
}
