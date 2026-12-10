//! The manifest-last write sequence of the internal initialisation operation
//! (§6.6, §12.1): the canonical files are written first and the manifest is
//! committed last as the single commit point. The refusal ladder established
//! that no canonical file exists, so every file this sequence writes is
//! created by this run. On a failure before the commit point those created
//! files are rolled back, and the created `.draftsman/` is removed when the
//! rollback emptied it; a directory whose emptiness cannot be verified is
//! kept and reported. Any incomplete rollback is reported honestly, naming
//! exactly which files remain.
//!
//! Canonical paths are never followed through symlinks for writes: the
//! refusal probe established every component as a real directory or regular
//! file under lstat semantics, and writes go to the literal canonical path
//! (§11.5 edge 7). The lstat→write race is the documented residual
//! limitation (§12.3, §12.6).

use std::path::{Path, PathBuf};

use crate::atomic::{atomic_write, remove_file};
use crate::codes;
use crate::envelope::{Finding, domain, severity};
use crate::init::manifest_init;
use crate::init::refusals::canonical_paths;

/// What the write sequence produced: whether the manifest was committed,
/// and the write-phase and rollback findings (empty on an uneventful
/// success).
#[derive(Debug)]
pub struct WriteReport {
    pub committed: bool,
    pub findings: Vec<Finding>,
}

/// The state threaded through the write phase and its rollback.
struct WriteState {
    root: PathBuf,
    created_dir: bool,
    /// The files this run created, in write order; the rollback removes
    /// them in reverse order.
    created: Vec<PathBuf>,
}

/// Executes the write sequence (§6.6): creation of `.draftsman/` when
/// absent, the glossary write, the governance write, and the manifest write
/// last — the single commit point. Every failure before the commit point
/// applies the best-effort rollback and reports the original error plus any
/// incomplete-rollback findings; after the commit point nothing can fail
/// the operation.
pub fn write_sequence(
    root: &Path,
    glossary_bytes: &[u8],
    governance_bytes: &[u8],
    draftsman_dir_present: bool,
) -> WriteReport {
    let mut findings = Vec::new();

    let draftsman_dir = root.join(".draftsman");
    let created_dir = !draftsman_dir_present;
    if created_dir && let Err(error) = std::fs::create_dir(&draftsman_dir) {
        findings.push(filesystem_error_finding(&draftsman_dir, &error));
        // Nothing has been written yet, so there is nothing to roll back.
        return WriteReport {
            committed: false,
            findings,
        };
    }

    let state = WriteState {
        root: root.to_path_buf(),
        created_dir,
        created: Vec::new(),
    };
    write_canonical_files(state, glossary_bytes, governance_bytes, findings)
}

/// The write phase over the three canonical files, in order, with the
/// manifest last.
fn write_canonical_files(
    mut state: WriteState,
    glossary_bytes: &[u8],
    governance_bytes: &[u8],
    findings: Vec<Finding>,
) -> WriteReport {
    let (glossary_path, governance_path, manifest_path) = canonical_paths(&state.root);

    state.created.push(glossary_path.clone());
    if let Err(error) = atomic_write(&glossary_path, glossary_bytes) {
        return fail(
            findings,
            filesystem_error_finding(&glossary_path, &error),
            &state,
        );
    }

    state.created.push(governance_path.clone());
    if let Err(error) = atomic_write(&governance_path, governance_bytes) {
        return fail(
            findings,
            filesystem_error_finding(&governance_path, &error),
            &state,
        );
    }

    // The manifest is committed last (§6.6).
    let manifest_bytes = manifest_init::serialise(&manifest_init::initial_manifest()).into_bytes();
    state.created.push(manifest_path.clone());
    if let Err(error) = atomic_write(&manifest_path, &manifest_bytes) {
        return fail(
            findings,
            filesystem_error_finding(&manifest_path, &error),
            &state,
        );
    }

    // The commit point has passed: the project is initialised (§6.5).
    WriteReport {
        committed: true,
        findings,
    }
}

