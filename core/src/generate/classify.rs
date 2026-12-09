//! The normative artefact state machine (§11.8, §12.3, §12.4): a pure
//! classification over the record's expectations, the file's presence and
//! content, and the regenerated-content hash. Filesystem effects are
//! applied by the engine's action phase, so every row is independently
//! testable.
//!
//! Classification order is normative: file absence first, then the
//! lstat/non-regular rule, then hash comparisons. Obsolete classification
//! preempts the table only in the §13.2 Vale removal flows; unknown kinds —
//! and supported-kind records outside the intended output set, which an
//! ordinary generation reports as leftovers — bypass the state machine
//! entirely with the cheap vocabulary.

use draftsman_core::manifest::sha256_hex;

/// The artefact state vocabulary (§11.8, §11.9, Appendix B.3): the full
/// state machine for supported kinds in the intended output set, the cheap
/// vocabulary (`match`, `changed`) for unknown kinds and supported-kind
/// leftovers, and the additive `non-regular` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Missing,
    Current,
    Stale,
    Modified,
    NonRegular,
    Match,
    Changed,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Missing => "missing",
            State::Current => "current",
            State::Stale => "stale",
            State::Modified => "modified",
            State::NonRegular => "non-regular",
            State::Match => "match",
            State::Changed => "changed",
        }
    }
}

/// The action vocabulary (Appendix B.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    None,
    Created,
    Updated,
    Removed,
    Retained,
    Blocked,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::None => "none",
            Action::Created => "created",
            Action::Updated => "updated",
            Action::Removed => "removed",
            Action::Retained => "retained",
            Action::Blocked => "blocked",
        }
    }
}

/// One classification result: the state and action an artefact is
/// reported with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Classification {
    pub state: State,
    pub action: Action,
}

impl Classification {
    fn new(state: State, action: Action) -> Classification {
        Classification { state, action }
    }
}

/// The effect a classification has on the manifest record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestEffect {
    /// The record is kept verbatim (unchanged, conflict-retained, blocked,
    /// or of an unknown kind).
    KeepVerbatim,
    /// The record is dropped by a §13.2 Vale removal flow (a hash-matching
    /// file under discontinuation or changed-path reconciliation, or an
    /// absent record under discontinuation).
    Drop,
    /// The record is updated to the new expected hash (a stale
    /// regeneration) — the record is constructed fresh from its known
    /// fields (§12.2, §15.1).
    Update { expected_hash: String },
    /// A fresh record is written with the regenerated hash (a created
    /// artefact).
    Write { expected_hash: String },
}

/// The file's presence at an artefact path, under lstat semantics,
/// observed after the containment walk (§11.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilePresence {
    Absent,
    NonRegular,
    Regular,
}

/// Classifies a supported-kind record that is in the intended output set
/// (§11.8's table, in order: file absence first, then lstat, then hashes).
///
/// `bytes` is the file's content when the presence is `Regular` (read by
/// the engine before classification; a read failure aborts the run before
/// any write, so no classification is produced for an unreadable file).
pub fn classify_in_set(
    expected_hash: &str,
    regen_hash: &str,
    presence: FilePresence,
    bytes: Option<&[u8]>,
) -> (Classification, ManifestEffect) {
    match presence {
        FilePresence::Absent => (
            Classification::new(State::Missing, Action::Created),
            ManifestEffect::Write {
                expected_hash: regen_hash.to_string(),
            },
        ),
        FilePresence::NonRegular => (
            Classification::new(State::NonRegular, Action::Blocked),
            ManifestEffect::KeepVerbatim,
        ),
        FilePresence::Regular => {
            let file_hash = sha256_hex(bytes.expect("regular presence carries bytes"));
            if file_hash == expected_hash && regen_hash == expected_hash {
                (
                    Classification::new(State::Current, Action::None),
                    ManifestEffect::KeepVerbatim,
                )
            } else if file_hash == expected_hash {
                (
                    Classification::new(State::Stale, Action::Updated),
                    ManifestEffect::Update {
                        expected_hash: regen_hash.to_string(),
                    },
                )
            } else {
                // A recorded artefact whose content differs from the
                // recorded hash is a conflict, whatever a regeneration
                // would produce now: a byte-equal file is not adopted
                // (§11.8).
                (
                    Classification::new(State::Modified, Action::Retained),
                    ManifestEffect::KeepVerbatim,
                )
            }
        }
    }
}

