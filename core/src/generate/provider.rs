//! The rule-content provider seam (§11.8 step 4, §13.4): the split point
//! where glossary knowledge becomes file content. This work item owns
//! everything on the state-machine side; the rule generator owns the
//! content side and implements this trait.
//!
//! Contract pinned here, consumed by the rule generator:
//!
//! - **Determinism:** identical glossary documents yield identical
//!   `PlannedArtefact` lists (same order, same bytes). This is what makes
//!   regeneration byte-identical and idempotent (§11.8).
//! - **Path ownership:** the fixed rule-file names and the
//!   emittable-entry-existence logic ("a kind's file is created only when
//!   at least one emittable entry exists", §13.4) are entirely the
//!   provider's. The engine never knows the names.
//! - **Serialisation normativity:** the §11.8 canonical-serialisation rule
//!   for generated content (NFC-sorted rule entries with the normative
//!   tie-breakers, fixed number formatting, UTF-8, LF) binds the provider's
//!   bytes. The engine verifies only the properties it depends on
//!   (determinism, path safety) and passes the bytes through untouched.

use draftsman_core::glossary::GlossaryDocument;

/// One artefact the generation run intends to exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedArtefact {
    /// Path relative to the generated style directory (`Draftsman/`),
    /// e.g. `DeprecatedSubstitution.yml`. No leading `/`, no `..`
    /// component.
    pub relative_path: String,
    /// The exact bytes to write (canonical serialisation per §11.8). Owned
    /// by the rule generator's rules.
    pub content: Vec<u8>,
}

/// The rule-content provider: a pure, deterministic function of the parsed
/// glossary document returning the intended artefact set (possibly empty).
/// The returned artefacts are all of manifest kind `vale-rule`; the `kind`
/// field is carried by the engine, not the provider.
pub trait RuleContentProvider {
    fn plan(&self, glossary: &GlossaryDocument) -> Vec<PlannedArtefact>;
}

/// The shipped interim provider: zero planned artefacts — exactly the
/// architecture's zero-emittable-entries behaviour (§13.2 bullet 1: zero
/// rules ⇒ empty style directory created on the creation run,
/// `styles_path` recorded with an empty artefact list). No placeholder
/// junk is ever written to a project.
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyRuleProvider;

impl RuleContentProvider for EmptyRuleProvider {
    fn plan(&self, _glossary: &GlossaryDocument) -> Vec<PlannedArtefact> {
        Vec::new()
    }
}

/// Defensive validation of a provider's returned paths (§11.8): no
/// leading `/`, no `..` component, unique across the plan. A violation can
/// only be a core bug, never user input; the engine surfaces it as an
/// `internal`-domain error.
pub fn validate_planned_paths(planned: &[PlannedArtefact]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for artefact in planned {
        if artefact.relative_path.starts_with('/') {
            return Err(format!(
                "the planned artefact path must not start with `/`: {}",
                artefact.relative_path
            ));
        }
        if artefact
            .relative_path
            .split('/')
            .any(|segment| segment == "..")
        {
            return Err(format!(
                "the planned artefact path must not contain a `..` component: {}",
                artefact.relative_path
            ));
        }
        if artefact.relative_path.is_empty() {
            return Err("the planned artefact path must not be empty".to_string());
        }
        if !seen.insert(artefact.relative_path.clone()) {
            return Err(format!(
                "the planned artefact paths must be unique: {}",
                artefact.relative_path
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planned(path: &str) -> PlannedArtefact {
        PlannedArtefact {
            relative_path: path.to_string(),
            content: b"content".to_vec(),
        }
    }

    #[test]
    fn empty_provider_plans_zero_artefacts() {
        let document =
            draftsman_core::glossary::parse_glossary(b"## Term\n\n### Definition\n\nText.\n")
                .document
                .expect("parses");
        let planned = EmptyRuleProvider.plan(&document);
        assert!(planned.is_empty(), "zero artefacts planned");
    }

    #[test]
    fn provider_path_rejects_leading_slash() {
        let error = validate_planned_paths(&[planned("/Rule.yml")]).expect_err("rejected");
        assert!(error.contains("must not start with"), "{error}");
    }

    #[test]
    fn provider_path_rejects_dotdot_component() {
        let error = validate_planned_paths(&[planned("a/../Rule.yml")]).expect_err("rejected");
        assert!(error.contains("`..`"), "{error}");
    }

    #[test]
    fn provider_paths_must_be_unique() {
        let error = validate_planned_paths(&[planned("Rule.yml"), planned("Rule.yml")])
            .expect_err("rejected");
        assert!(error.contains("unique"), "{error}");
        // Distinct paths pass.
        validate_planned_paths(&[planned("A.yml"), planned("B.yml")]).expect("accepted");
    }

    #[test]
    fn provider_path_rejects_empty_path() {
        let error = validate_planned_paths(&[planned("")]).expect_err("rejected");
        assert!(error.contains("empty"), "{error}");
    }
}
