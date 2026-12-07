//! The refusal ladder of the internal initialisation operation (§8.4):
//! the parameter validation, the regular-file probe within the operation's
//! file scope (§11.5 edge 7), the manifest assessment and the refusal
//! classification.
//!
//! Every refusal check precedes frame parsing entirely: standard input is
//! not read before the refusal checks resolve.

use std::path::{Path, PathBuf};

use crate::codes;
use crate::envelope::{Finding, domain, severity};
use crate::glossary::codes::MANIFEST_UNREADABLE;
use crate::manifest::registry::{ValidatorRegistry, shipped};
use crate::manifest::{ManifestState, assess_with_registry};

/// The canonical glossary path, project-root-relative.
pub const GLOSSARY_RELATIVE: &str = ".draftsman/glossary.md";

/// The canonical governance path, project-root-relative.
pub const GOVERNANCE_RELATIVE: &str = ".draftsman/governance.md";

/// The manifest path, project-root-relative.
pub const MANIFEST_RELATIVE: &str = ".draftsman/manifest.json";

/// The three-way lstat classification of the `.draftsman/` directory
/// (§11.5 edge 7: it must be a real directory when present).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirState {
    /// Not present.
    Absent,
    /// A real directory under lstat semantics.
    Directory,
    /// A symbolic link or other non-regular file.
    NonRegular,
    /// The probe itself failed for another I/O reason; the path cannot be
    /// classified, so it is never written (fail-safe).
    Unprobeable,
}

/// The four-way lstat classification of a canonical file path (§11.5
/// edge 7: only regular files count; links are never followed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    /// Not present.
    Absent,
    /// A regular file under lstat semantics.
    Regular,
    /// A symbolic link or other non-regular file.
    NonRegular,
    /// The probe itself failed for another I/O reason; the path cannot be
    /// classified, so it is never written (fail-safe).
    Unprobeable,
}

/// Which canonical files pre-exist as regular files. A pre-existing
/// `.draftsman/` directory holding no canonical file is not a refusal
/// condition (§8.4 refuses on a canonical file or manifest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PreExisting {
    pub glossary: bool,
    pub governance: bool,
    pub manifest: bool,
}

impl PreExisting {
    /// Whether any canonical file pre-exists.
    pub fn any(self) -> bool {
        self.glossary || self.governance || self.manifest
    }

    /// The pre-existing paths in the fixed reporting order: glossary,
    /// governance, manifest.
    pub fn paths(self) -> Vec<&'static str> {
        [
            (self.glossary, GLOSSARY_RELATIVE),
            (self.governance, GOVERNANCE_RELATIVE),
            (self.manifest, MANIFEST_RELATIVE),
        ]
        .iter()
        .filter(|(present, _)| *present)
        .map(|(_, path)| *path)
        .collect()
    }
}

/// The probe outcome over the operation's file scope (§11.5 edge 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeOutcome {
    pub draftsman_dir: DirState,
    pub glossary: FileState,
    pub governance: FileState,
    pub manifest: FileState,
}

impl ProbeOutcome {
    /// The pre-existing canonical files established by the probe.
    pub fn pre_existing(&self) -> PreExisting {
        PreExisting {
            glossary: self.glossary == FileState::Regular,
            governance: self.governance == FileState::Regular,
            manifest: self.manifest == FileState::Regular,
        }
    }
}

/// Why the operation refuses to run (§8.4). The override never lifts the
/// valid-initialised-manifest refusal; it lifts only the
/// canonical-file-exists refusal, and only for projects without a valid
/// initialised manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// A valid initialised manifest already exists (§6.5): a valid
    /// manifest in any generator state, a migration-gated manifest, or a
    /// newer-schema manifest.
    AlreadyInitialised { state: InitialisedState },
    /// A canonical file or manifest pre-exists without the override.
    AlreadyExists { paths: Vec<&'static str> },
    /// The retention parameter was passed without the override parameter.
    RetentionRequiresOverride,
    /// The retention parameter was passed but no governance file
    /// pre-exists.
    RetentionWithoutExistingGovernance,
}

/// The manifest state behind the valid-initialised-manifest refusal; the
/// finding message names the state and, where applicable, the recorded
/// schema version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitialisedState {
    Valid,
    MigrationGated { recorded: i64 },
    NewerSchema { recorded: i64 },
}

