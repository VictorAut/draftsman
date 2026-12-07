//! The `generate` command body: the normative no-manifest edge exits
//! `operational_failure` (§11.5 pinned edge 2); the manifest-present case is
//! the honest not-implemented boundary for the manifest-present case.

use crate::commands::{
    Context, ManifestProbe, Run, failure_envelope, human, not_implemented_finding,
    not_initialised_finding, prelude,
};
use crate::envelope::Envelope;
use crate::exit::ExitCategory;
use crate::handshake::ContractRange;

pub fn run(raw_root: &std::ffi::OsStr, range: Option<ContractRange>) -> Run {
    let context = match prelude("generate", raw_root, range) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    human(&body(context))
}

fn body(context: Context) -> Envelope {
    match context.probe {
        ManifestProbe::Absent => {
            let finding = not_initialised_finding();
            failure_envelope(
                "generate",
                Some(context.root),
                ExitCategory::OperationalFailure,
                true,
                vec![finding],
            )
        }
        ManifestProbe::NotRegular => {
            let finding = crate::commands::non_regular_manifest_finding(
                &context.root.join(".draftsman").join("manifest.json"),
            );
            failure_envelope(
                "generate",
                Some(context.root),
                ExitCategory::OperationalFailure,
                true,
                vec![finding],
            )
        }
        ManifestProbe::Unreadable => {
            let finding = crate::commands::unreadable_manifest_finding(
                &context.root.join(".draftsman").join("manifest.json"),
            );
            failure_envelope(
                "generate",
                Some(context.root),
                ExitCategory::OperationalFailure,
                true,
                vec![finding],
            )
        }
        ManifestProbe::Present => {
            let finding = not_implemented_finding("generate");
            failure_envelope(
                "generate",
                Some(context.root),
                ExitCategory::OperationalFailure,
                true,
                vec![finding],
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::unique_dir;

    #[test]
    fn no_manifest_is_operational_failure_with_the_informational_finding() {
        let fixture = unique_dir("generate-absent");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings().len(), 1);
        assert_eq!(run.envelope.findings()[0].code(), "NOT_INITIALISED");
        assert_eq!(run.envelope.findings()[0].severity(), "info");
        assert_eq!(run.envelope.project_root(), fixture.to_str());
    }

    #[test]
    fn no_manifest_envelope_still_carries_generation_and_artefacts() {
        let fixture = unique_dir("generate-absent-shape");
        let run = run(fixture.as_os_str(), None);
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["artefacts"], serde_json::json!([]));
        assert_eq!(value["generation"]["generator_version"], 1);
        assert!(value["generation"].get("styles_path").is_none());
    }

    #[test]
    fn non_regular_manifest_fails_operationally() {
        let fixture = unique_dir("generate-nonregular");
        std::fs::create_dir_all(fixture.join(".draftsman/manifest.json")).unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings()[0].domain(), "filesystem");
    }

    #[test]
    fn present_manifest_hits_the_not_implemented_boundary() {
        let fixture = unique_dir("generate-present");
        std::fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        std::fs::write(fixture.join(".draftsman/manifest.json"), b"{}").unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings()[0].code(), "NOT_IMPLEMENTED");
        assert!(run.envelope.findings()[0].message().contains("generate"));
    }
}
