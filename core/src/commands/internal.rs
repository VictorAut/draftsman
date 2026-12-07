//! The hidden internal subcommands `init`, `migrate` and `verify`
//! (architecture §8.4, §9.3, §15.3). They are functional dispatch targets
//! that run the shared prelude; their bodies are the honest
//! not-implemented boundary and are replaced by later core capabilities
//! without touching the CLI structure.

use crate::commands::{Run, failure_envelope, human, not_implemented_finding, prelude};
use crate::exit::ExitCategory;
use crate::handshake::ContractRange;

pub fn run(command: &'static str, raw_root: &std::ffi::OsStr, range: Option<ContractRange>) -> Run {
    let context = match prelude(command, raw_root, range) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    let envelope = failure_envelope(
        command,
        Some(context.root),
        ExitCategory::OperationalFailure,
        true,
        vec![not_implemented_finding(command)],
    );
    human(&envelope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::unique_dir;

    #[test]
    fn init_runs_the_prelude_and_reports_not_implemented() {
        let fixture = unique_dir("internal-init");
        let run = run("init", fixture.as_os_str(), None);
        assert_eq!(run.envelope.command(), "init");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::OperationalFailure
        );
        assert_eq!(run.envelope.findings()[0].code(), "NOT_IMPLEMENTED");
        assert_eq!(run.envelope.project_root(), fixture.to_str());
        let value = serde_json::to_value(&run.envelope).unwrap();
        // Presence table: compatibility present, artefacts and generation absent.
        assert!(value["compatibility"].is_object());
        assert!(value.get("artefacts").is_none());
        assert!(value.get("generation").is_none());
    }

    #[test]
    fn migrate_and_verify_use_their_fixed_command_values() {
        let fixture = unique_dir("internal-others");
        let migrate = run("migrate", fixture.as_os_str(), None);
        assert_eq!(migrate.envelope.command(), "migrate");
        let verify = run("verify", fixture.as_os_str(), None);
        assert_eq!(verify.envelope.command(), "verify");
    }

    #[test]
    fn internal_stubs_still_fail_the_handshake() {
        let fixture = unique_dir("internal-handshake");
        let run = run(
            "init",
            fixture.as_os_str(),
            Some(ContractRange { min: 2, max: 3 }),
        );
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::InvocationFailure
        );
        assert_eq!(
            run.envelope.findings()[0].code(),
            "UNSUPPORTED_CONTRACT_VERSION"
        );
    }
}
