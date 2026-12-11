//! The `version` command: the product version and the Unicode normalisation
//! version, as the two envelope keys. `version` never takes a project root.

use draftsman_core::glossary::unicode_version;

use crate::envelope::Envelope;

pub fn run() -> Envelope {
    Envelope::success("version", None, Vec::new())
        .with_version(env!("CARGO_PKG_VERSION"), unicode_version())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit::ExitCategory;

    #[test]
    fn version_reports_the_product_and_unicode_versions() {
        let envelope = run();
        assert_eq!(envelope.command(), "version");
        assert_eq!(envelope.outcome().as_str(), "success");
        assert_eq!(envelope.exit_category(), ExitCategory::Success);
        assert!(envelope.project_root().is_none());
        let value = serde_json::to_value(&envelope).unwrap();
        assert_eq!(value["version"], "0.1.0");
        assert_eq!(value["unicode_version"], "15.0.0");
        let keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "command",
                "exit_category",
                "findings",
                "outcome",
                "unicode_version",
                "version"
            ]
        );
        assert!(envelope.findings().is_empty());
    }
}
