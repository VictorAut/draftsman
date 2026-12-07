//! Vale scoping resolution (§13.2): the three inputs — the manifest's
//! `vale` section, the passed `--vale-styles-path` directory, and the
//! `--vale-discontinue` flag — resolve to one `ValeScope` the engine
//! executes. The passed directory is normalised to the canonical recorded
//! form (resolved against the canonical project root, relative, `.` and
//! `..` fully resolved, no trailing separator) before any comparison, and
//! the recorded form is compared the same way, so spelling variants never
//! trigger reconciliation.
//!
//! The styles directory itself is not interpreted: the core never parses
//! `.vale.ini` and reads no live configuration from it (§11.8).
//!
//! Violations of the *passed* directory are `invocation`-domain errors;
//! violations of the *recorded* directory are the operation-time findings
//! the engine reports (`manifest`/`filesystem` domain), because a recorded
//! value is manifest state, not user input.

use std::path::Path;

use crate::commands::codes;

use draftsman_core::manifest::model::ValeSection;
use draftsman_core::manifest::{
    PathCheckError, canonical_recorded_form, resolve_target_path, styles_path_violation,
};

/// The resolved §13.2 case for the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValeScope {
    /// No `vale` section, no directory passed: Vale artefacts are out of
    /// scope for the run; the run still refreshes the generation record.
    OutOfScope,
    /// No `vale` section, directory passed: the creation run (the opt-in
    /// flow's generation step).
    Creation {
        /// The canonical recorded form of the passed directory.
        styles_path: String,
    },
    /// `vale` section present and the passed directory (when any) equals
    /// the record after normalisation: regeneration from the record.
    Regenerate {
        /// The canonical recorded form of the recorded directory.
        styles_path: String,
    },
    /// Directory passed, `vale` section present, differs from the record
    /// after normalisation: changed-path reconciliation.
    ChangedPath {
        /// The canonical recorded form of the passed (new) directory.
        new: String,
        /// The canonical recorded form of the recorded directory.
        old: String,
    },
    /// Discontinuation with a recorded Vale state: the removal flow.
    Discontinue {
        /// The recorded directory as recorded (its resolution and
        /// under-check are bypassed; each record's own containment walk
        /// applies).
        styles_path: String,
    },
    /// Discontinuation with no recorded Vale state: a no-op reported
    /// informationally; the manifest is byte-untouched.
    DiscontinueNoop,
}

/// An `invocation`-domain scoping refusal (§13.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeError {
    /// `CONFLICTING_VALE_PARAMETERS` or `INVALID_STYLES_PATH`.
    pub code: &'static str,
    pub message: String,
}

/// Resolves the §13.2 case. The passed directory may be absolute or
/// project-root-relative; relative paths resolve against the canonical
/// project root.
pub fn resolve(
    root: &Path,
    vale: Option<&ValeSection>,
    passed: Option<&Path>,
    discontinue: bool,
) -> Result<ValeScope, ScopeError> {
    match (discontinue, passed) {
        // The intent is ambiguous: the operation stops (§13.2).
        (true, Some(_)) => Err(ScopeError {
            code: codes::CONFLICTING_VALE_PARAMETERS,
            message:
                "the Vale discontinuation flag cannot be combined with an explicit style directory"
                    .to_string(),
        }),
        (true, None) => match vale {
            Some(section) => Ok(ValeScope::Discontinue {
                styles_path: section.styles_path.clone(),
            }),
            None => Ok(ValeScope::DiscontinueNoop),
        },
        (false, Some(passed)) => {
            let relative = normalise_passed_directory(root, passed)?;
            match vale {
                Some(section) => {
                    let old = canonical_recorded_form(&section.styles_path);
                    if relative == old {
                        Ok(ValeScope::Regenerate { styles_path: old })
                    } else {
                        Ok(ValeScope::ChangedPath { new: relative, old })
                    }
                }
                None => Ok(ValeScope::Creation {
                    styles_path: relative,
                }),
            }
        }
        (false, None) => match vale {
            Some(section) => Ok(ValeScope::Regenerate {
                styles_path: canonical_recorded_form(&section.styles_path),
            }),
            None => Ok(ValeScope::OutOfScope),
        },
    }
}

