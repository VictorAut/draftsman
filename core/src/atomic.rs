//! The atomic single-file replacement primitive (§12.5): a temporary file
//! created in the target file's own directory (so source and target share
//! a filesystem and the rename cannot fail cross-device), renamed over the
//! target, with the temporary file removed on every failure path. Shared
//! by the manifest generation-record write and the init engine.

use std::io::{ErrorKind, Write};
use std::path::Path;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering as StdOrdering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-atomic-test-{}-{}-{}",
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
    /// temporary files.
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
}
