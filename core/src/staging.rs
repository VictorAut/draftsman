//! The §12.5 staging convention: a project-local `.draftsman-staging/`
//! directory with namespaced flow subdirectories (`core/` for the
//! deterministic core, `agent/` for agent-side flows), versioned attribution
//! sidecars, and refusal of unrecognisable pre-existing content in the
//! subtree a flow must create or use.
//!
//! Every writer cleans only the entries it created — never a whole
//! directory. Foreign entries elsewhere under `.draftsman-staging/` (for
//! example under `agent/`) are not a core flow's concern and are ignored.
//! The staging directory itself and the `core/` subtree must be real
//! directories under lstat semantics.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use crate::commands::codes;

/// The staging directory name (§12.5).
pub const STAGING_DIRECTORY: &str = ".draftsman-staging";

/// The core's namespaced staging subtree (§12.5).
pub const CORE_SUBDIRECTORY: &str = "core";

/// The sidecar schema version (§12.5: `sidecar_version: 1`).
pub const SIDECAR_VERSION: u64 = 1;

/// The sidecar suffix separating an entry's attribution sidecar from the
/// entry itself.
pub const SIDECAR_SUFFIX: &str = ".sidecar.json";

/// The sidecar roles named by §12.5: the full architecture vocabulary,
/// declared complete now; the flows that consume the remaining roles use
/// them as they land.
#[allow(dead_code)]
pub mod role {
    pub const PRE_EDIT: &str = "pre-edit";
    pub const WRITTEN: &str = "written";
    pub const RESTORE: &str = "restore";
    pub const ADOPTION: &str = "adoption";
    pub const MIGRATION_RESTORE: &str = "migration-restore";
    pub const REWRITE_BEFORE: &str = "rewrite-before";
    pub const TRANSPORT: &str = "transport";
}

/// A staging refusal: a `filesystem`-domain error condition (§12.5) that
/// the flow surfaces as an `operational_failure`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagingError {
    /// The stable finding code (`NON_REGULAR_PATH`,
    /// `UNRECOGNISABLE_STAGING_ENTRY` or `FILESYSTEM_ERROR`).
    pub code: &'static str,
    pub message: String,
}

impl StagingError {
    fn non_regular(message: String) -> StagingError {
        StagingError {
            code: codes::NON_REGULAR_PATH,
            message,
        }
    }

    fn unrecognisable(message: String) -> StagingError {
        StagingError {
            code: codes::UNRECOGNISABLE_STAGING_ENTRY,
            message,
        }
    }
}

/// A versioned attribution sidecar (§12.5): the five normative fields, all
/// required.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sidecar {
    pub sidecar_version: u64,
    pub flow: String,
    pub role: String,
    pub target: String,
    pub correlation_id: String,
}

/// The handle over a project's staging area: the canonical project root
/// plus the core subtree the core flows stage under.
#[derive(Debug, Clone)]
pub struct StagingHandle {
    root: PathBuf,
}

/// Per-process unique suffix source: monotonic counter seeded with the
/// process id, so names are unique per process invocation and never
/// deterministic across runs (§20.1).
static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A unique suffix for names that must never repeat within a process
/// invocation and never be deterministic across runs (§20.1).
pub fn unique_suffix() -> String {
    let counter = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!(
        "{:x}-{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        counter
    )
}

impl StagingHandle {
    /// The handle for a canonical project root.
    pub fn new(root: &Path) -> StagingHandle {
        StagingHandle {
            root: root.to_path_buf(),
        }
    }

    /// The `.draftsman-staging/` directory path.
    pub fn directory(&self) -> PathBuf {
        self.root.join(STAGING_DIRECTORY)
    }

    /// The `core/` subtree path.
    pub fn core_directory(&self) -> PathBuf {
        self.directory().join(CORE_SUBDIRECTORY)
    }

    /// Prepares the staging area for core use (§12.5): the staging
    /// directory must be a real directory under lstat semantics (absent ⇒
    /// created; a symlink or other non-regular file ⇒ `NON_REGULAR_PATH`
    /// refusal), the `core/` subtree likewise, and unrecognisable
    /// pre-existing content inside `core/` is refused
    /// (`UNRECOGNISABLE_STAGING_ENTRY`). A pre-existing directory that
    /// follows the convention is used, not a collision.
    pub fn prepare(&self) -> Result<(), StagingError> {
        prepare_real_directory(&self.directory(), "the staging directory")?;
        prepare_real_directory(&self.core_directory(), "the staging `core/` subtree")?;
        self.refuse_unrecognisable_core_entries()
    }