impl Refusal {
    /// The `invocation`-domain error finding for the refusal (§8.4).
    pub fn into_finding(self) -> Finding {
        match self {
            Refusal::AlreadyInitialised { state } => {
                let detail = match state {
                    InitialisedState::Valid => "the manifest is valid and initialised".to_string(),
                    InitialisedState::MigrationGated { recorded } => {
                        format!("the manifest is migration-gated at schema version {recorded}")
                    }
                    InitialisedState::NewerSchema { recorded } => {
                        format!("the manifest records a newer schema version ({recorded})")
                    }
                };
                Finding::new(
                    domain::INVOCATION,
                    severity::ERROR,
                    codes::ALREADY_INITIALISED,
                    format!("the project is already initialised: {detail}"),
                )
            }
            Refusal::AlreadyExists { paths } => {
                let named = paths.join(", ");
                Finding::new(
                    domain::INVOCATION,
                    severity::ERROR,
                    codes::ALREADY_EXISTS,
                    format!("the canonical files already exist: {named}"),
                )
            }
            Refusal::RetentionRequiresOverride => Finding::new(
                domain::INVOCATION,
                severity::ERROR,
                codes::RETENTION_REQUIRES_OVERRIDE,
                "the retention parameter requires the override parameter",
            ),
            Refusal::RetentionWithoutExistingGovernance => Finding::new(
                domain::INVOCATION,
                severity::ERROR,
                codes::RETENTION_WITHOUT_EXISTING_GOVERNANCE,
                format!("the retention parameter requires a pre-existing {GOVERNANCE_RELATIVE}"),
            ),
        }
    }
}

/// What the refusal classification yields: the operation proceeds with the
/// probe state, or refuses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Classification {
    Proceed(ProbeOutcome),
    Refused(Refusal),
}

/// Runs the refusal ladder with the shipped validator registry.
pub fn classify(
    root: &Path,
    override_: bool,
    retention: bool,
) -> Result<Classification, Vec<Finding>> {
    classify_with(root, override_, retention, &shipped())
}

/// Runs the refusal ladder (§8.4): the parameter validation, the
/// regular-file probe, the manifest assessment and the refusal
/// classification, in order. `Err` carries the `filesystem`-domain error
/// findings of the probe and the manifest read (exiting as an operational
/// failure); `Ok` carries the classification.
pub fn classify_with(
    root: &Path,
    override_: bool,
    retention: bool,
    registry: &ValidatorRegistry,
) -> Result<Classification, Vec<Finding>> {
    // The parameter validation precedes every filesystem check: the
    // retention parameter exists only on the override path (§8.4).
    if retention && !override_ {
        return Ok(Classification::Refused(Refusal::RetentionRequiresOverride));
    }

    let probe = probe(root)?;

    // The manifest is assessed only when it is present and regular
    // (§11.5 edge 6 covers the unreadable case).
    if probe.manifest == FileState::Regular {
        let manifest_path = root.join(MANIFEST_RELATIVE);
        let bytes = std::fs::read(&manifest_path).map_err(|_| {
            vec![Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                MANIFEST_UNREADABLE,
                format!("the manifest cannot be read: {}", manifest_path.display()),
            )]
        })?;
        match assess_with_registry(&bytes, registry).state {
            ManifestState::Valid { .. } => {
                return Ok(Classification::Refused(Refusal::AlreadyInitialised {
                    state: InitialisedState::Valid,
                }));
            }
            ManifestState::MigrationGated { recorded, .. } => {
                return Ok(Classification::Refused(Refusal::AlreadyInitialised {
                    state: InitialisedState::MigrationGated { recorded },
                }));
            }
            ManifestState::NewerSchema { recorded, .. } => {
                return Ok(Classification::Refused(Refusal::AlreadyInitialised {
                    state: InitialisedState::NewerSchema { recorded },
                }));
            }
            // An invalid manifest counts only as pre-existing: the project
            // is not initialised (§6.5), and the override can lift the
            // exists-refusal over it.
            _ => {}
        }
    }

    let pre_existing = probe.pre_existing();
    if retention && !pre_existing.governance {
        return Ok(Classification::Refused(
            Refusal::RetentionWithoutExistingGovernance,
        ));
    }
    if pre_existing.any() && !override_ {
        return Ok(Classification::Refused(Refusal::AlreadyExists {
            paths: pre_existing.paths(),
        }));
    }
    Ok(Classification::Proceed(probe))
}

