//! The draftsman core library: the deterministic glossary engine as a pure
//! library surface (the glossary schema of Appendix A). The binary wires
//! commands around it.
//!
//! The library contains no CLI types: the `validate` command wiring converts
//! its findings into the Appendix B envelope.

pub mod glossary;
pub mod manifest;
