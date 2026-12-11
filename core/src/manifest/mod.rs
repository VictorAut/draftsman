//! The manifest model: structural validity and the
//! manifest assessment, consumed by the commands that read the manifest.
//!
//! The model is a pure library surface: the assessment is a function of
//! manifest bytes alone, with no filesystem access (the parse-and-schema
//! property).

pub mod assessment;
pub mod model;
pub mod validity;

/// The governance directory holding the canonical files.
pub const GOVERNANCE_DIRECTORY: &str = ".draftsman";

pub use assessment::{ManifestState, assess};
pub use model::ManifestProblem;
