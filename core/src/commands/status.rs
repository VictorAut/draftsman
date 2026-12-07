//! The `status` command body: strictly observational, never failing on
//! finding-driven outcomes (architecture §11.5 pinned edge 10); the
//! manifest-present case is a temporary not-implemented boundary.

use crate::commands::{
    Context, ManifestProbe, Run, compatibility, failure_envelope, human, not_implemented_finding,
    not_initialised_finding, prelude,
};
use crate::envelope::Envelope;
use crate::exit::ExitCategory;
use crate::handshake::ContractRange;

pub fn run(raw_root: &std::ffi::OsStr, range: Option<ContractRange>) -> Run {
    let context = match prelude("status", raw_root, range) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    human(&body(context))
}

fn body(context: Context) -> Envelope {
    let root_text = context.root.to_string_lossy().into_owned();
    let findings = match context.probe {
        ManifestProbe::Absent => vec![not_initialised_finding()],
        ManifestProbe::NotRegular => vec![crate::commands::non_regular_manifest_finding(
            &context.root.join(".draftsman").join("manifest.json"),
        )],
        ManifestProbe::Unreadable => vec![crate::commands::unreadable_manifest_finding(
            &context.root.join(".draftsman").join("manifest.json"),
        )],
        // A documented temporary limitation of this build: the
        // manifest-present case has no implemented body yet, so `status`
        // fails here. Not a finding-driven outcome.
        ManifestProbe::Present => {
            return failure_envelope(
                "status",
                Some(context.root),
                ExitCategory::OperationalFailure,
                true,
                vec![not_implemented_finding("status")],
            );
        }
    };
    Envelope::success("status", Some(root_text), findings)
        .with_artefacts(Vec::new())
        .with_compatibility(compatibility(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::unique_dir;

    #[test]
    fn no_manifest_is_success_with_the_informational_finding() {
        let fixture = unique_dir("status-absent");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert_eq!(run.envelope.findings().len(), 1);
        assert_eq!(run.envelope.findings()[0].code(), "NOT_INITIALISED");
    }

    #[test]
    fn status_succeeds_with_a_non_regular_manifest_finding() {
        let fixture = unique_dir("status-nonregular");
        std::fs::create_dir_all(fixture.join(".draftsman/manifest.json")).unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert_eq!(run.envelope.findings()[0].domain(), "filesystem");
        assert_eq!(run.envelope.findings()[0].severity(), "error");
        assert_eq!(
            run.envelope.findings()[0].code(),
            "NON_REGULAR_CANONICAL_PATH"
        );
    }

    #[test]
    fn status_envelope_carries_compatibility_and_artefacts() {
        let fixture = unique_dir("status-shape");
        let run = run(fixture.as_os_str(), None);
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert_eq!(value["artefacts"], serde_json::json!([]));
        assert_eq!(value["compatibility"]["compatible"], true);
        assert!(value.get("generation").is_none());
    }

    #[test]
    fn present_manifest_hits_the_not_implemented_boundary() {
        let fixture = unique_dir("status-present");
        std::fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        std::fs::write(fixture.join(".draftsman/manifest.json"), b"{}").unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings()[0].code(), "NOT_IMPLEMENTED");
    }
}
