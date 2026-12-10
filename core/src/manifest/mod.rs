//! The manifest model (architecture §12.2): structural validity, the
//! manifest assessment and the recorded-form path helpers (§12.3),
//! consumed by the commands that read the manifest.
//!
//! The model is a pure library surface: the assessment is a function of
//! manifest bytes alone, with no filesystem access (§11.7's parse-and-schema
//! property).

pub mod assessment;
pub mod hash;
pub mod model;
pub mod paths;
pub mod validity;

pub use assessment::{Assessment, ManifestState, assess};
pub use hash::sha256_hex;
pub use model::ManifestProblem;
pub use paths::{PathCheckError, Resolution, WalkError, canonical_recorded_form, resolve_within};
