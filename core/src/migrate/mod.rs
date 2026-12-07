//! The approved-migration engine (architecture §15.3): the positional-input
//! contract, the refusal matrix, the migration-step seam with its
//! test-side injection design, the general migration mechanics — the
//! engine-enforced manifest invariants, candidate validation before any
//! write, and the staged restore-protected write phase with the manifest
//! as the single commit point.
//!
//! The engine is a library surface: it performs no rendering and no
//! prelude — the command wiring resolves the project root and the
//! compatibility handshake, hands the canonical root and the positional
//! inputs to [`run`], and maps the returned findings and exit category
//! onto the Appendix B envelope.
//!
//! Injection happens only at this engine API: [`MigrateDeps`] carries the
//! validator registry, the migration-step table and the write-phase
//! failure point. The command layer passes the shipped constants and has
//! no injection path, so the shipped binary — whose migration table is
//! empty — can never perform a migration.
//!
//! Exit mapping (§15.3, §11.5): the §15.3 refusal conditions exit as an
//! invocation failure with `manifest`-domain findings — an
//! architecture-stated domain-to-category override of the same kind as the
//! §11.5 pinned edges, implemented here as explicit mappings. Filesystem
//! conditions exit as an operational failure; candidate invalidity exits
//! as a validation failure (mirroring §8.4); invocation-shape defects exit
//! as an invocation failure by the default mapping.

pub mod step;
pub mod write;

use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::codes;
use crate::envelope::{Finding, domain, severity};
use crate::exit::ExitCategory;
use crate::glossary::{GlossarySeverity, validate_glossary};
use crate::init::manifest_init;
use crate::init::refusals::{GLOSSARY_RELATIVE, GOVERNANCE_RELATIVE, MANIFEST_RELATIVE};
use crate::manifest::gate::CORE_CONTRACT_VERSION;
use crate::manifest::registry::{SUPPORTED_SCHEMA_VERSION, ValidatorRegistry};
use crate::manifest::{ManifestState, assess_with_registry};
use crate::migrate::step::{TableDefect, check_table};
use crate::migrate::write::WriteRequest;

pub use step::{
    CanonicalFile, MIGRATIONS, MigrationInput, MigrationOutput, MigrationStep, TransformError,
};
pub use write::FailurePoint;

/// The parameters of one migration run. The command wiring constructs
/// these from the resolved prelude context.
pub struct MigrateParams {
    /// The canonicalised project root.
    pub root: PathBuf,
    /// The positional inputs as received: paths naming the canonical files
    /// in place (§15.3), never interpreted relative to the working
    /// directory.
    pub inputs: Vec<PathBuf>,
}

/// The engine's dependency bundle — the injection point. Production wiring
/// passes the shipped registry, the shipped (empty) migration table and no
/// failure point; engine tests inject their own.
#[derive(Debug, Clone, Copy)]
pub struct MigrateDeps<'a> {
    /// Shape validators for manifest assessment and candidate validation —
    /// the shipped registry in production, a test registry in engine tests
    /// (§12.2 rule 3's predecessor-validator mechanism).
    pub registry: ValidatorRegistry,
    /// The migration steps — the shipped (empty) table in production, an
    /// injected table in engine tests.
    pub steps: &'a [MigrationStep],
    /// The injected write-phase failure point (production: none).
    pub failure: FailurePoint,
}

/// What one migration run produced: the findings in emission order and the
/// exit category the command wiring reports.
#[derive(Debug)]
pub struct MigrateOutcome {
    pub findings: Vec<Finding>,
    pub exit: ExitCategory,
}

/// The three canonical paths, project-root-relative.
const CANONICAL_RELATIVES: [&str; 3] = [GLOSSARY_RELATIVE, GOVERNANCE_RELATIVE, MANIFEST_RELATIVE];

