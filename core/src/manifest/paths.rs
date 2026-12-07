//! Operation-time path checks (architecture §12.3): the lexical canonical
//! recorded form, the full-resolution containment walk, the canonical-target
//! and staging exclusions, record uniqueness, and the recorded Vale
//! styles-path validation.
//!
//! Pure string logic is separated from the filesystem walk so both are
//! independently testable. The walk is check-time-only and read-only; the
//! concurrent symlink-swap race between check and content access is the
//! documented §12.6 residual limitation.

use std::collections::HashMap;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

/// The symlink-expansion budget of the containment walk: the kernel's
/// `ELOOP` convention (§12.3).
pub const SYMLINK_EXPANSION_BUDGET: usize = 40;

/// The staging directory the recorded paths must not resolve into
/// (§12.5's staging convention, §12.3's exclusions).
pub const STAGING_DIRECTORY: &str = ".draftsman-staging";

/// The governance directory holding the canonical files (§6.1).
pub const GOVERNANCE_DIRECTORY: &str = ".draftsman";

/// The canonical files a recorded artefact path must not resolve to
/// (§12.3), as governance-directory-relative names.
pub const CANONICAL_FILES: [&str; 3] = ["glossary.md", "governance.md", "manifest.json"];

/// Why a containment walk failed other than by escaping (§12.3): a symlink
/// loop, a permission or other I/O failure on an existing component, or a
/// regular file in the middle of the recorded path.
#[derive(Debug)]
pub enum WalkError {
    Loop,
    NotDirectory,
    Io(std::io::Error),
}

/// A path-check error: the resolved target escapes the root subtree
/// (`manifest`-domain) or the walk failed for another reason
/// (`filesystem`-domain).
#[derive(Debug)]
pub enum PathCheckError {
    Escape,
    Walk(WalkError),
}

/// The outcome of a full-resolution containment walk (§12.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// The fully resolved target, within the root by construction; it may
    /// or may not exist.
    Target(PathBuf),
    /// A component of the recorded path does not exist, so the recorded
    /// path cannot exist (final component missing, or a missing or dangling
    /// intermediate component means everything below is absent). Not an
    /// error: observation commands report such artefacts as `missing`.
    Nonexistent,
}

/// Computes the canonical recorded form of a recorded path (§12.3): split
/// on `/` and drop empty segments (removing leading, trailing and
/// duplicated separators and neutralising a leading `/`), drop `.`
/// segments, resolve `..` segments against the project-root base without
/// clamping — a `..` at the base is preserved as a leading `..` segment so
/// escape detection stays the walk's job and uniqueness has no false
/// collisions. The empty result denotes the project root itself.
pub fn canonical_recorded_form(recorded: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    for segment in recorded.split('/') {
        match segment {
            "" | "." => {}
            ".." => match segments.last() {
                Some(last) if *last != ".." => {
                    segments.pop();
                }
                _ => segments.push(".."),
            },
            name => segments.push(name),
        }
    }
    segments.join("/")
}

