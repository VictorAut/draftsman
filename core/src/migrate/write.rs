//! The staged, restore-protected write phase of the approved-migration
//! operation (§12.5, §12.1, §6.6 pattern): the restore bytes of every
//! in-scope canonical file are staged under the §12.5 `migration-restore`
//! role before the first write, the rewritten canonical files are written
//! in fixed order with the manifest committed last as the single commit
//! point, and any failure before the commit point rolls the written files
//! back **from the staged entries** — each in-scope file's prior bytes
//! restored byte-exact by atomic replacement, in reverse write order. Any
//! incomplete rollback is reported honestly, naming exactly which files
//! remain and in which state.
//!
//! Staging is engaged on every invocation: every migration rewrites the
//! manifest, so the §12.5 unrecognisable-content refusal for the subtree
//! it must create or use applies to every run.
//!
//! Canonical paths are never followed through symlinks for writes: the
//! ladder's probe established every named input as a regular file and the
//! `.draftsman/` directory as a real directory under lstat semantics, and
//! writes go to the literal canonical path (§11.5 edge 7). The
//! lstat→write race is the documented residual limitation (§12.3, §12.6).

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::atomic::atomic_write;
use crate::codes;
use crate::envelope::{Finding, domain, severity};
use crate::init::manifest_init;
use crate::init::refusals::MANIFEST_RELATIVE;
use crate::migrate::step::CanonicalFile;
use crate::staging::{StagingHandle, role, unique_suffix};

/// The staging flow name and sidecar `flow` field of the migration
/// operation (§12.5).
const FLOW: &str = "migrate";

/// The write-phase failure points (§12.5, §6.6 pattern): injection seams
/// that make the staged-restore behaviour mechanically testable.
/// Production runs always use [`FailurePoint::None`]; the other variants
/// are constructed by the engine's own verification only.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FailurePoint {
    /// No injected failure.
    #[default]
    None,
    /// Fail immediately before the glossary write would begin.
    BeforeGlossaryWrite,
    /// Fail immediately after the glossary write completed.
    AfterGlossaryWrite,
    /// Fail immediately before the governance write would begin.
    BeforeGovernanceWrite,
    /// Fail immediately after the governance write completed.
    AfterGovernanceWrite,
    /// Fail immediately before the manifest write (the atomic rename
    /// leaves the previous manifest untouched).
    BeforeManifestWrite,
    /// Fail immediately after the manifest write — past the commit point:
    /// the migration has happened, and the report is a success with the
    /// uncleaned staging entries named as a warning.
    AfterManifestWrite,
    /// Fail at the k-th rollback restore (in application order, 0-based —
    /// reverse write order). The original failure fires after the last
    /// rewrite write completed, so a rollback actually runs, and the named
    /// restore step then fails during it.
    DuringRollbackRestore(usize),
    /// Make the post-commit staging cleanup fail, so the report shows the
    /// warning inside a successful outcome.
    DuringStagingCleanup,
}

/// One in-scope file's staged restore entry, keyed by its canonical-file
/// identity (`None` for the manifest).
#[derive(Debug)]
struct ScopedFile {
    file: Option<CanonicalFile>,
    staged_entry: PathBuf,
}

/// The write phase's request: the canonical project root, the candidate
/// representations, the current bytes they are compared against, and the
/// injected failure point.
pub struct WriteRequest<'a> {
    /// The canonical project root.
    pub root: &'a Path,
    /// The engine-invariant-applied candidate manifest value.
    pub manifest_candidate: &'a Value,
    /// The current exact bytes of the manifest file.
    pub current_manifest: &'a [u8],
    /// Candidate bytes per rewritten canonical file, in
    /// [`CanonicalFile`] order.
    pub rewrites: &'a [(CanonicalFile, Vec<u8>)],
    /// Current exact bytes per rewritten canonical file, in the same
    /// order.
    pub current: &'a [(CanonicalFile, Vec<u8>)],
    /// The injected write-phase failure point.
    pub failure: FailurePoint,
}

