//! The staged, manifest-last write sequence of the internal initialisation
//! operation (§6.6, §12.1, §12.5): the canonical files are written first
//! and the manifest is committed last as the single commit point. On a
//! failure before the commit point the newly created files are rolled back
//! and, on the override path, the pre-existing canonical files' bytes —
//! staged outside `.draftsman/` under the §12.5 convention before the
//! first overwrite — are restored byte-exact. Any incomplete rollback is
//! reported honestly, naming exactly which files remain and in which
//! state.
//!
//! Canonical paths are never followed through symlinks for writes: the
//! refusal probe established every component as a real directory or
//! regular file under lstat semantics, and writes go to the literal
//! canonical path (§11.5 edge 7). The lstat→write race is the documented
//! residual limitation (§12.3, §12.6).

use std::path::{Path, PathBuf};

use crate::atomic::{atomic_write, remove_file};
use crate::codes;
use crate::envelope::{Finding, domain, severity};
use crate::init::manifest_init;
use crate::init::refusals::{
    GLOSSARY_RELATIVE, GOVERNANCE_RELATIVE, MANIFEST_RELATIVE, PreExisting, canonical_paths,
};
use crate::manifest::sha256_hex;
use crate::staging::{StagingHandle, role, unique_suffix};

/// The staging flow name and sidecar `flow` field of the initialisation
/// operation (§12.5).
const FLOW: &str = "init";

/// The write-phase failure points (§6.6, §12.5): injection seams that make
/// the rollback behaviour mechanically testable. Production runs always
/// use [`FailurePoint::None`]; the other variants are constructed by the
/// engine's own verification only.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FailurePoint {
    /// No injected failure.
    #[default]
    None,
    /// Fail immediately after the glossary write completed.
    AfterGlossaryWrite,
    /// Fail immediately after the governance write completed.
    AfterGovernanceWrite,
    /// Fail immediately before the manifest write (the atomic rename
    /// leaves the previous manifest untouched).
    DuringManifestWrite,
    /// Fail at the k-th rollback step (in application order, 0-based —
    /// the manifest first, then the governance file, then the glossary).
    /// The failure fires after the governance write completes, so a
    /// rollback actually runs; the named step then fails during it.
    DuringRollbackStep(usize),
    /// Make the post-commit staging cleanup fail, so the report shows the
    /// warning inside a successful outcome.
    DuringStagingCleanup,
}

/// One rollback-journal entry, in write order. The journal records, per
/// canonical file, its state before the write phase (§6.6's
/// pre-existing/created state).
#[derive(Debug)]
struct JournalEntry {
    target: PathBuf,
    prior: Prior,
}

/// The prior state of a journaled file.
#[derive(Debug)]
enum Prior {
    /// The file is newly created by this run: the rollback removes it.
    Absent,
    /// The file pre-existed: its bytes are staged in the `restore` entry.
    Staged { entry: PathBuf },
}

/// The remaining state of a file whose rollback step failed (§6.6's
/// honest incomplete-rollback report).
fn remaining_state(prior: &Prior) -> String {
    match prior {
        Prior::Absent => "still present with the content written by this run; \
            the created file could not be deleted"
            .to_string(),
        Prior::Staged { .. } => "still contains the content written by this run; \
            the pre-existing bytes are preserved in its staging entry"
            .to_string(),
    }
}

/// A staged restore entry: the staging entry holding a pre-existing
/// canonical file's bytes, with the project-root-relative target the
/// sidecar names.
#[derive(Debug)]
struct StagedRestore {
    entry: PathBuf,
    relative: &'static str,
}

/// What the write sequence produced: whether the manifest was committed,
/// and the write-phase and rollback findings (empty on an uneventful
/// success apart from a post-commit cleanup warning).
#[derive(Debug)]
pub struct WriteReport {
    pub committed: bool,
    pub findings: Vec<Finding>,
}

/// The state threaded through the write phase and its rollback.
struct WriteState {
    root: PathBuf,
    created_dir: bool,
    journal: Vec<JournalEntry>,
    staged: Option<(StagingHandle, Vec<StagedRestore>)>,
    failure_point: FailurePoint,
}

