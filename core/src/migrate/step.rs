//! The migration-step seam (architecture §15.3): the declaration of one
//! migration step — the schema versions it bridges, the canonical files it
//! rewrites, and its transform — plus the shipped migration table.
//!
//! v1 ships no schema transition: the table is empty, the shipped binary
//! can never perform a migration, and the general migration mechanics are
//! exercised only through test-side injection at the engine API. A future
//! approved migration adds exactly its own step to the table.

use serde_json::Value;

/// The canonical files a migration may rewrite. The manifest is always
/// rewritten and is therefore not a variant. The declaration order is the
/// write order (§12.1, §6.6's manifest-last discipline): the glossary
/// before the governance file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CanonicalFile {
    Glossary,
    Governance,
}

impl CanonicalFile {
    /// The canonical path, project-root-relative.
    pub fn relative(self) -> &'static str {
        match self {
            CanonicalFile::Glossary => crate::init::refusals::GLOSSARY_RELATIVE,
            CanonicalFile::Governance => crate::init::refusals::GOVERNANCE_RELATIVE,
        }
    }
}

/// The input of one migration step's transform: the assessed manifest
/// value and the current exact bytes of each file in the step's rewrite
/// scope, in [`CanonicalFile`] order.
pub struct MigrationInput<'a> {
    /// The assessed manifest value (shape-valid per its recorded version's
    /// validator, §12.2 rule 3).
    pub manifest: &'a Value,
    /// Current exact bytes of each rewritten canonical file, in
    /// `CanonicalFile` order.
    pub files: &'a [(CanonicalFile, Vec<u8>)],
}

/// The output of one migration step's transform: the candidate manifest
/// value (the engine applies its own invariants afterwards) and the
/// candidate bytes per rewritten canonical file.
pub struct MigrationOutput {
    /// The candidate manifest value. The engine authoritatively sets
    /// `schema_version`, `generator_version` and `glossary_hash` (§12.2
    /// rule 6, §15.3's hash preservation).
    pub manifest: Value,
    /// Candidate bytes per rewritten canonical file; must cover exactly
    /// the step's declared `rewrites` (enforced defensively).
    pub files: Vec<(CanonicalFile, Vec<u8>)>,
}

/// Why a transform could not produce a candidate. The reason is rendered
/// as the `MIGRATION_TRANSFORM_FAILED` message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransformError {
    pub reason: String,
}

impl TransformError {
    pub fn new(reason: impl Into<String>) -> Self {
        TransformError {
            reason: reason.into(),
        }
    }
}

/// The transform of one migration step: a pure function over the assessed
/// manifest value and the in-scope canonical bytes. Function pointers keep
/// a step table const-constructible and dependency-free.
pub type Transform = fn(&MigrationInput) -> Result<MigrationOutput, TransformError>;

/// One migration step (§15.3): the mechanical transformation from one
/// recorded schema version to the next.
#[derive(Debug, Clone, Copy)]
pub struct MigrationStep {
    /// The recorded schema version the step migrates from.
    pub from_version: i64,
    /// The schema version the step migrates to.
    pub to_version: i64,
    /// The canonical files the step rewrites, in write order. The manifest
    /// is always rewritten and is not listed.
    pub rewrites: &'static [CanonicalFile],
    /// The transformation.
    pub transform: Transform,
}

/// The shipped migration table (§15.3: "A specific migration is implemented
/// only when a real version change requires it"). v1 ships no schema
/// transition, so the table is empty and the shipped binary can never
/// perform a migration.
pub static MIGRATIONS: &[MigrationStep] = &[];

/// The table well-formedness defects a dependency bundle can carry. All
/// are core-bug paths: unreachable with a well-formed table, surfaced as
/// `internal`-domain errors so a malformed table never writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableDefect {
    /// Two steps share a `from_version`; the step lookup would be
    /// ambiguous.
    DuplicateFromVersion { from_version: i64 },
    /// A step's `to_version` is not greater than its `from_version`.
    NonAdvancing { from_version: i64, to_version: i64 },
    /// A step's rewrite list is not in canonical write order or carries
    /// duplicates.
    UnorderedRewrites,
}