/// The failure path (§6.6): the original error finding, then the
/// best-effort rollback applied in reverse write order, then the honest
/// incomplete-rollback report.
fn fail(mut findings: Vec<Finding>, original: Finding, state: &WriteState) -> WriteReport {
    findings.push(original);

    // A step that fails does not abort the rollback; it continues.
    for target in state.created.iter().rev() {
        if remove_file(target).is_err() {
            findings.push(rollback_incomplete_finding(target));
        }
    }

    // A `.draftsman/` directory created by this run is removed only when the
    // rollback is verified to have emptied it. A listing failure leaves the
    // directory in place and is reported: a directory that could not be
    // verified empty is never removed.
    if state.created_dir {
        let draftsman_dir = state.root.join(".draftsman");
        match std::fs::read_dir(&draftsman_dir) {
            Ok(mut entries) => match entries.next() {
                // Verified empty: removal is attempted, and a failed removal
                // is reported.
                None => {
                    if std::fs::remove_dir(&draftsman_dir).is_err() {
                        findings.push(directory_rollback_incomplete_finding(
                            &draftsman_dir,
                            "the directory created by this run could not be removed",
                        ));
                    }
                }
                // Not empty: the directory is left in place. The file rollback
                // findings already report any file that could not be removed.
                Some(Ok(_)) => {}
                // The listing failed: emptiness cannot be verified, so the
                // directory is kept and the failure is reported.
                Some(Err(error)) => findings.push(directory_rollback_incomplete_finding(
                    &draftsman_dir,
                    &format!(
                        "the directory created by this run could not be verified empty: {error}"
                    ),
                )),
            },
            Err(error) => findings.push(directory_rollback_incomplete_finding(
                &draftsman_dir,
                &format!("the directory created by this run could not be verified empty: {error}"),
            )),
        }
    }

    WriteReport {
        committed: false,
        findings,
    }
}

fn rollback_incomplete_finding(target: &Path) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::ROLLBACK_INCOMPLETE,
        format!(
            "the rollback of the failed initialisation run is incomplete: {} \
             (still present with the content written by this run; \
             the created file could not be deleted)",
            target.display()
        ),
    )
}

fn directory_rollback_incomplete_finding(directory: &Path, detail: &str) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::ROLLBACK_INCOMPLETE,
        format!(
            "the rollback of the failed initialisation run is incomplete: {} ({detail})",
            directory.display()
        ),
    )
}

