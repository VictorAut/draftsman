//! Human-readable default output (architecture §11.4).
//!
//! Machine vocabulary is rendered in plain words so a direct user can act
//! without learning contract tokens. This module owns the full translation
//! table; future artefact-reporting commands reuse it.

use crate::envelope::{Compatibility, Envelope, Finding, Outcome};
use crate::handshake::ContractRange;

#[allow(dead_code)] // owned now and reused by future artefact-reporting commands
/// Renders a machine state/action token in plain words (§11.4). The table
/// is exhaustive over the vocabulary the envelope can carry; unknown tokens
/// cannot arise from this core but render defensively.
pub fn plain_words(token: &str) -> &'static str {
    match token {
        "match" => "unchanged since generation",
        "changed" => "changed since generation",
        "missing" => "missing",
        "non-regular" => "not a regular file (a directory or symbolic link)",
        "reconciled" => "adopted (content already matches what would be generated)",
        "retained" => "left untouched (conflict)",
        "blocked" => "blocked (unsafe to touch)",
        _ => "unknown state",
    }
}

/// The exit category summarised in plain words (§11.5 meanings).
fn exit_category_words(category: &str) -> &'static str {
    match category {
        "success" => "the operation completed",
        "validation_failure" => "invalid input data",
        "operational_failure" => "filesystem or internal failure",
        "invocation_failure" => "invalid invocation, argument or compatibility failure",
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

/// Human output for `version` (§11.10): the five substantive
/// lines, plus one explanatory line when a declared range is incompatible.
pub fn render_version(
    compatibility: &Compatibility,
    declared_range: Option<ContractRange>,
) -> String {
    let mut lines = vec![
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
        format!(
            "compatible: {}",
            if compatibility.compatible() {
                "yes"
            } else {
                "no"
            }
        ),
    ];
    if let Some(range) = declared_range
        && !compatibility.compatible()
    {
        lines.push(format!(
            "this core supports contract version {}; the declared range is {}",
            compatibility.core_contract_version(),
            range.to_display()
        ));
    }
    lines.join("\n") + "\n"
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
    // Per-artefact lines (§11.4): each entry on one line, its machine
    // state rendered in plain words. `status` is the reporting command;
    // the vocabulary table is shared with future artefact-reporting
    // commands.
    if let Some(artefacts) = envelope.artefacts()
        && !artefacts.is_empty()
    {
        lines.push("artefacts:".to_string());
        for artefact in artefacts {
            lines.push(format!(
                "  {}: {}",
                artefact.path(),
                plain_words(artefact.state())
            ));
        }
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
    fn every_machine_token_renders_plain_words() {
        assert_eq!(plain_words("match"), "unchanged since generation");
        assert_eq!(plain_words("changed"), "changed since generation");
        assert_eq!(plain_words("missing"), "missing");
        assert_eq!(
            plain_words("non-regular"),
            "not a regular file (a directory or symbolic link)"
        );
        assert_eq!(
            plain_words("reconciled"),
            "adopted (content already matches what would be generated)"
        );
        assert_eq!(plain_words("retained"), "left untouched (conflict)");
        assert_eq!(plain_words("blocked"), "blocked (unsafe to touch)");
    }

    #[test]
    fn unknown_token_renders_defensively() {
        assert_eq!(plain_words("nonsense"), "unknown state");
    }

    #[test]
    fn version_output_carries_the_compatibility_substance() {
        let compatibility = Compatibility::new(
            "0.1.0".to_string(),
            crate::handshake::CORE_CONTRACT_VERSION,
            crate::handshake::MANIFEST_SCHEMA_VERSION,
            true,
            crate::handshake::unicode_version(),
        );
        let text = render_version(&compatibility, None);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], "draftsman 0.1.0");
        assert_eq!(lines[1], "core contract version: 1");
        assert_eq!(lines[2], "manifest schema version: 1");
        assert_eq!(lines[3], "unicode version: 15.0.0");
        assert_eq!(lines[4], "compatible: yes");
    }

    #[test]
    fn incompatible_version_output_names_the_core_version_and_range() {
        let compatibility = Compatibility::new(
            "0.1.0".to_string(),
            crate::handshake::CORE_CONTRACT_VERSION,
            crate::handshake::MANIFEST_SCHEMA_VERSION,
            false,
            crate::handshake::unicode_version(),
        );
        let range = ContractRange { min: 2, max: 3 };
        let text = render_version(&compatibility, Some(range));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[4], "compatible: no");
        assert_eq!(
            lines[5],
            "this core supports contract version 1; the declared range is 2..3"
        );
    }

    #[test]
    fn compatible_version_output_has_no_explanation_line() {
        let compatibility = Compatibility::new(
            "0.1.0".to_string(),
            1,
            1,
            true,
            crate::handshake::unicode_version(),
        );
        let text = render_version(&compatibility, Some(ContractRange { min: 1, max: 1 }));
        assert_eq!(text.lines().count(), 5);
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
        assert_eq!(
            lines[0],
            "error: invalid invocation, argument or compatibility failure"
        );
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
