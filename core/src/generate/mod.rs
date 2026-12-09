//! Manifest generation-record refresh (architecture §11.8): `generate`
//! validates the glossary and refreshes the manifest's `glossary_hash` and
//! `generator_version`. It produces no artefacts; preserved records written
//! by earlier versions are left exactly as they are.

pub mod manifest_write;