/// Classifies a supported-kind record that is **not** in the intended
/// output set, for the §13.2 Vale removal flows only (discontinuation and
/// changed-path reconciliation): obsolete, regardless of hash
/// classification (§11.8, §12.4). `H_regen` does not exist for an obsolete
/// artefact. Obsolete classification preempts the state-machine table.
/// Ordinary generation never removes artefacts: it reports a supported-kind
/// record outside the intended set as a leftover with the cheap vocabulary.
pub fn classify_obsolete(
    expected_hash: &str,
    presence: FilePresence,
    bytes: Option<&[u8]>,
) -> (Classification, ManifestEffect) {
    match presence {
        // The lstat/non-regular rule preempts obsolete handling: the file
        // is never removed or hash-classified.
        FilePresence::NonRegular => (
            Classification::new(State::NonRegular, Action::Blocked),
            ManifestEffect::KeepVerbatim,
        ),
        // No content comparison: the record is dropped and the artefact
        // reported `removed` with state `missing`.
        FilePresence::Absent => (
            Classification::new(State::Missing, Action::Removed),
            ManifestEffect::Drop,
        ),
        FilePresence::Regular => {
            let file_hash = sha256_hex(bytes.expect("regular presence carries bytes"));
            if file_hash == expected_hash {
                // Removal only when the content still matches the recorded
                // hash (§12.4); the reported state is the pre-removal
                // classification, which is `current`.
                (
                    Classification::new(State::Current, Action::Removed),
                    ManifestEffect::Drop,
                )
            } else {
                (
                    Classification::new(State::Modified, Action::Retained),
                    ManifestEffect::KeepVerbatim,
                )
            }
        }
    }
}

/// Classifies a record that bypasses the state machine (§11.8): an
/// unknown-kind record, or a supported-kind record outside the intended
/// output set (an ordinary generation's leftover). It reports `action:
/// none` and the cheap vocabulary, with no obsolete handling and no
/// state-machine hash comparison. The record is preserved verbatim,
/// including unknown fields.
pub fn classify_cheap(
    expected_hash: &str,
    presence: FilePresence,
    bytes: Option<&[u8]>,
) -> (Classification, ManifestEffect) {
    let classification = match presence {
        FilePresence::Absent => Classification::new(State::Missing, Action::None),
        FilePresence::NonRegular => Classification::new(State::NonRegular, Action::None),
        FilePresence::Regular => {
            let file_hash = sha256_hex(bytes.expect("regular presence carries bytes"));
            if file_hash == expected_hash {
                Classification::new(State::Match, Action::None)
            } else {
                Classification::new(State::Changed, Action::None)
            }
        }
    };
    (classification, ManifestEffect::KeepVerbatim)
}

