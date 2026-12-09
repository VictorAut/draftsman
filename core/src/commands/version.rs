//! The `version` command: fully implemented (architecture §11.10).
//!
//! `version` never takes a project root and is never gated by the
//! compatibility handshake: with a contract-range argument it reports the
//! verdict instead of failing.

use crate::commands::{Run, compatibility};
use crate::handshake::ContractRange;
use crate::output::render_version;

pub fn run(range: Option<ContractRange>) -> Run {
    let compatible = range.is_none_or(|r| r.verdict());
    let compatibility = compatibility(compatible);
    let envelope = crate::envelope::Envelope::success("version", None, Vec::new())
        .with_compatibility(compatibility.clone());
    let human = render_version(&compatibility, range);
    Run { envelope, human }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit::ExitCategory;

    #[test]
    fn version_without_a_range_is_compatible() {
        let run = run(None);
        assert_eq!(run.envelope.command(), "version");
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert!(run.envelope.project_root().is_none());
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["compatibility"]["compatible"], true);
        assert_eq!(value["compatibility"]["core_version"], "0.1.0");
        assert_eq!(value["compatibility"]["core_contract_version"], 2);
        assert_eq!(value["compatibility"]["manifest_schema_version"], 1);
        assert_eq!(value["compatibility"]["unicode_version"], "15.0.0");
    }

    #[test]
    fn version_with_a_compatible_range_succeeds() {
        let run = run(Some(ContractRange { min: 2, max: 2 }));
        assert_eq!(run.envelope.outcome().as_str(), "success");
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["compatibility"]["compatible"], true);
    }

    #[test]
    fn version_is_never_gated_by_the_handshake() {
        let run = run(Some(ContractRange { min: 3, max: 4 }));
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["compatibility"]["compatible"], false);
        assert!(run.envelope.findings().is_empty());
    }

    #[test]
    fn version_human_output_carries_the_same_substance() {
        let run = run(Some(ContractRange { min: 3, max: 4 }));
        assert!(run.human.contains("draftsman 0.1.0"));
        assert!(run.human.contains("core contract version: 2"));
        assert!(run.human.contains("manifest schema version: 1"));
        assert!(run.human.contains("unicode version: 15.0.0"));
        assert!(run.human.contains("compatible: no"));
        assert!(run.human.contains("the declared range is 3..4"));
    }
}