fn filesystem_error_finding(path: &Path, error: &std::io::Error) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::FILESYSTEM_ERROR,
        format!("the file operation failed: {} ({error})", path.display()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::init::refusals::{GLOSSARY_RELATIVE, GOVERNANCE_RELATIVE, MANIFEST_RELATIVE};
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering as StdOrdering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-init-write-test-{}-{}-{}",
            label,
            std::process::id(),
            COUNTER.fetch_add(1, StdOrdering::Relaxed)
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

    fn assert_committed_files(root: &Path) {
        assert_eq!(fs::read(root.join(GLOSSARY_RELATIVE)).unwrap(), GLOSSARY);
        assert_eq!(
            fs::read(root.join(GOVERNANCE_RELATIVE)).unwrap(),
            GOVERNANCE
        );
        let manifest = fs::read_to_string(root.join(MANIFEST_RELATIVE)).unwrap();
        let value: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(value["initialised"]["state"], true);
    }

    #[test]
    fn the_happy_sequence_leaves_the_three_files() {
        let fixture = unique_dir("happy");
        let report = write_sequence(&fixture, GLOSSARY, GOVERNANCE, false);
        assert!(report.committed, "{:?}", report.findings);
        assert!(report.findings.is_empty(), "{:?}", report.findings);
        assert_committed_files(&fixture);
        // The created `.draftsman/` stays on success.
        assert!(fixture.join(".draftsman").is_dir());
        cleanup(&fixture);
    }

    #[test]
    fn a_failure_before_the_commit_point_removes_the_files_this_run_created() {
        // The `.draftsman/` directory pre-exists and a directory occupies
        // the manifest path, so the glossary and governance writes succeed
        // and the manifest commit fails. The refusal ladder would reject
        // this fixture; the write sequence's rollback is exercised directly.
        let fixture = unique_dir("rollback");
        fs::create_dir_all(fixture.join(MANIFEST_RELATIVE)).unwrap();
        let report = write_sequence(&fixture, GLOSSARY, GOVERNANCE, true);
        assert!(!report.committed);
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code() == codes::FILESYSTEM_ERROR)
        );
        assert!(
            !fixture.join(GLOSSARY_RELATIVE).exists(),
            "the created glossary is removed"
        );
        assert!(
            !fixture.join(GOVERNANCE_RELATIVE).exists(),
            "the created governance file is removed"
        );
        // The directory occupying the manifest path was not created by this
        // run and cannot be removed as a file: the rollback reports it.
        assert!(
            report.findings.iter().any(|finding| {
                finding.code() == codes::ROLLBACK_INCOMPLETE
                    && finding.message().contains(MANIFEST_RELATIVE)
            }),
            "{:?}",
            report.findings
        );
        cleanup(&fixture);
    }

    /// The failure-state fixture for the rollback tests: a `.draftsman/`
    /// directory created by this run and the files this run had written so
    /// far.
    fn created_dir_state(fixture: &Path, created: Vec<PathBuf>) -> WriteState {
        WriteState {
            root: fixture.to_path_buf(),
            created_dir: true,
            created,
        }
    }

    fn injected_failure(path: &Path) -> Finding {
        filesystem_error_finding(path, &std::io::Error::other("injected write failure"))
    }

    #[test]
    fn a_failed_run_removes_the_created_draftsman_directory_when_empty() {
        let fixture = unique_dir("created-dir-removed");
        let draftsman_dir = fixture.join(".draftsman");
        fs::create_dir(&draftsman_dir).unwrap();
        let glossary_path = fixture.join(GLOSSARY_RELATIVE);
        fs::write(&glossary_path, b"partial").unwrap();
        let state = created_dir_state(&fixture, vec![glossary_path.clone()]);

        let report = fail(Vec::new(), injected_failure(&glossary_path), &state);

        assert!(!report.committed);
        // The original failure only: the rollback itself was clean, and the
        // emptied directory was removed.
        assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
        assert_eq!(report.findings[0].code(), codes::FILESYSTEM_ERROR);
        assert!(
            !draftsman_dir.exists(),
            "the emptied directory created by this run is removed"
        );
        cleanup(&fixture);
    }

    #[test]
    fn an_empty_created_draftsman_directory_that_cannot_be_removed_is_reported() {
        let fixture = unique_dir("created-dir-unremovable");
        let draftsman_dir = fixture.join(".draftsman");
        fs::create_dir(&draftsman_dir).unwrap();
        let state = created_dir_state(&fixture, Vec::new());

        use std::os::unix::fs::PermissionsExt;
        // Removing the directory requires write permission on its parent.
        fs::set_permissions(&fixture, fs::Permissions::from_mode(0o555)).unwrap();
        let report = fail(
            Vec::new(),
            injected_failure(&fixture.join(GLOSSARY_RELATIVE)),
            &state,
        );
        fs::set_permissions(&fixture, fs::Permissions::from_mode(0o755)).unwrap();

        // The permission edge can only be exercised unprivileged: a
        // removable directory means the process is privileged and the
        // assertions are skipped.
        if !draftsman_dir.exists() {
            cleanup(&fixture);
            return;
        }
        assert_eq!(report.findings.len(), 2, "{:?}", report.findings);
        assert_eq!(report.findings[0].code(), codes::FILESYSTEM_ERROR);
        let rollback = &report.findings[1];
        assert_eq!(rollback.code(), codes::ROLLBACK_INCOMPLETE);
        assert!(
            rollback
                .message()
                .contains(&draftsman_dir.display().to_string()),
            "the finding names the directory: {}",
            rollback.message()
        );
        assert!(
            rollback.message().contains("could not be removed"),
            "{}",
            rollback.message()
        );
        assert!(
            draftsman_dir.exists(),
            "a directory that could not be removed stays in place"
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_created_draftsman_directory_whose_listing_fails_is_reported_and_kept() {
        let fixture = unique_dir("created-dir-unlistable");
        let draftsman_dir = fixture.join(".draftsman");
        fs::create_dir(&draftsman_dir).unwrap();
        let state = created_dir_state(&fixture, Vec::new());

        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&draftsman_dir, fs::Permissions::from_mode(0o000)).unwrap();
        let listing_error = match fs::read_dir(&draftsman_dir) {
            Ok(_) => None,
            Err(error) => Some(error.to_string()),
        };
        let report = fail(
            Vec::new(),
            injected_failure(&fixture.join(GLOSSARY_RELATIVE)),
            &state,
        );
        // As root the directory can be listed, so `fail` removes the emptied
        // directory; tolerate its absence when restoring permissions.
        let _ = fs::set_permissions(&draftsman_dir, fs::Permissions::from_mode(0o755));

        // Privileged processes can list the directory: the assertions are
        // skipped and the fixture cleaned up.
        let Some(listing_error) = listing_error else {
            cleanup(&fixture);
            return;
        };
        assert_eq!(report.findings.len(), 2, "{:?}", report.findings);
        assert_eq!(report.findings[0].code(), codes::FILESYSTEM_ERROR);
        let rollback = &report.findings[1];
        assert_eq!(rollback.code(), codes::ROLLBACK_INCOMPLETE);
        assert!(
            rollback
                .message()
                .contains(&draftsman_dir.display().to_string()),
            "the finding names the directory: {}",
            rollback.message()
        );
        assert!(
            rollback.message().contains(&listing_error),
            "the finding names the error: {}",
            rollback.message()
        );
        assert!(
            draftsman_dir.exists(),
            "a directory that could not be verified empty is never removed"
        );
        cleanup(&fixture);
    }
}
