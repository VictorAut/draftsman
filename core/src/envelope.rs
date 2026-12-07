//! Appendix B JSON envelope types (architecture §11.4, Appendix B).

use serde::Serialize;

use crate::exit::ExitCategory;

/// Serialises the exit category as its envelope vocabulary string.
fn serialize_exit_category<S: serde::Serializer>(
    category: &ExitCategory,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(category.as_str())
}

/// The Appendix B contract counter. Bumped only on Appendix B breaking
/// changes; never a hardcoded literal in output paths (this constant is the
/// single source).
pub const ENVELOPE_SCHEMA_VERSION: u64 = 1;

/// Finding domains (Appendix B.2, stable set of seven). Declared complete
/// complete now; the domain constants this build does not use yet are
/// consumed by future commands.
#[allow(dead_code)]
pub mod domain {
    pub const GLOSSARY: &str = "glossary";
    pub const MANIFEST: &str = "manifest";
    pub const ARTEFACT: &str = "artefact";
    pub const FILESYSTEM: &str = "filesystem";
    pub const INVOCATION: &str = "invocation";
    pub const COMPATIBILITY: &str = "compatibility";
    pub const INTERNAL: &str = "internal";
}

/// Finding severities (Appendix B.2). Declared complete now; later work
/// items consume the severity constants this build does not use yet.
#[allow(dead_code)]
pub mod severity {
    pub const ERROR: &str = "error";
    pub const WARNING: &str = "warning";
    pub const INFO: &str = "info";
}

/// Operation outcome (Appendix B.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Failure,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Success => "success",
            Outcome::Failure => "failure",
        }
    }
}

/// A structured finding (Appendix B.2).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Finding {
    domain: &'static str,
    severity: &'static str,
    code: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    location: Option<String>,
}

impl Finding {
    pub fn new(
        domain: &'static str,
        severity: &'static str,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Finding {
            domain,
            severity,
            code: code.into(),
            message: message.into(),
            location: None,
        }
    }

    pub fn with_location(mut self, location: impl Into<String>) -> Self {
        self.location = Some(location.into());
        self
    }

    pub fn domain(&self) -> &'static str {
        self.domain
    }

    pub fn severity(&self) -> &'static str {
        self.severity
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn location(&self) -> Option<&str> {
        self.location.as_deref()
    }
}

/// The `compatibility` sub-object (Appendix B.1 fixed shape, plus the
/// additive `unicode_version`).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Compatibility {
    core_version: String,
    core_contract_version: u64,
    manifest_schema_version: u64,
    compatible: bool,
    unicode_version: String,
}

impl Compatibility {
    pub fn new(
        core_version: String,
        core_contract_version: u64,
        manifest_schema_version: u64,
        compatible: bool,
        unicode_version: String,
    ) -> Self {
        Compatibility {
            core_version,
            core_contract_version,
            manifest_schema_version,
            compatible,
            unicode_version,
        }
    }

    pub fn compatible(&self) -> bool {
        self.compatible
    }

    pub fn core_version(&self) -> &str {
        &self.core_version
    }

    pub fn core_contract_version(&self) -> u64 {
        self.core_contract_version
    }

    pub fn manifest_schema_version(&self) -> u64 {
        self.manifest_schema_version
    }

    pub fn unicode_version(&self) -> &str {
        &self.unicode_version
    }
}

/// The `generation` sub-object (Appendix B.1 fixed shape). `styles_path` is
/// present only when Vale artefacts were in scope for the run.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Generation {
    generator_version: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    styles_path: Option<String>,
}

impl Generation {
    pub fn new(generator_version: u64) -> Self {
        Generation {
            generator_version,
            styles_path: None,
        }
    }

    /// Sets the `styles_path` presence (Appendix B.1: present only when
    /// Vale artefacts were in scope for the run).
    pub fn with_styles_path(mut self, styles_path: Option<String>) -> Self {
        self.styles_path = styles_path;
        self
    }
}

/// A per-artefact entry (Appendix B.3). `status` entries always carry
/// `action: none`; `generate` reports the full state-machine vocabulary.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ArtefactEntry {
    path: String,
    action: &'static str,
    state: &'static str,
}

impl ArtefactEntry {
    pub fn new(path: impl Into<String>, action: &'static str, state: &'static str) -> Self {
        ArtefactEntry {
            path: path.into(),
            action,
            state,
        }
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn action(&self) -> &'static str {
        self.action
    }

