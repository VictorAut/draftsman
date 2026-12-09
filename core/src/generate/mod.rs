//! The generation engine (architecture §11.8): the deterministic,
//! idempotent, ownership-safe generation of derived artefacts, with the
//! §13.2 Vale scoping, the normative artefact state machine, safe atomic
//! writes with best-effort rollback, and the §12.5 staging convention.
//!
//! Rule *content* is owned by the rule generator behind the
//! [`provider::PlannedArtefact`] split point; this module owns everything
//! on the state-machine side.

pub mod classify;
pub mod engine;
pub mod manifest_write;
pub mod provider;
pub mod rules;
pub mod scope;
pub mod write;
