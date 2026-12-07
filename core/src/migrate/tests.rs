//! Engine-level tests of the approved-migration operation: everything the
//! shipped binary cannot reach, exercised through the injected test
//! registry (a stub v0 predecessor validator plus the v1 validator) and an
//! injected test migration step registered test-side only.

use super::step::MigrationOutput;
use super::*;
use crate::exit::ExitCategory;
use crate::manifest::registry::ValidatorRegistry;
use crate::manifest::validity::validate_v1;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering as StdOrdering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn unique_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "draftsman-migrate-engine-test-{}-{}-{}",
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

/// A stub v0 predecessor validator: accepts any object shape. The shipped
/// v1 registry has no migration-gated versions; the mechanism is what the
/// injected registry exercises.
fn stub_v0_accept(_value: &Value) -> Result<(), Vec<crate::manifest::ManifestProblem>> {
    Ok(())
}

/// A stub v2 validator for the chained two-step table.
fn stub_v2_accept(_value: &Value) -> Result<(), Vec<crate::manifest::ManifestProblem>> {
    Ok(())
}

/// The injected test registry: the stub v0 predecessor validator for the
/// migration-gated assessment plus the v1 validator for candidate
/// validation against the destination version's shape rules.
static TEST_REGISTRY: ValidatorRegistry = ValidatorRegistry {
    validators: &[(0, stub_v0_accept), (1, validate_v1)],
};

/// A registry whose only entry is the v1 validator: a `schema_version` 0
/// manifest is unknown-older in it.
static V1_ONLY_REGISTRY: ValidatorRegistry = ValidatorRegistry {
    validators: &[(1, validate_v1)],
};

/// The injected test migration: a v0→v1 step rewriting the glossary. The
/// transform adds the unknown field `legacy` to the manifest (its own
/// provenance duty and a preservation probe) and rewrites the glossary's
/// prose.
const GLOSSARY_REWRITES: &[CanonicalFile] = &[CanonicalFile::Glossary];

fn test_transform(input: &MigrationInput) -> Result<MigrationOutput, TransformError> {
    let mut manifest = input.manifest.clone();
    if let Some(object) = manifest.as_object_mut() {
        object.insert("migrated".to_string(), json!(true));
    }
    let files = input
        .files
        .iter()
        .map(|(file, bytes)| {
            let text = String::from_utf8(bytes.clone())
                .map_err(|_| TransformError::new("the canonical file is not UTF-8"))?;
            Ok((*file, text.replace("Text.", "Migrated.").into_bytes()))
        })
        .collect::<Result<Vec<_>, TransformError>>()?;
    Ok(MigrationOutput { manifest, files })
}

const TEST_STEP: MigrationStep = MigrationStep {
    from_version: 0,
    to_version: 1,
    rewrites: GLOSSARY_REWRITES,
    transform: test_transform,
};

const MANIFEST_ONLY_REWRITES: &[CanonicalFile] = &[];

fn manifest_only_transform(input: &MigrationInput) -> Result<MigrationOutput, TransformError> {
    Ok(MigrationOutput {
        manifest: input.manifest.clone(),
        files: Vec::new(),
    })
}

const MANIFEST_ONLY_STEP: MigrationStep = MigrationStep {
    from_version: 0,
    to_version: 1,
    rewrites: MANIFEST_ONLY_REWRITES,
    transform: manifest_only_transform,
};

fn failing_transform(_input: &MigrationInput) -> Result<MigrationOutput, TransformError> {
    Err(TransformError::new("no migration path for this record"))
}

const FAILING_STEP: MigrationStep = MigrationStep {
    from_version: 0,
    to_version: 1,
    rewrites: GLOSSARY_REWRITES,
    transform: failing_transform,
};

fn invalid_manifest_transform(input: &MigrationInput) -> Result<MigrationOutput, TransformError> {
    let mut manifest = input.manifest.clone();
    // Dropping `initialised` breaks the destination version's shape rules.
    if let Some(object) = manifest.as_object_mut() {
        object.remove("initialised");
    }
    Ok(MigrationOutput {
        manifest,
        files: input.files.to_vec(),
    })
}

