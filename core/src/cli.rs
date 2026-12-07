//! Command-line surface: four public commands plus the hidden internal
//! subcommands, the fixed argument spellings, and the global JSON flag
//! (architecture §11.2, §11.3, §11.6, §14.2).

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::handshake::{ContractRange, RangeError};

/// Parses a contract-range value: `<min>..<max>` or a single integer (the
/// degenerate range). Malformed syntax is a clap value-validation error.
fn parse_contract_range(value: &str) -> Result<ContractRange, RangeError> {
    ContractRange::parse(value)
}

/// The arguments shared by every project-scoped command.
#[derive(Debug, Args)]
pub struct ProjectScope {
    /// Project root: must already exist, is resolved against the working
    /// directory and canonicalised, and is never created implicitly.
    #[arg(long, value_name = "path")]
    pub project_root: PathBuf,

    /// Inclusive closed range of supported core contract versions, given as
    /// `min..max` or a single integer.
    #[arg(long, value_name = "min..max", value_parser = parse_contract_range)]
    pub contract_range: Option<ContractRange>,
}

/// The `--contract-range` argument alone, for `version` (which takes no
/// project root but still reports the handshake verdict, §11.10).
#[derive(Debug, Args)]
pub struct VersionScope {
    #[arg(long, value_name = "min..max", value_parser = parse_contract_range)]
    pub contract_range: Option<ContractRange>,
}

/// The `generate` arguments (§11.3, §13.2): the shared project scope plus
/// the two Vale parameters — the style directory target (passed when Vale
/// artefacts are first generated and whenever the effective `StylesPath`
/// changes) and the discontinuation flag.
#[derive(Debug, Args)]
pub struct GenerateScope {
    #[command(flatten)]
    pub scope: ProjectScope,

    /// The Vale style directory target, absolute or project-root-relative;
    /// relative paths resolve against the canonical project root.
    #[arg(long, value_name = "dir")]
    pub vale_styles_path: Option<PathBuf>,

    /// Discontinue the recorded Vale state: remove each recorded Vale
    /// artefact whose content still matches its recorded hash.
    #[arg(long)]
    pub vale_discontinue: bool,
}

/// The `init` arguments (§8.4): the shared project scope plus the two
/// initialisation parameters. The subcommand is hidden; these flags never
/// appear in help output.
#[derive(Debug, Args)]
pub struct InitScope {
    #[command(flatten)]
    pub scope: ProjectScope,

    /// Permit overwriting pre-existing canonical files with the handed
    /// content; never lifts the valid-initialised-manifest refusal.
    #[arg(long = "override")]
    pub override_: bool,

    /// Retain the pre-existing governance file: stream 2 is the retained
    /// governance content.
    #[arg(long)]
    pub retain_governance: bool,
}

/// The `migrate` arguments (§15.3): the positional canonical paths naming
/// the canonical files in place — the operation's file scope handed over
/// explicitly — plus the shared project scope. The subcommand is hidden;
/// these arguments never appear in help output.
#[derive(Debug, Args)]
pub struct MigrateScope {
    /// The canonical files in place, each resolving to one of the three
    /// canonical paths under the project root; never staged copies, never
    /// standard input.
    #[arg(value_name = "canonical-path", required = true, num_args(1..))]
    pub paths: Vec<PathBuf>,

    #[command(flatten)]
    pub scope: ProjectScope,
}

/// The `verify` arguments (§9.3): the staged pre-edit copy — verify's single
/// primary operand — plus the shared project scope.
#[derive(Debug, Args)]
pub struct VerifyScope {
    /// The staged pre-edit copy to compare against the authoritative
    /// glossary. Relative paths resolve against the project root.
    #[arg(value_name = "staged-copy")]
    pub staged_copy: PathBuf,

    #[command(flatten)]
    pub scope: ProjectScope,
}

#[derive(Debug, Parser)]
#[command(
    name = "draftsman",
    version,
    about = "Deterministic linguistic-governance core",
    arg_required_else_help = true,
    // The public command surface is exactly four commands (§11.2); the
    // `--help` flag remains available at the top level and per command.
    disable_help_subcommand = true
)]
pub struct Cli {
    /// Emit the JSON contract envelope on stdout.
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Validate glossary structure and integrity.
    Validate(ProjectScope),

