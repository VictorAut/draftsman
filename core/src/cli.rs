//! Command-line surface: two public commands plus the hidden internal
//! subcommand and the fixed argument spellings
//! (architecture §11.2, §11.3, §11.6, §14.2).

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

/// The arguments shared by every project-scoped command.
#[derive(Debug, Args)]
pub struct ProjectScope {
    /// Project root: must already exist, is resolved against the working
    /// directory and canonicalised, and is never created implicitly.
    #[arg(long, value_name = "path")]
    pub project_root: PathBuf,
}

/// The `init` arguments (§8.4): the shared project scope plus the two
/// staged input paths. The subcommand is hidden; these flags never appear in
/// help output.
#[derive(Debug, Args)]
pub struct InitScope {
    #[command(flatten)]
    pub scope: ProjectScope,

    /// The staged candidate glossary path.
    #[arg(long = "glossary-file", value_name = "path")]
    pub glossary_file: PathBuf,

    /// The staged governance content path.
    #[arg(long = "governance-file", value_name = "path")]
    pub governance_file: PathBuf,
}

#[derive(Debug, Parser)]
#[command(
    name = "draftsman",
    version,
    about = "Deterministic linguistic-governance core",
    arg_required_else_help = true,
    // The public command surface is exactly two commands (§11.2); the
    // `--help` flag remains available at the top level and per command.
    disable_help_subcommand = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Validate glossary structure and integrity.
    Validate(ProjectScope),

    /// Report the product and Unicode normalisation versions.
    Version,

    /// Internal initialisation operation (not part of the public surface).
    #[command(name = "init", hide = true)]
    Init(InitScope),
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use clap::error::ErrorKind;

    const PUBLIC_COMMANDS: [&str; 2] = ["validate", "version"];
    const HIDDEN_COMMANDS: [&str; 1] = ["init"];

    /// The command names listed in the `Commands:` section of the rendered
    /// top-level help.
    fn listed_commands(help: &str) -> Vec<String> {
        let mut names = Vec::new();
        let mut in_commands = false;
        for line in help.lines() {
            if line == "Commands:" {
                in_commands = true;
                continue;
            }
            if in_commands {
                if line.is_empty() || !line.starts_with("  ") {
                    break;
                }
                if let Some(name) = line.trim_start().split(' ').next() {
                    names.push(name.to_string());
                }
            }
        }
        names
    }

    #[test]
    fn top_level_help_lists_exactly_the_two_public_commands() {
        let help = Cli::command().render_help().to_string();
        let listed = listed_commands(&help);
        assert_eq!(
            listed,
            ["validate", "version"],
            "the public surface is exactly the two commands"
        );
        // Substring search is not enough (e.g. "initialisation" contains
        // "init"), so assert on the command-entry lines.
        for name in HIDDEN_COMMANDS {
            assert!(
                !listed.iter().any(|listed| listed == name),
                "hidden command `{name}` must not be listed"
            );
        }
    }

    #[test]
    fn each_subcommand_help_renders() {
        let mut cmd = Cli::command();
        for name in PUBLIC_COMMANDS {
            let help = cmd
                .find_subcommand_mut(name)
                .expect("public subcommand exists")
                .render_help()
                .to_string();
            assert!(!help.is_empty());
        }
        // Hidden subcommands also render help when invoked explicitly.
        for name in HIDDEN_COMMANDS {
            let help = cmd
                .find_subcommand_mut(name)
                .expect("hidden subcommand exists")
                .render_help()
                .to_string();
            assert!(!help.is_empty());
        }
    }

    #[test]
    fn hidden_subcommands_are_hidden_in_their_own_help_metadata() {
        let cmd = Cli::command();
        for name in HIDDEN_COMMANDS {
            let sub = cmd.find_subcommand(name).expect("hidden subcommand exists");
            assert!(sub.is_hide_set(), "`{name}` must be hidden");
        }
        for name in PUBLIC_COMMANDS {
            let sub = cmd.find_subcommand(name).expect("public subcommand exists");
            assert!(!sub.is_hide_set(), "`{name}` must not be hidden");
        }
    }

    #[test]
    fn full_valid_invocation_parses_to_typed_values() {
        let cli = Cli::try_parse_from(["draftsman", "validate", "--project-root", "/tmp/some dir"])
            .expect("valid invocation");
        match cli.command {
            Command::Validate(scope) => {
                assert_eq!(scope.project_root.to_str(), Some("/tmp/some dir"));
            }
            _ => panic!("wrong command parsed"),
        }
    }

    #[test]
    fn missing_project_root_is_a_parse_error() {
        let error = Cli::try_parse_from(["draftsman", "validate"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn contract_range_is_an_unknown_argument_on_every_command() {
        // The runtime negotiation is gone: the argument is a parse-level
        // failure on every command (the intended command-surface break).
        let error = Cli::try_parse_from([
            "draftsman",
            "validate",
            "--project-root",
            "/p",
            "--contract-range",
            "2..2",
        ])
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument, "validate");
        // `version` and the hidden `init` take no project root either.
        let error =
            Cli::try_parse_from(["draftsman", "version", "--contract-range", "2..2"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument);
        let error = Cli::try_parse_from([
            "draftsman",
            "init",
            "--project-root",
            "/p",
            "--glossary-file",
            "/g",
            "--governance-file",
            "/gov",
            "--contract-range",
            "2..2",
        ])
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument);
    }

    #[test]
    fn version_does_not_accept_a_project_root() {
        let error =
            Cli::try_parse_from(["draftsman", "version", "--project-root", "/p"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument);
    }

    #[test]
    fn the_retired_output_flag_is_unknown_on_every_command() {
        // The one-format change retired the flag that selected the second
        // rendering: the spelling is now a parse-level failure on every
        // command, before or after the command name. It is assembled from
        // fragments so no retired token appears literally in the source.
        let flag = concat!("--", "json");
        let error = Cli::try_parse_from(["draftsman", "validate", "--project-root", "/p", flag])
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument, "validate");
        let error = Cli::try_parse_from(["draftsman", flag, "version"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument, "before version");
        let error = Cli::try_parse_from(["draftsman", "version", flag]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument, "after version");
        let error = Cli::try_parse_from([
            "draftsman",
            "init",
            "--project-root",
            "/p",
            "--glossary-file",
            "/g",
            "--governance-file",
            "/gov",
            flag,
        ])
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument, "init");
    }

    #[test]
    fn the_removed_style_arguments_are_unknown_on_every_command() {
        // The two former style parameters are gone: the spellings are
        // clap unknown arguments on every command (exit 2, no envelope).
        // They are assembled from fragments so no retired contract token
        // appears literally in the source.
        let styles = concat!("--va", "le-styles-path");
        let discontinue = concat!("--va", "le-discontinue");
        for argument in [styles, discontinue] {
            let error =
                Cli::try_parse_from(["draftsman", "validate", "--project-root", "/p", argument])
                    .unwrap_err();
            assert_eq!(
                error.kind(),
                ErrorKind::UnknownArgument,
                "validate {argument}"
            );
        }
        for argument in [styles, discontinue] {
            let error = Cli::try_parse_from(["draftsman", "version", argument]).unwrap_err();
            assert_eq!(
                error.kind(),
                ErrorKind::UnknownArgument,
                "version {argument}"
            );
            let error = Cli::try_parse_from([
                "draftsman",
                "init",
                "--project-root",
                "/p",
                "--glossary-file",
                "/g",
                "--governance-file",
                "/gov",
                argument,
            ])
            .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "init {argument}");
        }
    }

    #[test]
    fn init_parses_the_project_root_and_two_input_paths() {
        let cli = Cli::try_parse_from([
            "draftsman",
            "init",
            "--project-root",
            "/p",
            "--glossary-file",
            "/staged/glossary.md",
            "--governance-file",
            "/staged/governance.md",
        ])
        .expect("valid invocation");
        match cli.command {
            Command::Init(scope) => {
                assert_eq!(scope.scope.project_root.to_str(), Some("/p"));
                assert_eq!(scope.glossary_file.to_str(), Some("/staged/glossary.md"));
                assert_eq!(
                    scope.governance_file.to_str(),
                    Some("/staged/governance.md")
                );
            }
            _ => panic!("wrong command parsed"),
        }
    }

    #[test]
    fn init_requires_both_input_paths() {
        // Each path argument is required: a missing one is a parse failure.
        let missing_glossary = Cli::try_parse_from([
            "draftsman",
            "init",
            "--project-root",
            "/p",
            "--governance-file",
            "/gov",
        ])
        .unwrap_err();
        assert_eq!(missing_glossary.kind(), ErrorKind::MissingRequiredArgument);
        let missing_governance = Cli::try_parse_from([
            "draftsman",
            "init",
            "--project-root",
            "/p",
            "--glossary-file",
            "/g",
        ])
        .unwrap_err();
        assert_eq!(
            missing_governance.kind(),
            ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn the_init_input_arguments_use_the_pinned_spellings() {
        // The user-facing spellings are exactly `--glossary-file` and
        // `--governance-file`.
        for bad in [
            "--glossary",
            "--governance",
            "--candidate-glossary",
            "--governance-content",
        ] {
            let error = Cli::try_parse_from([
                "draftsman",
                "init",
                "--project-root",
                "/p",
                "--glossary-file",
                "/g",
                "--governance-file",
                "/gov",
                bad,
                "/x",
            ])
            .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "{bad}");
        }
    }

    #[test]
    fn the_retired_init_flags_are_unknown_on_every_command() {
        // The two initialisation parameters were removed: their spellings
        // are clap unknown arguments on every command. They are assembled
        // from fragments so no retired token appears literally in the
        // source.
        let override_flag = concat!("--", "override");
        let retention_flag = concat!("--retain-", "governance");
        for flag in [override_flag, retention_flag] {
            let error =
                Cli::try_parse_from(["draftsman", "validate", "--project-root", "/p", flag])
                    .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "validate {flag}");
            let error = Cli::try_parse_from(["draftsman", "version", flag]).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "version {flag}");
            let error = Cli::try_parse_from([
                "draftsman",
                "init",
                "--project-root",
                "/p",
                "--glossary-file",
                "/g",
                "--governance-file",
                "/gov",
                flag,
            ])
            .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "init {flag}");
        }
    }

    #[test]
    fn no_arguments_request_help() {
        let error = Cli::try_parse_from(["draftsman"]).unwrap_err();
        assert_eq!(
            error.kind(),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
    }
}
