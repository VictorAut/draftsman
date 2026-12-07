//! The hidden `verify` subcommand body (architecture §9.3): the staged
//! pre-edit copy is compared against the authoritative glossary as a pure
//! comparator. Verify writes nothing, creates nothing, cleans nothing and
//! reads no manifest (§12.5); it consumes only the staging path convention.
//!
//! Operation ladder (§9.3, §11.5 edges 4/7): prelude → staged-copy refusals
//! → authoritative-glossary checks → read both inputs → parse gate →
//! term-multiset comparison → envelope, aborting at the first failing step.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use draftsman_core::glossary::{
    GlossaryFinding, GlossarySeverity, IdentityKey, TermDelta, compare_term_multisets,
    entry_heading_lines, validate_glossary,
};

use crate::commands::{Run, compatibility, failure_envelope, human, prelude};
use crate::envelope::{Envelope, Finding, domain, severity};
use crate::exit::ExitCategory;
use crate::handshake::ContractRange;

/// The fixed path of the authoritative glossary beneath the canonical root.
const GLOSSARY_RELATIVE: &str = ".draftsman/glossary.md";

/// The staging directory's fixed name beneath the project root (§12.5).
const STAGING_DIR: &str = ".draftsman-staging";

pub fn run(staged_copy: &Path, raw_root: &std::ffi::OsStr, range: Option<ContractRange>) -> Run {
    let context = match prelude("verify", raw_root, range) {
        Ok(context) => context,
        Err(envelope) => return human(&envelope),
    };
    // Verify reads no manifest (§9.3): the prelude's probe result is
    // computed and ignored.
    let crate::commands::Context { root, .. } = context;
    human(&body(&root, staged_copy))
}

/// Why the invocation's staged-copy argument was refused or failed (§9.3).
#[derive(Debug)]
enum StagedFailure {
    /// The staged path does not exist (or resolves through a dangling
    /// symlink).
    Missing,
    /// The staged path exists but cannot be resolved for another I/O reason:
    /// a filesystem fault, not an invalid invocation.
    Unresolvable,
    /// The staged path is the canonical glossary, however spelled.
    IsCanonicalGlossary,
    /// The staged path is not strictly inside the staging directory.
    OutsideStaging,
    /// The staged path exists but is not a regular file.
    NotRegular,
}

impl StagedFailure {
    fn envelope(self, root: &Path, staged_argument: &Path, resolved: Option<&Path>) -> Envelope {
        let category;
        let finding = match self {
            StagedFailure::Missing => {
                category = ExitCategory::InvocationFailure;
                Finding::new(
                    domain::INVOCATION,
                    severity::ERROR,
                    "STAGED_COPY_MISSING",
                    format!(
                        "the staged copy does not exist: {}",
                        staged_argument.display()
                    ),
                )
            }
            StagedFailure::Unresolvable => {
                category = ExitCategory::OperationalFailure;
                Finding::new(
                    domain::FILESYSTEM,
                    severity::ERROR,
                    "STAGED_PATH_UNRESOLVABLE",
                    format!(
                        "the staged copy path cannot be resolved: {}",
                        staged_argument.display()
                    ),
                )
            }
            StagedFailure::IsCanonicalGlossary => {
                category = ExitCategory::InvocationFailure;
                Finding::new(
                    domain::INVOCATION,
                    severity::ERROR,
                    "STAGED_PATH_IS_CANONICAL_GLOSSARY",
                    format!(
                        "the staged copy resolves to the canonical glossary: {}",
                        resolved.unwrap_or(staged_argument).display()
                    ),
                )
            }
            StagedFailure::OutsideStaging => {
                category = ExitCategory::InvocationFailure;
                Finding::new(
                    domain::INVOCATION,
                    severity::ERROR,
                    "STAGED_PATH_OUTSIDE_STAGING",
                    format!(
                        "the staged copy does not lie strictly inside {}",
                        root.join(STAGING_DIR).display()
                    ),
                )
            }
            StagedFailure::NotRegular => {
                category = ExitCategory::InvocationFailure;
                Finding::new(
                    domain::INVOCATION,
                    severity::ERROR,
                    "STAGED_COPY_NOT_REGULAR",
                    format!(
                        "the staged copy is not a regular file: {}",
                        resolved.unwrap_or(staged_argument).display()
                    ),
                )
            }
        };
        failure_envelope(
            "verify",
            Some(root.to_path_buf()),
            category,
            true,
            vec![finding],
        )
    }
}

