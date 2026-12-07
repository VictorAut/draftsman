//! The generation engine's orchestration (§11.8 steps 4–11, §13.2): the
//! intended-output-set computation, the record-level §12.3 checks, the
//! per-artefact classification dispatch, the classification-actuated
//! behaviour, the safe-write action phase with the rollback journal, the
//! obsolete-cleanup and Vale scoping flows, and the report assembly.
//!
//! Steps 1–3 of the §11.8 sequence (root resolution, manifest ladder,
//! glossary validation) stay in the command wiring, where the shared
//! prelude and the manifest/glossary helpers live; the engine starts from
//! a validated manifest and a validated glossary.
//!
//! Classification runs completely before any mutation (§12.5): the state
//! machine is pure, the action phase is the only place with filesystem
//! effects, and the rollback journal plus the injectable failure points
//! make the safe-write behaviour mechanically testable.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use draftsman_core::glossary::GlossaryDocument;
use draftsman_core::manifest::model::{ArtefactRecord, ValidManifest};
use draftsman_core::manifest::{
    PathCheckError, StylesPathViolation, canonical_recorded_form, duplicate_groups,
    is_excluded_target, resolve_target_path, resolve_within, sha256_hex, styles_path_violation,
};
use serde_json::Value;

use crate::commands::codes;
use crate::envelope::{ArtefactEntry, Finding, domain, severity};
use crate::generate::classify::{self, FilePresence, ManifestEffect};
use crate::generate::manifest_write::{self, RecordSource, ValeDisposition};
use crate::generate::provider::{PlannedArtefact, RuleContentProvider, validate_planned_paths};
use crate::generate::scope::ValeScope;
use crate::generate::write::{FailurePoint, RollbackJournal, atomic_write, remove_file};
use crate::staging::{self, StagingHandle};

/// The engine's parameters: the canonical project root plus the two
/// Vale-scoping arguments (§13.2).
#[derive(Debug, Clone)]
pub struct GenerateParams {
    pub root: PathBuf,
    /// The passed Vale style directory, when any.
    pub vale_styles_path: Option<PathBuf>,
    /// The passed Vale-discontinuation flag.
    pub vale_discontinue: bool,
}

/// What the engine produced (Appendix B): the findings in emission order,
/// the artefact entries sorted by path, the `generation.styles_path`
/// presence, and whether the manifest write happened.
#[derive(Debug, Clone)]
pub struct EngineReport {
    pub findings: Vec<Finding>,
    pub artefacts: Vec<ArtefactEntry>,
    pub styles_path: Option<String>,
    /// Whether the manifest write happened; report-level information the
    /// command layer does not consume but the engine's own verification
    /// does (declared complete now, as the envelope's domain constants
    /// are).
    #[allow(dead_code)]
    pub manifest_written: bool,
}

/// The engine's inputs (§11.8 steps 4–11). The manifest value is the
/// parsed original; `manifest_bytes` are the exact file bytes as read, for
/// the skip-on-identical comparison.
pub struct EngineInput<'a> {
    pub params: &'a GenerateParams,
    pub provider: &'a dyn RuleContentProvider,
    pub manifest: &'a Value,
    pub manifest_bytes: &'a [u8],
    pub document: &'a ValidManifest,
    pub glossary: &'a GlossaryDocument,
    pub glossary_hash: &'a str,
    pub failure: FailurePoint,
}

/// Runs the engine. The report's findings drive the command's outcome and
/// exit category (an error-severity finding fails the operation, §16.1);
/// a discontinuation run that skipped a violating record still reports the
/// removals it performed (§13.2's skip semantics).
pub fn run(input: EngineInput<'_>) -> EngineReport {
    let root = &input.params.root;
    let scope = match crate::generate::scope::resolve(
        root,
        input.document.vale.as_ref(),
        input.params.vale_styles_path.as_deref(),
        input.params.vale_discontinue,
    ) {
        Ok(scope) => scope,
        Err(error) => {
            return aborted(
                vec![Finding::new(
                    domain::INVOCATION,
                    severity::ERROR,
                    error.code,
                    error.message,
                )],
                None,
            );
        }
    };

    let engine = Engine {
        root,
        manifest_path: root.join(".draftsman").join("manifest.json"),
        manifest: input.manifest,
        manifest_bytes: input.manifest_bytes,
        document: input.document,
        provider: input.provider,
        glossary: input.glossary,
        glossary_hash: input.glossary_hash,
        failure: input.failure,
    };

    match scope {
        ValeScope::DiscontinueNoop => {
            // No recorded Vale state: the manifest is byte-untouched — no
            // write at all, not even the generation record (§13.2).
            EngineReport {
                findings: vec![Finding::new(
                    domain::MANIFEST,
                    severity::INFO,
                    codes::VALE_DISCONTINUE_NOOP,
                    "the Vale discontinuation flag was passed but no Vale state is recorded; there is nothing to remove and the manifest is unchanged",
                )],
                artefacts: Vec::new(),
                styles_path: None,
                manifest_written: false,
            }
        }
        ValeScope::OutOfScope => engine.out_of_scope(),
        ValeScope::Creation { styles_path } => engine.generation_path(styles_path, None, true),
        ValeScope::Regenerate { styles_path } => {
            if let Some(report) = engine.validate_recorded_styles_path(&styles_path) {
                return report;
            }
            engine.generation_path(styles_path, None, false)
        }
        ValeScope::ChangedPath { new, old } => engine.generation_path(new, Some(old), false),
        ValeScope::Discontinue { styles_path } => engine.discontinue_path(&styles_path),
    }
}

fn aborted(findings: Vec<Finding>, styles_path: Option<String>) -> EngineReport {
    EngineReport {
        findings,
        artefacts: Vec::new(),
        styles_path,
        manifest_written: false,
    }
}

/// The file's presence and content at one resolved target, observed under
/// lstat semantics after the containment walk (§11.8).
struct FileState {
    presence: FilePresence,
    bytes: Option<Vec<u8>>,
}

/// One artefact's processing result.
struct ArtefactResult {
    /// The canonical recorded form: the sort key for findings and entries.
    path: String,
    entry: Option<ArtefactEntry>,
    findings: Vec<Finding>,
    record: RecordDisposition,
    action: PlannedAction,
}

/// What the manifest write does with a record. Kept records preserve
/// their unknown fields; newly written or updated records are constructed
/// fresh from the known fields (§12.2, §15.1's additive rule).
enum RecordDisposition {
    Verbatim,
    Fresh {
        path: String,
        expected_hash: String,
    },
    Dropped,
    /// A blocked artefact with no record to keep: it is neither written nor
    /// adopted, so it contributes no manifest record (§11.8's recording
    /// rule; §13.2 records only what the run actually created).
    Unrecorded,
}

/// The filesystem action the run performs for one artefact.
#[derive(Debug, Clone)]
enum PlannedAction {
    None,
    Write {
        target: PathBuf,
        bytes: Vec<u8>,
        /// The file's prior content, `None` when absent (a created file).
        prior: Option<Vec<u8>>,
    },
    Remove {
        target: PathBuf,
        prior: Vec<u8>,
    },
}

struct Engine<'a> {
    root: &'a Path,
    manifest_path: PathBuf,
    manifest: &'a Value,
    manifest_bytes: &'a [u8],
    document: &'a ValidManifest,
    provider: &'a dyn RuleContentProvider,
    glossary: &'a GlossaryDocument,
    glossary_hash: &'a str,
    failure: FailurePoint,
}

/// The classification results of a completing run.
struct Results {
    /// Per-artefact results; each carries its own findings.
    results: Vec<ArtefactResult>,
    /// Whether every obsolete Vale record under the previous style
    /// directory was dropped (the changed-path directory-removal
    /// condition, §13.2's directory rule).
    old_records_all_dropped: bool,
}

impl<'a> Engine<'a> {
    /// The Vale-out-of-scope run (§13.2): nothing is created, the
    /// informational note is reported, the generation record is refreshed
    /// (the record *is* "last generation"), and unknown-kind records are
    /// reported with the cheap vocabulary and preserved.
    fn out_of_scope(&self) -> EngineReport {
        let mut findings: Vec<Finding> = Vec::new();
        let mut results = Vec::new();
        for record in self.document.artefacts.iter() {
            if record.kind == "vale-rule" {
                // Validity rule 2 (§12.2) makes this unreachable; the
                // defensive handling preserves the record and fails the
                // run honestly.
                findings.push(Finding::new(
                    domain::MANIFEST,
                    severity::ERROR,
                    draftsman_core::glossary::codes::INVALID_MANIFEST,
                    format!(
                        "the manifest records a Vale artefact without a recorded Vale state: {}",
                        canonical_recorded_form(&record.path)
                    ),
                ));
                continue;
            }
            match self.unknown_kind_result(record) {
                // The per-artefact findings stay on the result;
                // `execute_phase` collects them once, in path order.
                Ok(result) => results.push(result),
                Err(abort) => return aborted(abort, None),
            }
        }
        let notes = vec![Finding::new(
            domain::MANIFEST,
            severity::INFO,
            codes::VALE_OUT_OF_SCOPE,
            "no Vale style directory is recorded and none was passed; Vale artefacts are out of scope for this run",
        )];
        self.execute_phase(
            results,
            findings,
            notes,
            ValeDisposition::Unchanged,
            None,
            None,
        )
    }

    /// The generation path (§13.2 cases: creation, regeneration,
    /// changed-path reconciliation).
    fn generation_path(
        &self,
        styles_path: String,
        old_styles_path: Option<String>,
        is_creation: bool,
    ) -> EngineReport {
        let mut findings: Vec<Finding> = Vec::new();
        let mut notes = Vec::new();

        // The provider plan (§11.8 step 4).
        let planned = self.provider.plan(self.glossary);
        if let Err(message) = validate_planned_paths(&planned) {
            // A violation can only be a core bug, never user input.
            findings.push(Finding::new(
                domain::INTERNAL,
                severity::ERROR,
                "PROVIDER_CONTRACT_VIOLATION",
                message,
            ));
            return aborted(findings, Some(styles_path.clone()));
        }
        if is_creation && planned.is_empty() {
            notes.push(Finding::new(
                domain::MANIFEST,
                severity::INFO,
                codes::VALE_ZERO_RULES,
                "the glossary produces zero Vale rules; the (possibly empty) style directory is created and the style path is recorded",
            ));
        }

        // The intended output set, composed and containment-checked
        // (§11.8 step 4: the §12.3 containment walk applies to intended
        // paths as well).
        let intended = match self.compute_intended_set(&styles_path, &planned) {
            Ok(intended) => intended,
            Err(abort) => return aborted(abort, Some(styles_path.clone())),
        };

        // Record-level checks (§12.3) run before any per-artefact work:
        // uniqueness, containment walk, exclusions, and the
        // under-`styles_path` check for records the run creates or
        // updates.
        let record_targets = match self.record_level_checks(&styles_path, &intended) {
            Ok(targets) => targets,
            Err(abort) => return aborted(abort, Some(styles_path.clone())),
        };

        // Classification (§11.8 step 5): everything first, purely.
        let classified =
            match self.classify_all(&intended, &record_targets, old_styles_path.as_deref()) {
                Ok(classified) => classified,
                Err(abort) => return aborted(abort, Some(styles_path.clone())),
            };

        // The creation run creates the style directory even with zero
        // artefacts (§13.2 bullet 1); regeneration runs never re-create
        // it.
        if is_creation && let Err(finding) = self.create_style_directory(&styles_path) {
            findings.push(finding);
            return aborted(findings, Some(styles_path.clone()));
        }

        // The old `Draftsman` directory is removed only when the
        // changed-path flow fully cleared its records (§13.2's directory
        // rule).
        let remove_directory = old_styles_path
            .as_deref()
            .filter(|_| classified.old_records_all_dropped)
            .map(|old| format!("{old}/Draftsman"));

        // The recorded Vale state is preserved verbatim on a regeneration
        // run (§13.2: the record is unchanged); a creation run records the
        // passed directory; a changed path records the new directory.
        let vale = if is_creation || old_styles_path.is_some() {
            ValeDisposition::Set(styles_path.clone())
        } else {
            ValeDisposition::Unchanged
        };
        let report_styles_path = if is_creation || old_styles_path.is_some() {
            Some(styles_path.clone())
        } else {
            self.document
                .vale
                .as_ref()
                .map(|section| section.styles_path.clone())
        };
        self.execute_phase(
            classified.results,
            findings,
            notes,
            vale,
            report_styles_path,
            remove_directory.as_deref(),
        )
    }

