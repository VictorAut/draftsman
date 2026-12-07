//! The vendored Unicode 15.0 identity tables for glossary identity (the
//! architecture's Appendix A.4 Unicode pinning): the single source of
//! truth for the effective Unicode version, derived from the NFC crate,
//! plus the vendored `White_Space` and simple case-folding tables.

mod case_folding;
mod white_space;

pub use case_folding::simple_case_fold;
pub use white_space::is_unicode_white_space;

/// The effective Unicode version, derived from `unicode-normalization`
/// 0.1.22 (generated from UCD 15.0.0). This is the single source of truth
/// for the `unicode_version` string `version` reports: it cannot disagree
/// with the NFC tables in force.
pub const UNICODE_VERSION: (u8, u8, u8) = unicode_normalization::UNICODE_VERSION;

/// The Unicode version formatted for the Appendix B `unicode_version` field.
pub fn unicode_version_string() -> String {
    format!(
        "{}.{}.{}",
        UNICODE_VERSION.0, UNICODE_VERSION.1, UNICODE_VERSION.2
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The version lock: the pin assertion fails if the
    /// `unicode-normalization` pin is ever bumped, forcing the vendored
    /// White_Space and CaseFolding tables to be regenerated from the
    /// matching Unicode version in lockstep.
    #[test]
    fn unicode_version_is_pinned_to_15_0_0() {
        assert_eq!(UNICODE_VERSION, (15, 0, 0));
        assert_eq!(unicode_version_string(), "15.0.0");
    }

    #[test]
    fn white_space_spot_checks() {
        // NBSP is whitespace; ZWSP is not.
        assert!(is_unicode_white_space('\u{00A0}'));
        assert!(!is_unicode_white_space('\u{200B}'));
        // The ASCII control whitespace set.
        for c in ['\t', '\n', '\u{000B}', '\u{000C}', '\r', ' '] {
            assert!(is_unicode_white_space(c), "U+{:04X}", c as u32);
        }
        // Selected exotic whitespace.
        assert!(is_unicode_white_space('\u{0085}'));
        assert!(is_unicode_white_space('\u{202F}'));
        assert!(is_unicode_white_space('\u{3000}'));
        // Everyday non-whitespace.
        assert!(!is_unicode_white_space('a'));
        assert!(!is_unicode_white_space('\u{FEFF}'));
    }

    #[test]
    fn simple_folding_spot_checks() {
        assert_eq!(simple_case_fold("API"), "api");
        assert_eq!(simple_case_fold("ß"), "ß", "sharp s folds to itself (C/S)");
        // The capital sharp S folds via status S to the sharp s (single
        // character; no C or S entry in CaseFolding.txt 15.0.0 maps to more
        // than one character — multi-character mappings exist only under
        // F/T statuses, which the identity pipeline does not apply).
        assert_eq!(simple_case_fold("\u{1E9E}"), "\u{00DF}");
        assert_eq!(simple_case_fold("Σ"), "σ");
        assert_eq!(simple_case_fold("ǅ"), "ǆ", "titlecase folds via S status");
        // U+0130 maps only under F and T statuses; C/S folding leaves it
        // unchanged.
        assert_eq!(simple_case_fold("İ"), "İ");
        // Pass-through for unmapped characters.
        assert_eq!(simple_case_fold("a—b"), "a—b");
        assert_eq!(simple_case_fold(""), "");
    }
}
