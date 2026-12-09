//! The `version` command: fully implemented (architecture §11.10).
//!
//! `version` never takes a project root and takes no contract-range
//! argument. Compatibility is guaranteed by release lockstep, so it always
//! reports `compatible: true`.

use crate::commands::{Run, compatibility};
use crate::output::render_version;

pub fn run() -> Run {
    let compatibility = compatibility();
    let envelope = crate::envelope::Envelope::success("version", None, Vec::new())
        .with_compatibility(compatibility.clone());
    let human = render_version(&compatibility);
    Run { envelope, human }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit::ExitCategory;

    #[test]
    fn version_reports_the_contract_and_is_compatible() {
        let run = run();
        assert_eq!(run.envelope.command(), "version");
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert!(run.envelope.project_root().is_none());
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["compatibility"]["compatible"], true);
        assert_eq!(value["compatibility"]["core_version"], "0.1.0");
        assert_eq!(value["compatibility"]["core_contract_version"], 5);
        assert_eq!(value["compatibility"]["manifest_schema_version"], 1);
        assert_eq!(value["compatibility"]["unicode_version"], "15.0.0");
        assert!(run.envelope.findings().is_empty());
    }

    #[test]
    fn version_human_output_carries_the_same_substance() {
        let run = run();
        assert!(run.human.contains("draftsman 0.1.0"));
        assert!(run.human.contains("core contract version: 5"));
        assert!(run.human.contains("manifest schema version: 1"));
        assert!(run.human.contains("unicode version: 15.0.0"));
        assert!(run.human.contains("compatible: yes"));
        assert!(!run.human.contains("declared range"));
    }
}
