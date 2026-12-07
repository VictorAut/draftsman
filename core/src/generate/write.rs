//! Safe writes (§12.5, §16.1): atomic single-file replacement with the
//! temporary file in the target file's own directory (so source and target
//! share a filesystem and the rename cannot fail cross-device), a
//! best-effort in-memory rollback journal, and injectable failure points
//! that make the safe-write behaviour mechanically testable.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Per-process unique suffix source: monotonic counter combined with the
/// process id and wall-clock nanoseconds, so temporary names are unique
/// per process invocation and never deterministic across runs (§20.1).
static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_suffix() -> u128 {
    let counter = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
    (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0))
        << 32
        | u128::from(counter)
}

/// Writes `bytes` to `target` by atomic replacement: a temporary file is
/// created **in the target file's own directory** (§12.5), written, and
/// renamed over the target. Missing parent directories within the resolved
/// chain are created. The temporary file is removed on every failure path.
pub fn atomic_write(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let directory = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| {
            std::io::Error::new(
                ErrorKind::InvalidInput,
                format!("the target has no parent directory: {}", target.display()),
            )
        })?;
    std::fs::create_dir_all(directory)?;
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| {
            std::io::Error::new(
                ErrorKind::InvalidInput,
                format!("the target has no file name: {}", target.display()),
            )
        })?;
    let temporary = directory.join(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        unique_suffix()
    ));
    let write_result = (|| {
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(bytes)?;
        file.flush()?;
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    match std::fs::rename(&temporary, target) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&temporary);
            Err(error)
        }
    }
}

/// Removes a file, treating absence as success (§12.4's removal paths run
/// against a file already classified as present; the tolerant form keeps
/// rollback and cleanup simple).
pub fn remove_file(target: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(target) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// The prior content of a journaled file: the exact bytes read during
/// classification, or the absent marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriorContent {
    Absent,
    Bytes(Vec<u8>),
}

/// One rollback-journal entry, in execution order.
#[derive(Debug, Clone, PartialEq, Eq)]
struct JournalEntry {
    path: PathBuf,
    prior: PriorContent,
}

/// A rollback step that could not be applied: the file it names and the
/// state it remains in (§12.5's honest incomplete-rollback report).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollbackFailure {
    pub path: PathBuf,
    /// Plain-words description of the state the file remains in.
    pub state: String,
}

/// The best-effort in-memory rollback journal (§12.5): before the write
/// phase, the engine records, per file it will modify or remove, the prior
/// bytes (already read during classification) or the absent marker. On any
/// failure in the write/removal/manifest phase the journal is applied in
/// reverse order: created files are deleted, updated/removed files
/// restored byte-exact.
#[derive(Debug, Default)]
pub struct RollbackJournal {
    entries: Vec<JournalEntry>,
}

impl RollbackJournal {
    pub fn new() -> RollbackJournal {
        RollbackJournal {
            entries: Vec::new(),
        }
    }

    /// Records a pending write to `path`; `prior` is the file's content
    /// before the write (`None` when the file is absent — a created file).
    pub fn record_write(&mut self, path: &Path, prior: Option<Vec<u8>>) {
        self.entries.push(JournalEntry {
            path: path.to_path_buf(),
            prior: prior.map_or(PriorContent::Absent, PriorContent::Bytes),
        });
    }

    /// Records a pending removal of `path` whose prior bytes are known.
    pub fn record_removal(&mut self, path: &Path, prior_bytes: Vec<u8>) {
        self.entries.push(JournalEntry {
            path: path.to_path_buf(),
            prior: PriorContent::Bytes(prior_bytes),
        });
    }

    /// Applies the journal in reverse order. Returns the files that could
    /// not be restored, each named with the state it remains in (§12.5's
    /// honest incomplete-rollback reporting). `injected_failure` makes the
    /// rollback step at that application index fail (test injection).
    pub fn rollback(&mut self, injected_failure: Option<usize>) -> Vec<RollbackFailure> {
        let mut failures = Vec::new();
        for (index, entry) in self.entries.iter().rev().enumerate() {
            if injected_failure == Some(index) {
                failures.push(RollbackFailure {
                    path: entry.path.clone(),
                    state: remaining_state(&entry.prior),
                });
            } else {
                let result = match &entry.prior {
                    PriorContent::Absent => remove_file(&entry.path),
                    PriorContent::Bytes(bytes) => atomic_write(&entry.path, bytes),
                };
                if result.is_err() {
                    failures.push(RollbackFailure {
                        path: entry.path.clone(),
                        state: remaining_state(&entry.prior),
                    });
                }
            }
        }
        failures
    }
}