/// Executes the write sequence (§6.6): staging of the override-path
/// restore bytes, creation of `.draftsman/` when absent, the glossary
/// write, the governance write, and the manifest write last — the single
/// commit point. Every failure before the commit point applies the
/// best-effort rollback and reports the original error plus any
/// incomplete-rollback findings; after the commit point nothing can fail
/// the operation (a post-commit staging-cleanup failure is a warning
/// inside a successful report).
pub fn write_sequence(
    root: &Path,
    glossary_bytes: &[u8],
    governance_bytes: &[u8],
    pre_existing: PreExisting,
    override_: bool,
    draftsman_dir_present: bool,
    failure_point: FailurePoint,
) -> WriteReport {
    let mut findings = Vec::new();

    // Staging is engaged only on the override path, and only for the
    // pre-existing files whose bytes must be restorable (§12.5): the
    // non-override path creates nothing under `.draftsman-staging/`.
    let staged = if override_ && pre_existing.any() {
        match stage_restore_bytes(root, pre_existing) {
            Ok(staged) => Some(staged),
            Err(findings) => {
                return WriteReport {
                    committed: false,
                    findings,
                };
            }
        }
    } else {
        None
    };

    let draftsman_dir = root.join(".draftsman");
    let created_dir = !draftsman_dir_present;
    if created_dir && let Err(error) = std::fs::create_dir(&draftsman_dir) {
        findings.push(filesystem_error_finding(&draftsman_dir, &error));
        // Nothing has been written yet; the staged entries are cleaned
        // and there is nothing to restore (§12.5).
        clean_staged_entries(&staged, &mut findings, &[]);
        return WriteReport {
            committed: false,
            findings,
        };
    }

    let state = WriteState {
        root: root.to_path_buf(),
        created_dir,
        journal: Vec::new(),
        staged,
        failure_point,
    };
    write_canonical_files(
        state,
        glossary_bytes,
        governance_bytes,
        pre_existing,
        findings,
    )
}

/// Stages the pre-existing canonical files' bytes (§12.5): role
/// `restore`, flow `init`, one correlation id per run, the
/// project-root-relative canonical path as the sidecar target — all three
/// pre-existing files, so an overwritten manifest is inside the rollback
/// scope as well. A staging failure before the first overwrite cleans the
/// entries staged so far and fails the operation before anything is
/// overwritten.
fn stage_restore_bytes(
    root: &Path,
    pre_existing: PreExisting,
) -> Result<(StagingHandle, Vec<StagedRestore>), Vec<Finding>> {
    let handle = StagingHandle::new(root);
    if let Err(error) = handle.prepare() {
        return Err(vec![staging_error_finding(&error)]);
    }
    let correlation_id = format!("{FLOW}-{}", unique_suffix());
    let mut entries = Vec::new();
    let mut findings = Vec::new();
    for (exists, relative) in [
        (pre_existing.glossary, GLOSSARY_RELATIVE),
        (pre_existing.governance, GOVERNANCE_RELATIVE),
        (pre_existing.manifest, MANIFEST_RELATIVE),
    ] {
        if !exists {
            continue;
        }
        let target = root.join(relative);
        let bytes = match std::fs::read(&target) {
            Ok(bytes) => bytes,
            Err(error) => {
                findings.push(filesystem_error_finding(&target, &error));
                clean_staged_entries(&Some((handle, entries)), &mut findings, &[]);
                return Err(findings);
            }
        };
        match handle.stage(FLOW, role::RESTORE, relative, &correlation_id, &bytes) {
            Ok(entry) => entries.push(StagedRestore { entry, relative }),
            Err(error) => {
                findings.push(staging_error_finding(&error));
                clean_staged_entries(&Some((handle, entries)), &mut findings, &[]);
                return Err(findings);
            }
        }
    }
    Ok((handle, entries))
}

