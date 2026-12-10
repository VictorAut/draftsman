//! The staged-file inputs of the internal initialisation operation (§8.4):
//! path resolution and containment, the lstat regular-file check, the file
//! read and the governance-content checks.
//!
//! Each input is an ordinary project file staged by the adapter. A relative
//! path resolves against the canonical project root; an absolute path must
//! lie beneath it. The parent path is resolved with
//! `std::fs::canonicalize` — the kernel follows symbolic links, resolves
//! `..` physically, stops at a missing component and reports a loop as
//! `ELOOP` — and must remain inside the root. The comparison is sound
//! because the project root is itself canonical (`crate::root`). The final
//! component is joined unresolved and probed with `symlink_metadata`, so a
//! final symbolic link — including one that would escape the root — is
//! refused and never followed or read.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use crate::codes;
use crate::envelope::{Finding, domain, severity};
use crate::exit::ExitCategory;
use crate::manifest::GOVERNANCE_DIRECTORY;

/// The kernel's symlink-loop errno (`ELOOP` on the supported Linux target).
/// The pinned toolchain still gates `std::io::ErrorKind::FilesystemLoop`
/// behind an unstable feature, so the loop arm recognises the errno the
/// standard library maps to that kind.
const ELOOP: i32 = 40;

/// The fixed governance-template marker token (§8.4, §6.7): the replacement
/// path's governance file must begin with these bytes, checked as a byte
/// prefix.
pub const GOVERNANCE_MARKER_PREFIX: &str = "<!-- draftsman:governance-template";

/// The class of an input defect (§8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputErrorKind {
    /// Outside the canonical root, under `.draftsman/`, or unresolvable.
    PathInvalid,
    /// A symbolic link, directory, FIFO or other non-regular file.
    NotRegular,
    /// Missing, permission-denied or otherwise unreadable.
    Unreadable,
}

/// One failed input (§8.4): the defect class, the argument spelling to name
/// and the path as the caller gave it.
#[derive(Debug)]
pub struct InputError {
    kind: InputErrorKind,
    argument: &'static str,
    path: PathBuf,
    detail: Option<String>,
}

impl InputError {
    fn path_invalid(argument: &'static str, path: &Path) -> Self {
        Self {
            kind: InputErrorKind::PathInvalid,
            argument,
            path: path.to_path_buf(),
            detail: None,
        }
    }

    fn not_regular(argument: &'static str, path: &Path) -> Self {
        Self {
            kind: InputErrorKind::NotRegular,
            argument,
            path: path.to_path_buf(),
            detail: None,
        }
    }

    fn unreadable(argument: &'static str, path: &Path, detail: Option<String>) -> Self {
        Self {
            kind: InputErrorKind::Unreadable,
            argument,
            path: path.to_path_buf(),
            detail,
        }
    }

    /// The defect class, for the engine's exit mapping and tests.
    pub fn kind(&self) -> InputErrorKind {
        self.kind
    }

    /// The exit category of the input defect (§8.4): a path violation is an
    /// invocation failure; a non-regular or unreadable input is an
    /// operational failure.
    pub fn exit_category(&self) -> ExitCategory {
        match self.kind {
            InputErrorKind::PathInvalid => ExitCategory::InvocationFailure,
            InputErrorKind::NotRegular | InputErrorKind::Unreadable => {
                ExitCategory::OperationalFailure
            }
        }
    }

    /// The envelope finding for the input defect (§8.4).
    pub fn into_finding(self) -> Finding {
        match self.kind {
            InputErrorKind::PathInvalid => Finding::new(
                domain::INVOCATION,
                severity::ERROR,
                codes::INIT_INPUT_PATH_INVALID,
                format!(
                    "{}: the input path is outside the project root, under `.draftsman/`, \
                     or cannot be resolved: {}",
                    self.argument,
                    self.path.display()
                ),
            ),
            InputErrorKind::NotRegular => Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::INIT_INPUT_NOT_REGULAR,
                format!(
                    "{}: the input is not a regular file (a symbolic link, directory, \
                     FIFO or other non-regular file): {}",
                    self.argument,
                    self.path.display()
                ),
            ),
            InputErrorKind::Unreadable => {
                let detail = self
                    .detail
                    .map(|detail| format!(" ({detail})"))
                    .unwrap_or_default();
                Finding::new(
                    domain::FILESYSTEM,
                    severity::ERROR,
                    codes::INIT_INPUT_UNREADABLE,
                    format!(
                        "{}: the input file cannot be read: {}{detail}",
                        self.argument,
                        self.path.display()
                    ),
                )
            }
        }
    }
}