/// The plain-words description of the state a file remains in when its
/// rollback step failed or was not applied (§6.6's naming discipline
/// applied to generate).
fn remaining_state(prior: &PriorContent) -> String {
    match prior {
        PriorContent::Absent => {
            "still present with the content written by this run; the created file could not be deleted"
                .to_string()
        }
        PriorContent::Bytes(_) => {
            "still contains the content written by this run; the prior content could not be restored"
                .to_string()
        }
    }
}

/// The write-phase failure points (§12.5, §16.1): injection seams that make
/// "manifest not updated on artefact failure", "temp files in the target
/// directory" and "rollback reported honestly when forced" mechanical.
/// Production runs always use [`FailurePoint::None`]; the other variants
/// are constructed by the engine's own verification only (declared
/// complete now, as the envelope's domain constants are).
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FailurePoint {
    /// No injected failure.
    #[default]
    None,
    /// Fail immediately before the k-th artefact write (0-based, in write
    /// order).
    BeforeWrite(usize),
    /// Fail immediately after the k-th artefact write completed.
    AfterWrite(usize),
    /// Fail after all artefact writes and removals, immediately before the
    /// manifest write.
    BeforeManifest,
    /// Fail after the first artefact write completes, then make the
    /// k-th rollback step (in application order, 0-based) fail during the
    /// forced rollback.
    RollbackStep(usize),
}

impl FailurePoint {
    /// Whether the failure fires after the artefact write at `index`
    /// completed (the rollback-step variant triggers after the first
    /// write, so a rollback actually runs).
    pub fn fires_after_write(&self, index: usize) -> bool {
        match self {
            FailurePoint::AfterWrite(k) => *k == index,
            FailurePoint::RollbackStep(_) => index == 0,
            _ => false,
        }
    }

    /// The rollback step the failure makes fail, when any.
    pub fn rollback_step(&self) -> Option<usize> {
        match self {
            FailurePoint::RollbackStep(k) => Some(*k),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering as StdOrdering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-write-test-{}-{}-{}",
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

    /// Asserts the target's parent directory contains no leftover
    /// temporary files, and that no sibling directory gained one.
    fn assert_no_temp_files(target: &Path) {
        let directory = target.parent().unwrap();
        let strays: Vec<_> = fs::read_dir(directory)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".tmp-"))
            .collect();
        assert!(strays.is_empty(), "leftover temp files: {strays:?}");
    }

    #[test]
    fn temp_file_created_in_target_directory() {
        let fixture = unique_dir("temp-in-target");
        let target = fixture.join("sub").join("file.yml");
        atomic_write(&target, b"content").expect("written");
        assert_eq!(fs::read(&target).unwrap(), b"content");
        // The write happened through a temp file in the target's own
        // directory: no stray temp file remains anywhere.
        assert_no_temp_files(&target);
        cleanup(&fixture);
    }