const INVALID_MANIFEST_STEP: MigrationStep = MigrationStep {
    from_version: 0,
    to_version: 1,
    rewrites: GLOSSARY_REWRITES,
    transform: invalid_manifest_transform,
};

fn invalid_glossary_transform(input: &MigrationInput) -> Result<MigrationOutput, TransformError> {
    let files = input
        .files
        .iter()
        .map(|(file, bytes)| {
            if *file == CanonicalFile::Glossary {
                return (
                    *file,
                    b"## Term\n\n### Definition\n\nT.\n\n### Aliases\n\n- Term\n".to_vec(),
                );
            }
            (*file, bytes.clone())
        })
        .collect();
    Ok(MigrationOutput {
        manifest: input.manifest.clone(),
        files,
    })
}

const INVALID_GLOSSARY_STEP: MigrationStep = MigrationStep {
    from_version: 0,
    to_version: 1,
    rewrites: GLOSSARY_REWRITES,
    transform: invalid_glossary_transform,
};

/// The v0 manifest fixture: v1-shaped readable fields (including the
/// glossary hash the engine preserves) plus an unknown field.
fn v0_manifest_value() -> Value {
    json!({
        "schema_version": 0,
        "initialised": {"state": true, "glossary_schema_version": 1},
        "generator_version": 1,
        "glossary_hash": crate::manifest::sha256_hex(GLOSSARY),
        "artefacts": [],
        "legacy": "v0 record",
    })
}

fn v0_manifest_bytes() -> Vec<u8> {
    let mut json = serde_json::to_string_pretty(&v0_manifest_value()).unwrap();
    json.push('\n');
    json.into_bytes()
}

/// Writes a full project fixture: the three canonical files, the manifest
/// recording `schema_version` 0.
fn write_project(root: &Path, manifest_bytes: &[u8]) {
    fs::create_dir_all(root.join(".draftsman")).unwrap();
    fs::write(root.join(GLOSSARY_RELATIVE), GLOSSARY).unwrap();
    fs::write(root.join(GOVERNANCE_RELATIVE), GOVERNANCE).unwrap();
    fs::write(root.join(MANIFEST_RELATIVE), manifest_bytes).unwrap();
}

fn params(root: &Path, inputs: &[&str]) -> MigrateParams {
    MigrateParams {
        root: root.to_path_buf(),
        inputs: inputs.iter().map(PathBuf::from).collect(),
    }
}

fn deps<'a>(steps: &'a [MigrationStep], failure: FailurePoint) -> MigrateDeps<'a> {
    MigrateDeps {
        registry: TEST_REGISTRY,
        steps,
        failure,
    }
}

fn deps_with_registry<'a>(
    registry: ValidatorRegistry,
    steps: &'a [MigrationStep],
) -> MigrateDeps<'a> {
    MigrateDeps {
        registry,
        steps,
        failure: FailurePoint::None,
    }
}