    /// Validate the glossary, then regenerate stale artefacts.
    Generate(GenerateScope),

    /// Report initialisation, compatibility and artefact state.
    Status(ProjectScope),

    /// Report core version and compatibility information.
    Version(VersionScope),

    /// Internal initialisation operation (not part of the public surface).
    #[command(name = "init", hide = true)]
    Init(InitScope),

    /// Internal approved-migration operation (not part of the public surface).
    #[command(name = "migrate", hide = true)]
    Migrate(MigrateScope),

    /// Internal glossary-verification operation (not part of the public surface).
    #[command(name = "verify", hide = true)]
    Verify(VerifyScope),
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use clap::error::ErrorKind;

    const PUBLIC_COMMANDS: [&str; 4] = ["validate", "generate", "status", "version"];
    const HIDDEN_COMMANDS: [&str; 3] = ["init", "migrate", "verify"];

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
    fn top_level_help_lists_exactly_the_four_public_commands() {
        let help = Cli::command().render_help().to_string();
        let listed = listed_commands(&help);
        assert_eq!(
            listed,
            ["validate", "generate", "status", "version"],
            "the public surface is exactly the four commands"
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
        let cli = Cli::try_parse_from([
            "draftsman",
            "--json",
            "validate",
            "--project-root",
            "/tmp/some dir",
            "--contract-range",
            "1..3",
        ])
        .expect("valid invocation");
        assert!(cli.json);
        match cli.command {
            Command::Validate(scope) => {
                assert_eq!(scope.project_root.to_str(), Some("/tmp/some dir"));
                assert_eq!(scope.contract_range, Some(ContractRange { min: 1, max: 3 }));
            }
            _ => panic!("wrong command parsed"),
        }
    }

    #[test]
    fn json_flag_is_accepted_before_or_after_the_subcommand() {
        let after = Cli::try_parse_from(["draftsman", "status", "--json", "--project-root", "/p"])
            .expect("flag after subcommand");
        assert!(after.json);
        let before = Cli::try_parse_from(["draftsman", "--json", "status", "--project-root", "/p"])
            .expect("flag before subcommand");
        assert!(before.json);
    }

    #[test]
    fn missing_project_root_is_a_parse_error() {
        let error = Cli::try_parse_from(["draftsman", "validate"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn malformed_contract_range_is_a_value_validation_error() {
        for bad in ["a..b", "3..2", "..2", "1..", "x", ""] {
            let error = Cli::try_parse_from([
                "draftsman",
                "validate",
                "--project-root",
                "/p",
                "--contract-range",
                bad,
            ])
            .unwrap_err();
            assert_eq!(
                error.kind(),
                ErrorKind::ValueValidation,
                "range `{bad}` must be rejected"
            );
        }
    }

    #[test]
    fn version_does_not_accept_a_project_root() {
        let error =
            Cli::try_parse_from(["draftsman", "version", "--project-root", "/p"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument);
    }

    #[test]
    fn version_accepts_the_contract_range() {
        let cli = Cli::try_parse_from(["draftsman", "version", "--contract-range", "2"])
            .expect("version accepts a range");
        match cli.command {
            Command::Version(scope) => {
                assert_eq!(scope.contract_range, Some(ContractRange { min: 2, max: 2 }));
            }
            _ => panic!("wrong command parsed"),
        }
    }

    #[test]
    fn verify_parses_the_staged_copy_positionally_with_the_project_scope() {
        let cli = Cli::try_parse_from([
            "draftsman",
            "verify",
            ".draftsman-staging/agent/pre-edit",
            "--project-root",
            "/p",
        ])
        .expect("valid verify invocation");
        match cli.command {
            Command::Verify(scope) => {
                assert_eq!(
                    scope.staged_copy.to_str(),
                    Some(".draftsman-staging/agent/pre-edit")
                );
                assert_eq!(scope.scope.project_root.to_str(), Some("/p"));
                assert_eq!(scope.scope.contract_range, None);
            }
            _ => panic!("wrong command parsed"),
        }
    }

    #[test]
    fn generate_parses_vale_styles_path() {
        let cli = Cli::try_parse_from([
            "draftsman",
            "generate",
            "--project-root",
            "/p",
            "--vale-styles-path",
            "styles",
        ])
        .expect("valid invocation");
        match cli.command {
            Command::Generate(scope) => {
                assert_eq!(
                    scope.vale_styles_path.as_ref().map(|path| path.to_str()),
                    Some(Some("styles"))
                );
                assert!(!scope.vale_discontinue);
            }
            _ => panic!("wrong command parsed"),
        }
    }

    #[test]
    fn generate_parses_vale_discontinue_flag() {
        let cli = Cli::try_parse_from([
            "draftsman",
            "generate",
            "--project-root",
            "/p",
            "--vale-discontinue",
        ])
        .expect("valid invocation");
        match cli.command {
            Command::Generate(scope) => {
                assert!(scope.vale_discontinue);
                assert!(scope.vale_styles_path.is_none());
            }
            _ => panic!("wrong command parsed"),
        }
    }

    #[test]
    fn vale_arguments_rejected_on_other_commands() {
        // The two Vale parameters belong to `generate` only (§13.2).
        for command in ["validate", "status"] {
            let error = Cli::try_parse_from([
                "draftsman",
                command,
                "--project-root",
                "/p",
                "--vale-styles-path",
                "styles",
            ])
            .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "{command}");
            let error = Cli::try_parse_from([
                "draftsman",
                command,
                "--project-root",
                "/p",
                "--vale-discontinue",
            ])
            .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "{command}");
        }
    }

    #[test]
    fn generate_help_documents_both_arguments() {
        let mut cmd = Cli::command();
        let help = cmd
            .find_subcommand_mut("generate")
            .expect("generate exists")
            .render_help()
            .to_string();
        assert!(help.contains("--vale-styles-path"), "{help}");
        assert!(help.contains("--vale-discontinue"), "{help}");
    }

    #[test]
    fn init_parses_the_override_and_retention_flags() {
        let cli = Cli::try_parse_from([
            "draftsman",
            "init",
            "--project-root",
            "/p",
            "--override",
            "--retain-governance",
        ])
        .expect("valid invocation");
        match cli.command {
            Command::Init(scope) => {
                assert!(scope.override_);
                assert!(scope.retain_governance);
                assert_eq!(scope.scope.project_root.to_str(), Some("/p"));
            }
            _ => panic!("wrong command parsed"),
        }
    }

    #[test]
    fn the_init_flags_belong_to_init_only() {
        for command in ["validate", "generate", "status", "migrate"] {
            let error =
                Cli::try_parse_from(["draftsman", command, "--project-root", "/p", "--override"])
                    .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "{command}");
            let error = Cli::try_parse_from([
                "draftsman",
                command,
                "--project-root",
                "/p",
                "--retain-governance",
            ])
            .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "{command}");
        }
    }

    #[test]
    fn the_init_flags_use_the_pinned_spellings() {
        // The user-facing spellings are exactly `--override` and
        // `--retain-governance`.
        for bad in ["--override_", "--retention", "--retain"] {
            let error = Cli::try_parse_from(["draftsman", "init", "--project-root", "/p", bad])
                .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "{bad}");
        }
    }

    #[test]
    fn migrate_parses_the_positional_canonical_paths() {
        let cli = Cli::try_parse_from([
            "draftsman",
            "migrate",
            ".draftsman/manifest.json",
            ".draftsman/glossary.md",
            "--project-root",
            "/p",
        ])
        .expect("valid invocation");
        match cli.command {
            Command::Migrate(scope) => {
                assert_eq!(scope.paths.len(), 2);
                assert_eq!(scope.paths[0].to_str(), Some(".draftsman/manifest.json"));
                assert_eq!(scope.paths[1].to_str(), Some(".draftsman/glossary.md"));
                assert_eq!(scope.scope.project_root.to_str(), Some("/p"));
                assert_eq!(scope.scope.contract_range, None);
            }
            _ => panic!("wrong command parsed"),
        }
    }

    #[test]
    fn migrate_requires_at_least_one_canonical_path() {
        let error =
            Cli::try_parse_from(["draftsman", "migrate", "--project-root", "/p"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn verify_requires_the_staged_copy_positional() {
        let error =
            Cli::try_parse_from(["draftsman", "verify", "--project-root", "/p"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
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