    pub fn state(&self) -> &'static str {
        self.state
    }
}

/// The Appendix B envelope. Field declaration order follows Appendix B's
/// example; fields the presence table does not assign to a command are
/// omitted via `skip_serializing_if`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Envelope {
    schema_version: u64,
    command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    project_root: Option<String>,
    outcome: &'static str,
    #[serde(serialize_with = "serialize_exit_category")]
    exit_category: ExitCategory,
    findings: Vec<Finding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    artefacts: Option<Vec<ArtefactEntry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    generation: Option<Generation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    compatibility: Option<Compatibility>,
}

impl Envelope {
    fn new(
        command: impl Into<String>,
        project_root: Option<String>,
        outcome: Outcome,
        exit_category: ExitCategory,
        findings: Vec<Finding>,
    ) -> Self {
        Envelope {
            schema_version: ENVELOPE_SCHEMA_VERSION,
            command: command.into(),
            project_root,
            outcome: outcome.as_str(),
            exit_category,
            findings,
            artefacts: None,
            generation: None,
            compatibility: None,
        }
    }

    /// A success envelope with the given findings (possibly empty).
    pub fn success(
        command: impl Into<String>,
        project_root: Option<String>,
        findings: Vec<Finding>,
    ) -> Self {
        Envelope::new(
            command,
            project_root,
            Outcome::Success,
            ExitCategory::Success,
            findings,
        )
    }

    /// A failure envelope.
    pub fn failure(
        command: impl Into<String>,
        project_root: Option<String>,
        exit_category: ExitCategory,
        findings: Vec<Finding>,
    ) -> Self {
        Envelope::new(
            command,
            project_root,
            Outcome::Failure,
            exit_category,
            findings,
        )
    }

    pub fn with_artefacts(mut self, artefacts: Vec<ArtefactEntry>) -> Self {
        self.artefacts = Some(artefacts);
        self
    }

    pub fn artefacts(&self) -> Option<&[ArtefactEntry]> {
        self.artefacts.as_deref()
    }

    pub fn with_generation(mut self, generation: Generation) -> Self {
        self.generation = Some(generation);
        self
    }

    pub fn with_compatibility(mut self, compatibility: Compatibility) -> Self {
        self.compatibility = Some(compatibility);
        self
    }

    pub fn outcome(&self) -> Outcome {
        if self.outcome == Outcome::Success.as_str() {
            Outcome::Success
        } else {
            Outcome::Failure
        }
    }

    pub fn exit_category(&self) -> ExitCategory {
        self.exit_category
    }

    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    pub fn project_root(&self) -> Option<&str> {
        self.project_root.as_deref()
    }

    pub fn command(&self) -> &str {
        &self.command
    }

    /// Serialises the envelope as pretty JSON (2-space indent) with exactly
    /// one trailing newline. Whitespace is not part of the contract.
    pub fn to_pretty(&self) -> String {
        let mut json =
            serde_json::to_string_pretty(self).expect("envelope serialisation cannot fail");
        json.push('\n');
        json
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handshake::{MANIFEST_SCHEMA_VERSION, unicode_version};
    use serde_json::Value;

    const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

    fn version_compatibility(compatible: bool) -> Compatibility {
        Compatibility::new(
            CORE_VERSION.to_string(),
            crate::handshake::CORE_CONTRACT_VERSION,
            MANIFEST_SCHEMA_VERSION,
            compatible,
            unicode_version(),
        )
    }

    #[test]
    fn version_envelope_has_the_appendix_b_shape() {
        let envelope = Envelope::success("version", None, Vec::new())
            .with_compatibility(version_compatibility(true));
        let text = envelope.to_pretty();
        // Field declaration order follows Appendix B's example; check the
        // order in the serialised text (to_value's map is sorted).
        let positions = [
            "schema_version",
            "command",
            "outcome",
            "exit_category",
            "findings",
            "compatibility",
        ]
        .map(|key| text.find(&format!("\"{key}\"")).expect("key present"));
        let mut sorted = positions;
        sorted.sort();
        assert_eq!(positions, sorted, "keys appear in declaration order");
    }

    #[test]
    fn version_envelope_fields_and_omissions() {
        let envelope = Envelope::success("version", None, Vec::new())
            .with_compatibility(version_compatibility(true));
        let value: Value = serde_json::to_value(&envelope).unwrap();

        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["command"], "version");
        assert_eq!(value["outcome"], "success");
        assert_eq!(value["exit_category"], "success");
        assert_eq!(value["findings"], serde_json::json!([]));
        // project_root, artefacts, generation are not assigned to `version`.
        assert!(value.get("project_root").is_none());
        assert!(value.get("artefacts").is_none());
        assert!(value.get("generation").is_none());

        let compatibility = &value["compatibility"];
        assert_eq!(compatibility["core_version"], CORE_VERSION);
        assert_eq!(compatibility["core_contract_version"], 1);
        assert_eq!(compatibility["manifest_schema_version"], 1);
        assert_eq!(compatibility["compatible"], true);
        assert_eq!(compatibility["unicode_version"], "15.0.0");
    }