/// A byte snapshot of the project tree (relative path, bytes), for
/// nothing-written and untouched-file assertions.
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, out);
            } else if let Ok(bytes) = fs::read(&path) {
                out.push((path.strip_prefix(base).unwrap().to_path_buf(), bytes));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

// --- The input contract -------------------------------------------------

#[test]
fn relative_and_absolute_canonical_inputs_both_resolve() {
    let relative_fixture = unique_dir("inputs-relative");
    write_project(&relative_fixture, &v0_manifest_bytes());
    let relative = run(
        &params(&relative_fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(relative.exit, ExitCategory::Success, "{relative:?}");

    let absolute_fixture = unique_dir("inputs-absolute");
    write_project(&absolute_fixture, &v0_manifest_bytes());
    let absolute = run(
        &params(
            &absolute_fixture,
            &[
                &format!("{}/{MANIFEST_RELATIVE}", absolute_fixture.display()),
                &format!("{}/{GLOSSARY_RELATIVE}", absolute_fixture.display()),
            ],
        ),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(absolute.exit, ExitCategory::Success, "{absolute:?}");
    cleanup(&relative_fixture);
    cleanup(&absolute_fixture);
}

#[test]
fn non_canonical_inputs_are_rejected() {
    let fixture = unique_dir("inputs-noncanonical");
    write_project(&fixture, &v0_manifest_bytes());
    for input in ["README.md", "../escape", ".", "draftsman/glossary.md"] {
        let outcome = run(
            &params(&fixture, &[input]),
            &deps(&[TEST_STEP], FailurePoint::None),
        );
        assert_eq!(outcome.exit, ExitCategory::InvocationFailure, "{input}");
        assert_eq!(outcome.findings[0].domain(), "invocation");
        assert_eq!(
            outcome.findings[0].code(),
            codes::MIGRATION_INPUT_NOT_CANONICAL
        );
        assert_eq!(outcome.findings[0].severity(), "error");
    }
    cleanup(&fixture);
}

#[test]
fn duplicate_inputs_are_rejected() {
    let fixture = unique_dir("inputs-duplicate");
    write_project(&fixture, &v0_manifest_bytes());
    let outcome = run(
        &params(
            &fixture,
            &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE, GLOSSARY_RELATIVE],
        ),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::InvocationFailure);
    let finding = &outcome.findings[0];
    assert_eq!(finding.domain(), "invocation");
    assert_eq!(finding.code(), codes::MIGRATION_INPUT_NOT_CANONICAL);
    assert!(
        finding.message().contains("exactly once"),
        "{}",
        finding.message()
    );
    cleanup(&fixture);
}

#[test]
fn an_input_set_outside_the_operation_scope_is_refused() {
    // The named set must be exactly {manifest} ∪ step.rewrites: neither a
    // subset nor a superset is accepted.
    let fixture = unique_dir("inputs-scope");
    write_project(&fixture, &v0_manifest_bytes());
    for inputs in [
        vec![MANIFEST_RELATIVE],
        vec![MANIFEST_RELATIVE, GLOSSARY_RELATIVE, GOVERNANCE_RELATIVE],
        vec![GLOSSARY_RELATIVE],
    ] {
        let outcome = run(
            &params(&fixture, &inputs),
            &deps(&[TEST_STEP], FailurePoint::None),
        );
        assert_eq!(outcome.exit, ExitCategory::InvocationFailure, "{inputs:?}");
        let finding = &outcome.findings[0];
        assert_eq!(finding.domain(), "invocation");
        assert_eq!(finding.code(), codes::MIGRATION_INPUT_SCOPE);
        assert!(
            finding.message().contains(MANIFEST_RELATIVE)
                && finding.message().contains(GLOSSARY_RELATIVE),
            "{}",
            finding.message()
        );
    }
    cleanup(&fixture);
}

// --- The refusal matrix --------------------------------------------------

#[test]
fn a_valid_manifest_refuses_migration_not_needed_regardless_of_the_generator_gate() {
    // The migration exemption (§11.5 edge 3): a generator-gated manifest
    // is still already at the supported version, and no
    // GENERATOR_VERSION_MISMATCH finding is emitted.
    let fixture = unique_dir("refusal-valid");
    let mut value = v0_manifest_value();
    value["schema_version"] = json!(1);
    value["generator_version"] = json!(CORE_CONTRACT_VERSION + 1);
    write_project(&fixture, value.to_string().as_bytes());
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::InvocationFailure);
    let finding = &outcome.findings[0];
    assert_eq!(finding.domain(), "manifest");
    assert_eq!(finding.severity(), "error");
    assert_eq!(finding.code(), codes::MIGRATION_NOT_NEEDED);
    assert!(finding.message().contains("no migration is needed"));
    assert!(
        !outcome
            .findings
            .iter()
            .any(|finding| finding.code() == codes::GENERATOR_VERSION_MISMATCH)
    );
    cleanup(&fixture);
}

#[test]
fn a_newer_schema_manifest_refuses_per_the_matrix() {
    let fixture = unique_dir("refusal-newer");
    let mut value = v0_manifest_value();
    value["schema_version"] = json!(2);
    write_project(&fixture, value.to_string().as_bytes());
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::InvocationFailure);
    let finding = &outcome.findings[0];
    assert_eq!(finding.domain(), "manifest");
    assert_eq!(finding.code(), codes::SCHEMA_VERSION_NEWER);
    assert!(finding.message().contains("2") && finding.message().contains("1"));
    cleanup(&fixture);
}

#[test]
fn a_gated_manifest_without_a_registered_step_refuses_unknown_schema_version() {
    // The unified below-predecessor refusal: a migration-gated manifest
    // whose recorded version has no registered step has no migration path.
    let fixture = unique_dir("refusal-gated-no-step");
    write_project(&fixture, &v0_manifest_bytes());
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE]),
        &deps(&[], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::InvocationFailure);
    let finding = &outcome.findings[0];
    assert_eq!(finding.domain(), "manifest");
    assert_eq!(finding.code(), codes::UNKNOWN_SCHEMA_VERSION);
    assert!(finding.message().contains("0"), "{}", finding.message());
    assert!(
        finding.message().contains("recovery"),
        "{}",
        finding.message()
    );
    // The unknown-older state refuses identically.
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE]),
        &deps_with_registry(V1_ONLY_REGISTRY, &[TEST_STEP]),
    );
    assert_eq!(outcome.exit, ExitCategory::InvocationFailure);
    assert_eq!(outcome.findings[0].code(), codes::UNKNOWN_SCHEMA_VERSION);
    cleanup(&fixture);
}