    /// Stages one entry under `core/`: writes the content bytes and its
    /// sidecar, and returns the staged entry's path. The entry name is
    /// `<flow>-<role>-<correlation_id>-<unique>` with a per-invocation
    /// unique suffix (§20.1).
    pub fn stage(
        &self,
        flow: &str,
        role: &str,
        target: &str,
        correlation_id: &str,
        bytes: &[u8],
    ) -> Result<PathBuf, StagingError> {
        let name = format!("{flow}-{role}-{correlation_id}-{}", unique_suffix());
        let entry = self.core_directory().join(&name);
        std::fs::write(&entry, bytes).map_err(|error| StagingError {
            code: codes::FILESYSTEM_ERROR,
            message: format!("the staging entry cannot be written: {error}"),
        })?;
        let sidecar = Sidecar {
            sidecar_version: SIDECAR_VERSION,
            flow: flow.to_string(),
            role: role.to_string(),
            target: target.to_string(),
            correlation_id: correlation_id.to_string(),
        };
        std::fs::write(sidecar_path(&entry), sidecar.to_json()).map_err(|error| StagingError {
            code: codes::FILESYSTEM_ERROR,
            message: format!("the staging sidecar cannot be written: {error}"),
        })?;
        Ok(entry)
    }

    /// Reads a staged entry's bytes.
    pub fn read_entry(&self, entry: &Path) -> Result<Vec<u8>, StagingError> {
        std::fs::read(entry).map_err(|error| StagingError {
            code: codes::FILESYSTEM_ERROR,
            message: format!("the staging entry cannot be read: {error}"),
        })
    }

    /// Reads and schema-validates a staged entry's sidecar. Part of the
    /// shared reading API; the flows that attribute leftovers by role use
    /// it as they land.
    #[allow(dead_code)]
    pub fn read_sidecar(&self, entry: &Path) -> Result<Sidecar, StagingError> {
        let bytes = std::fs::read(sidecar_path(entry)).map_err(|error| StagingError {
            code: codes::FILESYSTEM_ERROR,
            message: format!("the staging sidecar cannot be read: {error}"),
        })?;
        Sidecar::from_json(&bytes).ok_or_else(|| {
            StagingError::unrecognisable(format!(
                "the staging sidecar does not conform to the schema: {}",
                sidecar_path(entry).display()
            ))
        })
    }

    /// Cleans one entry the writer created: the entry file and its sidecar
    /// (§12.5 writer-cleans-own; never a whole directory). Missing files
    /// are already clean; other failures are reported.
    pub fn clean_entry(&self, entry: &Path) -> Result<(), StagingError> {
        for path in [entry.to_path_buf(), sidecar_path(entry)] {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(StagingError {
                        code: codes::FILESYSTEM_ERROR,
                        message: format!("the staging entry cannot be cleaned: {error}"),
                    });
                }
            }
        }
        Ok(())
    }

    /// Refuses unrecognisable content inside the `core/` subtree (§12.5):
    /// any non-regular entry; any regular entry (other than a sidecar)
    /// without a parseable conforming sidecar beside it; any sidecar
    /// failing the schema. A conforming leftover is used, not a collision;
    /// a conforming sidecar whose entry is absent is tolerated (additive
    /// scratch, not a refusal condition).
    fn refuse_unrecognisable_core_entries(&self) -> Result<(), StagingError> {
        let entries = match std::fs::read_dir(self.core_directory()) {
            Ok(entries) => entries,
            // The directory was just created or checked; an unreadable
            // listing is an I/O failure surfaced as a refusal condition.
            Err(error) => {
                return Err(StagingError {
                    code: codes::FILESYSTEM_ERROR,
                    message: format!("the staging subtree cannot be listed: {error}"),
                });
            }
        };
        for entry in entries {
            let entry = entry.map_err(|error| StagingError {
                code: codes::FILESYSTEM_ERROR,
                message: format!("the staging subtree cannot be listed: {error}"),
            })?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let metadata = match std::fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                // Raced away between listing and lstat: not present, not a
                // refusal condition.
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(StagingError {
                        code: codes::FILESYSTEM_ERROR,
                        message: format!("the staging entry cannot be inspected: {error}"),
                    });
                }
            };
            if name.ends_with(SIDECAR_SUFFIX) {
                if !metadata.is_file() {
                    return Err(StagingError::unrecognisable(format!(
                        "the staging sidecar is not a regular file: {}",
                        path.display()
                    )));
                }
                let bytes = std::fs::read(&path).map_err(|error| StagingError {
                    code: codes::FILESYSTEM_ERROR,
                    message: format!("the staging sidecar cannot be read: {error}"),
                })?;
                if Sidecar::from_json(&bytes).is_none() {
                    return Err(StagingError::unrecognisable(format!(
                        "the staging sidecar does not conform to the schema: {}",
                        path.display()
                    )));
                }
                continue;
            }
            if !metadata.is_file() {
                return Err(StagingError::unrecognisable(format!(
                    "the staging entry is not a regular file: {}",
                    path.display()
                )));
            }
            let sidecar = sidecar_path(&path);
            let sidecar_bytes = match std::fs::read(&sidecar) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    return Err(StagingError::unrecognisable(format!(
                        "the staging entry carries no sidecar: {}",
                        path.display()
                    )));
                }
                Err(error) => {
                    return Err(StagingError {
                        code: codes::FILESYSTEM_ERROR,
                        message: format!("the staging sidecar cannot be read: {error}"),
                    });
                }
            };
            if Sidecar::from_json(&sidecar_bytes).is_none() {
                return Err(StagingError::unrecognisable(format!(
                    "the staging entry carries a sidecar that does not conform to the schema: {}",
                    path.display()
                )));
            }
        }
        Ok(())
    }
}