/// What the write sequence produced: whether the migration was committed
/// (the manifest now records the destination state), the write-phase and
/// rollback findings, and the canonical files actually written (skipped
/// byte-identical candidates are not listed).
#[derive(Debug)]
pub struct WriteReport {
    pub committed: bool,
    pub findings: Vec<Finding>,
    pub written: Vec<CanonicalFile>,
}

/// Executes the write sequence (§12.5, §6.6 pattern): staging of the
/// migration restore bytes for every in-scope file, the rewritten
/// canonical files in fixed order with skip-on-identical, and the manifest
/// write last — the single commit point. Every failure before the commit
/// point applies the best-effort rollback from the staged entries and
/// reports the original error plus any incomplete-rollback findings; after
/// the commit point nothing can fail the operation (a post-commit
/// staging-cleanup failure is a warning inside a successful report).
pub fn write_sequence(request: &WriteRequest) -> WriteReport {
    let mut findings = Vec::new();

    // Staging is always engaged (every migration rewrites the manifest):
    // the §12.5 unrecognisable-content refusal applies to every run.
    let handle = StagingHandle::new(request.root);
    if let Err(error) = handle.prepare() {
        return WriteReport {
            committed: false,
            findings: vec![staging_error_finding(&error)],
            written: Vec::new(),
        };
    }
    let correlation_id = format!("{FLOW}-{}", unique_suffix());
    let mut staged: Vec<ScopedFile> = Vec::new();
    for scoped in in_scope_files(request) {
        match handle.stage(
            FLOW,
            role::MIGRATION_RESTORE,
            scoped.relative,
            &correlation_id,
            scoped.current_bytes,
        ) {
            Ok(entry) => staged.push(ScopedFile {
                file: scoped.file,
                staged_entry: entry,
            }),
            Err(error) => {
                findings.push(staging_error_finding(&error));
                clean_staged_entries(&handle, &staged, &mut findings, &[]);
                return WriteReport {
                    committed: false,
                    findings,
                    written: Vec::new(),
                };
            }
        }
    }

    let state = WriteState {
        handle,
        staged,
        journal: Vec::new(),
        written: Vec::new(),
        failure: request.failure,
    };
    write_files(request, state, findings)
}

/// One in-scope file's staging identity, before its entry exists.
struct InScopeFile<'a> {
    /// `None` for the manifest, `Some` for a rewritten canonical file.
    file: Option<CanonicalFile>,
    relative: &'static str,
    current_bytes: &'a [u8],
}

/// The in-scope files for staging: the manifest first, then the rewritten
/// canonical files in canonical order, each with its project-root-relative
/// path and its current bytes.
fn in_scope_files<'a>(request: &'a WriteRequest<'a>) -> Vec<InScopeFile<'a>> {
    let mut files = vec![InScopeFile {
        file: None,
        relative: MANIFEST_RELATIVE,
        current_bytes: request.current_manifest,
    }];
    for (index, (file, _)) in request.rewrites.iter().enumerate() {
        files.push(InScopeFile {
            file: Some(*file),
            relative: file.relative(),
            current_bytes: &request.current[index].1,
        });
    }
    files
}

/// The state threaded through the write phase and its rollback.
struct WriteState {
    handle: StagingHandle,
    staged: Vec<ScopedFile>,
    /// The files actually written so far, in write order, each with its
    /// staged restore entry.
    journal: Vec<(CanonicalFile, PathBuf, PathBuf)>,
    written: Vec<CanonicalFile>,
    failure: FailurePoint,
}