/// Probes the operation's file scope with `symlink_metadata` (lstat
/// semantics — never follows links): the `.draftsman/` directory and the
/// three canonical paths. Every violation is reported in one run; any
/// non-regular or unprobeable target is an `Err` carrying the
/// `filesystem`-domain error findings, so nothing is written through or
/// over an unclassifiable path.
pub fn probe(root: &Path) -> Result<ProbeOutcome, Vec<Finding>> {
    let draftsman_dir = root.join(".draftsman");
    let mut findings = Vec::new();
    let draftsman_dir_state = match std::fs::symlink_metadata(&draftsman_dir) {
        Ok(metadata) if metadata.is_dir() => DirState::Directory,
        Ok(_) => {
            findings.push(non_regular_finding(&draftsman_dir));
            DirState::NonRegular
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => DirState::Absent,
        Err(error) => {
            findings.push(probe_error_finding(&draftsman_dir, &error));
            DirState::Unprobeable
        }
    };
    let glossary = probe_file(&root.join(GLOSSARY_RELATIVE), &mut findings);
    let governance = probe_file(&root.join(GOVERNANCE_RELATIVE), &mut findings);
    let manifest = probe_file(&root.join(MANIFEST_RELATIVE), &mut findings);
    if findings.is_empty() {
        Ok(ProbeOutcome {
            draftsman_dir: draftsman_dir_state,
            glossary,
            governance,
            manifest,
        })
    } else {
        Err(findings)
    }
}

fn probe_file(path: &Path, findings: &mut Vec<Finding>) -> FileState {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => FileState::Regular,
        Ok(_) => {
            findings.push(non_regular_finding(path));
            FileState::NonRegular
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileState::Absent,
        Err(error) => {
            findings.push(probe_error_finding(path, &error));
            FileState::Unprobeable
        }
    }
}

/// The `filesystem`-domain error finding for a non-regular canonical path
/// (§11.5 edge 7); the message names the path.
pub fn non_regular_finding(path: &Path) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::NON_REGULAR_CANONICAL_PATH,
        format!(
            "the canonical path is not a regular file (a directory or symbolic link): {}",
            path.display()
        ),
    )
}

/// The `filesystem`-domain error finding for an unprobeable path: the
/// path cannot be classified, so it must not be overwritten blindly
/// (fail-safe).
pub fn probe_error_finding(path: &Path, error: &std::io::Error) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::FILESYSTEM_ERROR,
        format!(
            "the canonical path cannot be inspected: {} ({error})",
            path.display()
        ),
    )
}