fn sidecar_path(entry: &Path) -> PathBuf {
    let mut name = entry
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(SIDECAR_SUFFIX);
    entry.with_file_name(name)
}

/// lstat-creates a real directory: absent ⇒ created; present but not a
/// directory (symlink, regular file, anything else) ⇒ `NON_REGULAR_PATH`
/// refusal; other I/O ⇒ `FILESYSTEM_ERROR`.
fn prepare_real_directory(path: &Path, description: &str) -> Result<(), StagingError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(StagingError::non_regular(format!(
            "{description} is not a real directory (a symbolic link or other non-regular file): {}",
            path.display()
        ))),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            std::fs::create_dir_all(path).map_err(|error| StagingError {
                code: codes::FILESYSTEM_ERROR,
                message: format!("{description} cannot be created: {error}"),
            })
        }
        Err(error) => Err(StagingError {
            code: codes::FILESYSTEM_ERROR,
            message: format!("{description} cannot be accessed: {error}"),
        }),
    }
}

impl Sidecar {
    /// The sidecar serialised as a single JSON object with exactly the
    /// five normative fields (§12.5).
    pub fn to_json(&self) -> String {
        serde_json::json!({
            "sidecar_version": self.sidecar_version,
            "flow": self.flow,
            "role": self.role,
            "target": self.target,
            "correlation_id": self.correlation_id,
        })
        .to_string()
    }

    /// Parses and schema-validates sidecar bytes: a single JSON object
    /// with `sidecar_version` equal to 1 and the four required string
    /// fields non-empty.
    pub fn from_json(bytes: &[u8]) -> Option<Sidecar> {
        let value: Value = serde_json::from_slice(bytes).ok()?;
        let object = value.as_object()?;
        let version = object.get("sidecar_version")?;
        if !draftsman_core::manifest::model::is_integer(version) {
            return None;
        }
        let sidecar_version = version.as_u64()?;
        if sidecar_version != SIDECAR_VERSION {
            return None;
        }
        let flow = required_string(object, "flow")?;
        let role = required_string(object, "role")?;
        let target = required_string(object, "target")?;
        let correlation_id = required_string(object, "correlation_id")?;
        Some(Sidecar {
            sidecar_version,
            flow,
            role,
            target,
            correlation_id,
        })
    }
}