/// Resolves a recorded path within the canonical project root, resolving
/// every component — not only intermediate ones (§12.3). The walk is
/// seeded from the raw recorded components: `.` and empty segments are
/// skipped and `..` pops the physical path, so an interior `..` is
/// resolved physically — a symlink walked through on the way to the `..`
/// takes the walk out of the root, and a regular file in front of a `..`
/// is a walk error (§12.3's full-resolution semantics). The lexical
/// canonical recorded form (§12.3) is scoped to record lookups and
/// uniqueness, never to this walk. The walk follows symlinks up to the
/// expansion budget; `..` may not leave the root subtree; the final
/// component is resolved too, so a final symlink pointing outside the root
/// escapes even when dangling.
pub fn resolve_within(root: &Path, recorded: &str) -> Result<Resolution, PathCheckError> {
    let mut pending: VecDeque<OsString> = recorded
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(OsString::from)
        .collect();
    let mut current = root.to_path_buf();
    let mut expansions = 0usize;

    while let Some(component) = pending.pop_front() {
        match component.to_str() {
            Some(".") | Some("") => {}
            Some("..") => {
                let Some(parent) = current.parent() else {
                    return Err(PathCheckError::Escape);
                };
                // Containment is a component-wise prefix comparison, never
                // a string prefix.
                if !parent.starts_with(root) {
                    return Err(PathCheckError::Escape);
                }
                current = parent.to_path_buf();
            }
            _ => {
                let next = current.join(&component);
                let metadata = match std::fs::symlink_metadata(&next) {
                    Err(error) if error.kind() == ErrorKind::NotFound => {
                        return Ok(Resolution::Nonexistent);
                    }
                    Err(error) if error.kind() == ErrorKind::NotADirectory => {
                        return Err(PathCheckError::Walk(WalkError::NotDirectory));
                    }
                    Err(error) => return Err(PathCheckError::Walk(WalkError::Io(error))),
                    Ok(metadata) => metadata,
                };
                if metadata.is_dir() {
                    current = next;
                } else if metadata.file_type().is_symlink() {
                    expansions += 1;
                    if expansions > SYMLINK_EXPANSION_BUDGET {
                        return Err(PathCheckError::Walk(WalkError::Loop));
                    }
                    let target = std::fs::read_link(&next)
                        .map_err(|error| PathCheckError::Walk(WalkError::Io(error)))?;
                    // A relative target resolves against the link's
                    // directory; an absolute target replaces it — the walk
                    // restarts from the root and re-resolves the target's
                    // components, so every component is resolved and
                    // containment is enforced by the walk itself. A
                    // lexically escaping absolute target is an escape
                    // outright.
                    let target_relative = if target.is_absolute() {
                        let Ok(relative) = target.strip_prefix(root) else {
                            return Err(PathCheckError::Escape);
                        };
                        current = root.to_path_buf();
                        relative.to_path_buf()
                    } else {
                        target
                    };
                    for part in target_relative
                        .components()
                        .map(|part| part.as_os_str().to_os_string())
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                    {
                        pending.push_front(part);
                    }
                } else if pending.is_empty() {
                    return Ok(Resolution::Target(next));
                } else {
                    return Err(PathCheckError::Walk(WalkError::NotDirectory));
                }
            }
        }
    }
    Ok(Resolution::Target(current))
}

/// Whether the fully resolved target of a supported-kind record is
/// excluded (§12.3): a canonical file, the manifest, or anything at or
/// beneath the staging directory. The target being the project root itself
/// is not an exclusion; it is caught downstream as a non-regular target.
pub fn is_excluded_target(root: &Path, target: &Path) -> bool {
    let relative = match target.strip_prefix(root) {
        Ok(relative) => relative,
        Err(_) => return false,
    };
    let components: Vec<Component<'_>> = relative.components().collect();
    if components.len() == 2
        && components[0].as_os_str() == GOVERNANCE_DIRECTORY
        && CANONICAL_FILES.contains(&components[1].as_os_str().to_str().unwrap_or(""))
    {
        return true;
    }
    components
        .first()
        .is_some_and(|first| first.as_os_str() == std::ffi::OsStr::new(STAGING_DIRECTORY))
}

/// A recorded `vale.styles_path` violation (§12.3, §13.2's mirror rule):
/// the resolved target may not lie at or beneath the staging directory or
/// the governance directory, and may not be the project root itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StylesPathViolation {
    StagingDirectory,
    GovernanceDirectory,
    ProjectRoot,
}

/// Classifies the styles-path violations for a fully resolved target.
pub fn styles_path_violation(root: &Path, target: &Path) -> Option<StylesPathViolation> {
    if target == root {
        return Some(StylesPathViolation::ProjectRoot);
    }
    let relative = target.strip_prefix(root).ok()?;
    let first = relative.components().next()?;
    match first.as_os_str() {
        name if name == STAGING_DIRECTORY => Some(StylesPathViolation::StagingDirectory),
        name if name == GOVERNANCE_DIRECTORY => Some(StylesPathViolation::GovernanceDirectory),
        _ => None,
    }
}