#[test]
fn filesystem_conditions_of_the_ladder_exit_operational_failure() {
    let fixture = unique_dir("refusal-filesystem");
    write_project(&fixture, &v0_manifest_bytes());
    fs::remove_file(fixture.join(GLOSSARY_RELATIVE)).unwrap();
    fs::create_dir(fixture.join(GLOSSARY_RELATIVE)).unwrap();
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::OperationalFailure);
    let finding = &outcome.findings[0];
    assert_eq!(finding.domain(), "filesystem");
    assert_eq!(finding.code(), codes::NON_REGULAR_CANONICAL_PATH);
    assert!(finding.message().contains(GLOSSARY_RELATIVE));
    cleanup(&fixture);
}

#[test]
fn a_missing_named_input_refuses_before_the_assessment() {
    // The pinned missing-input refusal precedes the refusal matrix: even a
    // manifest that would be refused as up to date is not reached.
    let fixture = unique_dir("refusal-missing");
    let mut value = v0_manifest_value();
    value["schema_version"] = json!(1);
    write_project(&fixture, value.to_string().as_bytes());
    fs::remove_file(fixture.join(GOVERNANCE_RELATIVE)).unwrap();
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GOVERNANCE_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::InvocationFailure);
    let finding = &outcome.findings[0];
    assert_eq!(finding.domain(), "manifest");
    assert_eq!(finding.code(), codes::MIGRATION_INPUT_MISSING);
    assert!(finding.message().contains(GOVERNANCE_RELATIVE));
    cleanup(&fixture);
}

// --- Transform, invariants and candidate validation ----------------------

#[test]
fn transform_failure_exits_validation_failure_and_writes_nothing() {
    let fixture = unique_dir("transform-failure");
    write_project(&fixture, &v0_manifest_bytes());
    let before = snapshot(&fixture);
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[FAILING_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::ValidationFailure);
    let finding = &outcome.findings[0];
    assert_eq!(finding.domain(), "manifest");
    assert_eq!(finding.code(), codes::MIGRATION_TRANSFORM_FAILED);
    assert!(finding.message().contains("no migration path"));
    assert_eq!(snapshot(&fixture), before, "nothing was written");
    cleanup(&fixture);
}

#[test]
fn a_candidate_failing_the_destination_validator_writes_nothing() {
    let fixture = unique_dir("candidate-invalid");
    write_project(&fixture, &v0_manifest_bytes());
    let before = snapshot(&fixture);
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[INVALID_MANIFEST_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::ValidationFailure);
    let finding = &outcome.findings[0];
    assert_eq!(finding.domain(), "manifest");
    assert_eq!(finding.code(), crate::glossary::codes::INVALID_MANIFEST);
    assert!(
        finding.message().contains("initialised"),
        "{}",
        finding.message()
    );
    assert_eq!(snapshot(&fixture), before, "nothing was written");
    cleanup(&fixture);
}

