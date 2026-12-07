//! Term identity (architecture A.4): NFC → White_Space trim →
//! whitespace collapse, case-sensitive comparison, simple case folding for
//! case-insensitive comparisons.

use unicode_normalization::UnicodeNormalization;

use super::unicode15::{is_unicode_white_space, simple_case_fold};

/// The identity key of a term position: the result of the A.4 pipeline in
/// order — NFC, trim (White_Space), collapse internal whitespace runs to
/// U+0020. Comparison is case-sensitive.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IdentityKey(pub String);

/// The folded key: the identity key with Unicode simple case folding
/// applied character by character afterwards. Used only for
/// case-insensitive comparisons (the A.4 case-variant rule and the A.2
/// near-miss warning).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FoldedKey(pub String);

/// Applies the A.4 identity pipeline to raw term text.
pub fn identity_key(raw: &str) -> IdentityKey {
    let nfc: String = raw.nfc().collect();
    // Trim leading and trailing whitespace, where whitespace is any
    // character with the Unicode White_Space property.
    let trimmed = super::source::trim_white_space(&nfc);
    // Collapse each internal White_Space run to a single U+0020.
    let mut collapsed = String::with_capacity(trimmed.len());
    let mut in_whitespace_run = false;
    for c in trimmed.chars() {
        if is_unicode_white_space(c) {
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
    FoldedKey(simple_case_fold(&key.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_terms_pass_through() {
        assert_eq!(identity_key("API Gateway").0, "API Gateway");
    }

    #[test]
    fn trimming_uses_the_white_space_property_not_char_is_whitespace() {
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
    fn folded_keys_agree_across_case_variants() {
        assert_eq!(
            folded_key(&identity_key("API")),
            folded_key(&identity_key("api"))
        );
        // A genuine simple fold beyond ASCII: capital sharp S (status S)
        // folds to the sharp s. (No C or S entry in CaseFolding.txt 15.0.0
        // maps to more than one character, so a multi-character simple-fold
        // spot check does not exist; multi-character mappings are F/T
        // status only and are out of scope for the identity pipeline.)
        assert_eq!(
            folded_key(&identity_key("\u{1E9E}")),
            folded_key(&identity_key("\u{00DF}"))
        );
        // The identity keys remain distinct for case variants.
        assert_ne!(identity_key("API"), identity_key("api"));
    }

    #[test]
    fn turkic_dotted_capital_i_has_no_simple_c_s_folding() {
        // U+0130 maps only under F and T statuses in CaseFolding.txt, so
        // statuses-C-and-S simple folding passes it through unchanged.
        assert_eq!(simple_case_fold("İ"), "İ");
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
