//! The manifest model (architecture §12.2): structural validity, the
//! manifest version-state machine and the operation-time path checks
//! (§12.3), consumed by the commands that read or act on the manifest.
//!
//! The model is a pure library surface: the assessment is a function of
//! manifest bytes alone, with no filesystem access (§11.7's parse-and-schema
//! property).

pub mod gate;
pub mod hash;
pub mod model;
pub mod paths;
pub mod validity;

pub use gate::CORE_CONTRACT_VERSION;
pub use gate::SUPPORTED_SCHEMA_VERSION;
pub use gate::{Assessment, ManifestState, MutationGate, assess, mutation_gate};
pub use hash::sha256_hex;
pub use model::ManifestProblem;
pub use paths::{
    PathCheckError, Resolution, StylesPathViolation, WalkError, canonical_recorded_form,
    duplicate_groups, is_excluded_target, resolve_target_path, resolve_within,
    styles_path_violation,
};
