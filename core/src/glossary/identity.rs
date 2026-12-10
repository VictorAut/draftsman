//! Term identity (architecture A.4): NFC → trim → whitespace collapse,
//! case-sensitive comparison, ASCII case folding for case-insensitive
//! comparisons.

use unicode_normalization::UnicodeNormalization;

/// The identity key of a term position: the result of the A.4 pipeline in
/// order — NFC, trim, collapse internal whitespace runs to U+0020.
/// Comparison is case-sensitive.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IdentityKey(pub String);

/// The folded key: the identity key with ASCII lowercase mapping applied,
/// character by character. Used only for case-insensitive comparisons (the
/// A.4 case-variant rule and the A.2 near-miss warning). Non-ASCII case
/// variants (`é`/`É`, `ß`/`ẞ`, `Σ`/`σ`) stay distinct.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FoldedKey(pub String);

/// Applies the A.4 identity pipeline to raw term text.
pub fn identity_key(raw: &str) -> IdentityKey {
    let nfc: String = raw.nfc().collect();
    // Trim leading and trailing whitespace, where whitespace is any
    // character with the Unicode `White_Space` property (`str::trim`
    // matches exactly that property).
    let trimmed = nfc.trim();
    // Collapse each internal whitespace run to a single U+0020.
    let mut collapsed = String::with_capacity(trimmed.len());
    let mut in_whitespace_run = false;
    for c in trimmed.chars() {
        if c.is_whitespace() {
            if !in_whitespace_run {
                collapsed.push(' ');
            }
            in_whitespace_run = true;
        } else {
            collapsed.push(c);
            in_whitespace_run = false;
        }
    }
    IdentityKey(collapsed)
}

/// The folded key of an identity key (A.4 folding, applied after the
/// normalisation steps).
pub fn folded_key(key: &IdentityKey) -> FoldedKey {
    FoldedKey(key.0.to_ascii_lowercase())
}

/// The Unicode version of the normalisation data the identity pipeline uses
/// (§A.4), reported by `version` (§11.10). The value comes from the
/// `unicode-normalization` crate, which is pinned exactly, so it cannot
/// drift without a deliberate dependency change.
pub fn unicode_version() -> String {
    let (major, minor, patch) = unicode_normalization::UNICODE_VERSION;
    format!("{major}.{minor}.{patch}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_terms_pass_through() {
        assert_eq!(identity_key("API Gateway").0, "API Gateway");
    }

    #[test]
    fn trimming_uses_the_white_space_property() {
        // NBSP (U+00A0) has the White_Space property.
        assert_eq!(identity_key("\u{00A0}API\u{00A0}").0, "API");
        // NNBSP (U+202F) is whitespace.
        assert_eq!(identity_key("\u{202F}API").0, "API");
        // Ideographic space (U+3000) is whitespace.
        assert_eq!(identity_key("API\u{3000}").0, "API");
        // ZWSP (U+200B) is NOT whitespace and is preserved.
        assert_eq!(identity_key("A\u{200B}B").0, "A\u{200B}B");
    }

    #[test]
    fn internal_whitespace_runs_collapse_to_a_single_space() {
        assert_eq!(identity_key("A\t B\u{00A0}\u{3000}C").0, "A B C");
        assert_eq!(identity_key("A  B").0, "A B");
    }

    #[test]
    fn nfc_normalisation_applies_before_trimming_and_collapse() {
        // U+0065 U+0301 composes to U+00E9 under NFC.
        assert_eq!(identity_key("e\u{0301}").0, "\u{00E9}");
        // NFC first means the combining sequence collapses to one char and
        // the surrounding whitespace (U+00A0) still trims.
        assert_eq!(identity_key("\u{00A0}e\u{0301}\u{00A0}").0, "\u{00E9}");
    }

    #[test]
    fn whitespace_only_text_collapses_to_empty() {
        assert_eq!(identity_key("  \u{00A0}\t ").0, "");
        assert_eq!(identity_key("").0, "");
    }

    #[test]
    fn comparison_is_case_sensitive() {
        assert_ne!(identity_key("API"), identity_key("api"));
    }

    #[test]
    fn folded_keys_agree_across_ascii_case_variants() {
        assert_eq!(
            folded_key(&identity_key("API")),
            folded_key(&identity_key("api"))
        );
        // The identity keys remain distinct for case variants.
        assert_ne!(identity_key("API"), identity_key("api"));
    }

    #[test]
    fn non_ascii_case_variants_do_not_agree() {
        // Folding is ASCII-only: capital sharp S, accented capitals and
        // Greek capitals are distinct from their lowercase forms.
        assert_ne!(
            folded_key(&identity_key("\u{1E9E}")),
            folded_key(&identity_key("\u{00DF}"))
        );
        assert_ne!(
            folded_key(&identity_key("\u{00C9}")),
            folded_key(&identity_key("\u{00E9}"))
        );
        assert_ne!(
            folded_key(&identity_key("\u{03A3}")),
            folded_key(&identity_key("\u{03C3}"))
        );
    }

    #[test]
    fn folding_applies_after_normalisation_not_before() {
        // The composed and decomposed forms fold to the same key.
        assert_eq!(
            folded_key(&identity_key("E\u{0301}")),
            folded_key(&identity_key("É"))
        );
    }
}