/// The write phase over the rewritten canonical files and the manifest.
fn write_files(
    request: &WriteRequest,
    mut state: WriteState,
    mut findings: Vec<Finding>,
) -> WriteReport {
    for (index, (file, candidate_bytes)) in request.rewrites.iter().enumerate() {
        let target = request.root.join(file.relative());
        if state.failure == before_point(*file) {
            return fail(findings, injected_failure_finding(state.failure), &state);
        }
        // Skip-on-identical: a candidate byte-equal to the current content
        // is not written, so the file's mtime stays untouched.
        if candidate_bytes.as_slice() != request.current[index].1 {
            if let Err(error) = atomic_write(&target, candidate_bytes) {
                return fail(findings, filesystem_error_finding(&target, &error), &state);
            }
            let entry = state
                .staged
                .iter()
                .find(|scoped| scoped.file == Some(*file))
                .map(|scoped| scoped.staged_entry.clone())
                .expect("every in-scope file's restore bytes are staged");
            state.journal.push((*file, target, entry));
            state.written.push(*file);
        }
        if state.failure == after_point(*file) {
            return fail(findings, injected_failure_finding(state.failure), &state);
        }
    }

    // A rollback-restore injection fires the original failure after the
    // last rewrite write completed, so a rollback actually runs and the
    // named restore step then fails during it.
    if matches!(state.failure, FailurePoint::DuringRollbackRestore(_)) {
        return fail(findings, injected_failure_finding(state.failure), &state);
    }

    // The manifest is committed last (§6.6 pattern): the single commit
    // point whose atomic rename leaves the previous manifest untouched on
    // failure.
    let manifest_target = request.root.join(MANIFEST_RELATIVE);
    if state.failure == FailurePoint::BeforeManifestWrite {
        return fail(findings, injected_failure_finding(state.failure), &state);
    }
    let manifest_bytes = manifest_init::serialise(request.manifest_candidate).into_bytes();
    if manifest_bytes != request.current_manifest
        && let Err(error) = atomic_write(&manifest_target, &manifest_bytes)
    {
        return fail(
            findings,
            filesystem_error_finding(&manifest_target, &error),
            &state,
        );
    }
    if state.failure == FailurePoint::AfterManifestWrite {
        // Past the commit point: the migration has happened. The report is
        // a success whose uncleaned staging entries are named as a
        // warning (§16.1: never report failure for a completed run).
        let mut leftovers = Vec::new();
        for scoped in &state.staged {
            leftovers.push(scoped.staged_entry.display().to_string());
        }
        findings.push(cleanup_incomplete_finding(&leftovers));
        return WriteReport {
            committed: true,
            findings,
            written: state.written,
        };
    }

    // The commit point has passed: the project is migrated. The writer
    // cleans its own staging entries (§12.5); a cleanup failure is a
    // warning inside a successful report, never a denial of the migrated
    // state.
    let mut leftovers: Vec<String> = Vec::new();
    for scoped in &state.staged {
        let failed = state.failure == FailurePoint::DuringStagingCleanup
            || state.handle.clean_entry(&scoped.staged_entry).is_err();
        if failed {
            leftovers.push(scoped.staged_entry.display().to_string());
        }
    }
    if !leftovers.is_empty() {
        findings.push(cleanup_incomplete_finding(&leftovers));
    }
    WriteReport {
        committed: true,
        findings,
        written: state.written,
    }
}

fn before_point(file: CanonicalFile) -> FailurePoint {
    match file {
        CanonicalFile::Glossary => FailurePoint::BeforeGlossaryWrite,
        CanonicalFile::Governance => FailurePoint::BeforeGovernanceWrite,
    }
}

fn after_point(file: CanonicalFile) -> FailurePoint {
    match file {
        CanonicalFile::Glossary => FailurePoint::AfterGlossaryWrite,
        CanonicalFile::Governance => FailurePoint::AfterGovernanceWrite,
    }
}

