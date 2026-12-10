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

/// Finding domains (Appendix B.2, stable set of five).
pub mod domain {
    pub const GLOSSARY: &str = "glossary";
    pub const MANIFEST: &str = "manifest";
    pub const FILESYSTEM: &str = "filesystem";
    pub const INVOCATION: &str = "invocation";
    pub const INTERNAL: &str = "internal";
}

/// Finding severities (Appendix B.2).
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

/// The envelope. Field declaration order is the contract; optional fields
/// are omitted via `skip_serializing_if` where the command does not carry
/// them.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Envelope {
    command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    project_root: Option<String>,
    outcome: &'static str,
    #[serde(serialize_with = "serialize_exit_category")]
    exit_category: ExitCategory,
    findings: Vec<Finding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unicode_version: Option<String>,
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
            command: command.into(),
            project_root,
            outcome: outcome.as_str(),
            exit_category,
            findings,
            version: None,
            unicode_version: None,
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

    /// Attaches the product and Unicode normalisation versions (`version`
    /// only).
    pub fn with_version(
        mut self,
        version: impl Into<String>,
        unicode_version: impl Into<String>,
    ) -> Self {
        self.version = Some(version.into());
        self.unicode_version = Some(unicode_version.into());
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

    /// Serialises the envelope as compact JSON with exactly one trailing
    /// newline. Whitespace is not part of the contract; the newline is
    /// stream discipline.
    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string(self).expect("envelope serialisation cannot fail");
        json.push('\n');
        json
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glossary::unicode_version;
    use serde_json::Value;

    const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

    fn version_envelope() -> Envelope {
        Envelope::success("version", None, Vec::new()).with_version(CORE_VERSION, unicode_version())
    }

    #[test]
    fn version_envelope_keys_are_in_declaration_order() {
        let text = version_envelope().to_json();
        // Check the order in the serialised text (to_value's map is sorted).
        let positions = [
            "\"command\":",
            "\"outcome\":",
            "\"exit_category\":",
            "\"findings\":",
            "\"version\":",
            "\"unicode_version\":",
        ]
        .map(|needle| text.find(needle).expect("key present"));
        let mut sorted = positions;
        sorted.sort();
        assert_eq!(positions, sorted, "keys appear in declaration order");
    }

    #[test]
    fn version_envelope_fields_and_omissions() {
        let value: Value = serde_json::to_value(version_envelope()).unwrap();

        assert_eq!(value["command"], "version");
        assert_eq!(value["outcome"], "success");
        assert_eq!(value["exit_category"], "success");
        assert_eq!(value["findings"], serde_json::json!([]));
        // project_root is not assigned to `version`.
        assert!(value.get("project_root").is_none());
        assert_eq!(value["version"], CORE_VERSION);
        assert_eq!(value["unicode_version"], "15.0.0");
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
        assert!(value.get("version").is_none());
        assert!(value.get("unicode_version").is_none());
        assert_eq!(value["findings"][0]["domain"], "invocation");
        assert_eq!(value["findings"][0]["severity"], "error");
        assert_eq!(value["findings"][0]["code"], "PROJECT_ROOT_UNRESOLVABLE");
    }

    #[test]
    fn scoped_success_envelope_carries_project_root_only() {
        let envelope = Envelope::success("validate", Some("/p".to_string()), Vec::new());
        let value: Value = serde_json::to_value(&envelope).unwrap();
        assert_eq!(value["project_root"], "/p");
        assert!(value.get("version").is_none());
        assert!(value.get("unicode_version").is_none());
    }

    #[test]
    fn compact_output_has_no_indent_and_one_trailing_newline() {
        let text = version_envelope().to_json();
        assert!(text.ends_with("}\n"));
        assert!(!text.ends_with("\n\n"));
        assert!(!text.contains("\n  \"command\""));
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