    /// The discontinuation flow (§13.2). The recorded-`styles_path`
    /// resolution and under-checks are bypassed; each record's own
    /// containment walk and canonical-target exclusion are still enforced
    /// — a record whose walk escapes or whose target is excluded is
    /// reported with its §12.3 error-severity manifest finding, skipped
    /// (record kept, file untouched), and processing continues with the
    /// remaining records. Removals then execute for the non-violating
    /// records and the manifest is updated.
    fn discontinue_path(&self, styles_path: &str) -> EngineReport {
        let mut findings: Vec<Finding> = Vec::new();

        // Uniqueness over the canonical recorded forms still applies
        // (§12.3); a violation aborts before any mutation.
        if let Some(abort) = self.uniqueness_abort() {
            return aborted(abort, Some(styles_path.to_string()));
        }

        let mut results: Vec<ArtefactResult> = Vec::new();
        let mut all_removed = true;
        for record in self.document.artefacts.iter() {
            if record.kind != "vale-rule" {
                match self.unknown_kind_result(record) {
                    // The per-artefact findings stay on the result;
                    // `execute_phase` collects them once, in path order.
                    Ok(result) => results.push(result),
                    Err(abort) => {
                        return aborted([findings, abort].concat(), Some(styles_path.to_string()));
                    }
                }
                continue;
            }
            let canonical = canonical_recorded_form(&record.path);
            // The containment walk; an escape or an excluded target skips
            // the record (never touched), a walk error aborts.
            let walk = resolve_within(self.root, &record.path);
            let target = match walk {
                Err(PathCheckError::Escape) => {
                    findings.push(Finding::new(
                        domain::MANIFEST,
                        severity::ERROR,
                        codes::RECORDED_PATH_ESCAPES_ROOT,
                        format!(
                            "the recorded artefact path escapes the project root and is left untouched: {canonical}"
                        ),
                    ));
                    all_removed = false;
                    results.push(ArtefactResult {
                        path: canonical,
                        entry: None,
                        findings: Vec::new(),
                        record: RecordDisposition::Verbatim,
                        action: PlannedAction::None,
                    });
                    continue;
                }
                Err(_) => {
                    return aborted(
                        [
                            findings,
                            vec![Finding::new(
                                domain::FILESYSTEM,
                                severity::ERROR,
                                codes::RECORDED_PATH_WALK_ERROR,
                                format!(
                                    "the recorded artefact path cannot be resolved within the project root: {canonical}"
                                ),
                            )],
                        ]
                        .concat(),
                        Some(styles_path.to_string()),
                    );
                }
                Ok(_) => match resolve_target_path(self.root, &record.path) {
                    Ok(target) => target,
                    Err(_) => {
                        return aborted(
                            [
                                findings,
                                vec![Finding::new(
                                    domain::FILESYSTEM,
                                    severity::ERROR,
                                    codes::RECORDED_PATH_WALK_ERROR,
                                    format!(
                                        "the recorded artefact path cannot be resolved within the project root: {canonical}"
                                    ),
                                )],
                            ]
                            .concat(),
                            Some(styles_path.to_string()),
                        );
                    }
                },
            };
            if is_excluded_target(self.root, &target) {
                // The record is reported and skipped: never touched.
                findings.push(Finding::new(
                    domain::MANIFEST,
                    severity::ERROR,
                    codes::EXCLUDED_RECORDED_PATH,
                    format!(
                        "the recorded artefact path resolves to an excluded target and is left untouched: {canonical}"
                    ),
                ));
                all_removed = false;
                results.push(ArtefactResult {
                    path: canonical,
                    entry: None,
                    findings: Vec::new(),
                    record: RecordDisposition::Verbatim,
                    action: PlannedAction::None,
                });
                continue;
            }
            let state = match self.file_state(&target) {
                Ok(state) => state,
                Err(finding) => {
                    return aborted(
                        [findings, vec![finding]].concat(),
                        Some(styles_path.to_string()),
                    );
                }
            };
            let (classification, effect) = classify::classify_obsolete(
                &record.expected_hash,
                state.presence,
                state.bytes.as_deref(),
            );
            let result = obsolete_result(
                &canonical,
                &target,
                classification,
                effect,
                state.bytes,
                true,
            );
            if !matches!(result.record, RecordDisposition::Dropped) {
                all_removed = false;
            }
            // The per-artefact findings stay on the result;
            // `execute_phase` collects them once, in path order.
            results.push(result);
        }

        // The `vale` section is omitted only when every recorded Vale
        // artefact was removed (including the vacuous zero-record case,
        // §13.2); otherwise the section and its remaining records stay.
        let vale = if all_removed {
            ValeDisposition::Omit
        } else {
            ValeDisposition::Unchanged
        };
        let remove_directory = all_removed.then(|| format!("{styles_path}/Draftsman"));
        self.execute_phase(
            results,
            findings,
            Vec::new(),
            vale,
            Some(styles_path.to_string()),
            remove_directory.as_deref(),
        )
    }