#[test]
fn an_invalid_transformed_glossary_writes_nothing_and_carries_the_findings() {
    let fixture = unique_dir("candidate-glossary");
    write_project(&fixture, &v0_manifest_bytes());
    let before = snapshot(&fixture);
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[INVALID_GLOSSARY_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::ValidationFailure);
    assert!(
        outcome
            .findings
            .iter()
            .any(|finding| finding.domain() == "glossary"
                && finding.severity() == "error"
                && finding.code() == crate::glossary::codes::ALIAS_COLLIDES_CANONICAL
                && finding.location() == Some(".draftsman/glossary.md:9")),
        "{outcome:?}"
    );
    assert_eq!(snapshot(&fixture), before, "nothing was written");
    cleanup(&fixture);
}

#[test]
fn glossary_warnings_and_infos_do_not_block_and_are_carried() {
    // A candidate glossary with only a non-blocking finding (the
    // declared-empty glossary) migrates successfully and the finding is
    // carried into the report.
    fn empty_glossary_transform(input: &MigrationInput) -> Result<MigrationOutput, TransformError> {
        let files = input
            .files
            .iter()
            .map(|(file, bytes)| {
                if *file == CanonicalFile::Glossary {
                    return (*file, Vec::new());
                }
                (*file, bytes.clone())
            })
            .collect();
        Ok(MigrationOutput {
            manifest: input.manifest.clone(),
            files,
        })
    }
    const EMPTY_GLOSSARY_STEP: MigrationStep = MigrationStep {
        from_version: 0,
        to_version: 1,
        rewrites: GLOSSARY_REWRITES,
        transform: empty_glossary_transform,
    };
    let fixture = unique_dir("glossary-info");
    write_project(&fixture, &v0_manifest_bytes());
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[EMPTY_GLOSSARY_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
    let info = outcome
        .findings
        .iter()
        .find(|finding| finding.code() == crate::glossary::codes::EMPTY_GLOSSARY)
        .expect("the informational finding is carried");
    assert_eq!(info.domain(), "glossary");
    assert_eq!(info.severity(), "info");
    assert_eq!(info.location(), Some(".draftsman/glossary.md:1"));
    cleanup(&fixture);
}

#[test]
fn the_migrated_manifest_carries_the_engine_invariants() {
    let fixture = unique_dir("invariants");
    write_project(&fixture, &v0_manifest_bytes());
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
    let migrated: Value =
        serde_json::from_slice(&fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap()).unwrap();
    // The engine sets the three invariants; the transform's own fields and
    // the unknown pre-migration fields survive.
    assert_eq!(migrated["schema_version"], 1);
    assert_eq!(migrated["generator_version"], CORE_CONTRACT_VERSION);
    assert_eq!(
        migrated["glossary_hash"],
        crate::manifest::sha256_hex(GLOSSARY)
    );
    assert_eq!(migrated["legacy"], "v0 record");
    assert_eq!(migrated["migrated"], true);
    assert_eq!(migrated["initialised"]["state"], true);
    assert_eq!(migrated["artefacts"], json!([]));
    cleanup(&fixture);
}

#[test]
fn a_manifest_only_migration_leaves_the_glossary_untouched() {
    let fixture = unique_dir("manifest-only");
    write_project(&fixture, &v0_manifest_bytes());
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE]),
        &deps(&[MANIFEST_ONLY_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
    assert_eq!(
        fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(),
        GLOSSARY,
        "a manifest-only migration leaves the glossary byte-untouched"
    );
    let applied = outcome
        .findings
        .iter()
        .find(|finding| finding.code() == codes::MIGRATION_APPLIED)
        .expect("the applied step is named");
    assert!(applied.message().contains(MANIFEST_RELATIVE));
    assert!(!applied.message().contains(GLOSSARY_RELATIVE));
    cleanup(&fixture);
}

#[test]
fn one_invocation_performs_one_migration_step() {
    // Chaining is by repeated approved runs: each invocation applies
    // exactly the looked-up step, never the whole chain.
    const FIRST_REWRITES: &[CanonicalFile] = &[CanonicalFile::Glossary];
    fn chained_transform(input: &MigrationInput) -> Result<MigrationOutput, TransformError> {
        let mut manifest = input.manifest.clone();
        if let Some(object) = manifest.as_object_mut() {
            let recorded = object
                .get("schema_version")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            object.insert("chain".to_string(), json!(recorded + 1));
        }
        Ok(MigrationOutput {
            manifest,
            files: input.files.to_vec(),
        })
    }
    let steps = [
        MigrationStep {
            from_version: 0,
            to_version: 1,
            rewrites: FIRST_REWRITES,
            transform: chained_transform,
        },
        MigrationStep {
            from_version: 1,
            to_version: 2,
            rewrites: FIRST_REWRITES,
            transform: chained_transform,
        },
    ];
    let registry = ValidatorRegistry {
        validators: &[(0, stub_v0_accept), (1, validate_v1), (2, stub_v2_accept)],
    };
    let fixture = unique_dir("chained");
    write_project(&fixture, &v0_manifest_bytes());

    let first = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps_with_registry(registry, &steps),
    );
    assert_eq!(first.exit, ExitCategory::Success, "{first:?}");
    let migrated: Value =
        serde_json::from_slice(&fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap()).unwrap();
    assert_eq!(migrated["schema_version"], 1);
    assert_eq!(migrated["chain"], 1);

    // The second invocation performs no further step: the manifest is now
    // at the supported version, which no migration leaves.
    let second = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps_with_registry(registry, &steps),
    );
    assert_eq!(second.exit, ExitCategory::InvocationFailure, "{second:?}");
    assert_eq!(second.findings[0].code(), codes::MIGRATION_NOT_NEEDED);
    let migrated: Value =
        serde_json::from_slice(&fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap()).unwrap();
    assert_eq!(migrated["schema_version"], 1);
    assert_eq!(migrated["chain"], 1);
    cleanup(&fixture);
}

