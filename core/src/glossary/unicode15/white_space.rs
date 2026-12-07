//! Generated from PropList.txt (Unicode 15.0.0) by
//! `gen_unicode_tables.py`. Do not edit by hand: regenerate under the
//! version-lock rule instead (the pin-assertion test on
//! `UNICODE_VERSION` forces the tables to match the NFC crate's Unicode
//! version).

//! Source property: `White_Space`, Unicode 15.0.0.

/// The `White_Space` property ranges, ascending and non-overlapping.
const RANGES: [(u32, u32); 10] = [
    (0x0009, 0x000D),
    (0x0020, 0x0020),
    (0x0085, 0x0085),
    (0x00A0, 0x00A0),
    (0x1680, 0x1680),
    (0x2000, 0x200A),
    (0x2028, 0x2029),
    (0x202F, 0x202F),
    (0x205F, 0x205F),
    (0x3000, 0x3000),
];

/// Whether `c` has the Unicode `White_Space` property (Unicode
/// 15.0.0). The identity pipeline uses this instead of
/// `char::is_whitespace`, whose tables follow the Rust toolchain
/// version and are therefore not pinnable.
pub fn is_unicode_white_space(c: char) -> bool {
    let point = c as u32;
    RANGES
        .iter()
        .any(|&(start, end)| point >= start && point <= end)
}