/// The write phase over the three canonical files, in order, with the
/// manifest last.
fn write_canonical_files(
    mut state: WriteState,
    glossary_bytes: &[u8],
    governance_bytes: &[u8],
    pre_existing: PreExisting,
    mut findings: Vec<Finding>,
) -> WriteReport {
    let (glossary_path, governance_path, manifest_path) = canonical_paths(&state.root);
    let staged_entry = |relative: &str| -> Option<PathBuf> {
        state.staged.as_ref().and_then(|(_, entries)| {
            entries
                .iter()
                .find(|staged| staged.relative == relative)
                .map(|staged| staged.entry.clone())
        })
    };

    // Glossary.
    state.journal.push(JournalEntry {
        target: glossary_path.clone(),
        prior: prior_for(pre_existing.glossary, staged_entry(GLOSSARY_RELATIVE)),
    });
    if let Err(error) = atomic_write(&glossary_path, glossary_bytes) {
        return fail(
            findings,
            filesystem_error_finding(&glossary_path, &error),
            &state,
        );
    }
    if state.failure_point == FailurePoint::AfterGlossaryWrite {
        return fail(
            findings,
            injected_failure_finding(&state.failure_point),
            &state,
        );
    }

    // Governance.
    state.journal.push(JournalEntry {
        target: governance_path.clone(),
        prior: prior_for(pre_existing.governance, staged_entry(GOVERNANCE_RELATIVE)),
    });
    if let Err(error) = atomic_write(&governance_path, governance_bytes) {
        return fail(
            findings,
            filesystem_error_finding(&governance_path, &error),
            &state,
        );
    }
    if state.failure_point == FailurePoint::AfterGovernanceWrite
        || matches!(state.failure_point, FailurePoint::DuringRollbackStep(_))
    {
        return fail(
            findings,
            injected_failure_finding(&state.failure_point),
            &state,
        );
    }

    // The manifest is committed last (§6.6): the hash covers the exact
    // committed glossary bytes.
    let glossary_hash = sha256_hex(glossary_bytes);
    let manifest_bytes =
        manifest_init::serialise(&manifest_init::initial_manifest(&glossary_hash)).into_bytes();
    if state.failure_point == FailurePoint::DuringManifestWrite {
        return fail(
            findings,
            injected_failure_finding(&state.failure_point),
            &state,
        );
    }
    state.journal.push(JournalEntry {
        target: manifest_path.clone(),
        prior: prior_for(pre_existing.manifest, staged_entry(MANIFEST_RELATIVE)),
    });
    if let Err(error) = atomic_write(&manifest_path, &manifest_bytes) {
        return fail(
            findings,
            filesystem_error_finding(&manifest_path, &error),
            &state,
        );
    }

    // The commit point has passed: the project is initialised (§6.5). The
    // writer cleans its own staging entries (§12.5); a cleanup failure is
    // a warning inside a successful report, never a denial of the
    // initialised state.
    let mut leftovers: Vec<String> = Vec::new();
    if let Some((handle, entries)) = &state.staged {
        for staged in entries {
            let failed = state.failure_point == FailurePoint::DuringStagingCleanup
                || handle.clean_entry(&staged.entry).is_err();
            if failed {
                leftovers.push(staged.entry.display().to_string());
            }
        }
    }
    if !leftovers.is_empty() {
        findings.push(Finding::new(
            domain::FILESYSTEM,
            severity::WARNING,
            codes::STAGING_CLEANUP_INCOMPLETE,
            format!(
                "the project is initialised, but the staging entries of this run \
                 could not be cleaned: {}; their sidecars identify them",
                leftovers.join(", ")
            ),
        ));
    }
    WriteReport {
        committed: true,
        findings,
    }
}

/// The prior state of a journaled file: a pre-existing file's bytes are
/// staged, a created file is absent before the run.
fn prior_for(pre_existing: bool, staged_entry: Option<PathBuf>) -> Prior {
    match (pre_existing, staged_entry) {
        (true, Some(entry)) => Prior::Staged { entry },
        (true, None) => unreachable!("a pre-existing file's bytes are staged before the write"),
        (false, _) => Prior::Absent,
    }
}