    #[test]
    fn canonicalisation_failure_envelope_omits_project_root() {
        let finding = Finding::new(
            domain::INVOCATION,
            severity::ERROR,
            "PROJECT_ROOT_UNRESOLVABLE",
            "the project root does not exist",
        );
        let envelope = Envelope::failure(
            "validate",
            None,
            ExitCategory::InvocationFailure,
            vec![finding],
        );
        let value: Value = serde_json::to_value(&envelope).unwrap();

        assert_eq!(value["outcome"], "failure");
        assert_eq!(value["exit_category"], "invocation_failure");
        assert!(value.get("project_root").is_none());
        assert!(value.get("compatibility").is_none());
        assert_eq!(value["findings"][0]["domain"], "invocation");
        assert_eq!(value["findings"][0]["severity"], "error");
        assert_eq!(value["findings"][0]["code"], "PROJECT_ROOT_UNRESOLVABLE");
        // Presence table for validate: no artefacts or generation.
        assert!(value.get("artefacts").is_none());
        assert!(value.get("generation").is_none());
    }

    #[test]
    fn presence_table_status_has_compatibility_and_artefacts() {
        let envelope = Envelope::success("status", Some("/p".to_string()), Vec::new())
            .with_artefacts(Vec::new())
            .with_compatibility(version_compatibility(true));
        let value: Value = serde_json::to_value(&envelope).unwrap();
        assert_eq!(value["project_root"], "/p");
        assert_eq!(value["artefacts"], serde_json::json!([]));
        assert!(value["compatibility"].is_object());
        assert!(value.get("generation").is_none());
    }

    #[test]
    fn presence_table_generate_has_generation_and_artefacts() {
        let envelope = Envelope::success("generate", Some("/p".to_string()), Vec::new())
            .with_artefacts(Vec::new())
            .with_generation(Generation::new(1));
        let value: Value = serde_json::to_value(&envelope).unwrap();
        assert_eq!(value["artefacts"], serde_json::json!([]));
        assert_eq!(value["generation"]["generator_version"], 1);
        assert!(value["generation"].get("styles_path").is_none());
        assert!(value.get("compatibility").is_none());
    }

    #[test]
    fn presence_table_validate_has_neither() {
        let envelope = Envelope::success("validate", Some("/p".to_string()), Vec::new());
        let value: Value = serde_json::to_value(&envelope).unwrap();
        assert!(value.get("artefacts").is_none());
        assert!(value.get("generation").is_none());
        assert!(value.get("compatibility").is_none());
    }

    #[test]
    fn pretty_output_has_two_space_indent_and_one_trailing_newline() {
        let envelope = Envelope::success("version", None, Vec::new());
        let text = envelope.to_pretty();
        assert!(text.ends_with("}\n"));
        assert!(!text.ends_with("\n\n"));
        assert!(text.contains("\n  \"command\""));
    }

    #[test]
    fn finding_location_is_omitted_when_absent() {
        let with_location = Finding::new(domain::GLOSSARY, severity::ERROR, "X", "m")
            .with_location("glossary.md:12");
        let value = serde_json::to_value(&with_location).unwrap();
        assert_eq!(value["location"], "glossary.md:12");

        let without = Finding::new(domain::GLOSSARY, severity::ERROR, "X", "m");
        let value = serde_json::to_value(&without).unwrap();
        assert!(value.get("location").is_none());
    }
}
