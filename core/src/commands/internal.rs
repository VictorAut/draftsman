//! The hidden internal subcommand (architecture §8.4): `init` runs the
//! staged, manifest-last initialisation engine.

use std::ffi::OsStr;
use std::path::PathBuf;

use draftsman_core::init::{InitParams, run as run_init_engine};

use crate::commands::prelude;
use crate::envelope::Envelope;
use crate::exit::ExitCategory;

/// The `init` body (§8.4): the shared prelude, then the initialisation
/// engine with the two staged input paths. The engine never touches either
/// input on a refusal path.
pub fn run_init(raw_root: &OsStr, glossary_file: PathBuf, governance_file: PathBuf) -> Envelope {
    let context = match prelude("init", raw_root) {
        Ok(context) => context,
        Err(envelope) => return *envelope,
    };
    let params = InitParams {
        root: context.root.clone(),
        glossary_path: glossary_file,
        governance_path: governance_file,
    };
    let outcome = run_init_engine(params);
    let root_text = context.root.to_string_lossy().into_owned();
    match outcome.exit {
        ExitCategory::Success => Envelope::success("init", Some(root_text), outcome.findings),
        category => Envelope::failure("init", Some(root_text), category, outcome.findings),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::{cleanup, unique_dir};

    #[test]
    fn init_reports_the_refusal_before_reading_either_input() {
        // The refusal checks precede the input reads: the invocation passes
        // nonexistent input paths, and the pre-existing canonical file
        // refusal is reported instead of an unreadable-input failure.
        let fixture = unique_dir("internal-init-refusal");
        std::fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        std::fs::write(fixture.join(".draftsman/glossary.md"), b"prior").unwrap();
        let missing_glossary = fixture.join("absent-glossary.md");
        let missing_governance = fixture.join("absent-governance.md");
        let run = run_init(fixture.as_os_str(), missing_glossary, missing_governance);
        assert_eq!(run.command(), "init");
        assert_eq!(run.exit_category(), ExitCategory::InvocationFailure);
        assert_eq!(run.findings()[0].code(), "ALREADY_EXISTS");
        assert!(run.project_root().is_some());
        cleanup(&fixture);
    }
}
