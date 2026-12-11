//! Typed views over the parsed manifest (architecture §12.2): the named
//! shape problems the validators share.
//!
//! The manifest itself is inspected as a `serde_json::Value`, never a
//! derived struct (§12.2): missing-field and wrong-type failures must be
//! named, stable problems rather than serialisation error strings, and
//! unknown fields are tolerated by default.

/// A named, stable manifest shape problem (§12.2 validity rule).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestProblem {
    /// The manifest location the problem names, e.g. `initialised.state`.
    pub name: String,
    /// The human-readable description of the violation.
    pub message: String,
}

impl ManifestProblem {
    pub fn new(name: impl Into<String>, message: impl Into<String>) -> Self {
        ManifestProblem {
            name: name.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ManifestProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.name, self.message)
    }
}