/// Splits a project-root-relative path into its parent and its final normal
/// component. A path whose final component is `.`, `..` or absent has no
/// file name and is refused.
fn split_final(relative: &Path) -> Option<(&Path, &OsStr)> {
    let mut components = relative.components();
    let last = components.next_back()?;
    let Component::Normal(name) = last else {
        return None;
    };
    Some((relative.parent().unwrap_or_else(|| Path::new("")), name))
}

/// Resolves, checks and reads one staged input (§8.4). The parent path is
/// resolved with `std::fs::canonicalize` and must remain inside the
/// canonical root; the final component is joined unresolved and probed with
/// `symlink_metadata`, so a final symbolic link is never followed. The
/// resolved target must remain inside the root and outside `.draftsman/`.
pub fn read_input(
    root: &Path,
    given: &Path,
    argument: &'static str,
) -> Result<Vec<u8>, InputError> {
    let relative = if given.is_absolute() {
        given
            .strip_prefix(root)
            .map_err(|_| InputError::path_invalid(argument, given))?
    } else {
        given
    };

    let Some((parent, file_name)) = split_final(relative) else {
        return Err(InputError::path_invalid(argument, given));
    };
    // The parent is resolved with full-resolution semantics by the kernel's
    // own path resolution: a missing component means the input cannot exist
    // (unreadable), an interior `..` is resolved physically, a symlink loop
    // is `ELOOP`, and a regular file in the chain is `ENOTDIR`. The resolved
    // parent must remain inside the canonical root.
    let resolved_parent = if parent.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        let resolved = match std::fs::canonicalize(root.join(parent)) {
            Ok(resolved) => resolved,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(InputError::unreadable(argument, given, None));
            }
            Err(error)
                if error.kind() == ErrorKind::NotADirectory
                    || error.raw_os_error() == Some(ELOOP) =>
            {
                return Err(InputError::path_invalid(argument, given));
            }
            Err(error) => {
                return Err(InputError::unreadable(
                    argument,
                    given,
                    Some(error.to_string()),
                ));
            }
        };
        if !resolved.starts_with(root) {
            return Err(InputError::path_invalid(argument, given));
        }
        resolved
    };

    let target = resolved_parent.join(file_name);

    // Containment and the `.draftsman/` exclusion are checked on the resolved
    // target: a component-wise descendant whose first root-relative component
    // is not exactly `.draftsman`. `.draftsman-staging/` is permitted.
    let Ok(root_relative) = target.strip_prefix(root) else {
        return Err(InputError::path_invalid(argument, given));
    };
    let mut components = root_relative.components();
    if components
        .next()
        .is_some_and(|first| first.as_os_str() == OsStr::new(GOVERNANCE_DIRECTORY))
    {
        return Err(InputError::path_invalid(argument, given));
    }

    match std::fs::symlink_metadata(&target) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return Err(InputError::not_regular(argument, given)),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(InputError::unreadable(argument, given, None));
        }
        Err(error) if error.kind() == ErrorKind::NotADirectory => {
            return Err(InputError::path_invalid(argument, given));
        }
        Err(error) => {
            return Err(InputError::unreadable(
                argument,
                given,
                Some(error.to_string()),
            ));
        }
    }

    std::fs::read(&target)
        .map_err(|error| InputError::unreadable(argument, given, Some(error.to_string())))
}

/// A governance-content defect (§8.4): the marker check on the replacement
/// path, the non-empty check on the retention path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GovernanceError {
    /// The replacement path's governance file lacks the template marker.
    MarkerMissing,
    /// The retention path's governance file is empty.
    EmptyFile,
}

/// Checks the governance file's content (§8.4): on the replacement path it
/// must begin with the fixed governance-template marker token (a byte prefix,
/// with no trimming and no BOM handling); on the retention path it must
/// merely be non-empty and is written as the retained governance content.
pub fn check_governance(bytes: &[u8], retention: bool) -> Result<(), GovernanceError> {
    if retention {
        if bytes.is_empty() {
            Err(GovernanceError::EmptyFile)
        } else {
            Ok(())
        }
    } else if bytes.starts_with(GOVERNANCE_MARKER_PREFIX.as_bytes()) {
        Ok(())
    } else {
        Err(GovernanceError::MarkerMissing)
    }
}

