//! Term-multiset comparison for the verification operation (architecture
//! §9.3): the parsed-term multisets over every A.5 parsed position —
//! canonical terms, aliases, deprecated old and replacement parts, historical
//! items — keyed by the owning entry's canonical term, compared for identity
//! and count per entry.
//!
//! The module lives inside the glossary engine because it reduces each
//! position with the A.4 identity pipeline and extracts positions with term
//! extraction; nothing internal is newly exposed. The command layer consumes
//! the public result types only.

use std::collections::{BTreeMap, BTreeSet};

use super::identity::{IdentityKey, identity_key};
use super::items;
use super::model::{GlossaryDocument, TermRole};

/// One identity-level count change inside a role multiset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityChange {
    /// The identity whose count changed.
    pub identity: IdentityKey,
    /// How many occurrences the edit added (authoritative − staged).
    pub added: u32,
    /// How many occurrences the edit removed (staged − authoritative).
    pub removed: u32,
}

/// One (entry, role) multiset mismatch between the staged pre-edit copy and
/// the authoritative glossary (§9.3). There is one delta per mismatching
/// (entry, role) pair, carrying every identity-level count change of that
/// multiset.
///
/// The canonical term of an entry is the entry key itself and carries no role
/// multiset, so an entry-level delta — an entry added or removed, which
/// includes a canonical-term rename — is reported with the canonical role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermDelta {
    /// The owning entry's canonical identity key.
    pub entry_key: IdentityKey,
    /// The role whose multiset changed.
    pub role: TermRole,
    /// The identity-level changes, in ascending identity order.
    pub changes: Vec<IdentityChange>,
}

/// An identity key → count multiset for one role of one entry.
type Multiset = BTreeMap<IdentityKey, u32>;

/// The role multisets of one entry.
#[derive(Debug, Default)]
struct RoleMultisets {
    alias: Multiset,
    deprecated_old: Multiset,
    deprecated_replacement: Multiset,
    historical: Multiset,
}

impl RoleMultisets {
    fn multiset(&mut self, role: TermRole) -> &mut Multiset {
        match role {
            // The canonical term is the entry key itself; it is never stored
            // as a role multiset (§9.3).
            TermRole::Canonical => unreachable!("the canonical term is the entry key"),
            TermRole::Alias => &mut self.alias,
            TermRole::DeprecatedOld => &mut self.deprecated_old,
            TermRole::DeprecatedReplacement => &mut self.deprecated_replacement,
            TermRole::Historical => &mut self.historical,
        }
    }

    /// The four role multisets with their roles, in a fixed order.
    fn roles(&self) -> [(TermRole, &Multiset); 4] {
        [
            (TermRole::Alias, &self.alias),
            (TermRole::DeprecatedOld, &self.deprecated_old),
            (
                TermRole::DeprecatedReplacement,
                &self.deprecated_replacement,
            ),
            (TermRole::Historical, &self.historical),
        ]
    }
}

/// Reduces one document to entry key → per-role multisets. Every A.5 parsed
/// position participates through term extraction; each is reduced to its A.4
/// identity key, so identity-equal respellings are the same identity.
fn side_multisets(document: &GlossaryDocument) -> BTreeMap<IdentityKey, RoleMultisets> {
    let mut sides: BTreeMap<IdentityKey, RoleMultisets> = BTreeMap::new();
    // The canonical term of each entry is the entry key (§9.3).
    for entry in &document.entries {
        sides.entry(identity_key(&entry.canonical_raw)).or_default();
    }
    for position in &items::extract(document).positions {
        // The canonical term is the entry key itself, never a role multiset.
        if position.role == TermRole::Canonical {
            continue;
        }
        let entry_key = identity_key(&document.entries[position.entry_index].canonical_raw);
        let identity = identity_key(&position.raw);
        let entry = sides.entry(entry_key).or_default();
        *entry.multiset(position.role).entry(identity).or_insert(0) += 1;
    }
    sides
}