/// The fully resolved target path of a recorded path, tolerating missing
/// components: existing components are resolved exactly as
/// [`resolve_within`] resolves them; at the first missing component the
/// walk stops (nothing below it can exist or carry a symlink) and the
/// remaining components — including that one — are appended lexically,
/// with `.` and `..` processed against the resolved prefix. Escape is
/// detected identically; walk errors on existing components are reported
/// identically. Whether the target exists is the caller's question (an
/// lstat of the result); this function only answers "where is it".
///
/// This is the write-side companion of [`resolve_within`]: artefact writes
/// and removals happen at the containment-walk-resolved target
/// (§11.8, §12.3), including the target of a path whose final components
/// do not exist yet.
pub fn resolve_target_path(root: &Path, recorded: &str) -> Result<PathBuf, PathCheckError> {
    let mut current = root.to_path_buf();
    let mut pending: VecDeque<OsString> = recorded
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(OsString::from)
        .collect();
    let mut expansions = 0usize;

    while let Some(component) = pending.pop_front() {
        match component.to_str() {
            Some(".") | Some("") => {}
            Some("..") => {
                let Some(parent) = current.parent() else {
                    return Err(PathCheckError::Escape);
                };
                // Containment is a component-wise prefix comparison, never
                // a string prefix.
                if !parent.starts_with(root) {
                    return Err(PathCheckError::Escape);
                }
                current = parent.to_path_buf();
            }
            _ => {
                let next = current.join(&component);
                match std::fs::symlink_metadata(&next) {
                    Err(error) if error.kind() == ErrorKind::NotFound => {
                        // Nothing at or below this component exists: the
                        // remainder (including this component) is appended
                        // lexically against the resolved prefix.
                        let mut tail: Vec<OsString> = vec![component];
                        tail.extend(pending.drain(..));
                        return Ok(lexical_append(current, &tail));
                    }
                    Err(error) if error.kind() == ErrorKind::NotADirectory => {
                        return Err(PathCheckError::Walk(WalkError::NotDirectory));
                    }
                    Err(error) => return Err(PathCheckError::Walk(WalkError::Io(error))),
                    Ok(metadata) => {
                        if metadata.is_dir() {
                            current = next;
                        } else if metadata.file_type().is_symlink() {
                            expansions += 1;
                            if expansions > SYMLINK_EXPANSION_BUDGET {
                                return Err(PathCheckError::Walk(WalkError::Loop));
                            }
                            let target = std::fs::read_link(&next)
                                .map_err(|error| PathCheckError::Walk(WalkError::Io(error)))?;
                            // A relative target resolves against the link's
                            // directory; an absolute target replaces the
                            // walk's base — the target's components are
                            // re-resolved from the root (§12.3's
                            // full-resolution semantics).
                            let target_relative = if target.is_absolute() {
                                let Ok(relative) = target.strip_prefix(root) else {
                                    return Err(PathCheckError::Escape);
                                };
                                current = root.to_path_buf();
                                relative.to_path_buf()
                            } else {
                                target
                            };
                            for part in target_relative
                                .components()
                                .map(|part| part.as_os_str().to_os_string())
                                .collect::<Vec<_>>()
                                .into_iter()
                                .rev()
                            {
                                pending.push_front(part);
                            }
                        } else if pending.is_empty() {
                            return Ok(next);
                        } else {
                            return Err(PathCheckError::Walk(WalkError::NotDirectory));
                        }
                    }
                }
            }
        }
    }
    Ok(current)
}

/// Appends the remaining components lexically to a resolved prefix: `.`
/// and empty segments are skipped, `..` pops a segment (a `..` that pops
/// past the prefix is kept as a leading `..` segment, mirroring the
/// canonical recorded form so escape detection stays meaningful).
fn lexical_append(prefix: PathBuf, tail: &[OsString]) -> PathBuf {
    let mut segments: Vec<OsString> = Vec::new();
    for component in tail {
        match component.to_str() {
            Some(".") | Some("") => {}
            Some("..") => match segments.last() {
                Some(last) if *last != ".." => {
                    segments.pop();
                }
                _ => segments.push(component.clone()),
            },
            _ => segments.push(component.clone()),
        }
    }
    let mut result = prefix;
    for segment in segments {
        result.push(segment);
    }
    result
}