/// The finding for a governance-content defect (§8.4): an `invocation`-domain
/// error exiting as a validation failure (the architecture-stated
/// domain-to-category override).
pub fn governance_finding(error: GovernanceError) -> Finding {
    let (code, message) = match error {
        GovernanceError::MarkerMissing => (
            codes::GOVERNANCE_MARKER_MISSING,
            "the governance file does not begin with the governance-template marker",
        ),
        GovernanceError::EmptyFile => (
            codes::EMPTY_GOVERNANCE_STREAM,
            "the governance file is empty on the retention path",
        ),
    };
    Finding::new(domain::INVOCATION, severity::ERROR, code, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::symlink;
    use std::process::Command;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-init-inputs-test-{}-{}-{}",
            label,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("fixture directory can be created");
        dir
    }

    fn cleanup(path: &Path) {
        let _ = fs::remove_dir_all(path);
        let _ = fs::remove_file(path);
    }

    const GLOSSARY: &[u8] = b"## Term\n\n### Definition\n\nText.\n";
    const GOVERNANCE: &[u8] = b"<!-- draftsman:governance-template v1 -->\n\nGovernance.\n";

    fn write_staged(root: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = root.join(".draftsman-staging/agent").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn assert_kind(result: Result<Vec<u8>, InputError>, expected: InputErrorKind) {
        let error = result.expect_err("the input must be refused");
        assert_eq!(error.kind(), expected, "{error:?}");
    }

    #[test]
    fn a_relative_path_resolves_against_the_root() {
        let fixture = unique_dir("relative");
        let staged = write_staged(&fixture, "glossary.md", GLOSSARY);
        let relative = staged.strip_prefix(&fixture).unwrap();
        let bytes = read_input(&fixture, relative, "--glossary-file").expect("reads");
        assert_eq!(bytes, GLOSSARY);
        cleanup(&fixture);
    }

    #[test]
    fn an_absolute_path_beneath_the_root_is_accepted() {
        let fixture = unique_dir("absolute");
        let staged = write_staged(&fixture, "governance.md", GOVERNANCE);
        let bytes = read_input(&fixture, &staged, "--governance-file").expect("reads");
        assert_eq!(bytes, GOVERNANCE);
        cleanup(&fixture);
    }

    #[test]
    fn an_absolute_path_outside_the_root_is_refused() {
        let fixture = unique_dir("outside-root");
        let outside = unique_dir("outside-root-other");
        let file = outside.join("glossary.md");
        fs::write(&file, GLOSSARY).unwrap();
        assert_kind(
            read_input(&fixture, &file, "--glossary-file"),
            InputErrorKind::PathInvalid,
        );
        cleanup(&fixture);
        cleanup(&outside);
    }

    #[test]
    fn a_dotdot_escape_is_refused() {
        let fixture = unique_dir("dotdot");
        let outside = unique_dir("dotdot-other");
        fs::write(outside.join("glossary.md"), GLOSSARY).unwrap();
        assert_kind(
            read_input(&fixture, Path::new("../glossary.md"), "--glossary-file"),
            InputErrorKind::PathInvalid,
        );
        // An interior `..` that returns inside the root is accepted.
        write_staged(&fixture, "glossary.md", GLOSSARY);
        let relative = Path::new(".draftsman-staging/agent/../agent/glossary.md");
        assert_eq!(
            read_input(&fixture, relative, "--glossary-file").expect("reads"),
            GLOSSARY
        );
        cleanup(&fixture);
        cleanup(&outside);
    }

    #[test]
    fn an_escaping_intermediate_symlink_is_refused() {
        let fixture = unique_dir("intermediate-symlink");
        let outside = unique_dir("intermediate-symlink-outside");
        fs::write(outside.join("glossary.md"), GLOSSARY).unwrap();
        // The link target exists and resolves outside the root, so the
        // escaping parent is classified as an invalid path rather than a
        // missing one.
        symlink(&outside, fixture.join("up")).unwrap();
        assert_kind(
            read_input(&fixture, Path::new("up/glossary.md"), "--glossary-file"),
            InputErrorKind::PathInvalid,
        );
        cleanup(&fixture);
        cleanup(&outside);
    }

    #[test]
    fn a_missing_parent_followed_by_dotdot_escaping_is_unreadable() {
        // `absent/../../<outside>/secret.md` would lexically name a file
        // outside the root, but the missing `absent` prefix means
        // canonicalisation stops first: the input cannot exist and the
        // outside file is never read.
        let fixture = unique_dir("missing-prefix-escape");
        let outside = unique_dir("missing-prefix-escape-outside");
        fs::write(outside.join("secret.md"), GLOSSARY).unwrap();
        let outside_name = outside.file_name().unwrap().to_str().unwrap();
        let escape = PathBuf::from(format!("absent/../../{outside_name}/secret.md"));
        assert_kind(
            read_input(&fixture, &escape, "--glossary-file"),
            InputErrorKind::Unreadable,
        );
        // The outside file was not read or altered.
        assert_eq!(fs::read(outside.join("secret.md")).unwrap(), GLOSSARY);
        cleanup(&fixture);
        cleanup(&outside);
    }

    #[test]
    fn an_existing_directory_followed_by_excess_dotdot_is_path_invalid() {
        // The prefix exists, so resolution applies `..` physically and
        // detects the escape.
        let fixture = unique_dir("existing-dir-escape");
        fs::create_dir_all(fixture.join("existing-dir")).unwrap();
        assert_kind(
            read_input(
                &fixture,
                Path::new("existing-dir/../../escape.md"),
                "--glossary-file",
            ),
            InputErrorKind::PathInvalid,
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_missing_prefix_before_a_symlink_is_unreadable_without_following() {
        // A missing component is followed by `..` and a symlink whose target
        // is outside the root (or into `.draftsman/`). The missing prefix
        // short-circuits canonicalisation; the symlink is never followed.
        let fixture = unique_dir("missing-prefix-symlink");
        let outside = unique_dir("missing-prefix-symlink-outside");
        fs::write(outside.join("glossary.md"), GLOSSARY).unwrap();
        symlink(&outside, fixture.join("outside-link")).unwrap();
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        symlink(fixture.join(".draftsman"), fixture.join("dot-link")).unwrap();
        for path in [
            "absent/../outside-link/glossary.md",
            "absent/../dot-link/glossary.md",
        ] {
            assert_kind(
                read_input(&fixture, Path::new(path), "--glossary-file"),
                InputErrorKind::Unreadable,
            );
        }
        // The outside file was not read.
        assert_eq!(fs::read(outside.join("glossary.md")).unwrap(), GLOSSARY);
        cleanup(&fixture);
        cleanup(&outside);
    }

    #[test]
    fn a_symlink_loop_in_the_parent_is_path_invalid() {
        let fixture = unique_dir("symlink-loop");
        symlink("loop", fixture.join("loop")).unwrap();
        assert_kind(
            read_input(&fixture, Path::new("loop/f.md"), "--glossary-file"),
            InputErrorKind::PathInvalid,
        );
        // A two-link cycle is refused the same way.
        symlink("b", fixture.join("a")).unwrap();
        symlink("a", fixture.join("b")).unwrap();
        assert_kind(
            read_input(&fixture, Path::new("a/f.md"), "--glossary-file"),
            InputErrorKind::PathInvalid,
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_regular_file_in_the_parent_chain_is_path_invalid() {
        // A regular file canonicalises as a file; only the final probe's
        // `ENOTDIR` reveals that it cannot be a parent directory.
        let fixture = unique_dir("regular-parent");
        fs::write(fixture.join("file.md"), GLOSSARY).unwrap();
        fs::write(fixture.join("b.md"), GLOSSARY).unwrap();
        assert_kind(
            read_input(&fixture, Path::new("file.md/x.md"), "--glossary-file"),
            InputErrorKind::PathInvalid,
        );
        // A regular file in front of an interior `..` is likewise refused.
        assert_kind(
            read_input(&fixture, Path::new("file.md/../b.md"), "--glossary-file"),
            InputErrorKind::PathInvalid,
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_dangling_intermediate_symlink_is_unreadable() {
        let fixture = unique_dir("dangling-intermediate");
        symlink("gone", fixture.join("link")).unwrap();
        assert_kind(
            read_input(&fixture, Path::new("link/f.md"), "--glossary-file"),
            InputErrorKind::Unreadable,
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_symlink_resolving_into_the_governance_directory_is_path_invalid() {
        // The `.draftsman/` exclusion applies to the resolved path, so a
        // symlink that resolves into it is refused even when the link
        // itself is outside.
        let fixture = unique_dir("symlink-governance");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        symlink(".draftsman", fixture.join("dot-link")).unwrap();
        assert_kind(
            read_input(
                &fixture,
                Path::new("dot-link/glossary.md"),
                "--glossary-file",
            ),
            InputErrorKind::PathInvalid,
        );
        cleanup(&fixture);
    }

    #[test]
    fn an_intermediate_symlink_then_dotdot_escapes() {
        // The link resolves to a directory inside the root; its target then
        // resolves out with `..`, and the resolved parent is outside.
        let fixture = unique_dir("symlink-dotdot-escape");
        fs::create_dir_all(fixture.join("sub")).unwrap();
        symlink("../..", fixture.join("sub/up")).unwrap();
        assert_kind(
            read_input(&fixture, Path::new("sub/up/x.md"), "--glossary-file"),
            InputErrorKind::PathInvalid,
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_final_symlink_is_never_followed() {
        let fixture = unique_dir("final-symlink");
        // A final symlink pointing at a regular file inside the root.
        fs::write(fixture.join("target.md"), GLOSSARY).unwrap();
        symlink("target.md", fixture.join("link.md")).unwrap();
        assert_kind(
            read_input(&fixture, Path::new("link.md"), "--glossary-file"),
            InputErrorKind::NotRegular,
        );
        // A final symlink that would escape the root is refused the same way
        // and is never followed or read.
        let outside = unique_dir("final-symlink-outside");
        fs::write(outside.join("secret.md"), GOVERNANCE).unwrap();
        symlink(outside.join("secret.md"), fixture.join("escape.md")).unwrap();
        assert_kind(
            read_input(&fixture, Path::new("escape.md"), "--glossary-file"),
            InputErrorKind::NotRegular,
        );
        cleanup(&fixture);
        cleanup(&outside);
    }

    #[test]
    fn a_directory_target_is_not_regular() {
        let fixture = unique_dir("directory");
        fs::create_dir_all(fixture.join("dir.md")).unwrap();
        assert_kind(
            read_input(&fixture, Path::new("dir.md"), "--governance-file"),
            InputErrorKind::NotRegular,
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_fifo_target_is_not_regular() {
        let fixture = unique_dir("fifo");
        let fifo = fixture.join("pipe.md");
        let status = Command::new("mkfifo").arg(&fifo).status();
        match status {
            Ok(status) if status.success() => {}
            _ => {
                // The harness cannot create a FIFO; the lstat rule is covered
                // by the symlink and directory cases.
                fprintf_skip("a_fifo_target_is_not_regular");
                cleanup(&fixture);
                return;
            }
        }
        assert_kind(
            read_input(&fixture, Path::new("pipe.md"), "--glossary-file"),
            InputErrorKind::NotRegular,
        );
        cleanup(&fixture);
    }

    fn fprintf_skip(name: &str) {
        eprintln!("SKIP: {name} (mkfifo unavailable)");
    }

    #[test]
    fn a_missing_file_is_unreadable() {
        let fixture = unique_dir("missing");
        assert_kind(
            read_input(&fixture, Path::new("absent.md"), "--glossary-file"),
            InputErrorKind::Unreadable,
        );
        // A missing intermediate component is likewise unreadable.
        assert_kind(
            read_input(&fixture, Path::new("absent/glossary.md"), "--glossary-file"),
            InputErrorKind::Unreadable,
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_path_under_draftsman_is_refused() {
        let fixture = unique_dir("under-draftsman");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(fixture.join(".draftsman/glossary.md"), GLOSSARY).unwrap();
        assert_kind(
            read_input(
                &fixture,
                Path::new(".draftsman/glossary.md"),
                "--glossary-file",
            ),
            InputErrorKind::PathInvalid,
        );
        cleanup(&fixture);
    }

    #[test]
    fn the_staging_location_is_accepted() {
        let fixture = unique_dir("staging");
        write_staged(&fixture, "glossary.md", GLOSSARY);
        write_staged(&fixture, "governance.md", GOVERNANCE);
        assert_eq!(
            read_input(
                &fixture,
                Path::new(".draftsman-staging/agent/glossary.md"),
                "--glossary-file"
            )
            .expect("reads"),
            GLOSSARY
        );
        assert_eq!(
            read_input(
                &fixture,
                Path::new(".draftsman-staging/agent/governance.md"),
                "--governance-file"
            )
            .expect("reads"),
            GOVERNANCE
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_non_utf8_final_file_name_is_supported() {
        let fixture = unique_dir("non-utf8-name");
        let staged = write_staged(&fixture, "placeholder", GLOSSARY);
        let target = staged.with_file_name(OsStr::from_bytes(b"glossary-\xFF.md"));
        fs::rename(&staged, &target).unwrap();
        let relative = target.strip_prefix(&fixture).unwrap();
        assert_eq!(
            read_input(&fixture, relative, "--glossary-file").expect("reads"),
            GLOSSARY
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_non_utf8_parent_component_inside_the_root_is_accepted() {
        // `canonicalize` takes a `Path`, so a non-UTF-8 parent component is
        // carried through rather than refused; only containment decides.
        let fixture = unique_dir("non-utf8-parent");
        let directory = fixture.join(OsStr::from_bytes(b"staging-\xFF"));
        fs::create_dir_all(&directory).unwrap();
        let file = directory.join("glossary.md");
        fs::write(&file, GLOSSARY).unwrap();
        let relative = file.strip_prefix(&fixture).unwrap();
        assert_eq!(
            read_input(&fixture, relative, "--glossary-file").expect("reads"),
            GLOSSARY
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_missing_file_name_is_refused() {
        let fixture = unique_dir("no-file-name");
        for path in [Path::new("a/.."), Path::new(".."), Path::new(".")] {
            assert_kind(
                read_input(&fixture, path, "--glossary-file"),
                InputErrorKind::PathInvalid,
            );
        }
        cleanup(&fixture);
    }

    #[test]
    fn exit_categories_follow_the_defect_class() {
        let fixture = unique_dir("exit-categories");
        let outside = unique_dir("exit-categories-outside");
        fs::write(outside.join("glossary.md"), GLOSSARY).unwrap();
        let path_invalid = read_input(&fixture, &outside.join("glossary.md"), "--glossary-file")
            .expect_err("outside root");
        assert_eq!(
            path_invalid.exit_category(),
            ExitCategory::InvocationFailure
        );
        let unreadable =
            read_input(&fixture, Path::new("absent.md"), "--glossary-file").expect_err("missing");
        assert_eq!(unreadable.exit_category(), ExitCategory::OperationalFailure);
        cleanup(&fixture);
        cleanup(&outside);
    }

    #[test]
    fn marker_prefix_is_checked_as_exact_bytes() {
        assert!(check_governance(GOVERNANCE, false).is_ok());
        // The marker must begin the file: leading whitespace, a BOM and
        // near-miss tokens are rejected.
        assert_eq!(
            check_governance(b"  <!-- draftsman:governance-template", false),
            Err(GovernanceError::MarkerMissing)
        );
        assert_eq!(
            check_governance(b"\xEF\xBB\xBF<!-- draftsman:governance-template", false),
            Err(GovernanceError::MarkerMissing)
        );
        assert_eq!(
            check_governance(b"<!-- draftsman:governance-templeXt", false),
            Err(GovernanceError::MarkerMissing)
        );
        assert_eq!(
            check_governance(b"x<!-- draftsman:governance-template", false),
            Err(GovernanceError::MarkerMissing)
        );
        assert_eq!(
            check_governance(b"", false),
            Err(GovernanceError::MarkerMissing)
        );
        // The marker in the middle of the file is not a prefix.
        assert_eq!(
            check_governance(b"\n<!-- draftsman:governance-template", false),
            Err(GovernanceError::MarkerMissing)
        );
    }

    #[test]
    fn retention_requires_merely_a_non_empty_file() {
        assert!(check_governance(b"any user-approved content", true).is_ok());
        assert!(check_governance(b" ", true).is_ok());
        assert_eq!(check_governance(b"", true), Err(GovernanceError::EmptyFile));
    }

    #[test]
    fn the_governance_defect_findings_are_invocation_domain() {
        let marker = governance_finding(GovernanceError::MarkerMissing);
        assert_eq!(marker.domain(), "invocation");
        assert_eq!(marker.code(), "GOVERNANCE_MARKER_MISSING");
        let empty = governance_finding(GovernanceError::EmptyFile);
        assert_eq!(empty.domain(), "invocation");
        assert_eq!(empty.code(), "EMPTY_GOVERNANCE_STREAM");
        assert!(empty.message().contains("file is empty"));
    }
}