    /// Validates the recorded styles directory at operation time (§12.3,
    /// §13.2): containment and exclusions. Violations are manifest- or
    /// filesystem-domain findings, not invocation errors, because the
    /// recorded value is manifest state. Returns `Some(report)` when the
    /// run must abort.
    fn validate_recorded_styles_path(&self, styles_path: &str) -> Option<EngineReport> {
        let failure =
            |finding: Finding| Some(aborted(vec![finding], Some(styles_path.to_string())));
        if styles_path.is_empty() {
            return failure(Finding::new(
                domain::MANIFEST,
                severity::ERROR,
                codes::INVALID_STYLES_PATH,
                "the recorded style directory must not be the project root itself",
            ));
        }
        match resolve_target_path(self.root, styles_path) {
            Err(PathCheckError::Escape) => failure(Finding::new(
                domain::MANIFEST,
                severity::ERROR,
                codes::RECORDED_PATH_ESCAPES_ROOT,
                format!("the recorded style directory escapes the project root: {styles_path}"),
            )),
            Err(_) => failure(Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::RECORDED_PATH_WALK_ERROR,
                format!(
                    "the recorded style directory cannot be resolved within the project root: {styles_path}"
                ),
            )),
            Ok(target) => match styles_path_violation(self.root, &target) {
                Some(violation) => failure(Finding::new(
                    domain::MANIFEST,
                    severity::ERROR,
                    codes::INVALID_STYLES_PATH,
                    format!(
                        "the recorded style directory must not resolve into the {}: {styles_path}",
                        match violation {
                            StylesPathViolation::StagingDirectory => "staging directory",
                            StylesPathViolation::GovernanceDirectory => "governance directory",
                            StylesPathViolation::ProjectRoot => "project root itself",
                        }
                    ),
                )),
                None => None,
            },
        }
    }

    /// Computes the intended output set: full project-root-relative paths
    /// composed as `<styles_path>/Draftsman/<relative_path>`, normalised
    /// to the canonical recorded form, containment-checked.
    fn compute_intended_set(
        &self,
        styles_path: &str,
        planned: &[PlannedArtefact],
    ) -> Result<Vec<Intended>, Vec<Finding>> {
        let mut findings = Vec::new();
        let mut intended = Vec::new();
        for artefact in planned {
            let full = format!("{styles_path}/Draftsman/{}", artefact.relative_path);
            let canonical = canonical_recorded_form(&full);
            if let Err(error) = self.check_path(&canonical) {
                findings.extend(error);
                continue;
            }
            let target = match resolve_target_path(self.root, &canonical) {
                Ok(target) => target,
                Err(error) => {
                    findings.push(Finding::new(
                        domain::FILESYSTEM,
                        severity::ERROR,
                        codes::RECORDED_PATH_WALK_ERROR,
                        format!(
                            "the intended artefact path cannot be resolved within the project root: {canonical} ({error:?})"
                        ),
                    ));
                    continue;
                }
            };
            // Defensive: an intended path must not resolve into an
            // excluded target (unreachable through the provider contract).
            if is_excluded_target(self.root, &target) {
                findings.push(Finding::new(
                    domain::MANIFEST,
                    severity::ERROR,
                    codes::EXCLUDED_RECORDED_PATH,
                    format!(
                        "the intended artefact path resolves to an excluded target: {canonical}"
                    ),
                ));
                continue;
            }
            intended.push(Intended {
                canonical,
                target,
                content: artefact.content.clone(),
                regen_hash: sha256_hex(&artefact.content),
            });
        }
        if findings.is_empty() {
            Ok(intended)
        } else {
            Err(findings)
        }
    }

    /// The record-level §12.3 checks over supported-kind records:
    /// uniqueness over canonical recorded forms; the containment walk;
    /// canonical-target and staging exclusions; the under-`styles_path`
    /// check for records the run creates or updates (records in the
    /// intended set). Returns each record's resolved target.
    fn record_level_checks(
        &self,
        styles_path: &str,
        intended: &[Intended],
    ) -> Result<HashMap<usize, PathBuf>, Vec<Finding>> {
        if let Some(abort) = self.uniqueness_abort() {
            return Err(abort);
        }
        let mut findings = Vec::new();
        let mut targets = HashMap::new();
        let intended_paths: HashSet<&str> = intended.iter().map(|i| i.canonical.as_str()).collect();
        // The under-check compares resolved targets: a record in the
        // intended set must resolve under the recorded style directory,
        // whatever symlink path it takes to get there (§12.3).
        let styles_target = resolve_target_path(self.root, styles_path).map_err(|error| {
            vec![Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::RECORDED_PATH_WALK_ERROR,
                format!(
                    "the style directory cannot be resolved within the project root: {styles_path} ({error:?})"
                ),
            )]
        })?;
        for (index, record) in self.document.artefacts.iter().enumerate() {
            if record.kind != "vale-rule" {
                continue;
            }
            let canonical = canonical_recorded_form(&record.path);
            match self.check_record_path(&record.path) {
                Err(abort) => return Err(abort),
                Ok(Some(target)) => {
                    if is_excluded_target(self.root, &target) {
                        findings.push(Finding::new(
                            domain::MANIFEST,
                            severity::ERROR,
                            codes::EXCLUDED_RECORDED_PATH,
                            format!(
                                "the recorded artefact path resolves to an excluded target: {canonical}"
                            ),
                        ));
                        continue;
                    }
                    if intended_paths.contains(canonical.as_str())
                        && !target.starts_with(&styles_target)
                    {
                        findings.push(Finding::new(
                            domain::MANIFEST,
                            severity::ERROR,
                            codes::RECORD_NOT_UNDER_STYLES_PATH,
                            format!(
                                "the recorded artefact path to be generated must resolve under the recorded style directory: {canonical}"
                            ),
                        ));
                    }
                    targets.insert(index, target);
                }
                Ok(None) => {}
            }
        }
        if findings.is_empty() {
            Ok(targets)
        } else {
            Err(findings)
        }
    }

    /// Uniqueness over the canonical recorded forms of supported-kind
    /// records (§12.3); unknown kinds are exempt.
    fn uniqueness_abort(&self) -> Option<Vec<Finding>> {
        let forms: Vec<String> = self
            .document
            .artefacts
            .iter()
            .filter(|record| record.kind == "vale-rule")
            .map(|record| canonical_recorded_form(&record.path))
            .collect();
        let groups = duplicate_groups(&forms);
        if groups.is_empty() {
            return None;
        }
        let mut findings = Vec::new();
        for group in groups {
            findings.push(Finding::new(
                domain::MANIFEST,
                severity::ERROR,
                codes::DUPLICATE_RECORDED_PATH,
                format!(
                    "the manifest records duplicate artefact paths: {}",
                    group.join(", ")
                ),
            ));
        }
        Some(findings)
    }

    /// The §12.3 containment walk for one recorded path (seeded from the
    /// raw recorded components), returning the resolved target. An escape
    /// or a walk error is the §12.3 error outcome; exclusions are the
    /// caller's skip-or-abort decision.
    fn check_record_path(&self, recorded: &str) -> Result<Option<PathBuf>, Vec<Finding>> {
        let canonical = canonical_recorded_form(recorded);
        match resolve_within(self.root, recorded) {
            Err(PathCheckError::Escape) => Err(vec![Finding::new(
                domain::MANIFEST,
                severity::ERROR,
                codes::RECORDED_PATH_ESCAPES_ROOT,
                format!("the recorded artefact path escapes the project root: {canonical}"),
            )]),
            Err(_) => Err(vec![Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::RECORDED_PATH_WALK_ERROR,
                format!(
                    "the recorded artefact path cannot be resolved within the project root: {canonical}"
                ),
            )]),
            Ok(_) => resolve_target_path(self.root, recorded)
                .map(Some)
                .map_err(|error| {
                    vec![Finding::new(
                        domain::FILESYSTEM,
                        severity::ERROR,
                        codes::RECORDED_PATH_WALK_ERROR,
                        format!(
                            "the recorded artefact path cannot be resolved within the project root: {canonical} ({error:?})"
                        ),
                    )]
                }),
        }
    }

    /// The containment walk for one path, as an error-collecting check.
    fn check_path(&self, canonical: &str) -> Result<(), Vec<Finding>> {
        match resolve_within(self.root, canonical) {
            Err(PathCheckError::Escape) => Err(vec![Finding::new(
                domain::MANIFEST,
                severity::ERROR,
                codes::RECORDED_PATH_ESCAPES_ROOT,
                format!("the recorded artefact path escapes the project root: {canonical}"),
            )]),
            Err(_) => Err(vec![Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::RECORDED_PATH_WALK_ERROR,
                format!(
                    "the recorded artefact path cannot be resolved within the project root: {canonical}"
                ),
            )]),
            Ok(_) => Ok(()),
        }
    }

    /// Observes the file state at a resolved target (lstat semantics;
    /// content read for hashing). An unreadable regular file is a
    /// filesystem error aborting before any write; no artefact entry is
    /// produced for it.
    fn file_state(&self, target: &Path) -> Result<FileState, Finding> {
        match std::fs::symlink_metadata(target) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(FileState {
                presence: FilePresence::Absent,
                bytes: None,
            }),
            Err(error) => Err(Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::FILESYSTEM_ERROR,
                format!(
                    "the artefact path cannot be inspected: {} ({error})",
                    target.display()
                ),
            )),
            Ok(metadata) if metadata.is_file() => match std::fs::read(target) {
                Ok(bytes) => Ok(FileState {
                    presence: FilePresence::Regular,
                    bytes: Some(bytes),
                }),
                Err(_) => Err(Finding::new(
                    domain::FILESYSTEM,
                    severity::ERROR,
                    codes::ARTEFACT_UNREADABLE,
                    format!(
                        "the artefact file is present but cannot be read for hashing: {}",
                        target.display()
                    ),
                )),
            },
            Ok(_) => Ok(FileState {
                presence: FilePresence::NonRegular,
                bytes: None,
            }),
        }
    }

    /// Classifies every managed artefact (§11.8 step 5): intended-set
    /// records and unrecorded intended paths first, then the remaining
    /// records — obsolete supported kinds, and unknown kinds bypassing
    /// with the cheap vocabulary.
    fn classify_all(
        &self,
        intended: &[Intended],
        record_targets: &HashMap<usize, PathBuf>,
        old_styles_path: Option<&str>,
    ) -> Result<Results, Vec<Finding>> {
        let mut results: Vec<ArtefactResult> = Vec::new();
        let mut consumed: HashSet<usize> = HashSet::new();

        // Record lookup by canonical recorded form (§12.3).
        let mut record_map: HashMap<String, usize> = HashMap::new();
        for (index, record) in self.document.artefacts.iter().enumerate() {
            record_map.insert(canonical_recorded_form(&record.path), index);
        }

        for artefact in intended {
            let result = match record_map.get(&artefact.canonical) {
                Some(&index) => {
                    let record = &self.document.artefacts[index];
                    if record.kind == "vale-rule" {
                        consumed.insert(index);
                        self.in_set_result(index, artefact).map_err(vec1)?
                    } else {
                        // The unknown-kind bypass wins: the intended
                        // artefact is blocked with an `UNOWNED_PATH`
                        // warning naming the occupying record; the record
                        // is preserved verbatim.
                        consumed.insert(index);
                        let mut findings = Vec::new();
                        findings.push(Finding::new(
                            domain::ARTEFACT,
                            severity::WARNING,
                            codes::UNOWNED_PATH,
                            format!(
                                "a file exists at an intended artefact path that the manifest records with the unknown kind `{}`; move or remove it manually and re-run generate: {}",
                                record.kind, artefact.canonical
                            ),
                        ));
                        ArtefactResult {
                            path: artefact.canonical.clone(),
                            entry: Some(ArtefactEntry::new(
                                artefact.canonical.clone(),
                                "blocked",
                                "missing",
                            )),
                            findings,
                            record: RecordDisposition::Verbatim,
                            action: PlannedAction::None,
                        }
                    }
                }
                None => self.unrecorded_result(artefact).map_err(vec1)?,
            };
            results.push(result);
        }

        let mut old_records_all_dropped = true;
        for (index, record) in self.document.artefacts.iter().enumerate() {
            if consumed.contains(&index) {
                continue;
            }
            if record.kind == "vale-rule" {
                let canonical = canonical_recorded_form(&record.path);
                let target = record_targets
                    .get(&index)
                    .expect("record-level checks resolved every supported record");
                let state = self.file_state(target).map_err(vec1)?;
                let (classification, effect) = classify::classify_obsolete(
                    &record.expected_hash,
                    state.presence,
                    state.bytes.as_deref(),
                );
                if old_styles_path.is_some_and(|old| canonical.starts_with(&format!("{old}/")))
                    && !matches!(effect, ManifestEffect::Drop)
                {
                    old_records_all_dropped = false;
                }
                let mut result = obsolete_result(
                    &canonical,
                    target,
                    classification,
                    effect,
                    state.bytes,
                    false,
                );
                if classification.state == classify::State::Modified
                    && let Some(old) = old_styles_path
                {
                    // A retained old-directory record of a changed-path
                    // reconciliation is surfaced informationally (§12.3).
                    result.findings.push(Finding::new(
                        domain::MANIFEST,
                        severity::INFO,
                        codes::RETAINED_OUTSIDE_STYLES_PATH,
                        format!(
                            "the retained artefact lies under the previous style directory `{old}` and is exempt from the under-check; resolve the conflict and re-run, or remove the file manually: {canonical}"
                        ),
                    ));
                }
                results.push(result);
            } else {
                let result = self.unknown_kind_result(record)?;
                results.push(result);
            }
        }

        Ok(Results {
            results,
            old_records_all_dropped,
        })
    }

    /// One supported-kind record in the intended set (§11.8's table).
    fn in_set_result(&self, index: usize, artefact: &Intended) -> Result<ArtefactResult, Finding> {
        let record = &self.document.artefacts[index];
        let state = self.file_state(&artefact.target)?;
        let (classification, effect) = classify::classify_in_set(
            &record.expected_hash,
            &artefact.regen_hash,
            state.presence,
            state.bytes.as_deref(),
        );
        let canonical = artefact.canonical.clone();
        let mut findings = Vec::new();
        let entry = ArtefactEntry::new(
            canonical.clone(),
            classification.action.as_str(),
            classification.state.as_str(),
        );
        match classification.state {
            classify::State::NonRegular => findings.push(Finding::new(
                domain::ARTEFACT,
                severity::WARNING,
                codes::NON_REGULAR_ARTEFACT,
                format!(
                    "the artefact path is not a regular file (a directory or symbolic link): {canonical}"
                ),
            )),
            classify::State::Modified => findings.push(Finding::new(
                domain::ARTEFACT,
                severity::WARNING,
                codes::ARTEFACT_CONFLICT,
                format!(
                    "the generated artefact was modified after generation; it is preserved and left unchanged: {canonical}"
                ),
            )),
            _ => {}
        }
        let record_disposition = match effect {
            ManifestEffect::KeepVerbatim => RecordDisposition::Verbatim,
            ManifestEffect::Drop => RecordDisposition::Dropped,
            ManifestEffect::Update { expected_hash } | ManifestEffect::Write { expected_hash } => {
                RecordDisposition::Fresh {
                    path: record.path.clone(),
                    expected_hash,
                }
            }
        };
        let action = match classification.action {
            classify::Action::Created => PlannedAction::Write {
                target: artefact.target.clone(),
                bytes: artefact.content.clone(),
                prior: None,
            },
            classify::Action::Updated => PlannedAction::Write {
                target: artefact.target.clone(),
                bytes: artefact.content.clone(),
                prior: state.bytes,
            },
            _ => PlannedAction::None,
        };
        Ok(ArtefactResult {
            path: canonical,
            entry: Some(entry),
            findings,
            record: record_disposition,
            action,
        })
    }

    /// One intended-but-unrecorded path (§11.8).
    fn unrecorded_result(&self, artefact: &Intended) -> Result<ArtefactResult, Finding> {
        let state = self.file_state(&artefact.target)?;
        let (classification, effect) = classify::classify_intended_unrecorded(
            &artefact.regen_hash,
            state.presence,
            state.bytes.as_deref(),
        );
        let canonical = artefact.canonical.clone();
        let mut findings = Vec::new();
        let entry = ArtefactEntry::new(
            canonical.clone(),
            classification.action.as_str(),
            classification.state.as_str(),
        );
        if classification.action == classify::Action::Blocked {
            findings.push(Finding::new(
                domain::ARTEFACT,
                severity::WARNING,
                codes::UNOWNED_PATH,
                format!(
                    "a file exists at an intended artefact path that the manifest does not record; move or remove it manually and re-run generate: {canonical}"
                ),
            ));
        }
        let record = match effect {
            // A blocked intended-but-unrecorded path has no record to keep:
            // the artefact is neither written nor adopted, so it
            // contributes no manifest record (§11.8, §13.2). It is reported
            // through its finding and `artefacts[]` entry only.
            ManifestEffect::KeepVerbatim => RecordDisposition::Unrecorded,
            ManifestEffect::Drop => RecordDisposition::Dropped,
            ManifestEffect::Update { expected_hash } | ManifestEffect::Write { expected_hash } => {
                RecordDisposition::Fresh {
                    path: canonical.clone(),
                    expected_hash,
                }
            }
        };
        let action = match classification.action {
            classify::Action::Created => PlannedAction::Write {
                target: artefact.target.clone(),
                bytes: artefact.content.clone(),
                prior: None,
            },
            _ => PlannedAction::None,
        };
        Ok(ArtefactResult {
            path: canonical,
            entry: Some(entry),
            findings,
            record,
            action,
        })
    }

    /// One unknown-kind record: reported with the cheap vocabulary, using
    /// a direct lstat at the root-joined path (the §12.3 exemption's
    /// accepted consequence); preserved verbatim, including unknown
    /// fields. An unreadable or uninspectable path is an error abort.
    fn unknown_kind_result(&self, record: &ArtefactRecord) -> Result<ArtefactResult, Vec<Finding>> {
        let canonical = canonical_recorded_form(&record.path);
        let joined = self.root.join(&record.path);
        let mut findings = Vec::new();
        let state = match std::fs::symlink_metadata(&joined) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileState {
                presence: FilePresence::Absent,
                bytes: None,
            },
            Err(error) => {
                return Err(vec![Finding::new(
                    domain::FILESYSTEM,
                    severity::ERROR,
                    codes::FILESYSTEM_ERROR,
                    format!(
                        "the artefact path cannot be inspected: {} ({error})",
                        joined.display()
                    ),
                )]);
            }
            Ok(metadata) if metadata.is_file() => match std::fs::read(&joined) {
                Ok(bytes) => FileState {
                    presence: FilePresence::Regular,
                    bytes: Some(bytes),
                },
                Err(_) => {
                    return Err(vec![Finding::new(
                        domain::FILESYSTEM,
                        severity::ERROR,
                        codes::ARTEFACT_UNREADABLE,
                        format!(
                            "the artefact file is present but cannot be read for hashing: {}",
                            joined.display()
                        ),
                    )]);
                }
            },
            Ok(_) => {
                findings.push(Finding::new(
                    domain::ARTEFACT,
                    severity::WARNING,
                    codes::NON_REGULAR_ARTEFACT,
                    format!(
                        "the artefact path is not a regular file (a directory or symbolic link): {canonical}"
                    ),
                ));
                FileState {
                    presence: FilePresence::NonRegular,
                    bytes: None,
                }
            }
        };
        let (classification, _) = classify::classify_unknown_kind(
            &record.expected_hash,
            state.presence,
            state.bytes.as_deref(),
        );
        Ok(ArtefactResult {
            path: canonical.clone(),
            entry: Some(ArtefactEntry::new(
                canonical,
                classification.action.as_str(),
                classification.state.as_str(),
            )),
            findings,
            record: RecordDisposition::Verbatim,
            action: PlannedAction::None,
        })
    }

    /// Creates the `Draftsman` style directory under the effective styles
    /// path (§13.2 bullet 1: created even when the provider plans zero
    /// artefacts).
    fn create_style_directory(&self, styles_path: &str) -> Result<(), Finding> {
        let full = format!("{styles_path}/Draftsman");
        let target = resolve_target_path(self.root, &full).map_err(|error| {
            Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::FILESYSTEM_ERROR,
                format!(
                    "the style directory cannot be resolved within the project root: {full} ({error:?})"
                ),
            )
        })?;
        std::fs::create_dir_all(&target).map_err(|error| {
            Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::FILESYSTEM_ERROR,
                format!(
                    "the style directory cannot be created: {} ({error})",
                    target.display()
                ),
            )
        })
    }

    /// Executes the classified actions (§12.5): staging preparation, then
    /// artefact writes → obsolete removals → directory removals → the
    /// manifest write last (the single commit point). Classification is
    /// complete before this runs; adoption and conflict actions perform
    /// no file writes.
    fn execute_phase(
        &self,
        mut results: Vec<ArtefactResult>,
        mut findings: Vec<Finding>,
        notes: Vec<Finding>,
        vale: ValeDisposition,
        report_styles_path: Option<String>,
        remove_directory: Option<&str>,
    ) -> EngineReport {
        // Per-artefact findings in path order; entries sorted by path.
        results.sort_by(|left, right| left.path.cmp(&right.path));
        for result in &results {
            findings.extend(result.findings.iter().cloned());
        }
        findings.extend(notes);

        let mut writes: Vec<&PlannedAction> = Vec::new();
        let mut removals: Vec<&PlannedAction> = Vec::new();
        for result in &results {
            match &result.action {
                PlannedAction::Write { .. } => writes.push(&result.action),
                PlannedAction::Remove { .. } => removals.push(&result.action),
                PlannedAction::None => {}
            }
        }

        // The staging area is prepared only when the run must create or
        // use it (§12.5); unrecognisable pre-existing content in the
        // `core/` subtree is refused before any artefact write.
        let staging_needed = !writes.is_empty();
        let staging_handle = if staging_needed {
            let handle = StagingHandle::new(self.root);
            if let Err(error) = handle.prepare() {
                findings.push(Finding::new(
                    domain::FILESYSTEM,
                    severity::ERROR,
                    error.code,
                    error.message,
                ));
                return aborted(findings, report_styles_path);
            }
            Some(handle)
        } else {
            None
        };

        // The write phase with the rollback journal.
        let mut journal = RollbackJournal::new();
        let mut staged_entries: Vec<PathBuf> = Vec::new();
        let correlation_id = format!("generate-{}", staging::unique_suffix());

        for (index, action) in writes.iter().enumerate() {
            if matches!(self.failure, FailurePoint::BeforeWrite(k) if k == index) {
                return self.fail_after_mutation(
                    injected_failure_finding(&self.failure),
                    findings,
                    &mut journal,
                    &staged_entries,
                    staging_handle.as_ref(),
                    report_styles_path,
                );
            }
            let PlannedAction::Write {
                target,
                bytes,
                prior,
            } = action
            else {
                unreachable!("filtered above");
            };
            if let Some(handle) = &staging_handle {
                // The adoption candidate is staged and the atomic write is
                // sourced from the staged copy, so the sidecar is written
                // and consumed within the run (§12.5).
                let target_relative = target
                    .strip_prefix(self.root)
                    .unwrap_or(target)
                    .to_string_lossy()
                    .into_owned();
                let staged = handle
                    .stage(
                        "generate",
                        "adoption",
                        &target_relative,
                        &correlation_id,
                        bytes,
                    )
                    .and_then(|entry| handle.read_entry(&entry).map(|bytes| (entry, bytes)));
                match staged {
                    Ok((entry, staged_bytes)) => {
                        staged_entries.push(entry);
                        journal.record_write(target, prior.clone());
                        if let Err(error) = atomic_write(target, &staged_bytes) {
                            return self.fail_after_mutation(
                                filesystem_error_finding(target, &error),
                                findings,
                                &mut journal,
                                &staged_entries,
                                staging_handle.as_ref(),
                                report_styles_path,
                            );
                        }
                    }
                    Err(error) => {
                        return self.fail_after_mutation(
                            staging_error_finding(&error),
                            findings,
                            &mut journal,
                            &staged_entries,
                            staging_handle.as_ref(),
                            report_styles_path,
                        );
                    }
                }
            } else {
                // Defensive: no staging handle with pending writes.
                journal.record_write(target, prior.clone());
                if let Err(error) = atomic_write(target, bytes) {
                    return self.fail_after_mutation(
                        filesystem_error_finding(target, &error),
                        findings,
                        &mut journal,
                        &staged_entries,
                        None,
                        report_styles_path,
                    );
                }
            }
            if self.failure.fires_after_write(index) {
                {
                    return self.fail_after_mutation(
                        injected_failure_finding(&self.failure),
                        findings,
                        &mut journal,
                        &staged_entries,
                        staging_handle.as_ref(),
                        report_styles_path,
                    );
                }
            }
        }

        for action in &removals {
            let PlannedAction::Remove { target, prior } = action else {
                unreachable!("filtered above");
            };
            journal.record_removal(target, prior.clone());
            if let Err(error) = remove_file(target) {
                return self.fail_after_mutation(
                    filesystem_error_finding(target, &error),
                    findings,
                    &mut journal,
                    &staged_entries,
                    staging_handle.as_ref(),
                    report_styles_path,
                );
            }
        }

        // Directory removals (§13.2's directory rule): plain `rmdir`, only
        // when the directory is empty under lstat semantics; any remaining
        // entry — user file, symlink, anything — blocks removal silently.
        if let Some(directory) = remove_directory {
            self.remove_draftsman_directory(directory);
        }

        // The manifest write is the single commit point (§12.5).
        if let FailurePoint::BeforeManifest = self.failure {
            return self.fail_after_mutation(
                injected_failure_finding(&self.failure),
                findings,
                &mut journal,
                &staged_entries,
                staging_handle.as_ref(),
                report_styles_path,
            );
        }
        let records = self.record_sources(&results);
        let updated = manifest_write::build_updated_manifest(
            self.manifest,
            self.glossary_hash,
            draftsman_core::manifest::CORE_CONTRACT_VERSION,
            vale.clone(),
            records,
        );
        let manifest_written = match manifest_write::write_if_changed(
            &self.manifest_path,
            self.manifest_bytes,
            &updated,
        ) {
            Ok(written) => written,
            Err(error) => {
                let finding = filesystem_error_finding(&self.manifest_path, &error)
                    .with_location(".draftsman/manifest.json");
                return self.fail_after_mutation(
                    finding,
                    findings,
                    &mut journal,
                    &staged_entries,
                    staging_handle.as_ref(),
                    report_styles_path,
                );
            }
        };
        // Terminal outcome: the writer cleans its own staged entries
        // (§12.5).
        if let Some(handle) = &staging_handle {
            for entry in &staged_entries {
                let _ = handle.clean_entry(entry);
            }
        }
        let artefacts: Vec<ArtefactEntry> = results
            .iter()
            .filter_map(|result| result.entry.clone())
            .collect();
        EngineReport {
            findings,
            artefacts,
            styles_path: report_styles_path,
            manifest_written,
        }
    }

    /// A failure in the write/removal/manifest phase: the original
    /// filesystem error, the best-effort rollback applied in reverse
    /// order, and — honestly — any incomplete-rollback report naming
    /// exactly which files remain in which state. The manifest is never
    /// written on an artefact-phase failure, so a failed run leaves the
    /// manifest consistent with the pre-run state (§12.5).
    fn fail_after_mutation(
        &self,
        finding: Finding,
        mut findings: Vec<Finding>,
        journal: &mut RollbackJournal,
        staged_entries: &[PathBuf],
        staging: Option<&StagingHandle>,
        report_styles_path: Option<String>,
    ) -> EngineReport {
        findings.push(finding);
        let injected = self.failure.rollback_step();
        let failures = journal.rollback(injected);
        if !failures.is_empty() {
            let named = failures
                .iter()
                .map(|failure| format!("{} ({})", failure.path.display(), failure.state))
                .collect::<Vec<_>>()
                .join("; ");
            findings.push(Finding::new(
                domain::FILESYSTEM,
                severity::ERROR,
                codes::ROLLBACK_INCOMPLETE,
                format!("the rollback of the failed generation run is incomplete: {named}"),
            ));
        }
        if let Some(staging) = staging {
            for entry in staged_entries {
                let _ = staging.clean_entry(entry);
            }
        }
        aborted(findings, report_styles_path)
    }

    /// Assembles the surviving records for the manifest write.
    fn record_sources(&self, results: &[ArtefactResult]) -> Vec<RecordSource<'a>> {
        let raw_by_path = self.raw_records_by_path();
        let mut sources = Vec::new();
        let mut classified: HashSet<String> = HashSet::new();
        for result in results {
            classified.insert(result.path.clone());
            match &result.record {
                RecordDisposition::Verbatim => {
                    // Every verbatim-kept result corresponds to a record in
                    // the manifest (a current, retained-conflict, blocked
                    // non-regular or unknown-kind record); the lookup cannot
                    // fail.
                    let raw = raw_by_path
                        .get(&result.path)
                        .expect("a verbatim-kept artefact must correspond to a manifest record");
                    sources.push(RecordSource::Verbatim(raw));
                }
                RecordDisposition::Fresh {
                    path,
                    expected_hash,
                } => sources.push(RecordSource::Fresh {
                    path: path.clone(),
                    expected_hash: expected_hash.clone(),
                    kind: "vale-rule".to_string(),
                }),
                RecordDisposition::Dropped => {}
                // A blocked unrecorded artefact contributes no record
                // (§11.8, §13.2).
                RecordDisposition::Unrecorded => {}
            }
        }
        // Records the classification did not visit (defensive; every
        // completing run classifies every record) are preserved verbatim.
        for record in &self.document.artefacts {
            let canonical = canonical_recorded_form(&record.path);
            if !classified.contains(&canonical) {
                match raw_by_path.get(&canonical) {
                    Some(raw) => sources.push(RecordSource::Verbatim(raw)),
                    None => sources.push(RecordSource::Fresh {
                        path: record.path.clone(),
                        expected_hash: record.expected_hash.clone(),
                        kind: record.kind.clone(),
                    }),
                }
            }
        }
        sources
    }

    /// The raw `artefacts[]` record objects, keyed by canonical recorded
    /// form, so kept records preserve their unknown fields (§12.2).
    fn raw_records_by_path(&self) -> HashMap<String, &'a Value> {
        let mut map = HashMap::new();
        if let Some(records) = self
            .manifest
            .get("artefacts")
            .and_then(|value| value.as_array())
        {
            for value in records {
                if let Some(path) = value.get("path").and_then(|path| path.as_str()) {
                    map.insert(canonical_recorded_form(path), value);
                }
            }
        }
        map
    }

    /// Removes the generated `Draftsman` directory when its owning flow
    /// fully cleared the records and the directory is empty under lstat
    /// semantics; any remaining entry — user file, symlink, anything —
    /// blocks removal silently (§13.2's directory rule: user files always
    /// block).
    fn remove_draftsman_directory(&self, directory: &str) {
        let Ok(target) = resolve_target_path(self.root, directory) else {
            return;
        };
        let Ok(metadata) = std::fs::symlink_metadata(&target) else {
            return;
        };
        if !metadata.is_dir() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(&target) else {
            return;
        };
        if entries.count() > 0 {
            return;
        }
        let _ = std::fs::remove_dir(&target);
    }
}