/// Resolves the staged-copy argument through the refusal checks, in order
/// (§9.3). The staged path is the one path resolved against the canonical
/// project root rather than the working directory; the raw value is never
/// normalised before resolution, and the resolved form is fully canonical
/// (symlinks resolved) before any comparison.
fn resolve_staged(
    root: &Path,
    staged_argument: &Path,
) -> Result<PathBuf, (StagedFailure, Option<PathBuf>)> {
    let raw = if staged_argument.is_absolute() {
        staged_argument.to_path_buf()
    } else {
        root.join(staged_argument)
    };
    // A missing path: lstat ENOENT, or canonicalisation ENOENT (a dangling
    // symlink — the copy effectively is not there).
    if std::fs::symlink_metadata(&raw)
        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    {
        return Err((StagedFailure::Missing, None));
    }
    let resolved = match std::fs::canonicalize(&raw) {
        Ok(resolved) => resolved,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err((StagedFailure::Missing, None));
        }
        // Existing but unresolvable: the invocation is well-formed, the
        // filesystem is at fault.
        Err(_) => return Err((StagedFailure::Unresolvable, None)),
    };

    // Canonical-glossary equality, against both spellings: the canonical
    // spelling and the glossary's own resolved target, so a symlink from
    // staging to the glossary is refused whichever way it is spelled.
    let glossary = root.join(GLOSSARY_RELATIVE);
    let glossary_target = std::fs::canonicalize(&glossary).ok();
    if resolved == glossary || glossary_target.as_deref() == Some(resolved.as_path()) {
        return Err((StagedFailure::IsCanonicalGlossary, Some(resolved)));
    }

    // Strict containment under the canonical staging directory: the staged
    // path's resolved form must sit beneath the staging path's resolved form
    // (§12.5). A staging directory that cannot be resolved cannot contain
    // the copy.
    let staging = match std::fs::canonicalize(root.join(STAGING_DIR)) {
        Ok(staging) => staging,
        Err(_) => return Err((StagedFailure::OutsideStaging, Some(resolved))),
    };
    if !(resolved.starts_with(&staging) && resolved != staging) {
        return Err((StagedFailure::OutsideStaging, Some(resolved)));
    }

    // The resolved path is fully canonical, so lstat and stat agree here.
    if !resolved.is_file() {
        return Err((StagedFailure::NotRegular, Some(resolved)));
    }
    Ok(resolved)
}

