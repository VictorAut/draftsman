//! Process exit categories (architecture §11.5).

/// The four exit categories with stable, documented numeric values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCategory {
    Success,
    InvocationFailure,
    /// Constructed by glossary validation wiring.
    #[allow(dead_code)]
    ValidationFailure,
    OperationalFailure,
}

impl ExitCategory {
    /// The stable numeric exit code documented in `docs/reference/cli.md`.
    pub fn code(self) -> i32 {
        match self {
            ExitCategory::Success => 0,
            ExitCategory::InvocationFailure => 2,
            ExitCategory::ValidationFailure => 3,
            ExitCategory::OperationalFailure => 4,
        }
    }

    /// The envelope vocabulary string used for `exit_category`.
    pub fn as_str(self) -> &'static str {
        match self {
            ExitCategory::Success => "success",
            ExitCategory::InvocationFailure => "invocation_failure",
            ExitCategory::ValidationFailure => "validation_failure",
            ExitCategory::OperationalFailure => "operational_failure",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ExitCategory as E;

    #[test]
    fn success_is_zero() {
        assert_eq!(E::Success.code(), 0);
    }

    #[test]
    fn invocation_failure_is_two() {
        assert_eq!(E::InvocationFailure.code(), 2);
    }

    #[test]
    fn validation_failure_is_three() {
        assert_eq!(E::ValidationFailure.code(), 3);
    }

    #[test]
    fn operational_failure_is_four() {
        assert_eq!(E::OperationalFailure.code(), 4);
    }

    #[test]
    fn envelope_vocabulary_matches_categories() {
        assert_eq!(E::Success.as_str(), "success");
        assert_eq!(E::InvocationFailure.as_str(), "invocation_failure");
        assert_eq!(E::ValidationFailure.as_str(), "validation_failure");
        assert_eq!(E::OperationalFailure.as_str(), "operational_failure");
    }

    #[test]
    fn all_codes_are_distinct_and_documented_values() {
        let codes = [
            E::Success.code(),
            E::InvocationFailure.code(),
            E::ValidationFailure.code(),
            E::OperationalFailure.code(),
        ];
        let mut sorted = codes;
        sorted.sort();
        assert_eq!(sorted, [0, 2, 3, 4]);
        for (a, i) in codes.iter().enumerate() {
            for (b, j) in codes.iter().enumerate() {
                if a != b {
                    assert_ne!(i, j, "codes must be distinct");
                }
            }
        }
    }

    #[test]
    fn exit_codes_are_documented_in_the_cli_reference() {
        // The documented table must carry exactly one row per category with
        // these numeric values, so documentation and code cannot drift.
        let doc = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../docs/reference/cli.md"
        ))
        .expect("the CLI reference document exists");
        for (category, code) in [
            ("success", 0),
            ("invocation_failure", 2),
            ("validation_failure", 3),
            ("operational_failure", 4),
        ] {
            let row = format!("| `{category}` | {code} |");
            assert!(
                doc.contains(&row),
                "the CLI reference must contain the exit-code row: {row}"
            );
        }
    }
}
