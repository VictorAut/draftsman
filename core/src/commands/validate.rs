//! The `validate` command body: the normative no-manifest and non-regular
//! edges, with the honest not-implemented boundary beyond (architecture
//! §11.5 pinned edge 2; the manifest-present case is a temporary boundary).

use crate::commands::{
    Context, ManifestProbe, Run, failure_envelope, human, not_implemented_finding,
    not_initialised_finding, prelude,
};
use crate::envelope::Envelope;
use crate::exit::ExitCategory;
use crate::handshake::ContractRange;

pub fn run(raw_root: &std::ffi::OsStr, range: Option<ContractRange>) -> Run {
    let context = match prelude("validate", raw_root, range) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    human(&body(context))
}

fn body(context: Context) -> Envelope {
    let root_text = context.root.to_string_lossy().into_owned();
    match context.probe {
        ManifestProbe::Absent => {
            // No manifest is not a precondition gate: informational.
            Envelope::success("validate", Some(root_text), vec![not_initialised_finding()])
        }
        ManifestProbe::NotRegular => {
            let finding = crate::commands::non_regular_manifest_finding(
                &context.root.join(".draftsman").join("manifest.json"),
            );
            failure_envelope(
                "validate",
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
                "validate",
                Some(context.root),
                ExitCategory::OperationalFailure,
                true,
                vec![finding],
            )
        }
        ManifestProbe::Present => {
            let finding = not_implemented_finding("validate");
            failure_envelope(
                "validate",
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
    fn no_manifest_is_success_with_the_informational_finding() {
        let fixture = unique_dir("validate-absent");
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "success");
        assert_eq!(run.envelope.exit_category(), ExitCategory::Success);
        assert_eq!(run.envelope.project_root(), fixture.to_str());
        assert_eq!(run.envelope.findings().len(), 1);
        assert_eq!(run.envelope.findings()[0].code(), "NOT_INITIALISED");
        assert_eq!(run.envelope.findings()[0].severity(), "info");
    }

    #[test]
    fn non_regular_manifest_fails_operationally() {
        let fixture = unique_dir("validate-nonregular");
        std::fs::create_dir_all(fixture.join(".draftsman/manifest.json")).unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings()[0].domain(), "filesystem");
        assert_eq!(
            run.envelope.findings()[0].code(),
            "NON_REGULAR_CANONICAL_PATH"
        );
    }

    #[test]
    fn present_manifest_hits_the_not_implemented_boundary() {
        let fixture = unique_dir("validate-present");
        std::fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        std::fs::write(fixture.join(".draftsman/manifest.json"), b"{}").unwrap();
        let run = run(fixture.as_os_str(), None);
        assert_eq!(run.envelope.outcome().as_str(), "failure");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings()[0].code(), "NOT_IMPLEMENTED");
        assert!(run.envelope.findings()[0].message().contains("validate"));
    }
}