/// The operation ladder after the prelude (§9.3).
fn body(root: &Path, staged_argument: &Path) -> Envelope {
    // Staged-copy refusals.
    let staged = match resolve_staged(root, staged_argument) {
        Ok(staged) => staged,
        Err((failure, resolved)) => {
            return failure.envelope(root, staged_argument, resolved.as_deref());
        }
    };

    // The authoritative glossary checks (§11.5 edges 4/7): the regular-file
    // rule is a filesystem error exiting `operational_failure`; missing and
    // unreadable are glossary errors exiting `validation_failure`.
    let glossary = root.join(GLOSSARY_RELATIVE);
    match std::fs::symlink_metadata(&glossary) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => {
            return failure_envelope(
                "verify",
                Some(root.to_path_buf()),
                ExitCategory::OperationalFailure,
                true,
                vec![non_regular_glossary_finding(&glossary)],
            );
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return failure_envelope(
                "verify",
                Some(root.to_path_buf()),
                ExitCategory::ValidationFailure,
                true,
                vec![Finding::new(
                    domain::GLOSSARY,
                    severity::ERROR,
                    "MISSING_GLOSSARY",
                    format!("the canonical glossary is missing: {}", glossary.display()),
                )],
            );
        }
        Err(_) => {
            return failure_envelope(
                "verify",
                Some(root.to_path_buf()),
                ExitCategory::ValidationFailure,
                true,
                vec![authoritative_glossary_unreadable_finding(&glossary)],
            );
        }
    }
    let authoritative_bytes = match std::fs::read(&glossary) {
        Ok(bytes) => bytes,
        Err(_) => {
            return failure_envelope(
                "verify",
                Some(root.to_path_buf()),
                ExitCategory::ValidationFailure,
                true,
                vec![authoritative_glossary_unreadable_finding(&glossary)],
            );
        }
    };

    // The staged copy: already proven to be an existing regular file inside
    // staging; a read failure is a glossary error (§9.3).
    let staged_bytes = match std::fs::read(&staged) {
        Ok(bytes) => bytes,
        Err(_) => {
            return failure_envelope(
                "verify",
                Some(root.to_path_buf()),
                ExitCategory::ValidationFailure,
                true,
                vec![Finding::new(
                    domain::GLOSSARY,
                    severity::ERROR,
                    "STAGED_COPY_UNREADABLE",
                    format!("the staged copy cannot be read: {}", staged.display()),
                )],
            );
        }
    };

    // The parse gate: both inputs run through the full validation, and any
    // error-severity finding on either side fails the check — a corrupted
    // file can never pass by default (§9.3). All findings from both runs are
    // reported; warnings and infos never fail.
    let (staged_document, staged_findings) = validate_glossary(&staged_bytes);
    let (authoritative_document, authoritative_findings) = validate_glossary(&authoritative_bytes);
    let mut findings: Vec<Finding> = Vec::new();
    findings.extend(
        authoritative_findings
            .iter()
            .map(|finding| engine_finding(finding, None)),
    );
    // Staged-side locations carry the staged copy's project-root-relative
    // path; the root prefix is stripped because the refusal proved
    // containment.
    let staged_relative = staged.strip_prefix(root).unwrap_or(&staged).to_path_buf();
    findings.extend(
        staged_findings
            .iter()
            .map(|finding| engine_finding(finding, Some(&staged_relative))),
    );
    let either_side_has_errors = authoritative_findings
        .iter()
        .chain(staged_findings.iter())
        .any(|finding| finding.severity == GlossarySeverity::Error);
    if either_side_has_errors {
        return envelope_for(root, findings);
    }
    // A missing document always accompanies the error-severity encoding
    // finding, which the gate above refuses.
    let (Some(staged_document), Some(authoritative_document)) =
        (staged_document, authoritative_document)
    else {
        unreachable!("a missing parsed document always carries an error-severity finding");
    };

    // The term-multiset comparison (§9.3): deltas are glossary errors
    // exiting `validation_failure`, ordered after the parse findings.
    let deltas = compare_term_multisets(&staged_document, &authoritative_document);
    if !deltas.is_empty() {
        let headings = entry_heading_lines(&authoritative_document);
        findings.extend(deltas.iter().map(|delta| delta_finding(delta, &headings)));
        return envelope_for(root, findings);
    }

    envelope_for(root, findings)
}

/// Assembles the envelope with the exit category from the findings (§11.5's
/// fixed precedence): filesystem/internal errors dominate, then glossary
/// errors; warnings and infos never affect the category.
fn envelope_for(root: &Path, findings: Vec<Finding>) -> Envelope {
    let operational = findings.iter().any(|f| {
        f.severity() == severity::ERROR
            && (f.domain() == domain::FILESYSTEM || f.domain() == domain::INTERNAL)
    });
    let validation = findings
        .iter()
        .any(|f| f.severity() == severity::ERROR && f.domain() == domain::GLOSSARY);
    let category = if operational {
        ExitCategory::OperationalFailure
    } else if validation {
        ExitCategory::ValidationFailure
    } else {
        ExitCategory::Success
    };
    if category == ExitCategory::Success {
        Envelope::success("verify", Some(root_text(root)), findings)
            .with_compatibility(compatibility(true))
    } else {
        failure_envelope("verify", Some(root.to_path_buf()), category, true, findings)
    }
}

fn root_text(root: &Path) -> String {
    root.to_string_lossy().into_owned()
}

