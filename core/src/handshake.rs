//! Compatibility handshake: the supported core contract version range and
//! its verdict (architecture §14.2, §15.1).

use crate::envelope::{Finding, domain, severity};

/// The core contract version: a single integer governing the command
/// surface, the JSON contract and the compatibility handshake (§15.1).
pub const CORE_CONTRACT_VERSION: u64 = 1;

/// The core's supported manifest schema version (§15.1).
pub const MANIFEST_SCHEMA_VERSION: u64 = 1;

/// The effective vendored Unicode version used for glossary identity
/// (§A.4); reported by `version` (§11.10). Derived from the single source
/// of truth in the glossary engine's Unicode 15 module, so the reported
/// value cannot disagree with the NFC tables in force (A.4).
pub fn unicode_version() -> String {
    draftsman_core::glossary::unicode15::unicode_version_string()
}

/// A malformed contract-range argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RangeError {
    /// Empty or syntactically malformed range text.
    Malformed,
    /// The bounds are not non-negative integers.
    NotAnInteger,
    /// The lower bound exceeds the upper bound.
    Empty,
}

impl std::fmt::Display for RangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RangeError::Malformed => write!(f, "expected `<min>..<max>` or a single integer"),
            RangeError::NotAnInteger => write!(f, "range bounds must be non-negative integers"),
            RangeError::Empty => write!(f, "the range is empty: min must not exceed max"),
        }
    }
}

impl std::error::Error for RangeError {}

/// The inclusive closed range of supported core contract versions passed by
/// an adapter invocation (§14.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContractRange {
    pub min: u64,
    pub max: u64,
}

impl ContractRange {
    /// Parses `<min>..<max>` or a single integer (the degenerate range
    /// `n..n`). Rejects non-integers, empty parts and `min > max`.
    pub fn parse(text: &str) -> Result<ContractRange, RangeError> {
        if text.is_empty() {
            return Err(RangeError::Malformed);
        }
        let (min, max) = match text.split_once("..") {
            Some((min, max)) => (min, max),
            // A single integer is the degenerate range `n..n`.
            None => (text, text),
        };
        if min.is_empty() || max.is_empty() {
            return Err(RangeError::Malformed);
        }
        let min = min.parse::<u64>().map_err(|_| RangeError::NotAnInteger)?;
        let max = max.parse::<u64>().map_err(|_| RangeError::NotAnInteger)?;
        if min > max {
            return Err(RangeError::Empty);
        }
        Ok(ContractRange { min, max })
    }

    /// The handshake verdict: `min <= CORE_CONTRACT_VERSION <= max` (§14.2).
    pub fn verdict(&self) -> bool {
        ContractRange::verdict_for(self.min, self.max)
    }

    /// The verdict as a pure function of the bounds, for direct testing.
    pub fn verdict_for(min: u64, max: u64) -> bool {
        min <= CORE_CONTRACT_VERSION && CORE_CONTRACT_VERSION <= max
    }

    /// Human-readable rendering used in findings and messages, e.g. `2..3`.
    pub fn to_display(self) -> String {
        format!("{}..{}", self.min, self.max)
    }
}

/// The `compatibility`-domain error finding for a failed handshake (§14.2):
/// the message names the core's contract version and the declared range.
pub fn unsupported_contract_version_finding(range: ContractRange) -> Finding {
    Finding::new(
        domain::COMPATIBILITY,
        severity::ERROR,
        "UNSUPPORTED_CONTRACT_VERSION",
        format!(
            "core supports contract version {}; the invocation declared {}",
            CORE_CONTRACT_VERSION,
            range.to_display()
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_explicit_range() {
        assert_eq!(
            ContractRange::parse("1..2").unwrap(),
            ContractRange { min: 1, max: 2 }
        );
    }

    #[test]
    fn single_integer_is_the_degenerate_range() {
        assert_eq!(
            ContractRange::parse("2").unwrap(),
            ContractRange { min: 2, max: 2 }
        );
    }

    #[test]
    fn rejects_empty_text() {
        assert_eq!(ContractRange::parse(""), Err(RangeError::Malformed));
    }

    #[test]
    fn rejects_empty_parts() {
        assert_eq!(ContractRange::parse("..2"), Err(RangeError::Malformed));
        assert_eq!(ContractRange::parse("1.."), Err(RangeError::Malformed));
        assert_eq!(ContractRange::parse(".."), Err(RangeError::Malformed));
    }

    #[test]
    fn rejects_non_integers() {
        assert!(ContractRange::parse("a..b").is_err());
        assert!(ContractRange::parse("x").is_err());
        assert!(ContractRange::parse("-1..1").is_err());
        assert!(ContractRange::parse("1.0..2.0").is_err());
    }

    #[test]
    fn rejects_min_greater_than_max() {
        assert_eq!(ContractRange::parse("3..2"), Err(RangeError::Empty));
    }

    #[test]
    fn verdict_boundaries_at_min_and_max() {
        assert!(ContractRange::verdict_for(1, 5), "version == min");
        assert!(ContractRange::verdict_for(0, 1), "version == max");
        assert!(ContractRange::verdict_for(1, 1), "degenerate exact");
    }

    #[test]
    fn verdict_outside_both_ends() {
        assert!(!ContractRange::verdict_for(2, 3), "version below min");
        assert!(!ContractRange::verdict_for(0, 0), "version above max");
    }

    #[test]
    fn unsupported_contract_version_finding_shape() {
        let finding = unsupported_contract_version_finding(ContractRange { min: 2, max: 3 });
        assert_eq!(finding.domain(), "compatibility");
        assert_eq!(finding.severity(), "error");
        assert_eq!(finding.code(), "UNSUPPORTED_CONTRACT_VERSION");
        assert_eq!(
            finding.message(),
            "core supports contract version 1; the invocation declared 2..3"
        );
    }
}
