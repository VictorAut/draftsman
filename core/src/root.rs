//! Project-root contract: explicit root, canonicalised, never inferred
//! (architecture §11.3).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::envelope::{Finding, domain, severity};

/// Why a project root could not be canonicalised. The raw argument value is
/// carried so the finding message can name it as given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootError {
    /// The project-root value exactly as given on the command line.
    pub raw: std::ffi::OsString,
}

/// Resolves the project root: relative values are joined onto `cwd`
/// (normally the process working directory), then the result is
/// canonicalised with `std::fs::canonicalize`, which requires existence and
/// resolves symbolic links. The directory is never created and no parent
/// directories are searched.
///
/// Existence is the contract, not directory-ness: a path that exists but is
/// a regular file canonicalises successfully.
pub fn resolve_with_cwd(raw: &OsStr, cwd: &Path) -> Result<PathBuf, RootError> {
    let given = Path::new(raw);
    let absolute = if given.is_absolute() {
        given.to_path_buf()
    } else {
        cwd.join(given)
    };
    std::fs::canonicalize(&absolute).map_err(|_| RootError {
        raw: raw.to_os_string(),
    })
}

/// Resolves the project root against the process working directory.
pub fn resolve(raw: &OsStr) -> Result<PathBuf, RootError> {
    let cwd = std::env::current_dir().map_err(|_| RootError {
        raw: raw.to_os_string(),
    })?;
    resolve_with_cwd(raw, &cwd)
}

/// The `invocation`-domain error finding for an uncanonicalisable root:
/// the message names the argument value as given, so spaces and Unicode
/// pass through unchanged.
pub fn project_root_unresolvable_finding(error: &RootError) -> Finding {
    Finding::new(
        domain::INVOCATION,
        severity::ERROR,
        "PROJECT_ROOT_UNRESOLVABLE",
        format!(
            "the project root cannot be resolved as an existing path: {}",
            error.raw.to_string_lossy()
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env::temp_dir;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    /// A unique directory under the system temporary directory.
    fn unique_dir(label: &str) -> PathBuf {
        let dir = temp_dir().join(format!(
            "draftsman-root-test-{}-{}-{}",
            label,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("fixture directory can be created");
        dir
    }

    fn cleanup(path: &Path) {
        // Ignore absence; fixtures are removed best-effort.
        let _ = fs::remove_dir_all(path);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn missing_directory_is_an_error() {
        let missing = temp_dir().join("draftsman-does-not-exist-anywhere");
        cleanup(&missing);
        let error = resolve(missing.as_os_str()).unwrap_err();
        assert_eq!(error.raw, missing.as_os_str());
        cleanup(&missing);
    }

    #[test]
    fn relative_path_resolves_against_the_explicit_cwd() {
        let fixture = unique_dir("relative");
        let inner = fixture.join("proj");
        fs::create_dir_all(&inner).unwrap();

        let resolved =
            resolve_with_cwd(OsStr::new("proj"), &fixture).expect("relative path resolves");
        assert_eq!(resolved, inner);

        cleanup(&fixture);
    }

    #[test]
    fn symlinked_path_canonicalises_to_the_target() {
        let fixture = unique_dir("symlink");
        let target = fixture.join("real-project");
        fs::create_dir_all(&target).unwrap();
        let link = fixture.join("link-to-project");
        symlink(&target, &link).expect("symlink creation");

        let resolved = resolve(link.as_os_str()).expect("symlink resolves");
        assert_eq!(resolved, target, "symlinks are resolved to the target");

        cleanup(&fixture);
    }

    #[test]
    fn spaces_and_unicode_round_trip() {
        let fixture = unique_dir("unicode");
        let spaced = fixture.join("my project — Ωmega 📁 dir");
        fs::create_dir_all(&spaced).unwrap();

        let resolved = resolve(spaced.as_os_str()).expect("spaces and Unicode resolve");
        assert_eq!(resolved, spaced);

        let finding = project_root_unresolvable_finding(&RootError {
            raw: spaced.clone().into_os_string(),
        });
        assert!(
            finding
                .message()
                .contains(&spaced.to_string_lossy().to_string()),
            "the message names the value as given"
        );

        cleanup(&fixture);
    }

    #[test]
    fn an_existing_file_canonicalises_existence_is_the_contract() {
        // The root contract requires existence, not directory-ness.
        let fixture = unique_dir("file-root");
        let file = fixture.join("a-file");
        fs::write(&file, b"content").unwrap();

        let resolved = resolve(file.as_os_str()).expect("an existing regular file canonicalises");
        assert_eq!(resolved, file);

        cleanup(&fixture);
    }

    #[test]
    fn finding_message_carries_the_raw_value() {
        let error = RootError {
            raw: "some/missing root".into(),
        };
        let finding = project_root_unresolvable_finding(&error);
        assert_eq!(finding.domain(), "invocation");
        assert_eq!(finding.severity(), "error");
        assert_eq!(finding.code(), "PROJECT_ROOT_UNRESOLVABLE");
        assert!(finding.message().contains("some/missing root"));
    }
}