/// Checks a migration table's well-formedness: unique `from_version`s,
/// `to_version > from_version`, and rewrite lists in canonical order
/// without duplicates. The engine refuses to run against a defective
/// table.
pub fn check_table(steps: &[MigrationStep]) -> Result<(), TableDefect> {
    for (index, step) in steps.iter().enumerate() {
        if steps[..index]
            .iter()
            .any(|earlier| earlier.from_version == step.from_version)
        {
            return Err(TableDefect::DuplicateFromVersion {
                from_version: step.from_version,
            });
        }
        if step.to_version <= step.from_version {
            return Err(TableDefect::NonAdvancing {
                from_version: step.from_version,
                to_version: step.to_version,
            });
        }
        let mut ordered: Vec<CanonicalFile> = step.rewrites.to_vec();
        ordered.sort();
        ordered.dedup();
        if ordered.as_slice() != step.rewrites {
            return Err(TableDefect::UnorderedRewrites);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn identity_transform(input: &MigrationInput) -> Result<MigrationOutput, TransformError> {
        Ok(MigrationOutput {
            manifest: input.manifest.clone(),
            files: input.files.to_vec(),
        })
    }

    #[test]
    fn the_shipped_table_is_empty() {
        // v1 ships no schema transition: the shipped binary can never
        // perform a migration (§15.3).
        assert!(MIGRATIONS.is_empty());
        check_table(MIGRATIONS).expect("the shipped table is well-formed");
    }

    #[test]
    fn a_test_step_constructs_through_the_function_pointer_seam() {
        const REWRITES: &[CanonicalFile] = &[CanonicalFile::Glossary];
        let step = MigrationStep {
            from_version: 0,
            to_version: 1,
            rewrites: REWRITES,
            transform: identity_transform,
        };
        let input = MigrationInput {
            manifest: &json!({"schema_version": 0}),
            files: &[(CanonicalFile::Glossary, b"glossary".to_vec())],
        };
        let output = (step.transform)(&input).expect("the transform runs");
        assert_eq!(output.manifest, json!({"schema_version": 0}));
        assert_eq!(output.files.len(), 1);
    }

    #[test]
    fn canonical_files_order_glossary_before_governance() {
        assert!(CanonicalFile::Glossary < CanonicalFile::Governance);
        assert_eq!(
            CanonicalFile::Glossary.relative(),
            crate::init::refusals::GLOSSARY_RELATIVE
        );
        assert_eq!(
            CanonicalFile::Governance.relative(),
            crate::init::refusals::GOVERNANCE_RELATIVE
        );
    }

    #[test]
    fn a_duplicate_from_version_is_a_table_defect() {
        let step = |from: i64| MigrationStep {
            from_version: from,
            to_version: from + 1,
            rewrites: &[],
            transform: identity_transform,
        };
        let steps = [step(0), step(0)];
        assert_eq!(
            check_table(&steps),
            Err(TableDefect::DuplicateFromVersion { from_version: 0 })
        );
    }

    #[test]
    fn a_non_advancing_step_is_a_table_defect() {
        let steps = [MigrationStep {
            from_version: 1,
            to_version: 1,
            rewrites: &[],
            transform: identity_transform,
        }];
        assert_eq!(
            check_table(&steps),
            Err(TableDefect::NonAdvancing {
                from_version: 1,
                to_version: 1
            })
        );
    }

    #[test]
    fn unordered_or_duplicated_rewrites_are_a_table_defect() {
        let steps = [MigrationStep {
            from_version: 0,
            to_version: 1,
            rewrites: &[CanonicalFile::Governance, CanonicalFile::Glossary],
            transform: identity_transform,
        }];
        assert_eq!(check_table(&steps), Err(TableDefect::UnorderedRewrites));
        let steps = [MigrationStep {
            from_version: 0,
            to_version: 1,
            rewrites: &[CanonicalFile::Glossary, CanonicalFile::Glossary],
            transform: identity_transform,
        }];
        assert_eq!(check_table(&steps), Err(TableDefect::UnorderedRewrites));
    }

    #[test]
    fn a_well_formed_table_passes() {
        let steps = [
            MigrationStep {
                from_version: 0,
                to_version: 1,
                rewrites: &[],
                transform: identity_transform,
            },
            MigrationStep {
                from_version: 1,
                to_version: 2,
                rewrites: &[CanonicalFile::Glossary, CanonicalFile::Governance],
                transform: identity_transform,
            },
        ];
        check_table(&steps).expect("well-formed");
    }
}
