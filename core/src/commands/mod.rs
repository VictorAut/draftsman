//! Shared command prelude and per-command bodies (architecture §11.5,
//! §11.8 step 1, §14.2).

pub mod generate;
pub mod internal;
pub mod status;
pub mod validate;
pub mod version;

// The finding-code spellings are library code (shared with the staging
// and init engines); the commands re-export them under their established
// path.
pub use draftsman_core::codes;

use std::path::{Path, PathBuf};

use crate::envelope::{Compatibility, Envelope, Finding, Generation, domain, severity};
use crate::exit::ExitCategory;
use crate::output::render_envelope;
use crate::root;

/// What a command produces: the envelope (always built, used for JSON mode
/// and the exit category) and the human-mode rendering.
pub struct Run {
    pub envelope: Envelope,
    pub human: String,
}

impl Run {
    pub fn exit_code(&self) -> i32 {
        self.envelope.exit_category().code()
    }
}

/// The three-way classification of the manifest probe (lstat semantics).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestProbe {
    /// No manifest (covers "no `.draftsman/` directory" and "no manifest").
    Absent,
    /// Present but not a regular file (directory, symlink, other).
    NotRegular,
    /// The probe itself failed (e.g. permission).
    Unreadable,
    /// Present and a regular file.
    Present,
}

/// State established by the shared prelude, ready for the command body.
#[derive(Debug)]
pub struct Context {
    /// The canonicalised project root.
    pub root: PathBuf,
    pub probe: ManifestProbe,
}

/// The `manifest`-domain informational finding for the no-manifest state.
pub fn not_initialised_finding() -> Finding {
    Finding::new(
        domain::MANIFEST,
        severity::INFO,
        "NOT_INITIALISED",
        "governance is not initialised",
    )
}

/// The `filesystem`-domain error finding for a non-regular manifest path.
pub fn non_regular_manifest_finding(path: &Path) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        "NON_REGULAR_CANONICAL_PATH",
        format!(
            "the manifest path is not a regular file (a directory or symbolic link): {}",
            path.display()
        ),
    )
}

/// The `filesystem`-domain error finding for a non-regular canonical path
/// a command observes (§11.5 edge 7): the message names the path.
pub fn non_regular_canonical_path_finding(path: &Path) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        "NON_REGULAR_CANONICAL_PATH",
        format!(
            "the canonical path is not a regular file (a directory or symbolic link): {}",
            path.display()
        ),
    )
}

/// The `filesystem`-domain error finding for an unreadable manifest.
pub fn unreadable_manifest_finding(path: &Path) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        "MANIFEST_UNREADABLE",
        format!("the manifest cannot be read: {}", path.display()),
    )
}

/// The `compatibility` sub-object for this core (§11.10, Appendix B.1).
/// Compatibility is a release property (each adapter bundles its core), so
/// `compatible` is always `true`.
pub fn compatibility() -> Compatibility {
    Compatibility::new(
        env!("CARGO_PKG_VERSION").to_string(),
        crate::contract::CORE_CONTRACT_VERSION,
        crate::contract::MANIFEST_SCHEMA_VERSION,
        true,
        crate::contract::unicode_version(),
    )
}

/// The three-way manifest classification beneath the canonical root.
pub fn probe_manifest(root: &Path) -> ManifestProbe {
    let path = root.join(".draftsman").join("manifest.json");
    match std::fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() => ManifestProbe::Present,
        Ok(_) => ManifestProbe::NotRegular,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => ManifestProbe::Absent,
        Err(_) => ManifestProbe::Unreadable,
    }
}

/// Assembles a failure envelope with the command's presence-table fields.
pub(crate) fn failure_envelope(
    command: &'static str,
    root: Option<PathBuf>,
    exit_category: ExitCategory,
    findings: Vec<Finding>,
) -> Envelope {
    let root_text = root.map(|p| p.to_string_lossy().into_owned());
    let envelope = Envelope::failure(command, root_text, exit_category, findings);
    match command {
        "generate" => envelope
            .with_artefacts(Vec::new())
            .with_generation(Generation::new(crate::contract::CORE_CONTRACT_VERSION)),
        "status" => envelope
            .with_artefacts(Vec::new())
            .with_compatibility(compatibility()),
        "init" => envelope.with_compatibility(compatibility()),
        _ => envelope,
    }
}