/// Groups the canonical recorded forms byte-wise (§12.3's uniqueness is
/// lexical-only: two records resolving to the same file through different
/// spellings or symlinks are not a violation). Returns the duplicate
/// groups — canonical forms with more than one record — in first-occurrence
/// order, each group's members in record order.
pub fn duplicate_groups(recorded: &[String]) -> Vec<Vec<String>> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<String>> = HashMap::new();
    for path in recorded {
        let form = canonical_recorded_form(path);
        if !groups.contains_key(&form) {
            order.push(form);
        }
        groups
            .entry(canonical_recorded_form(path))
            .or_default()
            .push(path.clone());
    }
    order
        .into_iter()
        .filter_map(|form| {
            let members = groups.remove(&form).expect("group recorded");
            (members.len() > 1).then_some(members)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "draftsman-paths-test-{}-{}-{}",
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

    // --- Canonical recorded form (§12.3) ---

    #[test]
    fn canonical_drops_empty_and_dot_segments() {
        assert_eq!(canonical_recorded_form("a//b/./c"), "a/b/c");
        assert_eq!(canonical_recorded_form("./a"), "a");
    }

    #[test]
    fn canonical_resolves_dotdot_within_root() {
        assert_eq!(canonical_recorded_form("a/../b"), "b");
        assert_eq!(canonical_recorded_form("a/b/../.."), "");
    }

    #[test]
    fn canonical_preserves_excess_dotdot() {
        assert_eq!(canonical_recorded_form("a/../../x"), "../x");
        assert_eq!(canonical_recorded_form("../../x"), "../../x");
    }

    #[test]
    fn canonical_strips_trailing_slash() {
        assert_eq!(canonical_recorded_form("a/b/"), "a/b");
        assert_eq!(canonical_recorded_form("a/"), "a");
    }

    #[test]
    fn canonical_collapses_duplicate_slashes() {
        assert_eq!(canonical_recorded_form("a//b"), "a/b");
        assert_eq!(canonical_recorded_form("a///b"), "a/b");
    }

    #[test]
    fn canonical_leading_slash_neutralised() {
        assert_eq!(canonical_recorded_form("/a"), "a");
        assert_eq!(canonical_recorded_form("/"), "");
    }

    #[test]
    fn canonical_empty_and_dot_denote_root() {
        assert_eq!(canonical_recorded_form(""), "");
        assert_eq!(canonical_recorded_form("."), "");
        assert_eq!(canonical_recorded_form("./"), "");
        assert_eq!(canonical_recorded_form("./."), "");
    }

    #[test]
    fn canonical_no_false_collision() {
        assert_ne!(
            canonical_recorded_form("../../x"),
            canonical_recorded_form("x")
        );
    }

    // --- Walk resolution (§12.3) ---

    #[test]
    fn walk_plain_path_resolves_fully() {
        let fixture = unique_dir("walk-plain");
        fs::create_dir_all(fixture.join("a")).unwrap();
        fs::write(fixture.join("a/b.md"), b"content").unwrap();
        let resolution = resolve_within(&fixture, "a/b.md").expect("resolves");
        assert_eq!(resolution, Resolution::Target(fixture.join("a/b.md")));
        cleanup(&fixture);
    }

    #[test]
    fn walk_intermediate_symlink_resolved() {
        let fixture = unique_dir("walk-intermediate");
        fs::create_dir_all(fixture.join("real")).unwrap();
        fs::write(fixture.join("real/f.md"), b"content").unwrap();
        symlink("real", fixture.join("alias")).unwrap();
        let resolution = resolve_within(&fixture, "alias/f.md").expect("resolves");
        assert_eq!(resolution, Resolution::Target(fixture.join("real/f.md")));
        cleanup(&fixture);
    }

    #[test]
    fn walk_final_symlink_resolved() {
        let fixture = unique_dir("walk-final");
        fs::write(fixture.join("target.md"), b"content").unwrap();
        symlink("target.md", fixture.join("link.md")).unwrap();
        let resolution = resolve_within(&fixture, "link.md").expect("resolves");
        assert_eq!(resolution, Resolution::Target(fixture.join("target.md")));
        cleanup(&fixture);
    }

    #[test]
    fn walk_absolute_symlink_target_within_root_resolves_from_the_root() {
        // An absolute target replaces the walk's base: the target's
        // components are re-resolved from the root, not appended to the
        // link's directory.
        let fixture = unique_dir("walk-absolute");
        fs::create_dir_all(fixture.join("real")).unwrap();
        fs::write(fixture.join("real/f.md"), b"content").unwrap();
        symlink(fixture.join("real/f.md"), fixture.join("abs.md")).unwrap();
        let resolution = resolve_within(&fixture, "abs.md").expect("resolves");
        assert_eq!(resolution, Resolution::Target(fixture.join("real/f.md")));
        // An absolute target whose interior `..` walks out of the root
        // still escapes through the walk.
        symlink(
            fixture.join("real/../../outside-secret"),
            fixture.join("sneaky.md"),
        )
        .unwrap();
        assert!(matches!(
            resolve_within(&fixture, "sneaky.md"),
            Err(PathCheckError::Escape)
        ));
        cleanup(&fixture);
    }

    #[test]
    fn walk_dangling_final_symlink_within_root() {
        // A final symlink whose target is within the root but absent:
        // the walk resolves through the link and reports the absent
        // target as non-existent.
        let fixture = unique_dir("walk-dangling");
        symlink("nowhere.md", fixture.join("link.md")).unwrap();
        let resolution = resolve_within(&fixture, "link.md").expect("resolves");
        assert_eq!(resolution, Resolution::Nonexistent);
        cleanup(&fixture);
    }

    // --- Escape classification (§12.3) ---

    #[test]
    fn escape_via_final_symlink_out_of_root() {
        let fixture = unique_dir("escape-final");
        // Absolute target outside the root.
        let outside = unique_dir("escape-final-outside");
        fs::write(outside.join("secret.md"), b"x").unwrap();
        symlink(outside.join("secret.md"), fixture.join("abs.md")).unwrap();
        assert!(matches!(
            resolve_within(&fixture, "abs.md"),
            Err(PathCheckError::Escape)
        ));
        // Relative target outside the root, dangling (existence is not a
        // precondition for the escape classification).
        symlink("../outside-secret", fixture.join("rel.md")).unwrap();
        assert!(matches!(
            resolve_within(&fixture, "rel.md"),
            Err(PathCheckError::Escape)
        ));
        cleanup(&fixture);
        cleanup(&outside);
    }

    #[test]
    fn escape_via_intermediate_symlink() {
        let fixture = unique_dir("escape-intermediate");
        fs::create_dir_all(fixture.join("outside")).unwrap();
        fs::write(fixture.join("outside/f.md"), b"x").unwrap();
        // `..` from the linked directory escapes the root.
        symlink("..", fixture.join("up")).unwrap();
        assert!(matches!(
            resolve_within(&fixture, "up/outside/f.md"),
            Err(PathCheckError::Escape)
        ));
        cleanup(&fixture);
    }

    #[test]
    fn escape_via_dotdot() {
        let fixture = unique_dir("escape-dotdot");
        assert!(matches!(
            resolve_within(&fixture, "../x"),
            Err(PathCheckError::Escape)
        ));
        assert!(matches!(
            resolve_within(&fixture, "../../x"),
            Err(PathCheckError::Escape)
        ));
        // An escaping intermediate `..` behind an existing directory.
        fs::create_dir_all(fixture.join("sub")).unwrap();
        assert!(matches!(
            resolve_within(&fixture, "sub/../sub/../../x"),
            Err(PathCheckError::Escape)
        ));
        cleanup(&fixture);
    }

    #[test]
    fn escape_via_symlink_then_dotdot() {
        let fixture = unique_dir("escape-link-dotdot");
        fs::create_dir_all(fixture.join("sub")).unwrap();
        // The link resolves to a directory inside the root; its target
        // then walks out with `..`.
        symlink("../..", fixture.join("sub/up")).unwrap();
        assert!(matches!(
            resolve_within(&fixture, "sub/up/x"),
            Err(PathCheckError::Escape)
        ));
        cleanup(&fixture);
    }

    // --- Walk errors (§12.3) ---

    #[test]
    fn walk_symlink_loop_budget_exhausted() {
        let fixture = unique_dir("walk-loop");
        symlink("loop", fixture.join("loop")).unwrap();
        assert!(matches!(
            resolve_within(&fixture, "loop"),
            Err(PathCheckError::Walk(WalkError::Loop))
        ));
        // A two-link cycle is caught the same way.
        symlink("b", fixture.join("a")).unwrap();
        symlink("a", fixture.join("b")).unwrap();
        assert!(matches!(
            resolve_within(&fixture, "a"),
            Err(PathCheckError::Walk(WalkError::Loop))
        ));
        cleanup(&fixture);
    }

    #[test]
    #[cfg(unix)]
    fn walk_permission_error_on_intermediate() {
        use std::os::unix::fs::PermissionsExt;
        // Skip when the process is privileged: permissions do not apply.
        if is_privileged() {
            return;
        }
        let fixture = unique_dir("walk-perm");
        fs::create_dir_all(fixture.join("secret")).unwrap();
        fs::write(fixture.join("secret/f.md"), b"x").unwrap();
        fs::set_permissions(fixture.join("secret"), fs::Permissions::from_mode(0o000)).unwrap();
        let result = resolve_within(&fixture, "secret/f.md");
        fs::set_permissions(fixture.join("secret"), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(
            result,
            Err(PathCheckError::Walk(WalkError::Io(_)))
        ));
        cleanup(&fixture);
    }

    /// The effective user id, without a libc dependency: read it from the
    /// process status.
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

    #[test]
    fn walk_regular_file_as_intermediate_is_not_directory() {
        // A regular file in the middle of the recorded path is a walk
        // error, not absence: `lstat` of the full recorded path returns
        // ENOTDIR, an error rather than non-existence.
        let fixture = unique_dir("walk-notdir");
        fs::write(fixture.join("file.md"), b"x").unwrap();
        assert!(matches!(
            resolve_within(&fixture, "file.md/x"),
            Err(PathCheckError::Walk(WalkError::NotDirectory))
        ));
        cleanup(&fixture);
    }

    // --- Non-existence (§12.3) ---

    #[test]
    fn walk_missing_final_component_nonexistent() {
        let fixture = unique_dir("walk-missing-final");
        fs::create_dir_all(fixture.join("a")).unwrap();
        let resolution = resolve_within(&fixture, "a/absent.md").expect("resolves");
        assert_eq!(resolution, Resolution::Nonexistent);
        cleanup(&fixture);
    }

    // --- Full-resolution semantics across interior `..` (§12.3) ---

    #[test]
    fn walk_intermediate_symlink_then_dotdot_escapes() {
        // The walk is seeded from the raw recorded components: the lexical
        // canonical form of `a/../b.md` is `b.md`, but the recorded path's
        // full resolution walks through `a` first — and `a` pointing out
        // of the root escapes, even though a lexical walk of `b.md` would
        // have passed containment.
        let fixture = unique_dir("walk-dotdot-symlink-escape");
        fs::write(fixture.join("b.md"), b"content").unwrap();
        symlink("..", fixture.join("a")).unwrap();
        assert!(matches!(
            resolve_within(&fixture, "a/../b.md"),
            Err(PathCheckError::Escape)
        ));
        cleanup(&fixture);
    }

    #[test]
    fn walk_regular_file_before_dotdot_is_not_directory() {
        // A regular file in front of an interior `..` is physically
        // ENOTDIR — a walk error (§12.3), not the health of `b`.
        let fixture = unique_dir("walk-regular-before-dotdot");
        fs::write(fixture.join("a"), b"content").unwrap();
        fs::write(fixture.join("b"), b"content").unwrap();
        assert!(matches!(
            resolve_within(&fixture, "a/../b"),
            Err(PathCheckError::Walk(WalkError::NotDirectory))
        ));
        cleanup(&fixture);
    }

    #[test]
    fn walk_dotdot_after_missing_component_nonexistent() {
        // A missing component before an interior `..` means the recorded
        // path cannot exist (§12.3): the observation reports `missing`, not
        // the health of the lexically equivalent form.
        let fixture = unique_dir("walk-missing-before-dotdot");
        let resolution = resolve_within(&fixture, "a/../absent.md").expect("resolves");
        assert_eq!(resolution, Resolution::Nonexistent);
        cleanup(&fixture);
    }

    #[test]
    fn walk_missing_intermediate_nonexistent() {
        // A missing intermediate means everything below is absent; the
        // observation reports `missing`, not a filesystem error.
        let fixture = unique_dir("walk-missing-intermediate");
        let resolution = resolve_within(&fixture, "absent/f.md").expect("resolves");
        assert_eq!(resolution, Resolution::Nonexistent);
        cleanup(&fixture);
    }

    #[test]
    fn walk_dangling_intermediate_symlink_nonexistent() {
        let fixture = unique_dir("walk-dangling-intermediate");
        symlink("gone", fixture.join("link")).unwrap();
        let resolution = resolve_within(&fixture, "link/f.md").expect("resolves");
        assert_eq!(resolution, Resolution::Nonexistent);
        cleanup(&fixture);
    }

    // --- Exclusions (§12.3) ---

    fn assert_excluded(fixture: &Path, recorded: &str) {
        let target = resolve_within(fixture, recorded).expect("resolves");
        let Resolution::Target(target) = target else {
            panic!("{recorded} must resolve to a target");
        };
        assert!(
            is_excluded_target(fixture, &target),
            "{recorded} must be excluded"
        );
    }

    #[test]
    fn excluded_target_glossary_md() {
        let fixture = unique_dir("excluded-glossary");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(fixture.join(".draftsman/glossary.md"), b"x").unwrap();
        assert_excluded(&fixture, ".draftsman/./glossary.md");
        cleanup(&fixture);
    }

    #[test]
    fn excluded_target_governance_md() {
        let fixture = unique_dir("excluded-governance");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(fixture.join(".draftsman/governance.md"), b"x").unwrap();
        assert_excluded(&fixture, ".draftsman/governance.md");
        cleanup(&fixture);
    }

    #[test]
    fn excluded_target_manifest_json() {
        let fixture = unique_dir("excluded-manifest");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(fixture.join(".draftsman/manifest.json"), b"x").unwrap();
        assert_excluded(&fixture, ".draftsman//manifest.json");
        cleanup(&fixture);
    }

    #[test]
    fn excluded_target_under_staging() {
        let fixture = unique_dir("excluded-staging");
        fs::create_dir_all(fixture.join(".draftsman-staging/agent")).unwrap();
        fs::write(fixture.join(".draftsman-staging/agent/copy.md"), b"x").unwrap();
        assert_excluded(&fixture, ".draftsman-staging/agent/copy.md");
        cleanup(&fixture);
    }

    #[test]
    fn excluded_target_is_staging_dir() {
        let fixture = unique_dir("excluded-staging-dir");
        fs::create_dir_all(fixture.join(".draftsman-staging")).unwrap();
        assert_excluded(&fixture, ".draftsman-staging");
        cleanup(&fixture);
    }

    #[test]
    fn excluded_via_symlink_alias() {
        // The record resolves through a symlinked directory to a canonical
        // file: the resolved target is excluded.
        let fixture = unique_dir("excluded-alias");
        fs::create_dir_all(fixture.join(".draftsman")).unwrap();
        fs::write(fixture.join(".draftsman/glossary.md"), b"x").unwrap();
        symlink(".draftsman", fixture.join("a")).unwrap();
        assert_excluded(&fixture, "a/glossary.md");
        // A non-canonical file beneath the governance directory is not
        // excluded (the §12.3 exclusion list is exactly the three files
        // and the staging subtree).
        fs::write(fixture.join(".draftsman/other.md"), b"x").unwrap();
        let target = resolve_within(&fixture, "a/other.md").expect("resolves");
        let Resolution::Target(target) = target else {
            panic!("target expected");
        };
        assert!(!is_excluded_target(&fixture, &target));
        cleanup(&fixture);
    }

    // --- Uniqueness (§12.3, lexical-only) ---

    #[test]
    fn duplicate_canonical_forms_detected() {
        // The group members are named as recorded.
        let groups = duplicate_groups(&["a/b.md".to_string(), "a/./b.md".to_string()]);
        assert_eq!(
            groups,
            vec![vec!["a/b.md".to_string(), "a/./b.md".to_string()]]
        );
    }

    #[test]
    fn distinct_spellings_same_form_collide() {
        let groups = duplicate_groups(&["a/../b".to_string(), "b".to_string()]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), 2);
    }

    #[test]
    fn distinct_forms_do_not_collide() {
        let groups = duplicate_groups(&["a.md".to_string(), "b.md".to_string()]);
        assert!(groups.is_empty());
    }

    #[test]
    fn empty_form_groups_with_itself_only() {
        // The root-denoting form is one canonical form like any other.
        let groups = duplicate_groups(&[".".to_string(), "./".to_string(), "a".to_string()]);
        assert_eq!(groups, vec![vec![".".to_string(), "./".to_string()]]);
    }

    // --- Write-target resolution (§12.3's resolved target, write side) ---

    #[test]
    fn resolve_target_path_existing_components_resolved() {
        let fixture = unique_dir("target-existing");
        fs::create_dir_all(fixture.join("real")).unwrap();
        fs::write(fixture.join("real/f.md"), b"x").unwrap();
        symlink("real", fixture.join("alias")).unwrap();
        let target = resolve_target_path(&fixture, "alias/f.md").expect("resolves");
        assert_eq!(target, fixture.join("real/f.md"));
        cleanup(&fixture);
    }

    #[test]
    fn resolve_target_path_missing_tail_appended_lexically() {
        let fixture = unique_dir("target-missing-tail");
        let target = resolve_target_path(&fixture, "styles/Draftsman/R.yml").expect("resolves");
        assert_eq!(target, fixture.join("styles/Draftsman/R.yml"));
        // Interior `..` after a missing component is resolved lexically
        // against the resolved prefix.
        let target = resolve_target_path(&fixture, "absent/../x.md").expect("resolves");
        assert_eq!(target, fixture.join("x.md"));
        cleanup(&fixture);
    }

    #[test]
    fn resolve_target_path_interior_symlink_then_missing_tail() {
        let fixture = unique_dir("target-symlink-tail");
        fs::create_dir_all(fixture.join("real")).unwrap();
        symlink("real", fixture.join("alias")).unwrap();
        let target = resolve_target_path(&fixture, "alias/sub/R.yml").expect("resolves");
        assert_eq!(target, fixture.join("real/sub/R.yml"));
        cleanup(&fixture);
    }

    #[test]
    fn resolve_target_path_escape_and_walk_errors_match_the_walk() {
        let fixture = unique_dir("target-errors");
        symlink("..", fixture.join("up")).unwrap();
        assert!(matches!(
            resolve_target_path(&fixture, "up/out.md"),
            Err(PathCheckError::Escape)
        ));
        fs::write(fixture.join("file.md"), b"x").unwrap();
        assert!(matches!(
            resolve_target_path(&fixture, "file.md/x"),
            Err(PathCheckError::Walk(WalkError::NotDirectory))
        ));
        symlink("loop", fixture.join("loop")).unwrap();
        assert!(matches!(
            resolve_target_path(&fixture, "loop"),
            Err(PathCheckError::Walk(WalkError::Loop))
        ));
        cleanup(&fixture);
    }

    #[test]
    fn resolve_target_path_final_regular_file() {
        let fixture = unique_dir("target-final");
        fs::write(fixture.join("f.md"), b"x").unwrap();
        let target = resolve_target_path(&fixture, "f.md").expect("resolves");
        assert_eq!(target, fixture.join("f.md"));
        cleanup(&fixture);
    }

    // --- Styles path (§12.3, §13.2's mirror rule) ---

    fn resolved_target(fixture: &Path, recorded: &str) -> PathBuf {
        match resolve_within(fixture, recorded).expect("resolves") {
            Resolution::Target(target) => target,
            Resolution::Nonexistent => panic!("{recorded} resolved to a nonexistent target"),
        }
    }

    #[test]
    fn styles_path_into_staging_rejected() {
        let fixture = unique_dir("styles-staging");
        fs::create_dir_all(fixture.join(".draftsman-staging/styles")).unwrap();
        let target = resolved_target(&fixture, ".draftsman-staging/styles");
        assert_eq!(
            styles_path_violation(&fixture, &target),
            Some(StylesPathViolation::StagingDirectory)
        );
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_into_draftsman_rejected() {
        let fixture = unique_dir("styles-draftsman");
        fs::create_dir_all(fixture.join(".draftsman/styles")).unwrap();
        let target = resolved_target(&fixture, ".draftsman/styles");
        assert_eq!(
            styles_path_violation(&fixture, &target),
            Some(StylesPathViolation::GovernanceDirectory)
        );
        // At the governance directory itself is also a violation.
        let target = resolved_target(&fixture, ".draftsman");
        assert_eq!(
            styles_path_violation(&fixture, &target),
            Some(StylesPathViolation::GovernanceDirectory)
        );
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_to_root_itself_rejected() {
        let fixture = unique_dir("styles-root");
        let target = resolved_target(&fixture, ".");
        assert_eq!(
            styles_path_violation(&fixture, &target),
            Some(StylesPathViolation::ProjectRoot)
        );
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_out_of_root_is_escape() {
        let fixture = unique_dir("styles-escape");
        assert!(matches!(
            resolve_within(&fixture, "../outside-styles"),
            Err(PathCheckError::Escape)
        ));
        cleanup(&fixture);
    }

    #[test]
    fn styles_path_valid_resolves() {
        let fixture = unique_dir("styles-valid");
        fs::create_dir_all(fixture.join("styles")).unwrap();
        let target = resolved_target(&fixture, "styles");
        assert_eq!(styles_path_violation(&fixture, &target), None);
        cleanup(&fixture);
    }
}
