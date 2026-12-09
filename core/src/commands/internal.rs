//! The hidden internal subcommand (architecture §8.4): `init` runs the
//! staged, manifest-last initialisation engine.

use std::ffi::OsStr;
use std::path::PathBuf;

use draftsman_core::init::{InitParams, run as run_init_engine};

use crate::commands::{Run, compatibility, human, prelude};
use crate::envelope::Envelope;
use crate::exit::ExitCategory;

/// The `init` body (§8.4): the shared prelude, then the initialisation
/// engine with the two staged input paths. The engine never touches either
/// input on a refusal path.
pub fn run_init(
    raw_root: &OsStr,
    glossary_file: PathBuf,
    governance_file: PathBuf,
    override_: bool,
    retain_governance: bool,
) -> Run {
    let context = match prelude("init", raw_root) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    let params = InitParams {
        root: context.root.clone(),
        glossary_path: glossary_file,
        governance_path: governance_file,
        override_,
        retention: retain_governance,
    };
    let outcome = run_init_engine(params);
    let root_text = context.root.to_string_lossy().into_owned();
    let envelope = match outcome.exit {
        ExitCategory::Success => Envelope::success("init", Some(root_text), outcome.findings),
        category => Envelope::failure("init", Some(root_text), category, outcome.findings),
    }
    .with_compatibility(compatibility());
    human(&envelope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::unique_dir;

    #[test]
    fn init_reports_the_parameter_refusal_before_reading_either_input() {
        // The refusal checks precede the input reads: the invocation passes
        // nonexistent input paths, and the retention-without-override
        // refusal is reported instead of an unreadable-input failure.
        let fixture = unique_dir("internal-init-refusal");
        let missing_glossary = fixture.join("absent-glossary.md");
        let missing_governance = fixture.join("absent-governance.md");
        let run = run_init(
            fixture.as_os_str(),
            missing_glossary,
            missing_governance,
            false,
            true,
        );
        assert_eq!(run.envelope.command(), "init");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::InvocationFailure
        );
        assert_eq!(
            run.envelope.findings()[0].code(),
            "RETENTION_REQUIRES_OVERRIDE"
        );
        let value = serde_json::to_value(&run.envelope).unwrap();
        assert!(value["compatibility"].is_object());
        assert!(value.get("artefacts").is_none());
        assert!(value.get("generation").is_none());
    }
}
