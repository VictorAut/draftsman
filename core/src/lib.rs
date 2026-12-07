//! The draftsman core library: the deterministic glossary engine, the
//! manifest model, the envelope and exit vocabulary, the §12.5 staging
//! convention and the internal initialisation engine (§8.4). The binary
//! wires commands around it.
//!
//! The library contains no CLI types: the command wiring converts engine
//! findings into the Appendix B envelope.

/// The command-level finding-code spellings (Appendix B.2) are shared by
/// the library flows (staging, init) and the command wiring; the file
/// lives beside the commands and is compiled once, here.
#[path = "commands/codes.rs"]
pub mod codes;

pub mod atomic;
pub mod envelope;
pub mod exit;
pub mod glossary;
pub mod handshake;
pub mod init;
pub mod manifest;
pub mod migrate;
pub mod staging;