/// Compares the staged pre-edit copy against the authoritative glossary
/// (§9.3): entry-key set deltas first conceptually, then per-entry per-role
/// multiset deltas. The returned deltas are ordered by entry key, then by the
/// fixed role order — a deterministic entry order for the reported findings.
/// Delta direction is report-only: `added` counts what the edit added
/// (authoritative − staged), `removed` what it removed.
pub fn compare_term_multisets(
    staged: &GlossaryDocument,
    authoritative: &GlossaryDocument,
) -> Vec<TermDelta> {
    let staged_side = side_multisets(staged);
    let authoritative_side = side_multisets(authoritative);

    let keys: BTreeSet<&IdentityKey> = staged_side
        .keys()
        .chain(authoritative_side.keys())
        .collect();
    let mut deltas = Vec::new();
    for key in keys {
        match (staged_side.get(key), authoritative_side.get(key)) {
            (Some(staged_entry), Some(authoritative_entry)) => {
                for ((role, staged_multiset), (_, authoritative_multiset)) in staged_entry
                    .roles()
                    .into_iter()
                    .zip(authoritative_entry.roles())
                {
                    if let Some(delta) =
                        compare_multiset(key, role, staged_multiset, authoritative_multiset)
                    {
                        deltas.push(delta);
                    }
                }
            }
            (None, Some(_)) | (Some(_), None) => {
                // Entry-level delta: the entry key is present in exactly one
                // side — an entry added or removed by the edit (which
                // includes a canonical-term rename).
                let added = authoritative_side.contains_key(key);
                deltas.push(TermDelta {
                    entry_key: key.clone(),
                    role: TermRole::Canonical,
                    changes: vec![IdentityChange {
                        identity: key.clone(),
                        added: u32::from(added),
                        removed: u32::from(!added),
                    }],
                });
            }
            (None, None) => unreachable!("the key came from one of the two sides"),
        }
    }
    deltas
}

/// The (entry, role) delta for two multisets, or `None` when they are equal.
fn compare_multiset(
    entry_key: &IdentityKey,
    role: TermRole,
    staged: &Multiset,
    authoritative: &Multiset,
) -> Option<TermDelta> {
    let identities: BTreeSet<&IdentityKey> = staged.keys().chain(authoritative.keys()).collect();
    let mut changes = Vec::new();
    for identity in identities {
        let staged_count = staged.get(identity).copied().unwrap_or(0);
        let authoritative_count = authoritative.get(identity).copied().unwrap_or(0);
        if authoritative_count != staged_count {
            changes.push(IdentityChange {
                identity: identity.clone(),
                added: authoritative_count.saturating_sub(staged_count),
                removed: staged_count.saturating_sub(authoritative_count),
            });
        }
    }
    if changes.is_empty() {
        None
    } else {
        Some(TermDelta {
            entry_key: entry_key.clone(),
            role,
            changes,
        })
    }
}