/// The `filesystem`-domain error finding for a non-regular canonical
/// glossary path (§11.5 edge 7).
fn non_regular_glossary_finding(path: &Path) -> Finding {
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

/// The `glossary`-domain error finding for an unreadable authoritative
/// glossary (§9.3's verify-specific mapping, deliberately not validate's
/// filesystem-domain treatment of the same condition).
fn authoritative_glossary_unreadable_finding(path: &Path) -> Finding {
    Finding::new(
        domain::GLOSSARY,
        severity::ERROR,
        "AUTHORITATIVE_GLOSSARY_UNREADABLE",
        format!(
            "the authoritative glossary cannot be read: {}",
            path.display()
        ),
    )
}

/// Converts a glossary-engine finding into the Appendix B envelope type. All
/// glossary findings are `glossary`-domain; the location carries the
/// authoritative canonical glossary path, or — for the staged side — the
/// staged copy's project-root-relative path.
fn engine_finding(finding: &GlossaryFinding, staged_relative: Option<&Path>) -> Finding {
    let location = match staged_relative {
        None => finding.location_text(),
        Some(prefix) => format!("{}:{}", prefix.display(), finding.location.line),
    };
    Finding::new(
        domain::GLOSSARY,
        finding.severity.as_str(),
        finding.code,
        finding.message.clone(),
    )
    .with_location(location)
}

/// The `IDENTITY_DELTA` finding for one (entry, role) mismatch (§9.3): the
/// message names the entry's canonical term, the role, and the added/removed
/// identities with counts. The location is the affected entry's
/// authoritative heading line when identifiable.
fn delta_finding(delta: &TermDelta, headings: &BTreeMap<IdentityKey, u32>) -> Finding {
    let mut parts = Vec::new();
    for change in &delta.changes {
        if change.added > 0 {
            parts.push(format!("added `{}` ×{}", change.identity.0, change.added));
        }
        if change.removed > 0 {
            parts.push(format!(
                "removed `{}` ×{}",
                change.identity.0, change.removed
            ));
        }
    }
    let message = format!(
        "identity delta in the entry `{}` ({}): {}",
        delta.entry_key.0,
        delta.role.name(),
        parts.join(", "),
    );
    let finding = Finding::new(domain::GLOSSARY, severity::ERROR, "IDENTITY_DELTA", message);
    match headings.get(&delta.entry_key) {
        Some(line) => finding.with_location(format!("{GLOSSARY_RELATIVE}:{line}")),
        None => finding,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::unique_dir;
    use draftsman_core::glossary::TermRole;
    use std::fs;
    use std::os::unix::fs::symlink;

    const GLOSSARY: &str =
        "## API Gateway\n\n### Definition\n\nThe service that fronts internal HTTP APIs.\n";

    /// A fixture tree with the canonical glossary and a staged copy.
    fn fixture(label: &str) -> PathBuf {
        let dir = unique_dir(label);
        fs::create_dir_all(dir.join(".draftsman")).unwrap();
        fs::write(dir.join(".draftsman/glossary.md"), GLOSSARY).unwrap();
        fs::create_dir_all(dir.join(".draftsman-staging/agent")).unwrap();
        fs::write(
            dir.join(".draftsman-staging/agent/pre-edit"),
            "## API Gateway\n\n### Definition\n\nThe service that fronts internal HTTP APIs.\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn the_staging_directory_itself_is_not_strictly_inside_staging() {
        // The boundary is excluded: the staging directory itself, the
        // project root and anywhere else are refused.
        let dir = fixture("resolve-boundary");
        let error = resolve_staged(&dir, Path::new(".draftsman-staging")).unwrap_err();
        assert!(matches!(error.0, StagedFailure::OutsideStaging));
        // The project root itself.
        let error = resolve_staged(&dir, Path::new(".")).unwrap_err();
        assert!(matches!(error.0, StagedFailure::OutsideStaging));
        cleanup(&dir);
    }

    #[test]
    fn a_missing_staged_copy_is_refused() {
        let dir = fixture("resolve-missing");
        let error = resolve_staged(&dir, Path::new(".draftsman-staging/agent/nope")).unwrap_err();
        assert!(matches!(error.0, StagedFailure::Missing));
        cleanup(&dir);
    }

    #[test]
    fn a_dangling_symlink_staged_copy_is_refused_as_missing() {
        let dir = fixture("resolve-dangling");
        symlink(
            dir.join(".draftsman-staging/agent/gone"),
            dir.join(".draftsman-staging/agent/link"),
        )
        .unwrap();
        let error = resolve_staged(&dir, Path::new(".draftsman-staging/agent/link")).unwrap_err();
        assert!(matches!(error.0, StagedFailure::Missing));
        cleanup(&dir);
    }

    #[test]
    fn the_literal_canonical_glossary_path_is_refused() {
        let dir = fixture("resolve-glossary");
        let error = resolve_staged(&dir, &dir.join(".draftsman/glossary.md")).unwrap_err();
        assert!(matches!(error.0, StagedFailure::IsCanonicalGlossary));
        cleanup(&dir);
    }

    #[test]
    fn a_symlink_to_the_canonical_glossary_is_refused_via_resolution() {
        let dir = fixture("resolve-glossary-link");
        symlink(
            dir.join(".draftsman/glossary.md"),
            dir.join(".draftsman-staging/agent/link"),
        )
        .unwrap();
        let error = resolve_staged(&dir, Path::new(".draftsman-staging/agent/link")).unwrap_err();
        assert!(matches!(error.0, StagedFailure::IsCanonicalGlossary));
        cleanup(&dir);
    }

    #[test]
    fn a_path_outside_staging_is_refused() {
        let dir = fixture("resolve-outside");
        fs::write(dir.join("elsewhere.md"), "content").unwrap();
        let error = resolve_staged(&dir, &dir.join("elsewhere.md")).unwrap_err();
        assert!(matches!(error.0, StagedFailure::OutsideStaging));
        // A path reached through a link that leaves the staging directory is
        // refused on the resolved form.
        fs::write(dir.join("real-copy.md"), "content").unwrap();
        symlink(
            dir.join("real-copy.md"),
            dir.join(".draftsman-staging/agent/escape"),
        )
        .unwrap();
        let error = resolve_staged(&dir, Path::new(".draftsman-staging/agent/escape")).unwrap_err();
        assert!(matches!(error.0, StagedFailure::OutsideStaging));
        cleanup(&dir);
    }

    #[test]
    fn a_copy_reached_through_an_intra_staging_link_is_accepted() {
        let dir = fixture("resolve-inside-link");
        symlink(
            dir.join(".draftsman-staging/agent/pre-edit"),
            dir.join(".draftsman-staging/agent/link"),
        )
        .unwrap();
        let resolved =
            resolve_staged(&dir, Path::new(".draftsman-staging/agent/link")).expect("accepted");
        assert_eq!(resolved, dir.join(".draftsman-staging/agent/pre-edit"));
        cleanup(&dir);
    }

    #[test]
    fn a_directory_at_the_staged_path_is_refused_as_not_regular() {
        let dir = fixture("resolve-directory");
        fs::create_dir_all(dir.join(".draftsman-staging/agent/dir")).unwrap();
        let error = resolve_staged(&dir, Path::new(".draftsman-staging/agent/dir")).unwrap_err();
        assert!(matches!(error.0, StagedFailure::NotRegular));
        cleanup(&dir);
    }

    #[test]
    fn a_relative_staged_path_resolves_against_the_project_root() {
        let dir = fixture("resolve-relative");
        let resolved =
            resolve_staged(&dir, Path::new(".draftsman-staging/agent/pre-edit")).expect("resolves");
        assert_eq!(resolved, dir.join(".draftsman-staging/agent/pre-edit"));
        cleanup(&dir);
    }

    #[test]
    fn delta_messages_name_the_entry_the_role_and_the_counts() {
        use draftsman_core::glossary::{IdentityChange, IdentityKey};
        let delta = TermDelta {
            entry_key: IdentityKey("API Gateway".to_string()),
            role: TermRole::Alias,
            changes: vec![
                IdentityChange {
                    identity: IdentityKey("Gateway".to_string()),
                    added: 0,
                    removed: 2,
                },
                IdentityChange {
                    identity: IdentityKey("Gateway Main".to_string()),
                    added: 1,
                    removed: 0,
                },
            ],
        };
        let finding = delta_finding(&delta, &BTreeMap::new());
        assert_eq!(finding.code(), "IDENTITY_DELTA");
        assert_eq!(finding.domain(), "glossary");
        assert_eq!(finding.severity(), "error");
        assert_eq!(
            finding.message(),
            "identity delta in the entry `API Gateway` (alias): removed `Gateway` ×2, added `Gateway Main` ×1"
        );
        // Without an identifiable authoritative heading line there is no
        // location.
        assert_eq!(finding.location(), None);
    }

    #[test]
    fn staged_engine_findings_carry_the_relative_location_prefix() {
        let finding = GlossaryFinding::new(
            GlossarySeverity::Error,
            "CODE",
            "message",
            draftsman_core::glossary::Location::at(9),
        );
        let authoritative = engine_finding(&finding, None);
        assert_eq!(authoritative.location(), Some(".draftsman/glossary.md:9"));
        let staged = engine_finding(
            &finding,
            Some(Path::new(".draftsman-staging/agent/pre-edit")),
        );
        assert_eq!(
            staged.location(),
            Some(".draftsman-staging/agent/pre-edit:9")
        );
    }

    fn cleanup(path: &Path) {
        let _ = fs::remove_dir_all(path);
        let _ = fs::remove_file(path);
    }
}