/// The failure path (§12.5's restore protection): the original error
/// finding, then the best-effort rollback applied in reverse write order
/// — each written file's prior bytes restored byte-exact **from its staged
/// `migration-restore` entry** — then the honest incomplete-rollback
/// report and the staging cleanup. A restore that fails does not abort the
/// rollback; the journal continues, and the failed restore's entry is kept
/// deliberately (it may hold the only recoverable copy).
fn fail(mut findings: Vec<Finding>, original: Finding, state: &WriteState) -> WriteReport {
    findings.push(original);

    let mut keep: Vec<PathBuf> = Vec::new();
    for (index, (file, target, entry)) in state.journal.iter().rev().enumerate() {
        if state.failure == FailurePoint::DuringRollbackRestore(index) {
            findings.push(rollback_incomplete_finding(file.relative(), target));
            keep.push(entry.clone());
            continue;
        }
        let restored = state
            .handle
            .read_entry(entry)
            .ok()
            .and_then(|bytes| atomic_write(target, &bytes).ok());
        if restored.is_none() {
            findings.push(rollback_incomplete_finding(file.relative(), target));
            // The entry may hold the only recoverable copy of the
            // pre-migration bytes; it is kept deliberately and its sidecar
            // identifies it (§12.5).
            keep.push(entry.clone());
        }
    }

    // The flow cleans its staging entries except the ones whose restore
    // failed — those are kept deliberately (§12.5).
    clean_staged_entries(&state.handle, &state.staged, &mut findings, &keep);
    WriteReport {
        committed: false,
        findings,
        written: state.written.clone(),
    }
}

/// Cleans the flow's staging entries except the ones named in `keep`
/// (§12.5's writer-cleans-own discipline); cleanup failures are reported
/// as filesystem errors.
fn clean_staged_entries(
    handle: &StagingHandle,
    staged: &[ScopedFile],
    findings: &mut Vec<Finding>,
    keep: &[PathBuf],
) {
    for scoped in staged {
        if keep.contains(&scoped.staged_entry) {
            continue;
        }
        if let Err(error) = handle.clean_entry(&scoped.staged_entry) {
            findings.push(staging_error_finding(&error));
        }
    }
}

fn rollback_incomplete_finding(relative: &str, target: &Path) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::ROLLBACK_INCOMPLETE,
        format!(
            "the rollback of the failed migration run is incomplete: {} \
             (still contains the content written by this run; the pre-migration \
             bytes are preserved in its staging entry)",
            target.display(),
        ),
    )
    .with_location(relative)
}

