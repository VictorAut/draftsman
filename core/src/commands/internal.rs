//! The hidden internal subcommands (architecture §8.4, §15.3): `init`
//! runs the staged, manifest-last initialisation engine; `migrate` runs
//! the approved-migration engine with the shipped registry and the shipped
//! (empty) migration table; the `verify` operation (§9.3) has its own
//! module.

use std::ffi::OsStr;
use std::io;
use std::time::Duration;

use draftsman_core::init::write::FailurePoint as InitFailurePoint;
use draftsman_core::init::{InitParams, run as run_init_engine};
use draftsman_core::migrate::{self, MIGRATIONS, MigrateDeps, MigrateParams};

use crate::commands::{Run, compatibility, human, prelude};
use crate::envelope::Envelope;
use crate::exit::ExitCategory;
use crate::handshake::ContractRange;

/// The production budget of the advisory trailing read (§8.4): a bounded
/// 1-byte read on a helper thread waits this long for data before
/// concluding that no trailing bytes are immediately available. A
/// conforming adapter closes standard input after the second stream, so
/// the read returns end-of-stream immediately and the budget costs
/// nothing in the expected case.
const TRAILING_READ_BUDGET: Duration = Duration::from_millis(250);

/// The process standard input as the transport source (§8.4): a Send
/// wrapper over the shared stdin lock, since the advisory trailing read
/// moves the source to a helper thread. Each read acquires the shared
/// stdin lock, whose buffer persists across calls, so no byte is lost
/// between reads.
struct StdinTransport;

impl io::Read for StdinTransport {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        std::io::stdin().lock().read(buf)
    }
}

/// The `init` body (§8.4): the shared prelude, then the initialisation
/// engine with the standard input as its transport source. The engine
/// never touches standard input on a refusal path.
pub fn run_init(
    raw_root: &OsStr,
    range: Option<ContractRange>,
    override_: bool,
    retain_governance: bool,
) -> Run {
    let context = match prelude("init", raw_root, range) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    let verdict = range.is_none_or(|r| r.verdict());
    let params = InitParams {
        root: context.root.clone(),
        stdin: Box::new(StdinTransport),
        override_,
        retention: retain_governance,
        trailing_budget: TRAILING_READ_BUDGET,
        failure_point: InitFailurePoint::None,
    };
    let outcome = run_init_engine(params);
    let root_text = context.root.to_string_lossy().into_owned();
    let envelope = match outcome.exit {
        ExitCategory::Success => Envelope::success("init", Some(root_text), outcome.findings),
        category => Envelope::failure("init", Some(root_text), category, outcome.findings),
    }
    .with_compatibility(compatibility(verdict));
    human(&envelope)
}

/// The `migrate` body (§15.3): the shared prelude, then the
/// approved-migration engine with the shipped validator registry, the
/// shipped (empty) migration table and no injected failure. The engine's
/// injection seam exists only at its own API — the command layer has no
/// injection path, so the shipped binary can never perform a migration.
pub fn run_migrate(
    paths: &[std::path::PathBuf],
    raw_root: &OsStr,
    range: Option<ContractRange>,
) -> Run {
    let context = match prelude("migrate", raw_root, range) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    let verdict = range.is_none_or(|r| r.verdict());
    let params = MigrateParams {
        root: context.root.clone(),
        inputs: paths.to_vec(),
    };
    let deps = MigrateDeps {
        registry: draftsman_core::manifest::registry::shipped(),
        steps: MIGRATIONS,
        failure: migrate::FailurePoint::None,
    };
    let outcome = migrate::run(&params, &deps);
    let root_text = context.root.to_string_lossy().into_owned();
    let envelope = match outcome.exit {
        ExitCategory::Success => Envelope::success("migrate", Some(root_text), outcome.findings),
        category => Envelope::failure("migrate", Some(root_text), category, outcome.findings),
    }
    .with_compatibility(compatibility(verdict));
    human(&envelope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::unique_dir;

    #[test]
    fn migrate_reports_a_missing_named_manifest_input() {
        // The manifest is always a named input; on a project without one
        // the pinned missing-input refusal is the first finding.
        let fixture = unique_dir("internal-migrate");
        let manifest = fixture.join(".draftsman/manifest.json");
        let run = run_migrate(std::slice::from_ref(&manifest), fixture.as_os_str(), None);
        assert_eq!(run.envelope.command(), "migrate");
        assert_eq!(
            run.envelope.exit_category(),
            ExitCategory::InvocationFailure
        );
        assert_eq!(run.envelope.findings()[0].code(), "MIGRATION_INPUT_MISSING");
        assert_eq!(run.envelope.findings()[0].domain(), "manifest");
        assert_eq!(run.envelope.project_root(), fixture.to_str());
        let value = serde_json::to_value(&run.envelope).unwrap();
        // Presence table: compatibility present, artefacts and generation absent.
        assert!(value["compatibility"].is_object());
        assert!(value.get("artefacts").is_none());
        assert!(value.get("generation").is_none());
    }

    #[test]
    fn migrate_still_fails_the_handshake() {
        let fixture = unique_dir("internal-handshake");
        let run = run_migrate(
            &[fixture.join(".draftsman/manifest.json")],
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

    #[test]
    fn init_reports_the_parameter_refusal_before_reading_stdin() {
        // The refusal checks precede frame parsing: the run completes
        // without consuming the process standard input.
        let fixture = unique_dir("internal-init-refusal");
        let run = run_init(fixture.as_os_str(), None, false, true);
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