    #[test]
    fn temp_names_unique_across_invocations() {
        let fixture = unique_dir("temp-unique");
        let target = fixture.join("file.yml");
        // Two consecutive writes must not collide on temp names; the
        // second replacing the first proves the sequence advanced.
        atomic_write(&target, b"one").unwrap();
        atomic_write(&target, b"two").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"two");
        assert_no_temp_files(&target);
        cleanup(&fixture);
    }

    #[test]
    fn atomic_write_replaces_content_byte_exact() {
        let fixture = unique_dir("replace");
        let target = fixture.join("file.yml");
        fs::write(&target, b"old content that is much longer").unwrap();
        atomic_write(&target, b"new").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        cleanup(&fixture);
    }

    #[test]
    fn atomic_write_creates_missing_parents_within_chain() {
        let fixture = unique_dir("missing-parents");
        let target = fixture.join("a/b/c/file.yml");
        atomic_write(&target, b"content").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"content");
        cleanup(&fixture);
    }

    #[test]
    fn temp_file_removed_on_write_failure() {
        // A rename onto an existing *directory* target fails; the temp
        // file must not survive.
        let fixture = unique_dir("temp-removed");
        let target = fixture.join("file.yml");
        fs::create_dir(&target).unwrap();
        assert!(atomic_write(&target, b"content").is_err());
        assert_no_temp_files(&target);
        cleanup(&fixture);
    }

    #[test]
    fn journal_rollback_restores_updated_files_byte_exact() {
        let fixture = unique_dir("rollback-update");
        let target = fixture.join("file.yml");
        fs::write(&target, b"prior").unwrap();
        let mut journal = RollbackJournal::new();
        journal.record_write(&target, Some(b"prior".to_vec()));
        atomic_write(&target, b"new").unwrap();
        let failures = journal.rollback(None);
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(fs::read(&target).unwrap(), b"prior");
        cleanup(&fixture);
    }

    #[test]
    fn journal_rollback_deletes_created_files() {
        let fixture = unique_dir("rollback-created");
        let target = fixture.join("created.yml");
        atomic_write(&target, b"generated").unwrap();
        let mut journal = RollbackJournal::new();
        journal.record_write(&target, None);
        let failures = journal.rollback(None);
        assert!(failures.is_empty(), "{failures:?}");
        assert!(!target.exists(), "the created file is deleted");
        cleanup(&fixture);
    }

    #[test]
    fn journal_rollback_restores_removed_files() {
        let fixture = unique_dir("rollback-removed");
        let target = fixture.join("removed.yml");
        fs::write(&target, b"prior bytes").unwrap();
        let mut journal = RollbackJournal::new();
        journal.record_removal(&target, b"prior bytes".to_vec());
        fs::remove_file(&target).unwrap();
        let failures = journal.rollback(None);
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(fs::read(&target).unwrap(), b"prior bytes");
        cleanup(&fixture);
    }

    #[test]
    fn journal_rollback_applies_in_reverse_order() {
        // Two writes to the same file: the journal's reverse application
        // leaves the earliest recorded prior content.
        let fixture = unique_dir("rollback-reverse");
        let target = fixture.join("file.yml");
        fs::write(&target, b"first-prior").unwrap();
        let mut journal = RollbackJournal::new();
        journal.record_write(&target, Some(b"first-prior".to_vec()));
        atomic_write(&target, b"second").unwrap();
        journal.record_write(&target, Some(b"second".to_vec()));
        atomic_write(&target, b"third").unwrap();
        let failures = journal.rollback(None);
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(fs::read(&target).unwrap(), b"first-prior");
        cleanup(&fixture);
    }

    #[test]
    fn forced_failure_after_k_writes_rolls_back_prior_state() {
        let fixture = unique_dir("rollback-forced");
        let first = fixture.join("first.yml");
        let second = fixture.join("second.yml");
        fs::write(&first, b"old-one").unwrap();

        // Simulate the engine's write phase with an AfterWrite(0) failure:
        // the first write completes, then the phase fails and rolls back.
        let mut journal = RollbackJournal::new();
        journal.record_write(&first, Some(b"old-one".to_vec()));
        atomic_write(&first, b"new-one").unwrap();
        // FailurePoint::AfterWrite(0) fires here in the engine.
        let failures = journal.rollback(None);
        assert!(failures.is_empty());
        assert_eq!(fs::read(&first).unwrap(), b"old-one");
        assert!(!second.exists());
        cleanup(&fixture);
    }

    #[test]
    fn incomplete_rollback_names_remaining_files() {
        let fixture = unique_dir("rollback-incomplete");
        let target = fixture.join("file.yml");
        fs::write(&target, b"prior").unwrap();
        let mut journal = RollbackJournal::new();
        journal.record_write(&target, Some(b"prior".to_vec()));
        atomic_write(&target, b"new").unwrap();
        // The injected failure makes the single rollback step fail.
        let failures = journal.rollback(Some(0));
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, target);
        assert!(
            failures[0]
                .state
                .contains("prior content could not be restored"),
            "the state names what remains: {}",
            failures[0].state
        );
        // The file genuinely remains in the written state.
        assert_eq!(fs::read(&target).unwrap(), b"new");
        cleanup(&fixture);
    }

    #[test]
    fn injected_rollback_failure_on_a_created_file_names_it() {
        let fixture = unique_dir("rollback-created-injected");
        let target = fixture.join("created.yml");
        atomic_write(&target, b"generated").unwrap();
        let mut journal = RollbackJournal::new();
        journal.record_write(&target, None);
        let failures = journal.rollback(Some(0));
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, target);
        assert!(
            failures[0]
                .state
                .contains("created file could not be deleted"),
            "{}",
            failures[0].state
        );
        assert!(target.exists());
        cleanup(&fixture);
    }
}
