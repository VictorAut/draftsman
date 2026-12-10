//! The `version` command: fully implemented (architecture §11.10).
//!
//! `version` never takes a project root and takes no contract-range
//! argument. Compatibility is guaranteed by release lockstep, so it always
//! reports `compatible: true`.

use crate::commands::compatibility;
use crate::envelope::Envelope;

pub fn run() -> Envelope {
    Envelope::success("version", None, Vec::new()).with_compatibility(compatibility())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit::ExitCategory;

    #[test]
    fn version_reports_the_core_version_and_is_compatible() {
        let envelope = run();
        assert_eq!(envelope.command(), "version");
        assert_eq!(envelope.outcome().as_str(), "success");
        assert_eq!(envelope.exit_category(), ExitCategory::Success);
        assert!(envelope.project_root().is_none());
        let value = serde_json::to_value(&envelope).unwrap();
        assert_eq!(value["compatibility"]["compatible"], true);
        assert_eq!(value["compatibility"]["core_version"], "0.1.0");
        assert_eq!(value["compatibility"]["unicode_version"], "15.0.0");
        let keys: Vec<&str> = value["compatibility"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["compatible", "core_version", "unicode_version"]);
        assert!(envelope.findings().is_empty());
    }
}