/// The shared prelude, in order:
///
/// 1. resolve the project root (§11.3); on failure, an envelope without
///    `project_root`, `invocation_failure`, exit 2;
/// 2. the manifest probe (lstat classification).
///
/// `version` never uses this prelude (§11.10).
pub fn prelude(
    command: &'static str,
    raw_root: &std::ffi::OsStr,
) -> Result<Context, Box<Envelope>> {
    let resolved = match root::resolve(raw_root) {
        Ok(root) => root,
        Err(error) => {
            return Err(Box::new(failure_envelope(
                command,
                None,
                ExitCategory::InvocationFailure,
                vec![root::project_root_unresolvable_finding(&error)],
            )));
        }
    };

    Ok(Context {
        root: resolved.clone(),
        probe: probe_manifest(&resolved),
    })
}

/// Builds the human rendering for a project-scoped command's envelope.
pub fn human(envelope: &Envelope) -> Run {
    Run {
        human: render_envelope(envelope),
        envelope: envelope.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env::temp_dir;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    pub(crate) fn unique_dir(label: &str) -> PathBuf {
        let dir = temp_dir().join(format!(
            "draftsman-cmd-test-{}-{}-{}",
            label,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("fixture directory can be created");
        dir
    }

    pub(crate) fn cleanup(path: &Path) {
        let _ = fs::remove_dir_all(path);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn probe_classifies_the_three_way_lstat_states() {
        let fixture = unique_dir("probe");
        // Absent.
        assert_eq!(probe_manifest(&fixture), ManifestProbe::Absent);
        // Present and regular.
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(fixture.join(".draftsman/manifest.json"), b"{}").unwrap();
        assert_eq!(probe_manifest(&fixture), ManifestProbe::Present);
        // Not regular: a directory at the manifest path.
        fs::remove_file(fixture.join(".draftsman/manifest.json")).unwrap();
        fs::create_dir(fixture.join(".draftsman/manifest.json")).unwrap();
        assert_eq!(probe_manifest(&fixture), ManifestProbe::NotRegular);
        // Not regular: a symlink at the manifest path.
        fs::remove_dir(fixture.join(".draftsman/manifest.json")).unwrap();
        let target = fixture.join("target.json");
        fs::write(&target, b"{}").unwrap();
        symlink(&target, fixture.join(".draftsman/manifest.json")).unwrap();
        assert_eq!(probe_manifest(&fixture), ManifestProbe::NotRegular);
        cleanup(&fixture);
    }

    #[test]
    fn prelude_reports_an_unresolvable_root_without_project_root() {
        let missing = temp_dir().join("draftsman-unresolvable-nowhere");
        cleanup(&missing);
        let error = prelude("validate", missing.as_os_str()).unwrap_err();
        assert_eq!(error.outcome().as_str(), "failure");
        assert_eq!(error.exit_category(), ExitCategory::InvocationFailure);
        assert!(error.project_root().is_none());
        assert_eq!(error.findings().len(), 1);
        assert_eq!(error.findings()[0].code(), "PROJECT_ROOT_UNRESOLVABLE");
        cleanup(&missing);
    }

    #[test]
    fn status_root_failure_carries_the_compatibility_object() {
        // A root-resolution failure still carries the (always-true)
        // compatibility object for `status`.
        let missing = temp_dir().join("draftsman-status-missing");
        cleanup(&missing);
        let error = prelude("status", missing.as_os_str()).unwrap_err();
        let value = serde_json::to_value(&error).unwrap();
        assert_eq!(value["findings"][0]["code"], "PROJECT_ROOT_UNRESOLVABLE");
        assert_eq!(value["compatibility"]["compatible"], true);
        cleanup(&missing);
    }

    #[test]
    fn the_prelude_resolves_a_present_root_and_probes_the_manifest() {
        let fixture = unique_dir("prelude-pass");
        let context = prelude("validate", fixture.as_os_str()).expect("root resolves");
        assert_eq!(context.root, fixture);
        assert_eq!(context.probe, ManifestProbe::Absent);
        cleanup(&fixture);
    }
}