/// The absolute canonical paths of the three canonical files.
pub fn canonical_paths(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    (
        root.join(GLOSSARY_RELATIVE),
        root.join(GOVERNANCE_RELATIVE),
        root.join(MANIFEST_RELATIVE),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::ValidatorRegistry;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU32, Ordering as StdOrdering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-init-refusal-test-{}-{}-{}",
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

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    /// A valid v1 manifest (§12.2).
    fn valid_manifest() -> String {
        serde_json::json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": HASH_A,
            "artefacts": []
        })
        .to_string()
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    fn classify_ok(root: &Path, override_: bool, retention: bool) -> Classification {
        classify(root, override_, retention).expect("no filesystem findings")
    }

    #[test]
    fn a_fresh_project_proceeds() {
        let fixture = unique_dir("fresh");
        let probe = match classify_ok(&fixture, false, false) {
            Classification::Proceed(probe) => probe,
            other => panic!("expected Proceed, got {other:?}"),
        };
        assert_eq!(probe.draftsman_dir, DirState::Absent);
        assert_eq!(probe.pre_existing(), PreExisting::default());
        cleanup(&fixture);
    }

    #[test]
    fn a_valid_initialised_manifest_refuses_and_excludes_the_exists_refusal() {
        let fixture = unique_dir("valid-manifest");
        write_file(
            &fixture.join(MANIFEST_RELATIVE),
            valid_manifest().as_bytes(),
        );
        let refusal = match classify_ok(&fixture, false, false) {
            Classification::Refused(refusal) => refusal,
            other => panic!("expected Refused, got {other:?}"),
        };
        let Refusal::AlreadyInitialised { state } = &refusal else {
            panic!("wrong refusal: {refusal:?}")
        };
        assert_eq!(*state, InitialisedState::Valid);
        // The refusal is never lifted by the override.
        let refusal = match classify_ok(&fixture, true, false) {
            Classification::Refused(refusal) => refusal,
            other => panic!("expected Refused, got {other:?}"),
        };
        assert!(matches!(
            refusal,
            Refusal::AlreadyInitialised {
                state: InitialisedState::Valid
            }
        ));
        cleanup(&fixture);
    }

    /// A stub v0 predecessor validator, so the migration-gated state is
    /// reachable (the shipped v1 registry has no older versions).
    fn stub_v0_accept(
        _value: &serde_json::Value,
    ) -> Result<(), Vec<crate::manifest::ManifestProblem>> {
        Ok(())
    }

    static TEST_REGISTRY: ValidatorRegistry = ValidatorRegistry {
        validators: &[(0, stub_v0_accept)],
    };

    #[test]
    fn a_migration_gated_manifest_refuses_as_initialised() {
        let fixture = unique_dir("migration-gated");
        let manifest = serde_json::json!({
            "schema_version": 0,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": HASH_A,
            "artefacts": []
        })
        .to_string();
        write_file(&fixture.join(MANIFEST_RELATIVE), manifest.as_bytes());
        let bytes = fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap();
        let assessment = assess_with_registry(&bytes, &TEST_REGISTRY);
        assert!(matches!(
            assessment.state,
            ManifestState::MigrationGated { .. }
        ));
        let refusal = match classify_with(&fixture, false, false, &TEST_REGISTRY).expect("ok") {
            Classification::Refused(refusal) => refusal,
            other => panic!("expected Refused, got {other:?}"),
        };
        let Refusal::AlreadyInitialised {
            state: InitialisedState::MigrationGated { recorded },
        } = &refusal
        else {
            panic!("wrong refusal: {refusal:?}")
        };
        assert_eq!(*recorded, 0);
        cleanup(&fixture);
    }

    #[test]
    fn a_newer_schema_manifest_refuses_as_initialised() {
        let fixture = unique_dir("newer-schema");
        let manifest = serde_json::json!({
            "schema_version": 2,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": HASH_A,
            "artefacts": []
        })
        .to_string();
        write_file(&fixture.join(MANIFEST_RELATIVE), manifest.as_bytes());
        let refusal = match classify_ok(&fixture, false, false) {
            Classification::Refused(refusal) => refusal,
            other => panic!("expected Refused, got {other:?}"),
        };
        let Refusal::AlreadyInitialised {
            state: InitialisedState::NewerSchema { recorded },
        } = &refusal
        else {
            panic!("wrong refusal: {refusal:?}")
        };
        assert_eq!(*recorded, 2);
        cleanup(&fixture);
    }

    #[test]
    fn an_invalid_manifest_counts_only_as_pre_existing() {
        // A shape-invalid manifest is invalidity: the project is not
        // initialised, the exists-refusal applies, and the override can
        // lift it.
        let fixture = unique_dir("invalid-manifest");
        write_file(&fixture.join(MANIFEST_RELATIVE), b"not json");
        let paths = match classify_ok(&fixture, false, false) {
            Classification::Refused(Refusal::AlreadyExists { paths }) => paths,
            other => panic!("expected AlreadyExists, got {other:?}"),
        };
        assert_eq!(paths, vec![MANIFEST_RELATIVE]);
        // The override lifts the exists-refusal over the invalid manifest.
        assert!(matches!(
            classify_ok(&fixture, true, false),
            Classification::Proceed(_)
        ));
        cleanup(&fixture);
    }

    #[test]
    fn the_exists_refusal_names_every_pre_existing_path_in_fixed_order() {
        let fixture = unique_dir("exists-order");
        write_file(&fixture.join(GOVERNANCE_RELATIVE), b"governance");
        write_file(&fixture.join(GLOSSARY_RELATIVE), b"glossary");
        let paths = match classify_ok(&fixture, false, false) {
            Classification::Refused(Refusal::AlreadyExists { paths }) => paths,
            other => panic!("expected AlreadyExists, got {other:?}"),
        };
        // Fixed order: glossary, governance, manifest.
        assert_eq!(paths, vec![GLOSSARY_RELATIVE, GOVERNANCE_RELATIVE]);
        // With the override the operation proceeds.
        assert!(matches!(
            classify_ok(&fixture, true, false),
            Classification::Proceed(_)
        ));
        cleanup(&fixture);
    }

    #[test]
    fn an_empty_draftsman_directory_does_not_refuse() {
        let fixture = unique_dir("empty-dir");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        assert!(matches!(
            classify_ok(&fixture, false, false),
            Classification::Proceed(_)
        ));
        cleanup(&fixture);
    }

    #[test]
    fn retention_without_override_refuses_before_the_filesystem() {
        // The parameter validation precedes the probe: the refusal holds
        // even against a fresh project.
        let fixture = unique_dir("retention-needs-override");
        let refusal = match classify(&fixture, false, true).expect("no filesystem findings") {
            Classification::Refused(Refusal::RetentionRequiresOverride) => true,
            other => panic!("expected RetentionRequiresOverride, got {other:?}"),
        };
        assert!(refusal);
        cleanup(&fixture);
    }

    #[test]
    fn retention_without_a_pre_existing_governance_file_refuses() {
        let fixture = unique_dir("retention-no-governance");
        let refusal = match classify_ok(&fixture, true, true) {
            Classification::Refused(Refusal::RetentionWithoutExistingGovernance) => true,
            other => panic!("wrong classification: {other:?}"),
        };
        assert!(refusal);
        // With a pre-existing governance file the retention parameter is
        // coherent.
        write_file(&fixture.join(GOVERNANCE_RELATIVE), b"prior governance");
        assert!(matches!(
            classify_ok(&fixture, true, true),
            Classification::Proceed(_)
        ));
        cleanup(&fixture);
    }

    #[test]
    fn a_symlink_at_a_canonical_path_fails_operationally() {
        let fixture = unique_dir("symlink-file");
        write_file(&fixture.join("target.md"), b"content");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        symlink(fixture.join("target.md"), fixture.join(GLOSSARY_RELATIVE)).unwrap();
        let findings = classify(&fixture, false, false).expect_err("non-regular");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code(), codes::NON_REGULAR_CANONICAL_PATH);
        assert!(findings[0].message().contains(GLOSSARY_RELATIVE));
        cleanup(&fixture);
        cleanup(&fixture.join("target.md"));
    }

    #[test]
    fn a_symlink_at_the_draftsman_directory_fails_operationally() {
        let fixture = unique_dir("symlink-dir");
        let target = unique_dir("symlink-target");
        symlink(&target, fixture.join(".draftsman")).unwrap();
        let findings = classify(&fixture, false, false).expect_err("non-regular");
        assert!(findings.iter().any(
            |finding| finding.code() == codes::NON_REGULAR_CANONICAL_PATH
                && finding.message().contains(".draftsman")
        ));
        cleanup(&fixture);
        cleanup(&target);
    }

    #[test]
    fn a_directory_at_a_canonical_path_fails_operationally() {
        let fixture = unique_dir("dir-at-path");
        fs::create_dir_all(fixture.join(GOVERNANCE_RELATIVE)).unwrap();
        let findings = classify(&fixture, false, false).expect_err("non-regular");
        assert!(
            findings
                .iter()
                .all(|finding| finding.code() == codes::NON_REGULAR_CANONICAL_PATH)
        );
        cleanup(&fixture);
    }

    #[test]
    fn an_unprobeable_canonical_path_fails_safe() {
        // A `.draftsman/` directory whose entries cannot be inspected
        // (permission): the path cannot be classified, so the operation
        // fails safely instead of writing.
        let fixture = unique_dir("unprobeable");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            fixture.join(".draftsman"),
            fs::Permissions::from_mode(0o000),
        )
        .unwrap();
        let result = classify(&fixture, false, false);
        fs::set_permissions(
            fixture.join(".draftsman"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        // The permission edge can only be exercised unprivileged: a
        // readable listing means the process is privileged and the
        // assertions are skipped.
        if fs::read_dir(fixture.join(".draftsman")).is_ok() {
            cleanup(&fixture);
            return;
        }
        let findings = result.expect_err("unprobeable");
        assert!(
            findings
                .iter()
                .all(|finding| finding.code() == codes::FILESYSTEM_ERROR)
        );
        cleanup(&fixture);
    }

    #[test]
    fn probe_reports_all_violations_in_one_run() {
        let fixture = unique_dir("all-violations");
        fs::create_dir_all(fixture.join(GLOSSARY_RELATIVE)).unwrap();
        write_file(&fixture.join("target.md"), b"content");
        symlink(fixture.join("target.md"), fixture.join(GOVERNANCE_RELATIVE)).unwrap();
        let findings = classify(&fixture, false, false).expect_err("two violations");
        assert_eq!(findings.len(), 2);
        cleanup(&fixture);
        cleanup(&fixture.join("target.md"));
    }
}