/// The failure path (§6.6): the original error finding, then the
/// best-effort rollback applied in reverse write order, then the honest
/// incomplete-rollback report and the staging cleanup.
fn fail(mut findings: Vec<Finding>, original: Finding, state: &WriteState) -> WriteReport {
    findings.push(original);

    // The rollback is applied in reverse write order: the manifest first,
    // then the governance file, then the glossary. A step that fails does
    // not abort the rollback; the journal continues.
    let mut keep: Vec<PathBuf> = Vec::new();
    for (index, entry) in state.journal.iter().rev().enumerate() {
        if state.failure_point == FailurePoint::DuringRollbackStep(index) {
            findings.push(rollback_incomplete_finding(&entry.target, &entry.prior));
            if let Prior::Staged { entry } = &entry.prior {
                keep.push(entry.clone());
            }
            continue;
        }
        match &entry.prior {
            Prior::Absent => {
                if remove_file(&entry.target).is_err() {
                    findings.push(rollback_incomplete_finding(&entry.target, &entry.prior));
                }
            }
            Prior::Staged {
                entry: staged_entry,
            } => {
                let restored = state.staged.as_ref().and_then(|(handle, _)| {
                    handle
                        .read_entry(staged_entry)
                        .ok()
                        .and_then(|bytes| atomic_write(&entry.target, &bytes).ok())
                });
                if restored.is_none() {
                    findings.push(rollback_incomplete_finding(&entry.target, &entry.prior));
                    // The entry may hold the only recoverable copy of the
                    // pre-existing bytes; it is kept deliberately and its
                    // sidecar identifies it (§12.5).
                    keep.push(staged_entry.clone());
                }
            }
        }
    }

    // A `.draftsman/` directory created by this run is removed when the
    // rollback has emptied it (best-effort); its failure is reported
    // through the incomplete-rollback discipline.
    if state.created_dir {
        let draftsman_dir = state.root.join(".draftsman");
        let empty = std::fs::read_dir(&draftsman_dir)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if empty && std::fs::remove_dir(&draftsman_dir).is_err() {
            findings.push(Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::ROLLBACK_INCOMPLETE,
                format!(
                    "the rollback of the failed initialisation run is incomplete: {} \
                     (the directory created by this run could not be removed)",
                    draftsman_dir.display()
                ),
            ));
        }
    }

    // The flow cleans its staging entries except the `restore` entries
    // whose restore failed — those are kept deliberately (§12.5).
    clean_staged_entries(&state.staged, &mut findings, &keep);
    WriteReport {
        committed: false,
        findings,
    }
}

/// Cleans the flow's staging entries except the ones named in `keep`
/// (§12.5's writer-cleans-own discipline); cleanup failures are reported
/// as filesystem errors.
fn clean_staged_entries(
    staged: &Option<(StagingHandle, Vec<StagedRestore>)>,
    findings: &mut Vec<Finding>,
    keep: &[PathBuf],
) {
    if let Some((handle, entries)) = staged {
        for staged in entries {
            if keep.contains(&staged.entry) {
                continue;
            }
            if let Err(error) = handle.clean_entry(&staged.entry) {
                findings.push(staging_error_finding(&error));
            }
        }
    }
}

fn rollback_incomplete_finding(target: &Path, prior: &Prior) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::ROLLBACK_INCOMPLETE,
        format!(
            "the rollback of the failed initialisation run is incomplete: {} ({})",
            target.display(),
            remaining_state(prior)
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

fn staging_error_finding(error: &crate::staging::StagingError) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        error.code,
        error.message.clone(),
    )
}