// --- The write phase through the engine API ------------------------------

#[test]
fn the_injected_migration_rewrites_files_and_cleans_staging() {
    let fixture = unique_dir("success");
    write_project(&fixture, &v0_manifest_bytes());
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
    assert_eq!(
        fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(),
        b"## Term\n\n### Definition\n\nMigrated.\n".as_slice(),
    );
    let applied = outcome
        .findings
        .iter()
        .find(|finding| finding.code() == codes::MIGRATION_APPLIED)
        .expect("the applied step is named");
    assert_eq!(applied.domain(), "manifest");
    assert_eq!(applied.severity(), "info");
    assert!(
        applied.message().contains("0")
            && applied.message().contains("1")
            && applied.message().contains(GLOSSARY_RELATIVE)
            && applied.message().contains(MANIFEST_RELATIVE),
        "{}",
        applied.message()
    );
    // Staging is cleaned after a successful run; the directory itself
    // stays (the writer cleans only its own entries).
    let core = fixture.join(".draftsman-staging/core");
    assert_eq!(fs::read_dir(&core).unwrap().count(), 0, "{core:?}");
    cleanup(&fixture);
}

#[test]
fn an_injected_failure_rolls_back_from_the_staged_restore_entries() {
    let fixture = unique_dir("rollback");
    write_project(&fixture, &v0_manifest_bytes());
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::AfterGlossaryWrite),
    );
    assert_eq!(
        outcome.exit,
        ExitCategory::OperationalFailure,
        "{outcome:?}"
    );
    // The rewritten glossary is restored byte-exact from its staged
    // migration-restore entry; the manifest was never written.
    assert_eq!(fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(), GLOSSARY);
    assert_eq!(
        fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap(),
        v0_manifest_bytes()
    );
    // The original error finding is reported and the staging is cleaned.
    assert!(
        outcome
            .findings
            .iter()
            .any(|finding| finding.code() == codes::FILESYSTEM_ERROR)
    );
    assert!(
        !outcome
            .findings
            .iter()
            .any(|finding| finding.code() == codes::ROLLBACK_INCOMPLETE)
    );
    let core = fixture.join(".draftsman-staging/core");
    assert_eq!(fs::read_dir(&core).unwrap().count(), 0);
    cleanup(&fixture);
}