/// Runs the migration ladder (§15.3), aborting at the first failing step.
/// No canonical file is written before the write phase, and no staging
/// happens before the candidate validation.
pub fn run(params: &MigrateParams, deps: &MigrateDeps) -> MigrateOutcome {
    // The step table must be well-formed before anything runs: a defective
    // table is a core bug, never a user-facing refusal, and must not
    // write.
    if let Err(defect) = check_table(deps.steps) {
        return MigrateOutcome {
            findings: vec![table_defect_finding(&defect)],
            exit: ExitCategory::OperationalFailure,
        };
    }

    // Step 2 — the input canonical-form validation (§15.3): each positional
    // input is joined onto the canonical project root and must resolve
    // component-wise to exactly one of the three canonical paths; a
    // duplicate is the same failure.
    let mut resolved: Vec<PathBuf> = Vec::with_capacity(params.inputs.len());
    for input in &params.inputs {
        match resolve_input(&params.root, input) {
            Some(path) => {
                if resolved.contains(&path) {
                    return invocation_failure(vec![input_not_canonical_finding(
                        &input_text(input),
                        format!(
                            "the input names the canonical path {path:?} more than once; \
                             a migration's inputs name each canonical file exactly once",
                        ),
                    )]);
                }
                resolved.push(path);
            }
            None => {
                return invocation_failure(vec![input_not_canonical_finding(
                    &input_text(input),
                    "the input does not name a canonical file of the project \
                     (.draftsman/glossary.md, .draftsman/governance.md or \
                     .draftsman/manifest.json)",
                )]);
            }
        }
    }

    // Step 3 — the input probe (§11.5 edge 7, migrate's file scope):
    // symlink_metadata, never following links. A non-regular or
    // unprobeable path is a filesystem condition (fail-safe: the path is
    // never written); an absent path is the pinned missing-input refusal.
    let mut probe_findings: Vec<Finding> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for path in &resolved {
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => probe_findings.push(non_regular_finding(path)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing.push(path.display().to_string());
            }
            Err(error) => probe_findings.push(filesystem_error_finding(path, &error)),
        }
    }
    if !probe_findings.is_empty() {
        return MigrateOutcome {
            findings: probe_findings,
            exit: ExitCategory::OperationalFailure,
        };
    }
    if !missing.is_empty() {
        return invocation_failure(
            missing
                .iter()
                .map(|path| input_missing_finding(path))
                .collect(),
        );
    }

    // Step 4 — the `.draftsman/` directory regularity: the manifest write
    // renames a temporary file inside it, so it must be a real directory
    // under lstat semantics. An absent directory cannot survive the
    // manifest read below, which is the fail-safe that follows.
    let draftsman_dir = params.root.join(".draftsman");
    match std::fs::symlink_metadata(&draftsman_dir) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return MigrateOutcome {
                findings: vec![non_regular_finding(&draftsman_dir)],
                exit: ExitCategory::OperationalFailure,
            };
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return MigrateOutcome {
                findings: vec![filesystem_error_finding(&draftsman_dir, &error)],
                exit: ExitCategory::OperationalFailure,
            };
        }
    }

    // Step 5 — the manifest read and assessment. The manifest is always a
    // named input, so the probe established it present and regular; a
    // contract-violating invocation that does not name it still cannot
    // write: an absent manifest is refused here, and any other read
    // failure is a filesystem condition.
    let manifest_path = params.root.join(MANIFEST_RELATIVE);
    let manifest_bytes = match std::fs::read(&manifest_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return invocation_failure(vec![input_missing_finding(
                &manifest_path.display().to_string(),
            )]);
        }
        Err(_) => {
            return MigrateOutcome {
                findings: vec![Finding::new(
                    domain::FILESYSTEM,
                    severity::ERROR,
                    crate::glossary::codes::MANIFEST_UNREADABLE,
                    format!("the manifest cannot be read: {}", manifest_path.display()),
                )],
                exit: ExitCategory::OperationalFailure,
            };
        }
    };
    let assessment = assess_with_registry(&manifest_bytes, &deps.registry);

    // Step 6 — the refusal matrix (§15.3). All refusal findings are
    // `manifest`-domain errors exiting as an invocation failure, except
    // manifest invalidity, which is a validation failure like every other
    // invalid manifest.
    let recorded = match &assessment.state {
        ManifestState::Valid { .. } => {
            // The generator gate does not apply: migrate is the resolving
            // operation (§11.5 edge 3), and a generator-gated manifest is
            // still already at the supported version.
            return invocation_failure(vec![Finding::new(
                domain::MANIFEST,
                severity::ERROR,
                codes::MIGRATION_NOT_NEEDED,
                format!(
                    "the manifest is already at the supported version \
                     ({SUPPORTED_SCHEMA_VERSION}); no migration is needed",
                ),
            )]);
        }
        ManifestState::NewerSchema {
            recorded,
            supported,
        } => {
            return invocation_failure(vec![Finding::new(
                domain::MANIFEST,
                severity::ERROR,
                codes::SCHEMA_VERSION_NEWER,
                format!(
                    "the manifest's schema version {recorded} is newer than this core's \
                     supported version {supported}; no migration exists in that direction",
                ),
            )]);
        }
        ManifestState::UnknownOlder { recorded } => {
            return invocation_failure(vec![unknown_schema_version_finding(*recorded)]);
        }
        ManifestState::MigrationGated { recorded, .. } => *recorded,
        ManifestState::NotAnObject => {
            return validation_failure(vec![Finding::new(
                domain::MANIFEST,
                severity::ERROR,
                crate::glossary::codes::INVALID_MANIFEST,
                "the manifest is present but is not a parseable JSON object".to_string(),
            )]);
        }
        ManifestState::ShapeInvalid { problems } => {
            let named = problems
                .iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ");
            return validation_failure(vec![Finding::new(
                domain::MANIFEST,
                severity::ERROR,
                crate::glossary::codes::INVALID_MANIFEST,
                format!("the manifest is not valid: {named}"),
            )]);
        }
        // The manifest bytes were read above; the assessment cannot report
        // the no-file and I/O states here.
        ManifestState::Absent | ManifestState::Unreadable => unreachable!("manifest read above"),
    };

    // Step 7 — the step lookup: the registered step migrating from the
    // recorded version. A migration-gated manifest without a registered
    // step has no migration path in this core: the same refusal as the
    // unknown-older state, directing the user to the recovery routing.
    let Some(migration) = deps.steps.iter().find(|step| step.from_version == recorded) else {
        return invocation_failure(vec![unknown_schema_version_finding(recorded)]);
    };

    // Step 8 — the scope equality: the named-input set must be exactly the
    // operation's file scope, {manifest} ∪ step.rewrites (§12.1 grants
    // overwrite of exactly the canonical files and manifest the migration
    // is migrating).
    let mut expected: Vec<&str> = vec![MANIFEST_RELATIVE];
    expected.extend(migration.rewrites.iter().map(|file| file.relative()));
    expected.sort_unstable();
    let mut received: Vec<String> = resolved
        .iter()
        .map(|path| relative_of(&params.root, path))
        .collect();
    received.sort();
    if received != expected {
        return invocation_failure(vec![Finding::new(
            domain::INVOCATION,
            severity::ERROR,
            codes::MIGRATION_INPUT_SCOPE,
            format!(
                "the migration's inputs must name exactly its file scope \
                 ({}), received: {}",
                expected.join(", "),
                received.join(", "),
            ),
        )]);
    }

    // Step 9 — the current bytes of every in-scope rewritten file.
    let mut current: Vec<(CanonicalFile, Vec<u8>)> = Vec::with_capacity(migration.rewrites.len());
    for file in migration.rewrites {
        let path = params.root.join(file.relative());
        match std::fs::read(&path) {
            Ok(bytes) => current.push((*file, bytes)),
            Err(error) => {
                return MigrateOutcome {
                    findings: vec![filesystem_error_finding(&path, &error)],
                    exit: ExitCategory::OperationalFailure,
                };
            }
        }
    }

    // Step 10 — the transform, over the assessed manifest value and the
    // in-scope canonical bytes. Its failure is a candidate-family
    // condition: the migration could not produce a candidate from
    // validated input data.
    let raw: Value = match serde_json::from_slice(&manifest_bytes) {
        Ok(value) => value,
        Err(_) => {
            return validation_failure(vec![invalid_manifest_finding(
                "the manifest is present but is not a parseable JSON object".to_string(),
            )]);
        }
    };
    let input = MigrationInput {
        manifest: &raw,
        files: &current,
    };
    let output = match (migration.transform)(&input) {
        Ok(output) => output,
        Err(error) => {
            return validation_failure(vec![Finding::new(
                domain::MANIFEST,
                severity::ERROR,
                codes::MIGRATION_TRANSFORM_FAILED,
                format!("the migration transform failed: {}", error.reason),
            )]);
        }
    };

    // The transform's output must cover exactly the step's declared
    // rewrite scope, in canonical order.
    let declared: Vec<CanonicalFile> = migration.rewrites.to_vec();
    let produced: Vec<CanonicalFile> = output.files.iter().map(|(file, _)| *file).collect();
    if produced != declared {
        return validation_failure(vec![Finding::new(
            domain::MANIFEST,
            severity::ERROR,
            codes::MIGRATION_TRANSFORM_FAILED,
            format!(
                "the migration transform failed: its output covers {:?} but the step \
                 declares {:?}",
                produced, declared,
            ),
        )]);
    }

    // Step 11 — the engine-enforced manifest invariants: the schema
    // version is the migration's own transition, the generator version is
    // the core's supported contract version (§12.2 rule 6, which also
    // keeps the migrated project un-gated for the adapter's subsequent
    // generate), and the glossary hash is the recorded value (§15.3's
    // preservation; deliberately stale until the adapter's generate
    // refreshes it). The initialised object and unknown fields are the
    // transform's to preserve.
    let mut candidate = output.manifest;
    if candidate.is_object() {
        let object = candidate.as_object_mut().expect("checked above");
        object.insert(
            "schema_version".to_string(),
            serde_json::json!(migration.to_version),
        );
        object.insert(
            "generator_version".to_string(),
            serde_json::json!(CORE_CONTRACT_VERSION),
        );
        match raw.get("glossary_hash") {
            Some(recorded_hash) => {
                object.insert("glossary_hash".to_string(), recorded_hash.clone());
            }
            None => {
                object.remove("glossary_hash");
            }
        }
    }

    // Step 12 — candidate validation, before any staging and before any
    // write: the transformed representations are held to the destination
    // version's shape rules (§15.3 workflow steps 4–6). Error-severity
    // findings block; warnings and informational findings are carried into
    // the final report.
    let mut findings: Vec<Finding> = Vec::new();
    let mut blocking = false;
    let candidate_bytes = manifest_init::serialise(&candidate).into_bytes();
    let candidate_assessment = assess_with_registry(&candidate_bytes, &deps.registry);
    match &candidate_assessment.state {
        ManifestState::Valid { .. } | ManifestState::MigrationGated { .. } => {}
        ManifestState::ShapeInvalid { problems } => {
            let named = problems
                .iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ");
            blocking = true;
            findings.push(invalid_manifest_finding(format!(
                "the migrated manifest is not valid: {named}"
            )));
        }
        ManifestState::NotAnObject => {
            blocking = true;
            findings.push(invalid_manifest_finding(
                "the migrated manifest is not a parseable JSON object".to_string(),
            ));
        }
        ManifestState::NewerSchema {
            recorded,
            supported,
        } => {
            blocking = true;
            findings.push(invalid_manifest_finding(format!(
                "the migrated manifest records the schema version {recorded}, newer \
                 than this core's supported version {supported}"
            )));
        }
        ManifestState::UnknownOlder { recorded } => {
            blocking = true;
            findings.push(invalid_manifest_finding(format!(
                "the migrated manifest records the schema version {recorded}, older \
                 than the oldest version this core can assess"
            )));
        }
        ManifestState::Absent | ManifestState::Unreadable => unreachable!("byte assessment"),
    }
    // The glossary candidate is validated exactly as `validate` would
    // validate a glossary file when the step rewrites it; error-severity
    // findings fail the operation before anything is written, warnings and
    // informational findings are carried into the final report.
    if migration.rewrites.contains(&CanonicalFile::Glossary) {
        let glossary_candidate = output
            .files
            .iter()
            .find(|(file, _)| *file == CanonicalFile::Glossary)
            .map(|(_, bytes)| bytes)
            .expect("the output covers the declared rewrites");
        let (_, glossary_findings) = validate_glossary(glossary_candidate);
        if glossary_findings
            .iter()
            .any(|finding| finding.severity == GlossarySeverity::Error)
        {
            blocking = true;
        }
        findings.extend(
            glossary_findings
                .iter()
                .map(crate::init::convert_glossary_finding),
        );
    }
    if blocking {
        return MigrateOutcome {
            findings,
            exit: ExitCategory::ValidationFailure,
        };
    }

    // Steps 13–15 — the staged restore-protected write phase.
    let report = write::write_sequence(&WriteRequest {
        root: &params.root,
        manifest_candidate: &candidate,
        current_manifest: &manifest_bytes,
        rewrites: &output.files,
        current: &current,
        failure: deps.failure,
    });
    findings.extend(report.findings);
    let exit = if report.committed {
        // The applied step is named for the adapter's §15.3 step-7 report:
        // the versions it bridged and the files it rewrote.
        let mut rewritten: Vec<&str> = migration
            .rewrites
            .iter()
            .map(|file| file.relative())
            .collect();
        rewritten.push(MANIFEST_RELATIVE);
        findings.push(Finding::new(
            domain::MANIFEST,
            severity::INFO,
            codes::MIGRATION_APPLIED,
            format!(
                "migration applied: schema version {} → {}; rewrote {}",
                migration.from_version,
                migration.to_version,
                rewritten.join(", "),
            ),
        ));
        ExitCategory::Success
    } else {
        ExitCategory::OperationalFailure
    };
    MigrateOutcome { findings, exit }
}

