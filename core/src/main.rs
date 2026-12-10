//! Entry point: parse → dispatch → explicit exit-code mapping
//! (architecture §11.5, §11.6).

mod cli;
mod commands;
mod generate;
mod root;

// The shared envelope and exit modules are library code (the init engine is
// a library surface); the binary consumes them through the library crate.
// The root-level imports keep every `crate::<name>` path inside the command
// modules resolving unchanged.
use draftsman_core::{envelope, exit};

use std::io::Write;
use std::process::ExitCode;

use clap::Parser;
use clap::error::ErrorKind;

use crate::cli::{Cli, Command};

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return handle_parse_error(error),
    };

    let envelope = match cli.command {
        Command::Version => commands::version::run(),
        Command::Validate(scope) => commands::validate::run(scope.project_root.as_os_str()),
        Command::Generate(scope) => commands::generate::run(scope.project_root.as_os_str()),
        Command::Status(scope) => commands::status::run(scope.project_root.as_os_str()),
        Command::Init(scope) => {
            let root = scope.scope.project_root;
            commands::internal::run_init(
                root.as_os_str(),
                scope.glossary_file,
                scope.governance_file,
                scope.override_,
                scope.retain_governance,
            )
        }
    };

    // Stream discipline: the envelope is the only output format and always
    // goes to stdout, including envelopes that report a failure.
    write_stdout(&envelope.to_json());
    ExitCode::from(envelope.exit_category().code() as u8)
}

fn write_stdout(text: &str) {
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    let _ = lock.write_all(text.as_bytes());
    let _ = lock.flush();
}

fn write_stderr(text: &str) {
    let stderr = std::io::stderr();
    let mut lock = stderr.lock();
    let _ = lock.write_all(text.as_bytes());
    let _ = lock.flush();
}

/// Parse-level failures produce no envelope: the rendered clap error goes to
/// stderr and the process exits with the `invocation_failure` code. Help and
/// version requests exit successfully on stdout. The mapping is explicit;
/// clap's default exit behaviour is never relied on.
fn handle_parse_error(error: clap::error::Error) -> ExitCode {
    let kind = error.kind();
    let rendered = error.render().to_string();
    match kind {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            write_stdout(&rendered);
            ExitCode::SUCCESS
        }
        // Every other parse-level failure, including no arguments (the
        // top-level help is then the error message).
        _ => {
            write_stderr(&rendered);
            ExitCode::from(exit::ExitCategory::InvocationFailure.code() as u8)
        }
    }
}