/// The finding an injected failure point reports.
fn injected_failure_finding(point: &FailurePoint) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::FILESYSTEM_ERROR,
        format!("the file operation failed: injected failure at {point:?}"),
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
    const PRIOR_GLOSSARY: &[u8] = b"prior glossary";
    const PRIOR_GOVERNANCE: &[u8] = b"prior governance";
    const PRIOR_MANIFEST: &[u8] = b"{\n  \"old\": true\n}\n";

    fn pre_existing_all() -> PreExisting {
        PreExisting {
            glossary: true,
            governance: true,
            manifest: true,
        }
    }

    fn write_pre_existing(root: &Path) {
        fs::create_dir_all(root.join(".draftsman")).unwrap();
        fs::write(root.join(GLOSSARY_RELATIVE), PRIOR_GLOSSARY).unwrap();
        fs::write(root.join(GOVERNANCE_RELATIVE), PRIOR_GOVERNANCE).unwrap();
        fs::write(root.join(MANIFEST_RELATIVE), PRIOR_MANIFEST).unwrap();
    }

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
    fn the_happy_sequence_leaves_the_three_files_and_no_staging_leftovers() {
        let fixture = unique_dir("happy-override");
        write_pre_existing(&fixture);
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            pre_existing_all(),
            true,
            true,
            FailurePoint::None,
        );
        assert!(report.committed, "{:?}", report.findings);
        assert!(report.findings.is_empty(), "{:?}", report.findings);
        assert_committed_files(&fixture);
        // The override path's staging entries are cleaned on success.
        assert!(
            fs::read_dir(fixture.join(".draftsman-staging/core"))
                .unwrap()
                .count()
                == 0
        );
        cleanup(&fixture);
    }

    #[test]
    fn the_non_override_path_never_touches_staging() {
        let fixture = unique_dir("happy-fresh");
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            PreExisting::default(),
            false,
            false,
            FailurePoint::None,
        );
        assert!(report.committed, "{:?}", report.findings);
        assert_committed_files(&fixture);
        assert!(!fixture.join(".draftsman-staging").exists());
        // The created `.draftsman/` stays on success.
        assert!(fixture.join(".draftsman").is_dir());
        cleanup(&fixture);
    }

    #[test]
    fn a_failure_after_the_glossary_write_rolls_back_a_fresh_project() {
        let fixture = unique_dir("rollback-fresh");
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            PreExisting::default(),
            false,
            false,
            FailurePoint::AfterGlossaryWrite,
        );
        assert!(!report.committed);
        // The created glossary is removed; the governance file and the
        // manifest were never written.
        assert!(!fixture.join(GLOSSARY_RELATIVE).exists());
        assert!(!fixture.join(GOVERNANCE_RELATIVE).exists());
        assert!(!fixture.join(MANIFEST_RELATIVE).exists());
        // The created `.draftsman/` is removed when empty.
        assert!(!fixture.join(".draftsman").exists());
        // The original error finding is the injected failure.
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code() == codes::FILESYSTEM_ERROR
                    && finding.message().contains("injected failure"))
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_failure_on_the_override_path_restores_the_staged_bytes() {
        let fixture = unique_dir("rollback-override");
        write_pre_existing(&fixture);
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            pre_existing_all(),
            true,
            true,
            FailurePoint::AfterGovernanceWrite,
        );
        assert!(!report.committed);
        // All three pre-existing files are restored byte-exact.
        assert_eq!(
            fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(),
            PRIOR_GLOSSARY
        );
        assert_eq!(
            fs::read(fixture.join(GOVERNANCE_RELATIVE)).unwrap(),
            PRIOR_GOVERNANCE
        );
        assert_eq!(
            fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap(),
            PRIOR_MANIFEST
        );
        // The staging entries are cleaned after a complete restore.
        assert!(
            fs::read_dir(fixture.join(".draftsman-staging/core"))
                .unwrap()
                .count()
                == 0
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_failure_during_the_manifest_write_leaves_the_prior_state() {
        let fixture = unique_dir("rollback-manifest");
        write_pre_existing(&fixture);
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            pre_existing_all(),
            true,
            true,
            FailurePoint::DuringManifestWrite,
        );
        assert!(!report.committed);
        assert_eq!(
            fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(),
            PRIOR_GLOSSARY
        );
        assert_eq!(
            fs::read(fixture.join(GOVERNANCE_RELATIVE)).unwrap(),
            PRIOR_GOVERNANCE
        );
        assert_eq!(
            fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap(),
            PRIOR_MANIFEST
        );
        // No temporary file is left in the target directory.
        let strays: Vec<_> = fs::read_dir(fixture.join(".draftsman"))
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".tmp-"))
            .collect();
        assert!(strays.is_empty(), "leftover temp files: {strays:?}");
        cleanup(&fixture);
    }

    #[test]
    fn an_incomplete_rollback_is_reported_honestly_and_keeps_the_restore_entry() {
        let fixture = unique_dir("rollback-incomplete");
        write_pre_existing(&fixture);
        // Application order: governance (0), glossary (1) — the manifest
        // is never written by this run.
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            pre_existing_all(),
            true,
            true,
            FailurePoint::DuringRollbackStep(0),
        );
        assert!(!report.committed);
        // The manifest was never written; the governance restore was made
        // to fail; the glossary restore still ran.
        assert_eq!(
            fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap(),
            PRIOR_MANIFEST
        );
        assert_eq!(
            fs::read(fixture.join(GOVERNANCE_RELATIVE)).unwrap(),
            GOVERNANCE
        );
        assert_eq!(
            fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(),
            PRIOR_GLOSSARY
        );
        let incomplete: Vec<_> = report
            .findings
            .iter()
            .filter(|finding| finding.code() == codes::ROLLBACK_INCOMPLETE)
            .collect();
        assert_eq!(incomplete.len(), 1);
        assert!(
            incomplete[0].message().contains(GOVERNANCE_RELATIVE),
            "{}",
            incomplete[0].message()
        );
        assert!(
            incomplete[0]
                .message()
                .contains("pre-existing bytes are preserved"),
            "{}",
            incomplete[0].message()
        );
        // The failed-restore `restore` entry is kept with its sidecar.
        let core = fixture.join(".draftsman-staging/core");
        let leftovers: Vec<_> = fs::read_dir(&core)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.ends_with(".sidecar.json"))
            .collect();
        assert_eq!(leftovers.len(), 1, "the failed-restore entry is kept");
        assert!(
            core.join(format!("{}.sidecar.json", leftovers[0])).exists(),
            "the kept entry carries its sidecar"
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_mixed_created_and_restored_rollback_removes_and_restores() {
        // Only the glossary pre-exists: the governance file and manifest
        // are created (removed on rollback), the glossary restored.
        let fixture = unique_dir("rollback-mixed");
        write_pre_existing(&fixture);
        fs::remove_file(fixture.join(GOVERNANCE_RELATIVE)).unwrap();
        fs::remove_file(fixture.join(MANIFEST_RELATIVE)).unwrap();
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            PreExisting {
                glossary: true,
                governance: false,
                manifest: false,
            },
            true,
            true,
            FailurePoint::AfterGovernanceWrite,
        );
        assert!(!report.committed);
        assert_eq!(
            fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(),
            PRIOR_GLOSSARY
        );
        assert!(!fixture.join(GOVERNANCE_RELATIVE).exists());
        assert!(!fixture.join(MANIFEST_RELATIVE).exists());
        // The `.draftsman/` directory was not created by this run and
        // stays.
        assert!(fixture.join(".draftsman").is_dir());
        assert!(
            report
                .findings
                .iter()
                .all(|finding| finding.code() != codes::ROLLBACK_INCOMPLETE)
        );
        cleanup(&fixture);
    }

    #[test]
    fn a_created_directory_is_removed_on_rollback_when_empty() {
        let fixture = unique_dir("rollback-dir");
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            PreExisting::default(),
            false,
            false,
            FailurePoint::AfterGovernanceWrite,
        );
        assert!(!report.committed);
        assert!(!fixture.join(".draftsman").exists());
        cleanup(&fixture);
    }

    #[test]
    fn staging_engages_only_for_pre_existing_files() {
        // An override run against a fresh project engages no staging: the
        // unrecognisable-content refusal is not a fresh-run condition.
        let fixture = unique_dir("override-fresh");
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            PreExisting::default(),
            true,
            false,
            FailurePoint::None,
        );
        assert!(report.committed, "{:?}", report.findings);
        assert!(!fixture.join(".draftsman-staging").exists());
        assert_committed_files(&fixture);
        cleanup(&fixture);
    }

    #[test]
    fn unrecognisable_staging_content_is_refused_before_any_overwrite() {
        let fixture = unique_dir("staging-refusal");
        write_pre_existing(&fixture);
        let core = fixture.join(".draftsman-staging/core");
        fs::create_dir_all(&core).unwrap();
        fs::write(core.join("mystery"), b"no sidecar").unwrap();
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            pre_existing_all(),
            true,
            true,
            FailurePoint::None,
        );
        assert!(!report.committed);
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code() == codes::UNRECOGNISABLE_STAGING_ENTRY)
        );
        // Nothing was overwritten.
        assert_eq!(
            fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(),
            PRIOR_GLOSSARY
        );
        cleanup(&fixture);
    }

    #[test]
    fn the_post_commit_cleanup_failure_is_a_warning_inside_success() {
        let fixture = unique_dir("cleanup-warning");
        write_pre_existing(&fixture);
        let report = write_sequence(
            &fixture,
            GLOSSARY,
            GOVERNANCE,
            pre_existing_all(),
            true,
            true,
            FailurePoint::DuringStagingCleanup,
        );
        // The commit point has passed: the project is initialised and the
        // report says so.
        assert!(report.committed);
        assert_eq!(
            report
                .findings
                .iter()
                .filter(|finding| finding.code() == codes::STAGING_CLEANUP_INCOMPLETE)
                .count(),
            1
        );
        let warning = report
            .findings
            .iter()
            .find(|finding| finding.code() == codes::STAGING_CLEANUP_INCOMPLETE)
            .unwrap();
        assert_eq!(warning.severity(), "warning");
        assert!(warning.message().contains("the project is initialised"));
        // The committed files are in place and the leftovers are named.
        assert_committed_files(&fixture);
        assert!(warning.message().contains(".draftsman-staging"));
        cleanup(&fixture);
    }
}