fn required_string(object: &serde_json::Map<String, Value>, name: &str) -> Option<String> {
    object
        .get(name)
        .and_then(|value| value.as_str())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU32, Ordering as StdOrdering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-staging-test-{}-{}-{}",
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

    fn handle(fixture: &Path) -> StagingHandle {
        StagingHandle::new(fixture)
    }

    #[test]
    fn staging_dir_created_when_absent() {
        let fixture = unique_dir("created");
        handle(&fixture).prepare().expect("prepare succeeds");
        assert!(fixture.join(".draftsman-staging").is_dir());
        cleanup(&fixture);
    }

    #[test]
    fn staging_symlink_refused_non_regular_path() {
        let fixture = unique_dir("symlink-dir");
        let target = unique_dir("symlink-target");
        symlink(&target, fixture.join(".draftsman-staging")).unwrap();
        let error = handle(&fixture).prepare().expect_err("refused");
        assert_eq!(error.code, "NON_REGULAR_PATH");
        assert!(error.message.contains(".draftsman-staging"));
        cleanup(&fixture);
        cleanup(&target);
    }

    #[test]
    fn staging_regular_file_refused_non_regular_path() {
        let fixture = unique_dir("regular-file-dir");
        fs::write(fixture.join(".draftsman-staging"), b"not a directory").unwrap();
        let error = handle(&fixture).prepare().expect_err("refused");
        assert_eq!(error.code, "NON_REGULAR_PATH");
        cleanup(&fixture);
    }

    #[test]
    fn core_subtree_created_when_absent() {
        let fixture = unique_dir("core-created");
        handle(&fixture).prepare().expect("prepare succeeds");
        assert!(fixture.join(".draftsman-staging/core").is_dir());
        cleanup(&fixture);
    }

    #[test]
    fn core_subtree_non_regular_refused() {
        let fixture = unique_dir("core-nonregular");
        fs::create_dir_all(fixture.join(".draftsman-staging")).unwrap();
        fs::write(fixture.join(".draftsman-staging/core"), b"file").unwrap();
        let error = handle(&fixture).prepare().expect_err("refused");
        assert_eq!(error.code, "NON_REGULAR_PATH");
        assert!(error.message.contains("core"));
        cleanup(&fixture);
    }

    #[test]
    fn unrecognisable_entry_refused_plain_file_without_sidecar() {
        let fixture = unique_dir("no-sidecar");
        fs::create_dir_all(fixture.join(".draftsman-staging/core")).unwrap();
        fs::write(fixture.join(".draftsman-staging/core/leftover"), b"bytes").unwrap();
        let error = handle(&fixture).prepare().expect_err("refused");
        assert_eq!(error.code, "UNRECOGNISABLE_STAGING_ENTRY");
        cleanup(&fixture);
    }

    #[test]
    fn unrecognisable_entry_refused_unparseable_sidecar() {
        let fixture = unique_dir("bad-sidecar");
        let core = fixture.join(".draftsman-staging/core");
        fs::create_dir_all(&core).unwrap();
        fs::write(core.join("entry"), b"bytes").unwrap();
        fs::write(core.join("entry.sidecar.json"), b"not json").unwrap();
        let error = handle(&fixture).prepare().expect_err("refused");
        assert_eq!(error.code, "UNRECOGNISABLE_STAGING_ENTRY");
        cleanup(&fixture);
    }

    #[test]
    fn unrecognisable_entry_refused_wrong_sidecar_version() {
        let fixture = unique_dir("wrong-version");
        let core = fixture.join(".draftsman-staging/core");
        fs::create_dir_all(&core).unwrap();
        fs::write(core.join("entry"), b"bytes").unwrap();
        fs::write(
            core.join("entry.sidecar.json"),
            serde_json::json!({
                "sidecar_version": 2,
                "flow": "generate",
                "role": "adoption",
                "target": "a/b",
                "correlation_id": "c"
            })
            .to_string(),
        )
        .unwrap();
        let error = handle(&fixture).prepare().expect_err("refused");
        assert_eq!(error.code, "UNRECOGNISABLE_STAGING_ENTRY");
        cleanup(&fixture);
    }

    #[test]
    fn unrecognisable_entry_refused_missing_sidecar_field() {
        let fixture = unique_dir("missing-field");
        let core = fixture.join(".draftsman-staging/core");
        fs::create_dir_all(&core).unwrap();
        fs::write(core.join("entry"), b"bytes").unwrap();
        fs::write(
            core.join("entry.sidecar.json"),
            serde_json::json!({
                "sidecar_version": 1,
                "flow": "generate",
                "role": "adoption",
                "target": "a/b"
            })
            .to_string(),
        )
        .unwrap();
        let error = handle(&fixture).prepare().expect_err("refused");
        assert_eq!(error.code, "UNRECOGNISABLE_STAGING_ENTRY");
        cleanup(&fixture);
    }

    #[test]
    fn unrecognisable_entry_refused_non_regular_entry_in_core() {
        let fixture = unique_dir("non-regular-entry");
        let core = fixture.join(".draftsman-staging/core");
        fs::create_dir_all(&core).unwrap();
        fs::create_dir(core.join("a-directory")).unwrap();
        let error = handle(&fixture).prepare().expect_err("refused");
        assert_eq!(error.code, "UNRECOGNISABLE_STAGING_ENTRY");
        cleanup(&fixture);
    }

    #[test]
    fn conforming_leftover_used_not_collision() {
        let fixture = unique_dir("conforming-leftover");
        let core = fixture.join(".draftsman-staging/core");
        fs::create_dir_all(&core).unwrap();
        fs::write(core.join("old-entry"), b"old bytes").unwrap();
        fs::write(
            core.join("old-entry.sidecar.json"),
            serde_json::json!({
                "sidecar_version": 1,
                "flow": "generate",
                "role": "adoption",
                "target": "styles/Draftsman/R.yml",
                "correlation_id": "old-run"
            })
            .to_string(),
        )
        .unwrap();
        handle(&fixture)
            .prepare()
            .expect("conforming leftover is used");
        cleanup(&fixture);
    }

    #[test]
    fn foreign_agent_entries_ignored() {
        // Entries outside the `core/` subtree are not the core's concern.
        let fixture = unique_dir("foreign-agent");
        fs::create_dir_all(fixture.join(".draftsman-staging/agent")).unwrap();
        fs::write(fixture.join(".draftsman-staging/agent/mystery"), b"??").unwrap();
        handle(&fixture).prepare().expect("agent entries ignored");
        cleanup(&fixture);
    }

    #[test]
    fn sidecar_carries_all_five_required_fields() {
        let fixture = unique_dir("sidecar-fields");
        let staging = handle(&fixture);
        staging.prepare().unwrap();
        let entry = staging
            .stage(
                "generate",
                "adoption",
                "styles/Draftsman/R.yml",
                "corr-1",
                b"content",
            )
            .expect("staged");
        let sidecar = staging.read_sidecar(&entry).expect("sidecar reads");
        assert_eq!(sidecar.sidecar_version, 1);
        assert_eq!(sidecar.flow, "generate");
        assert_eq!(sidecar.role, "adoption");
        assert_eq!(sidecar.target, "styles/Draftsman/R.yml");
        assert_eq!(sidecar.correlation_id, "corr-1");
        // The written sidecar file parses to the same five fields.
        let written: Value =
            serde_json::from_str(&fs::read_to_string(sidecar_path(&entry)).unwrap()).unwrap();
        for field in [
            "sidecar_version",
            "flow",
            "role",
            "target",
            "correlation_id",
        ] {
            assert!(written.get(field).is_some(), "{field} present");
        }
        cleanup(&fixture);
    }

    #[test]
    fn staged_names_are_unique_across_invocations() {
        let fixture = unique_dir("unique-names");
        let staging = handle(&fixture);
        staging.prepare().unwrap();
        let first = staging
            .stage("generate", "adoption", "t", "c", b"one")
            .unwrap();
        let second = staging
            .stage("generate", "adoption", "t", "c", b"two")
            .unwrap();
        assert_ne!(first, second, "staged names never collide");
        cleanup(&fixture);
    }

    #[test]
    fn clean_entry_removes_entry_and_sidecar_only() {
        let fixture = unique_dir("clean-entry");
        let staging = handle(&fixture);
        staging.prepare().unwrap();
        let entry = staging
            .stage("generate", "adoption", "t", "c", b"x")
            .unwrap();
        // A foreign entry in the same subtree survives writer cleanup.
        fs::write(staging.core_directory().join("other"), b"keep").unwrap();
        staging.clean_entry(&entry).expect("cleaned");
        assert!(!entry.exists());
        assert!(!sidecar_path(&entry).exists());
        assert!(staging.core_directory().join("other").exists());
        // Cleaning twice is already-clean, not an error.
        staging.clean_entry(&entry).expect("idempotent cleanup");
        cleanup(&fixture);
    }
}
