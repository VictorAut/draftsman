//! The manifest model (architecture §12.2): structural validity and the
//! manifest assessment, consumed by the commands that read the manifest.
//!
//! The model is a pure library surface: the assessment is a function of
//! manifest bytes alone, with no filesystem access (§11.7's parse-and-schema
//! property).

pub mod assessment;
pub mod hash;
pub mod model;
pub mod validity;

/// The governance directory holding the canonical files (§6.1).
pub const GOVERNANCE_DIRECTORY: &str = ".draftsman";

pub use assessment::{Assessment, ManifestState, assess};
pub use hash::sha256_hex;
pub use model::ManifestProblem;