/// Resolves one positional input (§15.3): joined onto the canonical
/// project root — an absolute input replaces the base — normalised
/// component-wise, and accepted only when the result is exactly one of the
/// three canonical paths. Inputs are never interpreted relative to the
/// working directory and never followed through symlinks.
fn resolve_input(root: &Path, input: &Path) -> Option<PathBuf> {
    let normalised = normalise(&root.join(input));
    CANONICAL_RELATIVES
        .iter()
        .any(|relative| normalised == normalise(&root.join(relative)))
        .then_some(normalised)
}

/// Normalises a path component-wise: collapses `.` and `..` lexically,
/// never touching the filesystem. A path escaping its base normalises to a
/// prefix-free form that cannot match a canonical path.
fn normalise(path: &Path) -> PathBuf {
    let mut normalised = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalised.pop();
            }
            component => normalised.push(component),
        }
    }
    normalised
}

/// The project-root-relative form of a canonical input path.
fn relative_of(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn input_text(input: &Path) -> String {
    format!("{input:?}")
}

fn invocation_failure(findings: Vec<Finding>) -> MigrateOutcome {
    MigrateOutcome {
        findings,
        exit: ExitCategory::InvocationFailure,
    }
}

fn validation_failure(findings: Vec<Finding>) -> MigrateOutcome {
    MigrateOutcome {
        findings,
        exit: ExitCategory::ValidationFailure,
    }
}

fn input_not_canonical_finding(input: &str, detail: impl Into<String>) -> Finding {
    Finding::new(
        domain::INVOCATION,
        severity::ERROR,
        codes::MIGRATION_INPUT_NOT_CANONICAL,
        format!(
            "the migration input {input} is not a canonical path: {}",
            detail.into()
        ),
    )
}

fn input_missing_finding(path: &str) -> Finding {
    Finding::new(
        domain::MANIFEST,
        severity::ERROR,
        codes::MIGRATION_INPUT_MISSING,
        format!("the canonical path named as a migration input does not exist: {path}",),
    )
}

/// The unified below-predecessor refusal: the manifest's recorded version
/// has no migration path in this core. The report directs the user to the
/// missing-or-invalid-manifest recovery routing.
fn unknown_schema_version_finding(recorded: i64) -> Finding {
    Finding::new(
        domain::MANIFEST,
        severity::ERROR,
        codes::UNKNOWN_SCHEMA_VERSION,
        format!(
            "the manifest's schema version {recorded} has no migration path in this \
             core, which supports schema version {SUPPORTED_SCHEMA_VERSION}; restore the \
             manifest from Git history or a backup, or perform agent-assisted \
             recovery with explicit user approval",
        ),
    )
}

fn invalid_manifest_finding(message: String) -> Finding {
    Finding::new(
        domain::MANIFEST,
        severity::ERROR,
        crate::glossary::codes::INVALID_MANIFEST,
        message,
    )
}

fn non_regular_finding(path: &Path) -> Finding {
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

fn filesystem_error_finding(path: &Path, error: &std::io::Error) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::FILESYSTEM_ERROR,
        format!("the file operation failed: {} ({error})", path.display()),
    )
}

fn table_defect_finding(defect: &TableDefect) -> Finding {
    Finding::new(
        domain::INTERNAL,
        severity::ERROR,
        codes::MIGRATION_TABLE_MALFORMED,
        format!("the migration step table is malformed: {defect:?}"),
    )
}

#[cfg(test)]
mod tests;