/// Classifies an intended-but-unrecorded path (§11.8): no record at that
/// canonical path, of any kind.
pub fn classify_intended_unrecorded(
    regen_hash: &str,
    presence: FilePresence,
) -> (Classification, ManifestEffect) {
    match presence {
        FilePresence::Absent => (
            Classification::new(State::Missing, Action::Created),
            ManifestEffect::Write {
                expected_hash: regen_hash.to_string(),
            },
        ),
        // An occupied path is never adopted by comparing content: an
        // occupant -- including one whose bytes equal the regenerated
        // output -- is blocked with the state that applies once the path
        // is clear (`missing`) (§11.8).
        FilePresence::NonRegular | FilePresence::Regular => (
            Classification::new(State::Missing, Action::Blocked),
            ManifestEffect::KeepVerbatim,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH_A: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const HASH_B: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const BYTES_A: &[u8] = b"";
    const BYTES_B: &[u8] = b"abc";

    // --- In-set rows (§11.8's table) ---

    #[test]
    fn missing_row_absent_file() {
        let (classification, effect) = classify_in_set(HASH_A, HASH_B, FilePresence::Absent, None);
        assert_eq!(classification.state, State::Missing);
        assert_eq!(classification.action, Action::Created);
        assert_eq!(
            effect,
            ManifestEffect::Write {
                expected_hash: HASH_B.to_string()
            }
        );
    }

    #[test]
    fn current_row_untouched() {
        let (classification, effect) =
            classify_in_set(HASH_A, HASH_A, FilePresence::Regular, Some(BYTES_A));
        assert_eq!(classification.state, State::Current);
        assert_eq!(classification.action, Action::None);
        assert_eq!(effect, ManifestEffect::KeepVerbatim);
    }

    #[test]
    fn stale_row_regen_differs() {
        let (classification, effect) =
            classify_in_set(HASH_A, HASH_B, FilePresence::Regular, Some(BYTES_A));
        assert_eq!(classification.state, State::Stale);
        assert_eq!(classification.action, Action::Updated);
        assert_eq!(
            effect,
            ManifestEffect::Update {
                expected_hash: HASH_B.to_string()
            }
        );
    }

    #[test]
    fn modified_row_conflict() {
        // The file matches neither expectation: never overwritten or
        // removed.
        let file_bytes = b"user edit";
        let file_hash = sha256_hex(file_bytes);
        assert_ne!(file_hash, HASH_A);
        assert_ne!(file_hash, HASH_B);
        let (classification, effect) =
            classify_in_set(HASH_A, HASH_B, FilePresence::Regular, Some(file_bytes));
        assert_eq!(classification.state, State::Modified);
        assert_eq!(classification.action, Action::Retained);
        assert_eq!(effect, ManifestEffect::KeepVerbatim);
    }

    #[test]
    fn modified_row_byte_equal_to_regen_is_conflict() {
        // file == H_regen ≠ H_expected: a byte-equal edit is a conflict,
        // not an adoption; the record is kept and the file is untouched.
        let (classification, effect) =
            classify_in_set(HASH_A, HASH_B, FilePresence::Regular, Some(BYTES_B));
        assert_eq!(classification.state, State::Modified);
        assert_eq!(classification.action, Action::Retained);
        assert_eq!(effect, ManifestEffect::KeepVerbatim);
    }

    // --- Ordering rules (§11.8) ---

    #[test]
    fn file_absence_preempts_hash_comparison() {
        // An absent file on a would-be-modified record classifies
        // `missing`, not `modified`.
        let (classification, _) = classify_in_set(HASH_B, HASH_A, FilePresence::Absent, None);
        assert_eq!(classification.state, State::Missing);
        assert_eq!(classification.action, Action::Created);
    }

    #[test]
    fn non_regular_preempts_hash_and_recreate() {
        let (classification, effect) =
            classify_in_set(HASH_A, HASH_B, FilePresence::NonRegular, None);
        assert_eq!(classification.state, State::NonRegular);
        assert_eq!(classification.action, Action::Blocked);
        assert_eq!(effect, ManifestEffect::KeepVerbatim);
    }

    // --- Obsolete preemption (§11.8, §12.4) ---

    #[test]
    fn obsolete_preempts_table_hash_match_removed_state_current() {
        // A hash-matching obsolete file is removed; the reported state is
        // the pre-removal classification, which is `current`.
        let (classification, effect) =
            classify_obsolete(HASH_A, FilePresence::Regular, Some(BYTES_A));
        assert_eq!(classification.state, State::Current);
        assert_eq!(classification.action, Action::Removed);
        assert_eq!(effect, ManifestEffect::Drop);
    }

    #[test]
    fn obsolete_modified_retained_conflict_state_modified() {
        let (classification, effect) =
            classify_obsolete(HASH_A, FilePresence::Regular, Some(BYTES_B));
        assert_eq!(classification.state, State::Modified);
        assert_eq!(classification.action, Action::Retained);
        assert_eq!(effect, ManifestEffect::KeepVerbatim);
    }

    #[test]
    fn obsolete_absent_record_dropped_removed_state_missing() {
        // No content comparison for an absent obsolete record.
        let (classification, effect) = classify_obsolete(HASH_A, FilePresence::Absent, None);
        assert_eq!(classification.state, State::Missing);
        assert_eq!(classification.action, Action::Removed);
        assert_eq!(effect, ManifestEffect::Drop);
    }

    #[test]
    fn obsolete_non_regular_blocked_state_non_regular_record_kept() {
        let (classification, effect) = classify_obsolete(HASH_A, FilePresence::NonRegular, None);
        assert_eq!(classification.state, State::NonRegular);
        assert_eq!(classification.action, Action::Blocked);
        assert_eq!(effect, ManifestEffect::KeepVerbatim);
    }

    #[test]
    fn obsolete_ignores_h_regen() {
        // Obsolete classification does not use `H_regen`, which does not
        // exist for it: a file matching the regenerated content but not
        // the record is still a conflict, not an adoption.
        let (classification, effect) =
            classify_obsolete(HASH_A, FilePresence::Regular, Some(BYTES_B));
        assert_eq!(classification.state, State::Modified);
        assert_eq!(classification.action, Action::Retained);
        assert_eq!(effect, ManifestEffect::KeepVerbatim);
    }

    // --- Unknown kinds bypass (§11.8) ---

    #[test]
    fn unknown_kind_bypasses_state_machine_match() {
        let (classification, effect) = classify_cheap(HASH_A, FilePresence::Regular, Some(BYTES_A));
        assert_eq!(classification.state, State::Match);
        assert_eq!(classification.action, Action::None);
        assert_eq!(effect, ManifestEffect::KeepVerbatim);
    }

    #[test]
    fn unknown_kind_bypasses_changed() {
        let (classification, _) = classify_cheap(HASH_B, FilePresence::Regular, Some(BYTES_A));
        assert_eq!(classification.state, State::Changed);
        assert_eq!(classification.action, Action::None);
    }

    #[test]
    fn unknown_kind_bypasses_missing() {
        let (classification, _) = classify_cheap(HASH_A, FilePresence::Absent, None);
        assert_eq!(classification.state, State::Missing);
        assert_eq!(classification.action, Action::None);
    }

    #[test]
    fn unknown_kind_non_regular_action_none_state_non_regular_with_warning() {
        let (classification, _) = classify_cheap(HASH_A, FilePresence::NonRegular, None);
        assert_eq!(classification.state, State::NonRegular);
        assert_eq!(classification.action, Action::None);
    }

    // --- Intended-but-unrecorded paths (§11.8) ---

    #[test]
    fn intended_unrecorded_absent_created() {
        let (classification, effect) = classify_intended_unrecorded(HASH_B, FilePresence::Absent);
        assert_eq!(classification.state, State::Missing);
        assert_eq!(classification.action, Action::Created);
        assert_eq!(
            effect,
            ManifestEffect::Write {
                expected_hash: HASH_B.to_string()
            }
        );
    }

    #[test]
    fn intended_unrecorded_occupied_blocked_state_missing_unowned_path() {
        let (classification, _) = classify_intended_unrecorded(HASH_B, FilePresence::NonRegular);
        assert_eq!(classification.state, State::Missing);
        assert_eq!(classification.action, Action::Blocked);
    }

    #[test]
    fn intended_unrecorded_occupied_blocked_state_missing() {
        // Any regular occupant is blocked once the path is occupied; no
        // content comparison can establish ownership.
        let (classification, effect) = classify_intended_unrecorded(HASH_B, FilePresence::Regular);
        assert_eq!(classification.state, State::Missing);
        assert_eq!(classification.action, Action::Blocked);
        assert_eq!(effect, ManifestEffect::KeepVerbatim);
    }

    #[test]
    fn intended_unrecorded_occupied_and_non_regular_blocked_identically() {
        // No content and no file-type exception: both presences yield the
        // same classification and manifest effect.
        assert_eq!(
            classify_intended_unrecorded(HASH_B, FilePresence::Regular),
            classify_intended_unrecorded(HASH_B, FilePresence::NonRegular)
        );
    }

    #[test]
    fn intended_unrecorded_byte_difference_blocked() {
        let (classification, _) = classify_intended_unrecorded(HASH_B, FilePresence::Regular);
        assert_eq!(classification.state, State::Missing);
        assert_eq!(classification.action, Action::Blocked);
    }
}