fn cleanup_incomplete_finding(leftovers: &[String]) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::WARNING,
        codes::STAGING_CLEANUP_INCOMPLETE,
        format!(
            "the project is migrated, but the staging entries of this run \
             could not be cleaned: {}; their sidecars identify them",
            leftovers.join(", ")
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
fn injected_failure_finding(point: FailurePoint) -> Finding {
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
    use serde_json::json;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering as StdOrdering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-migrate-write-test-{}-{}-{}",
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

    const PRIOR_GLOSSARY: &[u8] = b"prior glossary";
    const CANDIDATE_GLOSSARY: &[u8] = b"candidate glossary";
    const PRIOR_GOVERNANCE: &[u8] = b"prior governance";
    const CANDIDATE_GOVERNANCE: &[u8] = b"candidate governance";
    const PRIOR_MANIFEST: &[u8] = b"{\n  \"schema_version\": 0\n}\n";

    fn candidate_manifest() -> Value {
        json!({"schema_version": 1, "initialised": {"state": true}})
    }

    fn candidate_manifest_bytes() -> Vec<u8> {
        manifest_init::serialise(&candidate_manifest()).into_bytes()
    }

    fn write_project(root: &Path) {
        fs::create_dir_all(root.join(".draftsman")).unwrap();
        fs::write(root.join(".draftsman/glossary.md"), PRIOR_GLOSSARY).unwrap();
        fs::write(root.join(".draftsman/governance.md"), PRIOR_GOVERNANCE).unwrap();
        fs::write(root.join(".draftsman/manifest.json"), PRIOR_MANIFEST).unwrap();
    }

    fn request<'a>(
        root: &'a Path,
        candidate: &'a Value,
        rewrites: &'a [(CanonicalFile, Vec<u8>)],
        current: &'a [(CanonicalFile, Vec<u8>)],
        failure: FailurePoint,
    ) -> WriteRequest<'a> {
        WriteRequest {
            root,
            manifest_candidate: candidate,
            current_manifest: PRIOR_MANIFEST,
            rewrites,
            current,
            failure,
        }
    }

    fn assert_project_untouched(root: &Path) {
        assert_eq!(
            fs::read(root.join(".draftsman/glossary.md")).unwrap(),
            PRIOR_GLOSSARY
        );
        assert_eq!(
            fs::read(root.join(".draftsman/governance.md")).unwrap(),
            PRIOR_GOVERNANCE
        );
        assert_eq!(
            fs::read(root.join(".draftsman/manifest.json")).unwrap(),
            PRIOR_MANIFEST
        );
    }

    fn staging_entries(root: &Path) -> Vec<String> {
        let core = root.join(".draftsman-staging/core");
        fs::read_dir(&core)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.ends_with(".sidecar.json"))
            .collect()
    }

    #[test]
    fn the_write_sequence_rewrites_files_with_the_manifest_last() {
        let fixture = unique_dir("happy");
        write_project(&fixture);
        let rewrites = vec![
            (CanonicalFile::Glossary, CANDIDATE_GLOSSARY.to_vec()),
            (CanonicalFile::Governance, CANDIDATE_GOVERNANCE.to_vec()),
        ];
        let current = vec![
            (CanonicalFile::Glossary, PRIOR_GLOSSARY.to_vec()),
            (CanonicalFile::Governance, PRIOR_GOVERNANCE.to_vec()),
        ];
        let candidate = candidate_manifest();
        let report = write_sequence(&request(
            &fixture,
            &candidate,
            &rewrites,
            &current,
            FailurePoint::None,
        ));
        assert!(report.committed, "{:?}", report.findings);
        assert!(report.findings.is_empty(), "{:?}", report.findings);
        assert_eq!(
            report.written,
            vec![CanonicalFile::Glossary, CanonicalFile::Governance]
        );
        assert_eq!(
            fs::read(fixture.join(".draftsman/glossary.md")).unwrap(),
            CANDIDATE_GLOSSARY
        );
        assert_eq!(
            fs::read(fixture.join(".draftsman/governance.md")).unwrap(),
            CANDIDATE_GOVERNANCE
        );
        assert_eq!(
            fs::read(fixture.join(".draftsman/manifest.json")).unwrap(),
            candidate_manifest_bytes()
        );
        // The restore entries are cleaned after a committed run.
        assert!(staging_entries(&fixture).is_empty());
        cleanup(&fixture);
    }

    #[test]
    fn the_staged_entries_carry_the_migration_restore_role() {
        let fixture = unique_dir("sidecar-role");
        write_project(&fixture);
        let rewrites = vec![(CanonicalFile::Glossary, CANDIDATE_GLOSSARY.to_vec())];
        let current = vec![(CanonicalFile::Glossary, PRIOR_GLOSSARY.to_vec())];
        // A mid-phase failure keeps the run from committing; the staged
        // entries are cleaned, but the sidecar discipline is observable
        // through a kept failed-restore entry in the dedicated test below.
        let candidate = candidate_manifest();
        let report = write_sequence(&request(
            &fixture,
            &candidate,
            &rewrites,
            &current,
            FailurePoint::DuringRollbackRestore(0),
        ));
        assert!(!report.committed);
        let core = fixture.join(".draftsman-staging/core");
        let leftovers = staging_entries(&fixture);
        assert_eq!(leftovers.len(), 1);
        let sidecar: Value = serde_json::from_slice(
            &fs::read(core.join(format!("{}.sidecar.json", leftovers[0]))).unwrap(),
        )
        .unwrap();
        assert_eq!(sidecar["flow"], "migrate");
        assert_eq!(sidecar["role"], role::MIGRATION_RESTORE);
        assert_eq!(sidecar["target"], ".draftsman/glossary.md");
        cleanup(&fixture);
    }

    #[test]
    fn a_failure_after_a_rewrite_restores_from_the_staged_entry() {
        let fixture = unique_dir("rollback-glossary");
        write_project(&fixture);
        let rewrites = vec![(CanonicalFile::Glossary, CANDIDATE_GLOSSARY.to_vec())];
        let current = vec![(CanonicalFile::Glossary, PRIOR_GLOSSARY.to_vec())];
        let candidate = candidate_manifest();
        let report = write_sequence(&request(
            &fixture,
            &candidate,
            &rewrites,
            &current,
            FailurePoint::AfterGlossaryWrite,
        ));
        assert!(!report.committed);
        // The glossary was restored byte-exact from its staged entry; the
        // manifest was never touched.
        assert_eq!(
            fs::read(fixture.join(".draftsman/glossary.md")).unwrap(),
            PRIOR_GLOSSARY
        );
        assert_eq!(
            fs::read(fixture.join(".draftsman/manifest.json")).unwrap(),
            PRIOR_MANIFEST
        );
        // The original error is the injected failure; no incomplete
        // rollback finding.
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code() == codes::FILESYSTEM_ERROR
                    && finding.message().contains("injected failure"))
        );
        assert!(
            !report
                .findings
                .iter()
                .any(|finding| finding.code() == codes::ROLLBACK_INCOMPLETE)
        );
        assert!(staging_entries(&fixture).is_empty());
        cleanup(&fixture);
    }

    #[test]
    fn a_manifest_write_failure_leaves_the_pre_migration_state() {
        let fixture = unique_dir("rollback-manifest");
        write_project(&fixture);
        let rewrites = vec![
            (CanonicalFile::Glossary, CANDIDATE_GLOSSARY.to_vec()),
            (CanonicalFile::Governance, CANDIDATE_GOVERNANCE.to_vec()),
        ];
        let current = vec![
            (CanonicalFile::Glossary, PRIOR_GLOSSARY.to_vec()),
            (CanonicalFile::Governance, PRIOR_GOVERNANCE.to_vec()),
        ];
        let candidate = candidate_manifest();
        let report = write_sequence(&request(
            &fixture,
            &candidate,
            &rewrites,
            &current,
            FailurePoint::BeforeManifestWrite,
        ));
        assert!(!report.committed);
        assert_project_untouched(&fixture);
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
    fn a_failed_restore_is_reported_and_its_entry_kept() {
        let fixture = unique_dir("rollback-incomplete");
        write_project(&fixture);
        let rewrites = vec![
            (CanonicalFile::Glossary, CANDIDATE_GLOSSARY.to_vec()),
            (CanonicalFile::Governance, CANDIDATE_GOVERNANCE.to_vec()),
        ];
        let current = vec![
            (CanonicalFile::Glossary, PRIOR_GLOSSARY.to_vec()),
            (CanonicalFile::Governance, PRIOR_GOVERNANCE.to_vec()),
        ];
        // Application order (reverse write): governance (0), glossary (1).
        let candidate = candidate_manifest();
        let report = write_sequence(&request(
            &fixture,
            &candidate,
            &rewrites,
            &current,
            FailurePoint::DuringRollbackRestore(0),
        ));
        assert!(!report.committed);
        // The governance restore was made to fail; the glossary restore
        // still ran.
        assert_eq!(
            fs::read(fixture.join(".draftsman/governance.md")).unwrap(),
            CANDIDATE_GOVERNANCE
        );
        assert_eq!(
            fs::read(fixture.join(".draftsman/glossary.md")).unwrap(),
            PRIOR_GLOSSARY
        );
        let incomplete: Vec<_> = report
            .findings
            .iter()
            .filter(|finding| finding.code() == codes::ROLLBACK_INCOMPLETE)
            .collect();
        assert_eq!(incomplete.len(), 1);
        assert_eq!(incomplete[0].location(), Some(".draftsman/governance.md"));
        assert!(
            incomplete[0]
                .message()
                .contains("pre-migration bytes are preserved"),
            "{}",
            incomplete[0].message()
        );
        // The failed-restore entry is kept deliberately, with its sidecar.
        let leftovers = staging_entries(&fixture);
        assert_eq!(leftovers.len(), 1);
        assert!(
            fixture
                .join(".draftsman-staging/core")
                .join(format!("{}.sidecar.json", leftovers[0]))
                .exists()
        );
        cleanup(&fixture);
    }

    #[test]
    fn unrecognisable_staging_content_blocks_the_run_before_any_write() {
        let fixture = unique_dir("staging-refusal");
        write_project(&fixture);
        let core = fixture.join(".draftsman-staging/core");
        fs::create_dir_all(&core).unwrap();
        fs::write(core.join("mystery"), b"no sidecar").unwrap();
        let rewrites = vec![(CanonicalFile::Glossary, CANDIDATE_GLOSSARY.to_vec())];
        let current = vec![(CanonicalFile::Glossary, PRIOR_GLOSSARY.to_vec())];
        let candidate = candidate_manifest();
        let report = write_sequence(&request(
            &fixture,
            &candidate,
            &rewrites,
            &current,
            FailurePoint::None,
        ));
        assert!(!report.committed);
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code() == codes::UNRECOGNISABLE_STAGING_ENTRY)
        );
        assert_project_untouched(&fixture);
        cleanup(&fixture);
    }

    #[test]
    fn a_post_commit_cleanup_failure_is_a_warning_inside_success() {
        let fixture = unique_dir("cleanup-warning");
        write_project(&fixture);
        let rewrites = vec![(CanonicalFile::Glossary, CANDIDATE_GLOSSARY.to_vec())];
        let current = vec![(CanonicalFile::Glossary, PRIOR_GLOSSARY.to_vec())];
        let candidate = candidate_manifest();
        let report = write_sequence(&request(
            &fixture,
            &candidate,
            &rewrites,
            &current,
            FailurePoint::DuringStagingCleanup,
        ));
        assert!(report.committed);
        assert_eq!(
            fs::read(fixture.join(".draftsman/glossary.md")).unwrap(),
            CANDIDATE_GLOSSARY
        );
        let warning = report
            .findings
            .iter()
            .find(|finding| finding.code() == codes::STAGING_CLEANUP_INCOMPLETE)
            .expect("the leftover entries are named");
        assert_eq!(warning.severity(), "warning");
        assert!(warning.message().contains("the project is migrated"));
        assert_eq!(staging_entries(&fixture).len(), 2);
        cleanup(&fixture);
    }

    #[test]
    fn byte_identical_candidates_are_not_rewritten() {
        let fixture = unique_dir("skip-identical");
        write_project(&fixture);
        let prior_manifest: Value = serde_json::from_slice(PRIOR_MANIFEST).unwrap();
        let rewrites = vec![(CanonicalFile::Glossary, PRIOR_GLOSSARY.to_vec())];
        let current = vec![(CanonicalFile::Glossary, PRIOR_GLOSSARY.to_vec())];
        let request = WriteRequest {
            root: &fixture,
            manifest_candidate: &prior_manifest,
            current_manifest: PRIOR_MANIFEST,
            rewrites: &rewrites,
            current: &current,
            failure: FailurePoint::None,
        };
        let glossary_mtime = fs::metadata(fixture.join(".draftsman/glossary.md"))
            .unwrap()
            .modified()
            .unwrap();
        let manifest_mtime = fs::metadata(fixture.join(".draftsman/manifest.json"))
            .unwrap()
            .modified()
            .unwrap();
        let report = write_sequence(&request);
        assert!(report.committed, "{:?}", report.findings);
        assert!(report.written.is_empty(), "nothing needed writing");
        assert_eq!(
            fs::metadata(fixture.join(".draftsman/glossary.md"))
                .unwrap()
                .modified()
                .unwrap(),
            glossary_mtime,
            "the glossary's mtime is untouched"
        );
        assert_eq!(
            fs::metadata(fixture.join(".draftsman/manifest.json"))
                .unwrap()
                .modified()
                .unwrap(),
            manifest_mtime,
            "the manifest's mtime is untouched"
        );
        assert!(staging_entries(&fixture).is_empty());
        cleanup(&fixture);
    }
}