/// Normalises and validates the passed style directory (§13.2): it must
/// resolve within the canonical project root, must not resolve into the
/// staging directory or the governance directory, and must not be the
/// project root itself. The result is the canonical recorded form.
fn normalise_passed_directory(root: &Path, passed: &Path) -> Result<String, ScopeError> {
    let invalid = |message: String| ScopeError {
        code: codes::INVALID_STYLES_PATH,
        message,
    };
    let passed_text = passed
        .to_str()
        .ok_or_else(|| invalid("the passed style directory is not valid UTF-8".to_string()))?;
    let raw = passed.to_path_buf();
    let relative = if raw.is_absolute() {
        // An absolute path is resolved fully when it exists; a
        // not-yet-existing absolute path is accepted only when it is
        // lexically beneath the canonical root, because its resolution
        // cannot be proven to stay within the root otherwise.
        match std::fs::canonicalize(&raw) {
            Ok(canonical) => {
                if !canonical.starts_with(root) {
                    return Err(invalid(format!(
                        "the passed style directory resolves outside the project root: {passed_text}"
                    )));
                }
                relative_string(root, &canonical)
            }
            Err(_) => match raw.strip_prefix(root) {
                Ok(rest) => rest.to_string_lossy().into_owned(),
                Err(_) => {
                    return Err(invalid(format!(
                        "the passed style directory must be project-root-relative or resolve within the project root: {passed_text}"
                    )));
                }
            },
        }
    } else {
        match resolve_target_path(root, passed_text) {
            Ok(target) => relative_string(root, &target),
            Err(PathCheckError::Escape) => {
                return Err(invalid(format!(
                    "the passed style directory resolves outside the project root: {passed_text}"
                )));
            }
            Err(_) => {
                return Err(invalid(format!(
                    "the passed style directory cannot be resolved within the project root: {passed_text}"
                )));
            }
        }
    };
    // The validation runs against the resolved target (a non-existent
    // directory is resolved lexically; the exclusion checks are
    // component-based and equally meaningful).
    let resolved = root.join(&relative);
    match styles_path_violation(root, &resolved) {
        Some(violation) => Err(invalid(match violation {
            draftsman_core::manifest::StylesPathViolation::StagingDirectory => format!(
                "the passed style directory must not resolve into the staging directory: {passed_text}"
            ),
            draftsman_core::manifest::StylesPathViolation::GovernanceDirectory => format!(
                "the passed style directory must not resolve into the governance directory: {passed_text}"
            ),
            draftsman_core::manifest::StylesPathViolation::ProjectRoot => format!(
                "the passed style directory must not be the project root itself: {passed_text}"
            ),
        })),
        None => Ok(canonical_recorded_form(&relative)),
    }
}

