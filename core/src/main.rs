//! Entry point: parse → dispatch → explicit exit-code mapping
//! (architecture §11.5, §11.6).

mod cli;
mod commands;
mod generate;
mod output;
mod root;

// The shared envelope, exit, handshake and staging modules are library
// code (the init engine is a library surface); the binary consumes them
// through the library crate. The root-level imports keep every
// `crate::<name>` path inside the command modules resolving unchanged.
use draftsman_core::{envelope, exit, handshake, staging};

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

    let run = match cli.command {
        Command::Version(scope) => commands::version::run(scope.contract_range),
        Command::Validate(scope) => {
            commands::validate::run(scope.project_root.as_os_str(), scope.contract_range)
        }
        Command::Generate(scope) => commands::generate::run(
            scope.scope.project_root.as_os_str(),
            scope.scope.contract_range,
            scope.vale_styles_path,
            scope.vale_discontinue,
        ),
        Command::Status(scope) => {
            commands::status::run(scope.project_root.as_os_str(), scope.contract_range)
        }
        Command::Init(scope) => commands::internal::run_init(
            scope.scope.project_root.as_os_str(),
            scope.scope.contract_range,
            scope.override_,
            scope.retain_governance,
        ),
        Command::Migrate(scope) => commands::internal::run_migrate(
            &scope.paths,
            scope.scope.project_root.as_os_str(),
            scope.scope.contract_range,
        ),
        Command::Verify(scope) => commands::verify::run(
            &scope.staged_copy,
            scope.scope.project_root.as_os_str(),
            scope.scope.contract_range,
        ),
    };

    write_output(&run, cli.json);
    ExitCode::from(run.exit_code() as u8)
}

/// Stream discipline: JSON envelopes go to stdout always; human output goes
/// to stdout on success and stderr on failure.
fn write_output(run: &commands::Run, json: bool) {
    if json {
        write_stdout(&run.envelope.to_pretty());
    } else if run.envelope.outcome().as_str() == "success" {
        write_stdout(&run.human);
    } else {
        write_stderr(&run.human);
    }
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