/// The heading line of each entry, keyed by the entry's canonical identity
/// key (§9.3: `IDENTITY_DELTA` findings carry the affected entry's
/// authoritative heading line when identifiable).
pub fn entry_heading_lines(document: &GlossaryDocument) -> BTreeMap<IdentityKey, u32> {
    document
        .entries
        .iter()
        .map(|entry| (identity_key(&entry.canonical_raw), entry.heading_line))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses glossary source into a document. Comparison is a pure
    /// post-parse operation, so fixtures need not pass the parse gate.
    fn document(source: &str) -> GlossaryDocument {
        let outcome = super::super::parse_glossary(source.as_bytes());
        outcome.document.expect("valid UTF-8 parses")
    }

    /// The base fixture: one entry with one position of each role.
    const BASE: &str = "\
## API Gateway

### Definition

The service that fronts internal HTTP APIs.

### Aliases

- Gateway
- API Front Door

### Deprecated

- API Front Door → API Gateway

### Historical

- API Frontdoor
";

    fn deltas(staged: &str, authoritative: &str) -> Vec<TermDelta> {
        compare_term_multisets(&document(staged), &document(authoritative))
    }

    fn identity(term: &str) -> IdentityKey {
        identity_key(term)
    }

    // --- the §9.3 consequence table, row by row ---

    #[test]
    fn compare_term_multisets_returns_empty_for_identical_documents() {
        assert!(deltas(BASE, BASE).is_empty());
    }

    #[test]
    fn reordering_within_a_single_list_passes() {
        let reordered = BASE.replace(
            "- Gateway\n- API Front Door\n",
            "- API Front Door\n- Gateway\n",
        );
        assert!(deltas(&reordered, BASE).is_empty());
    }

    #[test]
    fn identity_preserving_respelling_passes() {
        // Extra internal and surrounding whitespace is the same identity
        // (A.4: trim, then collapse internal White_Space runs to U+0020).
        let respelled = BASE.replace("- Gateway\n", "-\t Gateway \n");
        assert!(deltas(&respelled, BASE).is_empty());
    }

    #[test]
    fn case_change_is_a_delta() {
        let changed = BASE.replace("- Gateway\n", "- gateway\n");
        let result = deltas(&changed, BASE);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].role, TermRole::Alias);
        assert_eq!(result[0].changes.len(), 2);
    }

    #[test]
    fn a_single_identity_change_at_any_position_is_a_delta() {
        // Canonical term.
        let changed = BASE.replace("## API Gateway\n", "## API Endpoint\n");
        let result = deltas(&changed, BASE);
        assert_eq!(
            result.len(),
            2,
            "the old entry key disappears, the new appears"
        );
        for delta in &result {
            assert_eq!(delta.role, TermRole::Canonical);
        }
        // Alias.
        let changed = BASE.replace("- Gateway\n", "- Gateway Main\n");
        assert_eq!(deltas(&changed, BASE).len(), 1);
        // Deprecated single form: the old part is identity-equal on both
        // sides, so only the replacement multiset changes.
        let with_single_form =
            BASE.replace("- API Front Door → API Gateway\n", "- API Front Door\n");
        let result = deltas(&with_single_form, BASE);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].role, TermRole::DeprecatedReplacement);
        // Deprecated old part.
        let changed = BASE.replace(
            "- API Front Door → API Gateway\n",
            "- API Front Gate → API Gateway\n",
        );
        let result = deltas(&changed, BASE);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].role, TermRole::DeprecatedOld);
        // Deprecated replacement part.
        let changed = BASE.replace(
            "- API Front Door → API Gateway\n",
            "- API Front Door → API Gateway Service\n",
        );
        let result = deltas(&changed, BASE);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].role, TermRole::DeprecatedReplacement);
        // Historical item.
        let changed = BASE.replace("- API Frontdoor\n", "- API Front Door Old\n");
        let result = deltas(&changed, BASE);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].role, TermRole::Historical);
    }

    #[test]
    fn a_cross_position_move_within_one_entry_is_a_delta() {
        // The alias `Gateway` becomes the `Deprecated` old part: both roles'
        // multisets change.
        let moved = BASE
            .replace("- Gateway\n- API Front Door\n", "- API Front Door\n")
            .replace(
                "- API Front Door → API Gateway\n",
                "- Gateway → API Gateway\n",
            );
        let result = deltas(&moved, BASE);
        assert_eq!(result.len(), 2);
        let roles: Vec<TermRole> = result.iter().map(|d| d.role).collect();
        assert!(roles.contains(&TermRole::Alias));
        assert!(roles.contains(&TermRole::DeprecatedOld));
    }

    #[test]
    fn a_cross_entry_move_at_the_same_position_is_a_delta() {
        // The alias `Gateway` moves from entry 1's `Aliases` to entry 2's:
        // per-entry keying catches what a global multiset would miss.
        let second = "## Service Mesh\n\n### Definition\n\nThe mesh that governs service-to-service traffic.\n\n### Aliases\n\n- Mesh\n";
        let moved = format!(
            "{}{}",
            BASE.replace("- Gateway\n- API Front Door\n", "- API Front Door\n"),
            second.replace("- Mesh\n", "- Mesh\n- Gateway\n")
        );
        let both = format!("{BASE}{second}");
        let result = deltas(&moved, &both);
        assert_eq!(result.len(), 2);
        let entry_keys: Vec<&IdentityKey> = result.iter().map(|d| &d.entry_key).collect();
        assert!(entry_keys.contains(&&identity("API Gateway")));
        assert!(entry_keys.contains(&&identity("Service Mesh")));
        for delta in &result {
            assert_eq!(delta.role, TermRole::Alias);
        }
    }

    #[test]
    fn removing_a_duplicate_item_is_a_delta() {
        let duplicated = BASE.replace("- Gateway\n", "- Gateway\n- Gateway\n");
        let result = deltas(&duplicated, BASE);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].role, TermRole::Alias);
        assert_eq!(
            result[0].changes,
            vec![IdentityChange {
                identity: identity("Gateway"),
                added: 0,
                removed: 1,
            }]
        );
    }

    #[test]
    fn adding_or_removing_a_whole_entry_is_a_delta() {
        let extra = format!(
            "{BASE}## Service Mesh\n\n### Definition\n\nThe mesh that governs service-to-service traffic.\n"
        );
        let result = deltas(&extra, BASE);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].role, TermRole::Canonical);
        assert_eq!(result[0].entry_key, identity("Service Mesh"));
        assert_eq!(
            result[0].changes,
            vec![IdentityChange {
                identity: identity("Service Mesh"),
                added: 0,
                removed: 1,
            }]
        );
        // The reverse direction: the entry is added by the edit.
        let result = deltas(BASE, &extra);
        assert_eq!(result[0].changes[0].added, 1);
        assert_eq!(result[0].changes[0].removed, 0);
    }

    #[test]
    fn an_alias_promoted_to_a_new_entry_is_a_delta() {
        // The alias `Gateway` is removed from entry 1 and a new entry is
        // created with that canonical term: both effects.
        let promoted = format!(
            "{}{}",
            BASE.replace("- Gateway\n- API Front Door\n", "- API Front Door\n"),
            "## Gateway\n\n### Definition\n\nThe gateway of the API surface.\n"
        );
        let result = deltas(&promoted, BASE);
        assert_eq!(result.len(), 2);
        assert!(
            result
                .iter()
                .any(|d| d.role == TermRole::Alias && d.entry_key == identity("API Gateway"))
        );
        assert!(
            result
                .iter()
                .any(|d| d.role == TermRole::Canonical && d.entry_key == identity("Gateway"))
        );
    }

    // --- the delta contracts ---

    #[test]
    fn deltas_report_direction_as_added_and_removed_counts() {
        // The edit added one occurrence of the alias.
        let added = BASE.replace("- Gateway\n", "- Gateway\n- Gateway\n");
        let result = deltas(BASE, &added);
        assert_eq!(
            result[0].changes,
            vec![IdentityChange {
                identity: identity("Gateway"),
                added: 1,
                removed: 0,
            }]
        );
    }

    #[test]
    fn one_delta_per_entry_and_role() {
        // Two alias identities are replaced by two others in one entry's
        // `Aliases` list: one delta for the (entry, role) pair, carrying all
        // four identity-level changes (two removals, two additions).
        let changed = BASE.replace("- Gateway\n", "- Gateway Main\n");
        let changed = changed.replace("- API Front Door\n", "- Front Door\n");
        let result = deltas(&changed, BASE);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].role, TermRole::Alias);
        assert_eq!(result[0].changes.len(), 4);
        let added: usize = result[0]
            .changes
            .iter()
            .map(|c| usize::from(c.added > 0))
            .sum();
        let removed: usize = result[0]
            .changes
            .iter()
            .map(|c| usize::from(c.removed > 0))
            .sum();
        assert_eq!(added, 2);
        assert_eq!(removed, 2);
    }

    #[test]
    fn entry_keys_use_the_a4_identity_pipeline() {
        // Whitespace differences and NFC composition are the same entry key;
        // case is significant.
        let respelled = BASE.replace("## API Gateway\n", "## \u{00A0}API  Gateway\t\n");
        assert!(deltas(&respelled, BASE).is_empty());
        // Decomposed (NFD) and precomposed spellings share one key under NFC.
        let decomposed = "## Cafe\u{0301} Latte\n\n### Definition\n\nText.\n";
        let composed = "## Caf\u{00E9} Latte\n\n### Definition\n\nText.\n";
        assert!(deltas(decomposed, composed).is_empty());
        assert_ne!(identity("API"), identity("api"));
    }

    #[test]
    fn entry_heading_lines_key_entries_by_their_canonical_identity() {
        let lines = entry_heading_lines(&document(BASE));
        assert_eq!(lines.get(&identity("API Gateway")), Some(&1));
    }
}