/// The project-root-relative form of a path beneath the root, as a string.
fn relative_string(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-scope-test-{}-{}-{}",
            label,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("fixture directory can be created");
        dir
    }

    fn cleanup(path: &Path) {
        let _ = fs::remove_dir_all(path);
        let _ = fs::remove_file(path);
    }

    fn vale_section(styles_path: &str) -> Option<ValeSection> {
        Some(ValeSection {
            styles_path: styles_path.to_string(),
        })
    }

    fn resolve_with(
        fixture: &Path,
        vale: Option<ValeSection>,
        passed: Option<&str>,
        discontinue: bool,
    ) -> Result<ValeScope, ScopeError> {
        resolve(fixture, vale.as_ref(), passed.map(Path::new), discontinue)
    }

    #[test]
    fn scope_conflicting_parameters_rejected() {
        let fixture = unique_dir("conflicting");
        let error = resolve_with(&fixture, None, Some("styles"), true).expect_err("rejected");
        assert_eq!(error.code, "CONFLICTING_VALE_PARAMETERS");
        cleanup(&fixture);
    }

    #[test]
    fn scope_creation_vale_absent_dir_passed() {
        let fixture = unique_dir("creation");
        let scope = resolve_with(&fixture, None, Some("styles"), false).expect("resolved");
        assert_eq!(
            scope,
            ValeScope::Creation {
                styles_path: "styles".to_string()
            }
        );
        cleanup(&fixture);
    }

    #[test]
    fn scope_regeneration_vale_present_no_dir() {
        let fixture = unique_dir("regen");
        let scope = resolve_with(&fixture, vale_section("styles"), None, false).expect("resolved");
        assert_eq!(
            scope,
            ValeScope::Regenerate {
                styles_path: "styles".to_string()
            }
        );
        cleanup(&fixture);
    }

    #[test]
    fn scope_out_of_scope_vale_absent_no_dir() {
        let fixture = unique_dir("out-of-scope");
        let scope = resolve_with(&fixture, None, None, false).expect("resolved");
        assert_eq!(scope, ValeScope::OutOfScope);
        cleanup(&fixture);
    }

    #[test]
    fn scope_changed_path_dir_differs_after_normalisation() {
        let fixture = unique_dir("changed");
        let scope = resolve_with(
            &fixture,
            vale_section("styles"),
            Some("other-styles"),
            false,
        )
        .expect("resolved");
        assert_eq!(
            scope,
            ValeScope::ChangedPath {
                new: "other-styles".to_string(),
                old: "styles".to_string()
            }
        );
        cleanup(&fixture);
    }

    #[test]
    fn scope_equal_dir_after_normalisation_is_regeneration() {
        // Spelling variants of the same directory never trigger
        // reconciliation (§13.2).
        let fixture = unique_dir("equal-dir");
        fs::create_dir_all(fixture.join("styles")).unwrap();
        for spelling in ["styles/", "./styles", "styles/./", "styles/../styles"] {
            let scope = resolve_with(&fixture, vale_section("styles"), Some(spelling), false)
                .expect("resolved");
            assert_eq!(
                scope,
                ValeScope::Regenerate {
                    styles_path: "styles".to_string()
                },
                "spelling `{spelling}` is regeneration"
            );
        }
        cleanup(&fixture);
    }

    #[test]
    fn scope_discontinue_vale_present() {
        let fixture = unique_dir("discontinue");
        let scope = resolve_with(&fixture, vale_section("styles"), None, true).expect("resolved");
        assert_eq!(
            scope,
            ValeScope::Discontinue {
                styles_path: "styles".to_string()
            }
        );
        cleanup(&fixture);
    }

    #[test]
    fn scope_discontinue_no_vale_is_noop() {
        let fixture = unique_dir("discontinue-noop");
        let scope = resolve_with(&fixture, None, None, true).expect("resolved");
        assert_eq!(scope, ValeScope::DiscontinueNoop);
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_out_of_root_rejected() {
        let fixture = unique_dir("out-of-root");
        let error =
            resolve_with(&fixture, None, Some("../outside-styles"), false).expect_err("rejected");
        assert_eq!(error.code, "INVALID_STYLES_PATH");
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_into_staging_rejected() {
        let fixture = unique_dir("into-staging");
        let error = resolve_with(&fixture, None, Some(".draftsman-staging/styles"), false)
            .expect_err("rejected");
        assert_eq!(error.code, "INVALID_STYLES_PATH");
        assert!(error.message.contains("staging"), "{error:?}");
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_into_draftsman_rejected() {
        let fixture = unique_dir("into-draftsman");
        let error = resolve_with(&fixture, None, Some(".draftsman"), false).expect_err("rejected");
        assert_eq!(error.code, "INVALID_STYLES_PATH");
        assert!(error.message.contains("governance"), "{error:?}");
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_root_itself_rejected() {
        let fixture = unique_dir("root-itself");
        let error = resolve_with(&fixture, None, Some("."), false).expect_err("rejected");
        assert_eq!(error.code, "INVALID_STYLES_PATH");
        assert!(error.message.contains("project root itself"), "{error:?}");
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_relative_resolves_against_root() {
        // A relative path resolves against the canonical project root, not
        // the working directory.
        let fixture = unique_dir("relative-root");
        fs::create_dir_all(fixture.join("styles")).unwrap();
        let scope = resolve_with(&fixture, None, Some("styles"), false).expect("resolved");
        assert_eq!(
            scope,
            ValeScope::Creation {
                styles_path: "styles".to_string()
            }
        );
        // A directory reached through a sibling symlink resolves to its
        // target inside the root.
        fs::create_dir_all(fixture.join("real-styles")).unwrap();
        symlink("real-styles", fixture.join("alias")).unwrap();
        let scope = resolve_with(&fixture, None, Some("alias"), false).expect("resolved");
        assert_eq!(
            scope,
            ValeScope::Creation {
                styles_path: "real-styles".to_string()
            }
        );
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_absolute_inside_root_is_normalised() {
        let fixture = unique_dir("absolute-inside");
        fs::create_dir_all(fixture.join("styles")).unwrap();
        let passed = fixture.join("styles");
        let scope = resolve_with(&fixture, None, passed.to_str(), false).expect("resolved");
        assert_eq!(
            scope,
            ValeScope::Creation {
                styles_path: "styles".to_string()
            }
        );
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_absolute_outside_root_is_rejected() {
        let outside = unique_dir("absolute-outside");
        let error = resolve_with(&outside, None, outside.to_str(), false).expect_err("rejected");
        assert_eq!(error.code, "INVALID_STYLES_PATH");
        cleanup(&outside);
    }

    #[test]
    fn styles_path_not_yet_existing_is_accepted_for_creation() {
        // The creation run's style directory does not exist yet.
        let fixture = unique_dir("not-yet-existing");
        let scope = resolve_with(&fixture, None, Some("new-styles"), false).expect("resolved");
        assert_eq!(
            scope,
            ValeScope::Creation {
                styles_path: "new-styles".to_string()
            }
        );
        cleanup(&fixture);
    }
}