#[test]
fn a_malformed_step_table_is_a_core_bug_refusal() {
    let fixture = unique_dir("table-defect");
    write_project(&fixture, &v0_manifest_bytes());
    let steps = [TEST_STEP, TEST_STEP];
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE]),
        &deps(&steps, FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::OperationalFailure);
    let finding = &outcome.findings[0];
    assert_eq!(finding.domain(), "internal");
    assert_eq!(finding.code(), codes::MIGRATION_TABLE_MALFORMED);
    cleanup(&fixture);
}

#[test]
fn a_manifest_write_injection_leaves_the_pre_migration_state() {
    let fixture = unique_dir("rollback-manifest");
    write_project(&fixture, &v0_manifest_bytes());
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::BeforeManifestWrite),
    );
    assert_eq!(
        outcome.exit,
        ExitCategory::OperationalFailure,
        "{outcome:?}"
    );
    assert_eq!(fs::read(fixture.join(GLOSSARY_RELATIVE)).unwrap(), GLOSSARY);
    assert_eq!(
        fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap(),
        v0_manifest_bytes()
    );
    cleanup(&fixture);
}

#[test]
fn a_staging_refusal_blocks_the_migration_before_any_write() {
    let fixture = unique_dir("staging-refusal");
    write_project(&fixture, &v0_manifest_bytes());
    let core = fixture.join(".draftsman-staging/core");
    fs::create_dir_all(&core).unwrap();
    fs::write(core.join("mystery"), b"no sidecar").unwrap();
    let before = snapshot(&fixture);
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(
        outcome.exit,
        ExitCategory::OperationalFailure,
        "{outcome:?}"
    );
    let finding = &outcome.findings[0];
    assert_eq!(finding.domain(), "filesystem");
    assert_eq!(finding.code(), codes::UNRECOGNISABLE_STAGING_ENTRY);
    assert_eq!(snapshot(&fixture), before, "nothing was written");
    cleanup(&fixture);
}

#[test]
fn a_post_commit_cleanup_failure_reports_success_with_a_warning() {
    // Both post-commit injections behave the same way: past the commit
    // point the project is migrated and the report is a success whose
    // uncleaned staging entries are named as a warning.
    for failure in [
        FailurePoint::DuringStagingCleanup,
        FailurePoint::AfterManifestWrite,
    ] {
        let fixture = unique_dir("post-commit-case");
        write_project(&fixture, &v0_manifest_bytes());
        let outcome = run(
            &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
            &deps(&[TEST_STEP], failure),
        );
        assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
        let warning = outcome
            .findings
            .iter()
            .find(|finding| finding.code() == codes::STAGING_CLEANUP_INCOMPLETE)
            .expect("the leftover entries are named");
        assert_eq!(warning.severity(), "warning");
        assert!(
            warning.message().contains("the project is migrated"),
            "{}",
            warning.message()
        );
        let migrated: Value =
            serde_json::from_slice(&fs::read(fixture.join(MANIFEST_RELATIVE)).unwrap()).unwrap();
        assert_eq!(migrated["schema_version"], 1);
        cleanup(&fixture);
    }
}

#[test]
fn migrate_writes_exactly_its_operation_scope() {
    // §12.1's named exception: the migration rewrites exactly the
    // in-scope canonical files and the manifest — nothing else in the
    // project tree changes.
    let fixture = unique_dir("scope-confinement");
    write_project(&fixture, &v0_manifest_bytes());
    let before = snapshot(&fixture);
    let outcome = run(
        &params(&fixture, &[MANIFEST_RELATIVE, GLOSSARY_RELATIVE]),
        &deps(&[TEST_STEP], FailurePoint::None),
    );
    assert_eq!(outcome.exit, ExitCategory::Success, "{outcome:?}");
    let after = snapshot(&fixture);
    let changed: Vec<PathBuf> = after
        .iter()
        .zip(before.iter())
        .filter(|((_, new), (_, old))| new != old)
        .map(|((path, _), _)| path.clone())
        .collect();
    assert_eq!(
        changed,
        vec![
            PathBuf::from(GLOSSARY_RELATIVE),
            PathBuf::from(MANIFEST_RELATIVE)
        ],
        "only the in-scope files changed"
    );
    cleanup(&fixture);
}