struct Intended {
    canonical: String,
    target: PathBuf,
    content: Vec<u8>,
    regen_hash: String,
}

fn vec1(finding: Finding) -> Vec<Finding> {
    vec![finding]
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

fn filesystem_error_finding(path: &Path, error: &std::io::Error) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        codes::FILESYSTEM_ERROR,
        format!("the file operation failed: {} ({error})", path.display()),
    )
}

fn staging_error_finding(error: &staging::StagingError) -> Finding {
    Finding::new(
        domain::FILESYSTEM,
        severity::ERROR,
        error.code,
        error.message.clone(),
    )
}

/// Builds the result for an obsolete supported-kind record (§11.8, §12.4).
/// The reported state is the pre-removal classification; an absent record
/// is dropped without any content comparison. `discontinuation` adds the
/// resolve-and-re-run guidance to the conflict message (§13.2).
fn obsolete_result(
    canonical: &str,
    target: &Path,
    classification: classify::Classification,
    effect: ManifestEffect,
    prior: Option<Vec<u8>>,
    discontinuation: bool,
) -> ArtefactResult {
    let mut findings = Vec::new();
    let entry = ArtefactEntry::new(
        canonical.to_string(),
        classification.action.as_str(),
        classification.state.as_str(),
    );
    match classification.state {
        classify::State::Modified => {
            let guidance = if discontinuation {
                " Resolve the conflict (restore or delete the file manually) and re-run the discontinuation, or remove the file manually."
            } else {
                ""
            };
            findings.push(Finding::new(
                domain::ARTEFACT,
                severity::WARNING,
                codes::ARTEFACT_CONFLICT,
                format!(
                    "the generated artefact was modified after generation; it is preserved and left unchanged: {canonical}.{guidance}"
                ),
            ));
        }
        classify::State::NonRegular => {
            findings.push(Finding::new(
                domain::ARTEFACT,
                severity::WARNING,
                codes::NON_REGULAR_ARTEFACT,
                format!(
                    "the artefact path is not a regular file (a directory or symbolic link): {canonical}"
                ),
            ));
        }
        _ => {}
    }
    let record = match effect {
        ManifestEffect::KeepVerbatim => RecordDisposition::Verbatim,
        ManifestEffect::Drop => RecordDisposition::Dropped,
        ManifestEffect::Update { expected_hash } | ManifestEffect::Write { expected_hash } => {
            RecordDisposition::Fresh {
                path: canonical.to_string(),
                expected_hash,
            }
        }
    };
    // A removal is attempted only for a file that is present; an absent
    // record's drop needs no filesystem action (§11.8).
    let action = match (classification.action, prior) {
        (classify::Action::Removed, Some(prior_bytes)) => PlannedAction::Remove {
            target: target.to_path_buf(),
            prior: prior_bytes,
        },
        _ => PlannedAction::None,
    };
    ArtefactResult {
        path: canonical.to_string(),
        entry: Some(entry),
        findings,
        record,
        action,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::rules::ValeRuleProvider;
    use draftsman_core::glossary::validate_glossary;
    use draftsman_core::manifest::{assess, sha256_hex};
    use serde_json::json;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering as StdOrdering};
    use std::time::SystemTime;

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-engine-test-{}-{}-{}",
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

    const GLOSSARY: &str = "## Term\n\n### Definition\n\nText.\n";
    const CONTENT_A: &[u8] = b"generated rule content A\n";
    const CONTENT_B: &[u8] = b"generated rule content B\n";

    /// A deterministic test provider: plans the artefacts it was given,
    /// independent of the glossary (the plan's determinism contract binds
    /// the real provider, not the engine).
    struct FixedProvider(Vec<PlannedArtefact>);

    impl RuleContentProvider for FixedProvider {
        fn plan(&self, _glossary: &GlossaryDocument) -> Vec<PlannedArtefact> {
            self.0.clone()
        }
    }

    fn planned(relative: &str, content: &[u8]) -> PlannedArtefact {
        PlannedArtefact {
            relative_path: relative.to_string(),
            content: content.to_vec(),
        }
    }

    /// A temp-dir project tree with `.draftsman/glossary.md` and a
    /// manifest the test can rewrite.
    struct Tree {
        root: PathBuf,
    }

    impl Tree {
        fn new(label: &str) -> Tree {
            let root = unique_dir(label);
            fs::create_dir_all(root.join(".draftsman")).unwrap();
            fs::write(root.join(".draftsman/glossary.md"), GLOSSARY).unwrap();
            let manifest = json!({
                "schema_version": 1,
                "initialised": {"state": true, "glossary_schema_version": 1},
                "generator_version": 1,
                "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
                "artefacts": [],
            });
            fs::write(root.join(".draftsman/manifest.json"), manifest.to_string()).unwrap();
            Tree { root }
        }

        fn manifest_path(&self) -> PathBuf {
            self.root.join(".draftsman/manifest.json")
        }

        fn manifest_bytes(&self) -> Vec<u8> {
            fs::read(self.manifest_path()).unwrap()
        }

        fn glossary_path(&self) -> PathBuf {
            self.root.join(".draftsman/glossary.md")
        }

        fn manifest_value(&self) -> Value {
            serde_json::from_slice(&fs::read(self.manifest_path()).unwrap()).unwrap()
        }

        /// Overwrites the manifest file with the given value (compact
        /// serialisation, as a hand-crafted fixture would be).
        fn write_manifest(&self, value: &Value) {
            fs::write(self.manifest_path(), value.to_string()).unwrap();
        }

        fn record(path: &str, content: &[u8]) -> Value {
            json!({"path": path, "expected_hash": sha256_hex(content), "kind": "vale-rule"})
        }

        /// The assessed and parsed state the engine consumes.
        fn setup(&self) -> Setup {
            let manifest_bytes = fs::read(self.manifest_path()).unwrap();
            let manifest_value: Value = serde_json::from_slice(&manifest_bytes).unwrap();
            let assessment = assess(&manifest_bytes);
            let document = assessment.document().expect("valid manifest").clone();
            let glossary_bytes = fs::read(self.glossary_path()).unwrap();
            let (glossary, findings) = validate_glossary(&glossary_bytes);
            assert!(findings.is_empty(), "fixture glossary must be valid");
            Setup {
                manifest_value,
                manifest_bytes,
                document,
                glossary: glossary.expect("valid UTF-8"),
                glossary_hash: sha256_hex(&glossary_bytes),
            }
        }
    }

    struct Setup {
        manifest_value: Value,
        manifest_bytes: Vec<u8>,
        document: ValidManifest,
        glossary: GlossaryDocument,
        glossary_hash: String,
    }

    fn drive(
        tree: &Tree,
        setup: &Setup,
        styles: Option<&str>,
        discontinue: bool,
        provider: &dyn RuleContentProvider,
        failure: FailurePoint,
    ) -> EngineReport {
        let params = GenerateParams {
            root: tree.root.clone(),
            vale_styles_path: styles.map(PathBuf::from),
            vale_discontinue: discontinue,
        };
        run(EngineInput {
            params: &params,
            provider,
            manifest: &setup.manifest_value,
            manifest_bytes: &setup.manifest_bytes,
            document: &setup.document,
            glossary: &setup.glossary,
            glossary_hash: &setup.glossary_hash,
            failure,
        })
    }

    fn error_findings(report: &EngineReport) -> Vec<&Finding> {
        report
            .findings
            .iter()
            .filter(|finding| finding.severity() == severity::ERROR)
            .collect()
    }

    fn finding_with_code<'r>(report: &'r EngineReport, code: &str) -> Option<&'r Finding> {
        report
            .findings
            .iter()
            .find(|finding| finding.code() == code)
    }

    fn mtime(path: &Path) -> SystemTime {
        fs::metadata(path).unwrap().modified().unwrap()
    }

    /// Asserts no temporary file survives anywhere in the tree.
    fn assert_no_temp_files(root: &Path) {
        fn walk(dir: &Path, strays: &mut Vec<String>) {
            for entry in fs::read_dir(dir).expect("tree is readable") {
                let entry = entry.unwrap();
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.contains(".tmp-") {
                    strays.push(entry.path().to_string_lossy().into_owned());
                }
                if entry.path().is_dir() {
                    walk(&entry.path(), strays);
                }
            }
        }
        let mut strays = Vec::new();
        walk(root, &mut strays);
        assert!(strays.is_empty(), "leftover temp files: {strays:?}");
    }

    // --- Record-level checks (§12.3) ---

    #[test]
    fn record_level_error_aborts_before_any_mutation() {
        // A duplicate-record violation aborts the run before any write.
        let tree = Tree::new("dup-records");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [
                Tree::record("styles/Draftsman/A.yml", CONTENT_A),
                Tree::record("styles/./Draftsman/A.yml", CONTENT_A),
            ],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        let before = fs::read(tree.manifest_path()).unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert_eq!(error_findings(&report).len(), 1);
        assert_eq!(
            error_findings(&report)[0].code(),
            codes::DUPLICATE_RECORDED_PATH
        );
        assert!(report.artefacts.is_empty());
        assert!(!report.manifest_written);
        assert_eq!(fs::read(tree.manifest_path()).unwrap(), before);
        cleanup(&tree.root);
    }

    #[test]
    fn escape_record_yields_validation_failure_no_writes() {
        // A record whose containment walk escapes the root is a
        // manifest-domain error and the run stops safely.
        let tree = Tree::new("escape-record");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("../outside/x.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        let error = &error_findings(&report)[0];
        assert_eq!(error.domain(), domain::MANIFEST);
        assert_eq!(error.code(), codes::RECORDED_PATH_ESCAPES_ROOT);
        assert!(report.artefacts.is_empty());
        cleanup(&tree.root);
    }

    #[test]
    fn walk_error_yields_operational_failure_no_writes() {
        // A regular file in the middle of a recorded path is a walk error:
        // a filesystem-domain error, not an escape.
        let tree = Tree::new("walk-error-record");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/A.yml/below.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("styles")).unwrap();
        fs::write(tree.root.join("styles/A.yml"), b"file").unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        let error = &error_findings(&report)[0];
        assert_eq!(error.domain(), domain::FILESYSTEM);
        assert_eq!(error.code(), codes::RECORDED_PATH_WALK_ERROR);
        assert!(report.artefacts.is_empty());
        cleanup(&tree.root);
    }

    #[test]
    fn excluded_record_yields_validation_failure_no_writes() {
        let tree = Tree::new("excluded-record");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record(".draftsman/glossary.md", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        let error = &error_findings(&report)[0];
        assert_eq!(error.domain(), domain::MANIFEST);
        assert_eq!(error.code(), codes::EXCLUDED_RECORDED_PATH);
        assert!(report.artefacts.is_empty());
        cleanup(&tree.root);
    }

    #[test]
    fn duplicate_records_yield_validation_failure_no_writes() {
        let tree = Tree::new("duplicates");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [
                Tree::record("styles/Draftsman/A.yml", CONTENT_A),
                Tree::record("styles/Draftsman/../Draftsman/A.yml", CONTENT_A),
            ],
        });
        tree.write_manifest(&manifest);
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert_eq!(
            error_findings(&report)[0].code(),
            codes::DUPLICATE_RECORDED_PATH
        );
        assert!(report.artefacts.is_empty());
        cleanup(&tree.root);
    }

    #[test]
    fn under_check_violation_on_update_record_error() {
        // A record in the intended set whose resolved target escapes the
        // recorded style directory through a symlinked `Draftsman`
        // subdirectory violates the under-check.
        let tree = Tree::new("under-check");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("styles")).unwrap();
        fs::create_dir_all(tree.root.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(
            tree.root.join("elsewhere"),
            tree.root.join("styles/Draftsman"),
        )
        .unwrap();
        fs::write(tree.root.join("elsewhere/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        let report = drive(&tree, &setup, None, false, &provider, FailurePoint::None);
        let error = &error_findings(&report)[0];
        assert_eq!(error.domain(), domain::MANIFEST);
        assert_eq!(error.code(), codes::RECORD_NOT_UNDER_STYLES_PATH);
        assert!(report.artefacts.is_empty());
        // The file is untouched.
        assert_eq!(
            fs::read(tree.root.join("elsewhere/A.yml")).unwrap(),
            CONTENT_A
        );
        cleanup(&tree.root);
    }

    #[test]
    fn retained_old_directory_record_exempt_and_informational() {
        // A changed-path run retains a modified old-directory record
        // without an under-check error and surfaces it informationally.
        let tree = Tree::new("retained-old");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "old"},
            "artefacts": [Tree::record("old/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("old/Draftsman")).unwrap();
        fs::write(tree.root.join("old/Draftsman/A.yml"), b"user edit").unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        let report = drive(
            &tree,
            &setup,
            Some("new"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty(), "{report:?}");
        assert!(finding_with_code(&report, codes::RETAINED_OUTSIDE_STYLES_PATH).is_some());
        assert!(finding_with_code(&report, codes::ARTEFACT_CONFLICT).is_some());
        // The record is kept; the new artefact is written under `new`.
        let updated = tree.manifest_value();
        assert_eq!(updated["vale"]["styles_path"], "new");
        assert_eq!(
            updated["artefacts"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|record| record["path"] == "old/Draftsman/A.yml")
                .count(),
            1
        );
        cleanup(&tree.root);
    }

    // --- Idempotence (§11.8) ---

    #[test]
    fn two_consecutive_runs_identical_bytes_second_rewrites_nothing() {
        let tree = Tree::new("idempotence");
        fs::create_dir_all(tree.root.join("styles")).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        let first = drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(error_findings(&first).is_empty());
        let artefact = tree.root.join("styles/Draftsman/A.yml");
        let content = fs::read(&artefact).unwrap();
        let manifest_bytes = fs::read(tree.manifest_path()).unwrap();
        let artefact_mtime = mtime(&artefact);
        let manifest_mtime = mtime(&tree.manifest_path());

        let setup2 = tree.setup();
        let second = drive(&tree, &setup2, None, false, &provider, FailurePoint::None);
        assert!(error_findings(&second).is_empty());
        assert!(!second.manifest_written, "the second run rewrites nothing");
        assert_eq!(fs::read(&artefact).unwrap(), content);
        assert_eq!(fs::read(tree.manifest_path()).unwrap(), manifest_bytes);
        assert_eq!(mtime(&artefact), artefact_mtime, "mtime untouched");
        assert_eq!(mtime(&tree.manifest_path()), manifest_mtime);
        // The second run reports the artefact as current with no action.
        assert_eq!(second.artefacts.len(), 1);
        assert_eq!(second.artefacts[0].state(), "current");
        cleanup(&tree.root);
    }

    #[test]
    fn identical_inputs_byte_identical_artefacts() {
        let tree = Tree::new("byte-identical");
        fs::create_dir_all(tree.root.join("styles")).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &provider,
            FailurePoint::None,
        );
        let first = fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap();
        // Delete the artefact: the regeneration recreates it byte-identical.
        fs::remove_file(tree.root.join("styles/Draftsman/A.yml")).unwrap();
        let setup2 = tree.setup();
        drive(&tree, &setup2, None, false, &provider, FailurePoint::None);
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            first
        );
        cleanup(&tree.root);
    }

    // --- Modified-artefact protection (§12.3, §16.6) ---

    #[test]
    fn modified_artefact_never_overwritten_or_removed() {
        let tree = Tree::new("modified-protected");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::write(tree.root.join("styles/Draftsman/A.yml"), b"user edit").unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        let report = drive(&tree, &setup, None, false, &provider, FailurePoint::None);
        assert_eq!(report.artefacts[0].state(), "modified");
        assert_eq!(report.artefacts[0].path(), "styles/Draftsman/A.yml");
        assert!(finding_with_code(&report, codes::ARTEFACT_CONFLICT).is_some());
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            b"user edit"
        );
        // The record is left unchanged.
        let updated = tree.manifest_value();
        assert_eq!(
            updated["artefacts"][0]["expected_hash"],
            sha256_hex(CONTENT_A)
        );
        cleanup(&tree.root);
    }

    #[test]
    fn reconcilable_artefact_adopted_manifest_updated_no_write() {
        let tree = Tree::new("reconcilable");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        // The file's content equals the regenerated output.
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_B).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        let report = drive(&tree, &setup, None, false, &provider, FailurePoint::None);
        assert_eq!(report.artefacts[0].state(), "reconcilable");
        assert!(error_findings(&report).is_empty());
        // No write happened: the file bytes are untouched.
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            CONTENT_B
        );
        // The record's expected hash is updated to the file's hash.
        let updated = tree.manifest_value();
        assert_eq!(
            updated["artefacts"][0]["expected_hash"],
            sha256_hex(CONTENT_B)
        );
        assert!(report.manifest_written);
        cleanup(&tree.root);
    }

    #[test]
    fn conflicts_reported_outcome_success() {
        // A run with retained conflicts has no error-severity finding, so
        // the command reports outcome success (§16.1).
        let tree = Tree::new("conflicts-success");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::write(tree.root.join("styles/Draftsman/A.yml"), b"user edit").unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        let report = drive(&tree, &setup, None, false, &provider, FailurePoint::None);
        assert!(error_findings(&report).is_empty());
        assert!(!report.findings.is_empty());
        assert!(report.manifest_written);
        cleanup(&tree.root);
    }

    // --- Obsolete cleanup (§12.4) ---

    #[test]
    fn obsolete_hash_match_removed() {
        let tree = Tree::new("obsolete-match");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/Gone.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::write(tree.root.join("styles/Draftsman/Gone.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert_eq!(report.artefacts[0].state(), "current");
        assert_eq!(report.artefacts[0].path(), "styles/Draftsman/Gone.yml");
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["action"], "removed");
        assert!(!tree.root.join("styles/Draftsman/Gone.yml").exists());
        // The record is dropped; the recorded Vale scope stays recorded
        // (a recorded-but-empty scope regenerates nothing but stays
        // recorded, §13.2).
        let updated = tree.manifest_value();
        assert_eq!(updated["artefacts"], json!([]));
        assert_eq!(updated["vale"]["styles_path"], "styles");
        cleanup(&tree.root);
    }

    #[test]
    fn obsolete_modified_retained_with_conflict() {
        let tree = Tree::new("obsolete-modified");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/Gone.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::write(tree.root.join("styles/Draftsman/Gone.yml"), b"user edit").unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert_eq!(report.artefacts[0].state(), "modified");
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["action"], "retained");
        assert!(finding_with_code(&report, codes::ARTEFACT_CONFLICT).is_some());
        assert!(tree.root.join("styles/Draftsman/Gone.yml").exists());
        let updated = tree.manifest_value();
        assert_eq!(updated["artefacts"].as_array().unwrap().len(), 1);
        cleanup(&tree.root);
    }

    #[test]
    fn obsolete_absent_dropped_and_reported() {
        let tree = Tree::new("obsolete-absent");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/Gone.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert_eq!(report.artefacts[0].state(), "missing");
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["action"], "removed");
        assert!(error_findings(&report).is_empty());
        let updated = tree.manifest_value();
        assert_eq!(updated["artefacts"], json!([]));
        cleanup(&tree.root);
    }

    // --- Changed-path reconciliation (§13.2) ---

    fn changed_path_tree(label: &str, old_content: Option<&[u8]>) -> Tree {
        let tree = Tree::new(label);
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "old"},
            "artefacts": [Tree::record("old/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("old/Draftsman")).unwrap();
        if let Some(content) = old_content {
            fs::write(tree.root.join("old/Draftsman/A.yml"), content).unwrap();
        }
        tree
    }

    #[test]
    fn changed_path_writes_new_dir_and_records_it() {
        let tree = changed_path_tree("changed-new", Some(CONTENT_A));
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        let report = drive(
            &tree,
            &setup,
            Some("new"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert_eq!(
            fs::read(tree.root.join("new/Draftsman/A.yml")).unwrap(),
            CONTENT_B
        );
        assert_eq!(report.styles_path.as_deref(), Some("new"));
        cleanup(&tree.root);
    }

    #[test]
    fn changed_path_old_hash_match_removed_record_dropped() {
        let tree = changed_path_tree("changed-removed", Some(CONTENT_A));
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        drive(
            &tree,
            &setup,
            Some("new"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(!tree.root.join("old/Draftsman/A.yml").exists());
        let updated = tree.manifest_value();
        let paths: Vec<&str> = updated["artefacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths, ["new/Draftsman/A.yml"]);
        cleanup(&tree.root);
    }

    #[test]
    fn changed_path_old_modified_retained_conflict() {
        let tree = changed_path_tree("changed-modified", Some(b"user edit"));
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        let report = drive(
            &tree,
            &setup,
            Some("new"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(finding_with_code(&report, codes::ARTEFACT_CONFLICT).is_some());
        assert!(tree.root.join("old/Draftsman/A.yml").exists());
        let updated = tree.manifest_value();
        let paths: Vec<&str> = updated["artefacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths, ["new/Draftsman/A.yml", "old/Draftsman/A.yml"]);
        cleanup(&tree.root);
    }

    #[test]
    fn changed_path_old_absent_dropped() {
        let tree = changed_path_tree("changed-absent", None);
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        let report = drive(
            &tree,
            &setup,
            Some("new"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        let updated = tree.manifest_value();
        let paths: Vec<&str> = updated["artefacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths, ["new/Draftsman/A.yml"]);
        cleanup(&tree.root);
    }

    #[test]
    fn changed_path_old_draftsman_dir_removed_when_empty() {
        let tree = changed_path_tree("changed-dir-removed", Some(CONTENT_A));
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        drive(
            &tree,
            &setup,
            Some("new"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(
            !tree.root.join("old/Draftsman").exists(),
            "the emptied old style directory is removed"
        );
        assert!(
            tree.root.join("old").exists(),
            "only the `Draftsman` directory is removed"
        );
        cleanup(&tree.root);
    }

    #[test]
    fn changed_path_old_dir_user_file_blocks_removal() {
        let tree = changed_path_tree("changed-dir-blocked", Some(CONTENT_A));
        fs::write(tree.root.join("old/Draftsman/User.yml"), b"user file").unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        drive(
            &tree,
            &setup,
            Some("new"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(
            tree.root.join("old/Draftsman").exists(),
            "a user file blocks the directory removal"
        );
        assert!(tree.root.join("old/Draftsman/User.yml").exists());
        cleanup(&tree.root);
    }

    // --- Discontinuation (§13.2) ---

    #[test]
    fn discontinue_hash_match_removed() {
        let tree = Tree::new("discontinue-match");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            true,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["action"], "removed");
        assert_eq!(value["state"], "current");
        assert!(!tree.root.join("styles/Draftsman/A.yml").exists());
        // The section is omitted and the emptied style directory removed.
        let updated = tree.manifest_value();
        assert!(updated.get("vale").is_none());
        assert_eq!(updated["artefacts"], json!([]));
        assert!(!tree.root.join("styles/Draftsman").exists());
        assert!(report.manifest_written);
        cleanup(&tree.root);
    }

    #[test]
    fn discontinue_modified_retained_section_kept_success_with_conflicts() {
        let tree = Tree::new("discontinue-retained");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        fs::write(tree.root.join("styles/Draftsman/A.yml"), b"user edit").unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            true,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        // Retained conflicts are warnings: the run completes successfully,
        // and the conflict finding is emitted exactly once.
        assert!(error_findings(&report).is_empty());
        assert_eq!(report.findings.len(), 1, "{report:?}");
        assert_eq!(report.findings[0].code(), codes::ARTEFACT_CONFLICT);
        assert_eq!(report.findings[0].severity(), severity::WARNING);
        assert!(tree.root.join("styles/Draftsman/A.yml").exists());
        let updated = tree.manifest_value();
        assert_eq!(updated["vale"]["styles_path"], "styles");
        assert_eq!(updated["artefacts"].as_array().unwrap().len(), 1);
        assert!(report.styles_path.as_deref() == Some("styles"));
        cleanup(&tree.root);
    }

    #[test]
    fn discontinue_absent_record_dropped() {
        let tree = Tree::new("discontinue-absent");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/Gone.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            true,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert_eq!(report.artefacts[0].state(), "missing");
        let updated = tree.manifest_value();
        assert!(updated.get("vale").is_none());
        cleanup(&tree.root);
    }

    #[test]
    fn discontinue_zero_records_vacuous_section_omitted() {
        let tree = Tree::new("discontinue-vacuous");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [],
        });
        tree.write_manifest(&manifest);
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            true,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert!(report.artefacts.is_empty());
        let updated = tree.manifest_value();
        assert!(updated.get("vale").is_none());
        assert!(!tree.root.join("styles/Draftsman").exists());
        cleanup(&tree.root);
    }

    #[test]
    fn discontinue_no_vale_manifest_byte_untouched() {
        let tree = Tree::new("discontinue-noop");
        let before = fs::read(tree.manifest_path()).unwrap();
        let manifest_mtime = mtime(&tree.manifest_path());
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            true,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert_eq!(
            finding_with_code(&report, codes::VALE_DISCONTINUE_NOOP)
                .expect("the no-op note")
                .severity(),
            severity::INFO
        );
        assert!(report.artefacts.is_empty());
        assert!(report.styles_path.is_none());
        assert!(!report.manifest_written);
        assert_eq!(fs::read(tree.manifest_path()).unwrap(), before);
        assert_eq!(mtime(&tree.manifest_path()), manifest_mtime);
        cleanup(&tree.root);
    }

    #[test]
    fn discontinue_removes_empty_draftsman_dir() {
        let tree = Tree::new("discontinue-dir");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [],
        });
        tree.write_manifest(&manifest);
        let setup = tree.setup();
        drive(
            &tree,
            &setup,
            None,
            true,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(!tree.root.join("styles/Draftsman").exists());
        cleanup(&tree.root);
    }

    #[test]
    fn discontinue_skips_violating_record_and_continues() {
        // A record whose containment walk escapes is reported, skipped
        // (kept, untouched), and processing continues with the remaining
        // records (§13.2's skip semantics).
        let tree = Tree::new("discontinue-skip");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [
                Tree::record("../outside/evil.yml", CONTENT_A),
                Tree::record("styles/Draftsman/A.yml", CONTENT_A),
            ],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            true,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        // The escape is an error-severity manifest finding.
        let error = finding_with_code(&report, codes::RECORDED_PATH_ESCAPES_ROOT)
            .expect("the escaping record is reported");
        assert_eq!(error.domain(), domain::MANIFEST);
        assert_eq!(error.severity(), severity::ERROR);
        // The non-violating record's removal was performed and reported.
        assert!(!tree.root.join("styles/Draftsman/A.yml").exists());
        assert_eq!(report.artefacts.len(), 1);
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["path"], "styles/Draftsman/A.yml");
        assert_eq!(value["action"], "removed");
        // The manifest was updated: the removed record is dropped, the
        // skipped record is kept, so the `vale` section stays.
        let updated = tree.manifest_value();
        assert_eq!(updated["vale"]["styles_path"], "styles");
        let paths: Vec<&str> = updated["artefacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths, ["../outside/evil.yml"]);
        cleanup(&tree.root);
    }

    #[test]
    fn discontinue_bypasses_under_check_but_enforces_containment() {
        // A recorded path outside the style directory is still removed
        // when its content matches: only the styles-path resolution and
        // under-checks are bypassed, not the record's own containment.
        let tree = Tree::new("discontinue-elsewhere");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("elsewhere/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("elsewhere")).unwrap();
        fs::write(tree.root.join("elsewhere/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            true,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert!(!tree.root.join("elsewhere/A.yml").exists());
        let updated = tree.manifest_value();
        assert!(updated.get("vale").is_none());
        cleanup(&tree.root);
    }

    #[test]
    fn discontinue_skips_excluded_record_and_continues() {
        // The exclusion variant of the skip semantics: a record whose
        // resolved target hits a canonical-target/staging exclusion is
        // reported, skipped (kept, untouched), and processing continues
        // with the remaining records — the same mechanism as the escape
        // case, a different violation class.
        let tree = Tree::new("discontinue-skip-excluded");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [
                Tree::record(".draftsman/glossary.md", CONTENT_A),
                Tree::record("styles/Draftsman/A.yml", CONTENT_A),
            ],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            true,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        // The exclusion is an error-severity manifest finding naming the
        // record, and it is the run's only finding.
        assert_eq!(report.findings.len(), 1, "{report:?}");
        let error = &report.findings[0];
        assert_eq!(error.domain(), domain::MANIFEST);
        assert_eq!(error.severity(), severity::ERROR);
        assert_eq!(error.code(), codes::EXCLUDED_RECORDED_PATH);
        assert!(error.message().contains(".draftsman/glossary.md"));
        // The non-violating record's removal was performed and reported.
        assert!(!tree.root.join("styles/Draftsman/A.yml").exists());
        assert_eq!(report.artefacts.len(), 1);
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["path"], "styles/Draftsman/A.yml");
        assert_eq!(value["action"], "removed");
        assert_eq!(value["state"], "current");
        // The manifest was updated: the removed record is dropped, the
        // skipped record is kept, so the `vale` section stays.
        let updated = tree.manifest_value();
        assert_eq!(updated["vale"]["styles_path"], "styles");
        let paths: Vec<&str> = updated["artefacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths, [".draftsman/glossary.md"]);
        cleanup(&tree.root);
    }

    #[test]
    fn discontinue_reports_skipped_records_alongside_a_later_abort() {
        // A run with one escape-skipped record and one walk-error record
        // reports both findings in emission order: the skip findings
        // already reported for earlier violating records survive the
        // abort, and nothing is mutated.
        let tree = Tree::new("discontinue-skip-then-abort");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [
                Tree::record("../outside/evil.yml", CONTENT_A),
                Tree::record("styles/A.yml/below.yml", CONTENT_A),
            ],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("styles")).unwrap();
        fs::write(tree.root.join("styles/A.yml"), b"file").unwrap();
        let before = tree.manifest_bytes();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            true,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        // The escape skip is reported, then the walk error aborts the run.
        assert_eq!(report.findings.len(), 2, "{report:?}");
        assert_eq!(report.findings[0].code(), codes::RECORDED_PATH_ESCAPES_ROOT);
        assert_eq!(report.findings[0].severity(), severity::ERROR);
        assert_eq!(report.findings[1].code(), codes::RECORDED_PATH_WALK_ERROR);
        assert_eq!(report.findings[1].domain(), domain::FILESYSTEM);
        // No mutation happened.
        assert!(report.artefacts.is_empty());
        assert!(!report.manifest_written);
        assert_eq!(tree.manifest_bytes(), before);
        cleanup(&tree.root);
    }

    #[test]
    fn out_of_scope_non_regular_unknown_kind_reported_once_in_order() {
        // An out-of-scope run still classifies unknown-kind records with
        // the cheap vocabulary: a non-regular file at one of their paths
        // is reported exactly once, in path order, ahead of the note.
        let tree = Tree::new("out-of-scope-non-regular");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "artefacts": [
                {"path": "a/Match.yml", "expected_hash": sha256_hex(CONTENT_A), "kind": "future-kind", "future_field": 1},
                {"path": "b/Link.yml", "expected_hash": sha256_hex(CONTENT_A), "kind": "future-kind"},
            ],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("a")).unwrap();
        fs::write(tree.root.join("a/Match.yml"), CONTENT_A).unwrap();
        fs::create_dir_all(tree.root.join("b/Link.yml")).unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        // Exactly one NON_REGULAR_ARTEFACT finding, in path order, with
        // the note last (emission order: per-artefact findings, then
        // notes).
        assert_eq!(report.findings.len(), 2, "{report:?}");
        assert_eq!(report.findings[0].code(), codes::NON_REGULAR_ARTEFACT);
        assert_eq!(report.findings[0].severity(), severity::WARNING);
        assert!(report.findings[0].message().contains("b/Link.yml"));
        assert_eq!(report.findings[1].code(), codes::VALE_OUT_OF_SCOPE);
        // The entries are sorted by path with the cheap vocabulary.
        let paths: Vec<&str> = report.artefacts.iter().map(|e| e.path()).collect();
        assert_eq!(paths, ["a/Match.yml", "b/Link.yml"]);
        assert_eq!(report.artefacts[0].state(), "match");
        assert_eq!(report.artefacts[1].state(), "non-regular");
        // The manifest write still happened (the generation record is
        // refreshed) and both records are preserved verbatim.
        assert!(report.manifest_written);
        let updated = tree.manifest_value();
        assert_eq!(updated["artefacts"][0]["future_field"], 1);
        assert_eq!(updated["artefacts"][1]["kind"], "future-kind");
        cleanup(&tree.root);
    }

    // --- Safe writes under failure (§12.5) ---

    fn failing_write_tree(label: &str) -> (Tree, Setup) {
        // Two artefacts: one to update, one to create.
        let tree = Tree::new(label);
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        (tree, setup)
    }

    #[test]
    fn manifest_not_updated_on_artefact_failure() {
        let (tree, setup) = failing_write_tree("failure-manifest");
        let before = fs::read(tree.manifest_path()).unwrap();
        let provider = FixedProvider(vec![
            planned("A.yml", CONTENT_B),
            planned("B.yml", CONTENT_B),
        ]);
        // Fail before the second write (the writes are in path order:
        // A.yml then B.yml).
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &provider,
            FailurePoint::BeforeWrite(1),
        );
        assert!(
            !error_findings(&report).is_empty(),
            "the injected failure is reported"
        );
        assert!(report.artefacts.is_empty());
        assert!(!report.manifest_written);
        assert_eq!(fs::read(tree.manifest_path()).unwrap(), before);
        // The first write was rolled back.
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            CONTENT_A
        );
        assert!(!tree.root.join("styles/Draftsman/B.yml").exists());
        cleanup(&tree.root);
    }

    #[test]
    fn failed_run_leaves_no_temp_files() {
        let (tree, setup) = failing_write_tree("failure-temp");
        let provider = FixedProvider(vec![
            planned("A.yml", CONTENT_B),
            planned("B.yml", CONTENT_B),
        ]);
        drive(
            &tree,
            &setup,
            None,
            false,
            &provider,
            FailurePoint::BeforeWrite(1),
        );
        assert_no_temp_files(&tree.root);
        cleanup(&tree.root);
    }

    #[test]
    fn forced_failure_rolls_back_writes_and_removals() {
        // One stale update and one obsolete removal; the failure after
        // the first write rolls both back.
        let tree = Tree::new("failure-rollback");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [
                Tree::record("styles/Draftsman/A.yml", CONTENT_A),
                Tree::record("styles/Draftsman/Gone.yml", CONTENT_A),
            ],
        });
        tree.write_manifest(&manifest);
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        fs::write(tree.root.join("styles/Draftsman/Gone.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &provider,
            FailurePoint::AfterWrite(0),
        );
        assert!(!report.manifest_written);
        assert!(report.artefacts.is_empty());
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            CONTENT_A
        );
        assert!(tree.root.join("styles/Draftsman/Gone.yml").exists());
        assert_no_temp_files(&tree.root);
        cleanup(&tree.root);
    }

    #[test]
    fn rollback_failure_reported_honestly() {
        let (tree, setup) = failing_write_tree("failure-rollback-honest");
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &provider,
            FailurePoint::RollbackStep(0),
        );
        // The write failed; the rollback step failed too and is named.
        let incomplete = finding_with_code(&report, codes::ROLLBACK_INCOMPLETE)
            .expect("the incomplete rollback is reported");
        assert_eq!(incomplete.severity(), severity::ERROR);
        assert!(
            incomplete.message().contains("styles/Draftsman/A.yml"),
            "the message names the file: {}",
            incomplete.message()
        );
        assert!(
            incomplete
                .message()
                .contains("prior content could not be restored"),
            "{}",
            incomplete.message()
        );
        // The file remains in the written state.
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            CONTENT_B
        );
        cleanup(&tree.root);
    }

    #[test]
    fn before_manifest_failure_leaves_manifest_untouched() {
        let (tree, setup) = failing_write_tree("failure-before-manifest");
        let before = fs::read(tree.manifest_path()).unwrap();
        let provider = FixedProvider(vec![planned("B.yml", CONTENT_B)]);
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &provider,
            FailurePoint::BeforeManifest,
        );
        assert!(!report.manifest_written);
        assert_eq!(fs::read(tree.manifest_path()).unwrap(), before);
        // The created artefact was rolled back.
        assert!(!tree.root.join("styles/Draftsman/B.yml").exists());
        cleanup(&tree.root);
    }

    // --- Staging in the flow (§12.5) ---

    #[test]
    fn adoption_candidate_staged_per_write() {
        // Each written artefact is staged as the adoption candidate with
        // its sidecar, and the atomic write is sourced from the staged
        // copy: after the run's terminal outcome the writer's entries are
        // consumed (cleaned), so the staging subtree is left empty.
        let tree = Tree::new("staging-write");
        fs::create_dir_all(tree.root.join("styles")).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![
            planned("A.yml", CONTENT_A),
            planned("B.yml", CONTENT_B),
        ]);
        let report = drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        let core = tree.root.join(".draftsman-staging/core");
        assert!(
            core.is_dir(),
            "the core staging subtree was created and used"
        );
        assert!(
            fs::read_dir(&core).unwrap().count() == 0,
            "the staged entries were written and consumed within the run"
        );
        cleanup(&tree.root);
    }

    #[test]
    fn write_sourced_from_staged_copy() {
        // The sourcing is structural (stage → read entry → atomic write);
        // the observable contract is that the write's bytes land at the
        // target exactly as staged, and no sidecar or entry survives the
        // run.
        let tree = Tree::new("staging-sourced");
        fs::create_dir_all(tree.root.join("styles")).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            CONTENT_A
        );
        let core = tree.root.join(".draftsman-staging/core");
        assert_eq!(fs::read_dir(&core).unwrap().count(), 0);
        cleanup(&tree.root);
    }

    #[test]
    fn staging_entries_cleaned_on_success() {
        let tree = Tree::new("staging-clean-success");
        fs::create_dir_all(tree.root.join("styles")).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert_eq!(
            fs::read_dir(tree.root.join(".draftsman-staging/core"))
                .unwrap()
                .count(),
            0
        );
        cleanup(&tree.root);
    }

    #[test]
    fn staging_entries_cleaned_after_rollback() {
        let (tree, setup) = failing_write_tree("staging-clean-rollback");
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        drive(
            &tree,
            &setup,
            None,
            false,
            &provider,
            FailurePoint::AfterWrite(0),
        );
        assert_eq!(
            fs::read_dir(tree.root.join(".draftsman-staging/core"))
                .unwrap()
                .count(),
            0
        );
        cleanup(&tree.root);
    }

    #[test]
    fn unrecognisable_staging_content_refuses_before_writes() {
        let tree = Tree::new("staging-refusal");
        fs::create_dir_all(tree.root.join(".draftsman-staging/core")).unwrap();
        // An unrecognisable pre-existing entry in the core subtree.
        fs::write(tree.root.join(".draftsman-staging/core/mystery"), b"??").unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        let report = drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &provider,
            FailurePoint::None,
        );
        let error =
            finding_with_code(&report, codes::UNRECOGNISABLE_STAGING_ENTRY).expect("the refusal");
        assert_eq!(error.severity(), severity::ERROR);
        assert!(report.artefacts.is_empty());
        assert!(
            !tree.root.join("styles/Draftsman/A.yml").exists(),
            "the refusal happens before any artefact write"
        );
        cleanup(&tree.root);
    }

    // --- Out-of-scope, creation and regeneration notes (§13.2) ---

    #[test]
    fn out_of_scope_run_refreshes_record_and_notes() {
        let tree = Tree::new("out-of-scope");
        // The recorded glossary hash is stale: the run refreshes it.
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(b"stale glossary content"),
            "artefacts": [],
        });
        tree.write_manifest(&manifest);
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert!(finding_with_code(&report, codes::VALE_OUT_OF_SCOPE).is_some());
        assert!(report.styles_path.is_none());
        assert!(
            report.manifest_written,
            "the generation record is refreshed"
        );
        let updated = tree.manifest_value();
        assert_eq!(updated["glossary_hash"], sha256_hex(GLOSSARY.as_bytes()));
        assert_eq!(updated["artefacts"], json!([]));
        cleanup(&tree.root);
    }

    #[test]
    fn creation_run_creates_empty_style_dir_with_zero_rules_note() {
        let tree = Tree::new("creation-empty");
        fs::create_dir_all(tree.root.join("styles")).unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert!(finding_with_code(&report, codes::VALE_ZERO_RULES).is_some());
        assert!(
            tree.root.join("styles/Draftsman").is_dir(),
            "the style directory is created even with zero artefacts"
        );
        let updated = tree.manifest_value();
        assert_eq!(updated["vale"]["styles_path"], "styles");
        assert_eq!(updated["artefacts"], json!([]));
        assert_eq!(report.styles_path.as_deref(), Some("styles"));
        cleanup(&tree.root);
    }

    #[test]
    fn regeneration_leaves_dir_when_last_rule_gone() {
        let tree = Tree::new("regeneration-leaves-dir");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(
            tree.root.join("styles/Draftsman").is_dir(),
            "an ordinary regeneration leaves the style directory in place"
        );
        let updated = tree.manifest_value();
        assert_eq!(updated["vale"]["styles_path"], "styles");
        cleanup(&tree.root);
    }

    // --- Unknown kinds and unowned paths (§11.8) ---

    #[test]
    fn unknown_kind_record_preserved_verbatim_including_unknown_fields() {
        let tree = Tree::new("unknown-kind");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "artefacts": [
                {"path": "unknown/A.yml", "expected_hash": sha256_hex(CONTENT_A), "kind": "future-kind", "future_field": 42}
            ],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("unknown")).unwrap();
        fs::write(tree.root.join("unknown/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert_eq!(report.artefacts[0].state(), "match");
        let updated = tree.manifest_value();
        let record = &updated["artefacts"][0];
        assert_eq!(record["kind"], "future-kind");
        assert_eq!(record["future_field"], 42);
        assert_eq!(record["path"], "unknown/A.yml");
        cleanup(&tree.root);
    }

    #[test]
    fn intended_path_occupied_by_unknown_kind_record_blocked() {
        // An intended path occupied by an unknown-kind record is blocked
        // with an `UNOWNED_PATH` warning naming the occupying record.
        let tree = Tree::new("unknown-occupied");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [
                {"path": "styles/Draftsman/A.yml", "expected_hash": sha256_hex(CONTENT_A), "kind": "future-kind"}
            ],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        let report = drive(&tree, &setup, None, false, &provider, FailurePoint::None);
        assert!(error_findings(&report).is_empty());
        assert_eq!(report.artefacts[0].state(), "missing");
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["action"], "blocked");
        let warning = finding_with_code(&report, codes::UNOWNED_PATH).expect("the warning");
        assert_eq!(warning.severity(), severity::WARNING);
        assert!(
            warning.message().contains("future-kind"),
            "the warning names the occupying record: {}",
            warning.message()
        );
        // The file is untouched and the record preserved.
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            CONTENT_A
        );
        let updated = tree.manifest_value();
        assert_eq!(updated["artefacts"][0]["kind"], "future-kind");
        cleanup(&tree.root);
    }

    #[test]
    fn unowned_row_not_reported_not_touched() {
        // A file that is neither recorded nor intended is invisible to
        // generate: no entry, no touch.
        let tree = Tree::new("unowned");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        fs::write(tree.root.join("styles/Draftsman/User.yml"), b"user file").unwrap();
        let setup = tree.setup();
        let report = drive(
            &tree,
            &setup,
            None,
            false,
            &ValeRuleProvider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert!(
            !report
                .artefacts
                .iter()
                .any(|entry| entry.path() == "styles/Draftsman/User.yml")
        );
        assert!(tree.root.join("styles/Draftsman/User.yml").exists());
        cleanup(&tree.root);
    }

    #[test]
    fn intended_unrecorded_occupied_by_foreign_file_blocked() {
        // A regular file at an intended-but-unrecorded path blocks
        // creation unless its content byte-equals the planned output.
        let tree = Tree::new("unowned-occupied");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        fs::write(tree.root.join("styles/Draftsman/A.yml"), b"user content").unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        let report = drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert_eq!(report.artefacts[0].state(), "missing");
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["action"], "blocked");
        assert!(finding_with_code(&report, codes::UNOWNED_PATH).is_some());
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            b"user content"
        );
        cleanup(&tree.root);
    }

    #[test]
    fn blocked_unrecorded_artefact_contributes_no_manifest_record() {
        // A creation run whose planned path is pre-occupied by a foreign
        // user file blocks the artefact (warning, `blocked`/`missing`) and
        // records only what it actually created: no record for the blocked
        // path, and the manifest stays valid (§11.8's recording rule,
        // §13.2's recording clause, §12.2's validity).
        let tree = Tree::new("blocked-no-record");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        fs::write(tree.root.join("styles/Draftsman/A.yml"), b"user content").unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        let report = drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert_eq!(report.artefacts[0].path(), "styles/Draftsman/A.yml");
        assert_eq!(report.artefacts[0].action(), "blocked");
        assert_eq!(report.artefacts[0].state(), "missing");
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            b"user content",
            "the foreign file is never touched"
        );
        let updated = tree.manifest_value();
        assert_eq!(updated["vale"]["styles_path"], "styles");
        assert_eq!(
            updated["artefacts"],
            json!([]),
            "the blocked artefact contributes no record"
        );
        // The manifest record shape stays valid: the hash is a real
        // digest-shaped string everywhere.
        for record in updated["artefacts"].as_array().unwrap() {
            assert_eq!(
                record["expected_hash"].as_str().unwrap().len(),
                64,
                "every written record carries a full hash: {record:?}"
            );
        }
        cleanup(&tree.root);
    }

    #[test]
    fn intended_unrecorded_byte_equal_adopted_engine_level() {
        // Crash debris whose content byte-equals the planned output is
        // adopted losslessly.
        let tree = Tree::new("adoption");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        let report = drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &provider,
            FailurePoint::None,
        );
        assert!(error_findings(&report).is_empty());
        assert_eq!(report.artefacts[0].state(), "reconcilable");
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["action"], "reconciled");
        let updated = tree.manifest_value();
        assert_eq!(
            updated["artefacts"][0]["expected_hash"],
            sha256_hex(CONTENT_A)
        );
        assert!(report.manifest_written);
        cleanup(&tree.root);
    }

    #[test]
    fn missing_artefact_recreated() {
        // A recorded artefact whose file is absent is recreated when
        // ownership is valid.
        let tree = Tree::new("recreate");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        let report = drive(&tree, &setup, None, false, &provider, FailurePoint::None);
        assert_eq!(report.artefacts[0].state(), "missing");
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["action"], "created");
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            CONTENT_A
        );
        assert!(error_findings(&report).is_empty());
        cleanup(&tree.root);
    }

    #[test]
    fn stale_artefact_regenerated() {
        let tree = Tree::new("stale");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_B)]);
        let report = drive(&tree, &setup, None, false, &provider, FailurePoint::None);
        assert_eq!(report.artefacts[0].state(), "stale");
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["action"], "updated");
        assert_eq!(
            fs::read(tree.root.join("styles/Draftsman/A.yml")).unwrap(),
            CONTENT_B
        );
        let updated = tree.manifest_value();
        assert_eq!(
            updated["artefacts"][0]["expected_hash"],
            sha256_hex(CONTENT_B)
        );
        assert!(error_findings(&report).is_empty());
        cleanup(&tree.root);
    }

    #[test]
    fn non_regular_recorded_artefact_blocked() {
        // A directory at a recorded artefact path is reported blocked with
        // the additive state, never recreated or hashed.
        let tree = Tree::new("non-regular");
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::create_dir_all(tree.root.join("styles/Draftsman/A.yml")).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("A.yml", CONTENT_A)]);
        let report = drive(&tree, &setup, None, false, &provider, FailurePoint::None);
        assert!(error_findings(&report).is_empty());
        assert_eq!(report.artefacts[0].state(), "non-regular");
        let value = serde_json::to_value(&report.artefacts[0]).unwrap();
        assert_eq!(value["action"], "blocked");
        assert!(finding_with_code(&report, codes::NON_REGULAR_ARTEFACT).is_some());
        assert!(
            tree.root.join("styles/Draftsman/A.yml").is_dir(),
            "the non-regular file is never replaced"
        );
        cleanup(&tree.root);
    }

    #[test]
    fn artefact_entries_sorted_by_path() {
        let tree = Tree::new("entry-sort");
        fs::create_dir_all(tree.root.join("styles")).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![
            planned("B.yml", CONTENT_B),
            planned("A.yml", CONTENT_A),
        ]);
        let report = drive(
            &tree,
            &setup,
            Some("styles"),
            false,
            &provider,
            FailurePoint::None,
        );
        let paths: Vec<&str> = report.artefacts.iter().map(|e| e.path()).collect();
        assert_eq!(paths, ["styles/Draftsman/A.yml", "styles/Draftsman/B.yml"]);
        cleanup(&tree.root);
    }

    #[test]
    #[cfg(unix)]
    fn unreadable_artefact_aborts_before_any_write() {
        // A regular artefact file that cannot be read for hashing is a
        // filesystem error and the run stops before any write.
        use std::os::unix::fs::PermissionsExt;
        let tree = Tree::new("unreadable");
        fs::create_dir_all(tree.root.join("styles/Draftsman")).unwrap();
        let manifest = json!({
            "schema_version": 1,
            "initialised": {"state": true, "glossary_schema_version": 1},
            "generator_version": 1,
            "glossary_hash": sha256_hex(GLOSSARY.as_bytes()),
            "vale": {"styles_path": "styles"},
            "artefacts": [Tree::record("styles/Draftsman/A.yml", CONTENT_A)],
        });
        tree.write_manifest(&manifest);
        fs::write(tree.root.join("styles/Draftsman/A.yml"), CONTENT_A).unwrap();
        let setup = tree.setup();
        let provider = FixedProvider(vec![planned("B.yml", CONTENT_B)]);
        if is_privileged() {
            return;
        }
        fs::set_permissions(
            tree.root.join("styles/Draftsman/A.yml"),
            fs::Permissions::from_mode(0o000),
        )
        .unwrap();
        let report = drive(&tree, &setup, None, false, &provider, FailurePoint::None);
        fs::set_permissions(
            tree.root.join("styles/Draftsman/A.yml"),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        let error = finding_with_code(&report, codes::ARTEFACT_UNREADABLE)
            .expect("the unreadable artefact is reported");
        assert_eq!(error.severity(), severity::ERROR);
        assert!(report.artefacts.is_empty());
        assert!(!tree.root.join("styles/Draftsman/B.yml").exists());
        cleanup(&tree.root);
    }

    /// The effective user id, without a libc dependency.
    #[cfg(unix)]
    fn is_privileged() -> bool {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|status| {
                status
                    .lines()
                    .find(|line| line.starts_with("Uid:"))
                    .and_then(|line| line.split_whitespace().nth(1).map(str::to_string))
            })
            == Some("0".to_string())
    }
}
