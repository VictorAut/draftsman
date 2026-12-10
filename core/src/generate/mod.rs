//! Manifest hash refresh (architecture §11.8): `generate` validates the
//! glossary and refreshes the manifest's `glossary_hash`. It writes no file
//! other than the manifest; every other manifest field, including legacy
//! data, is preserved as unknown data.

pub mod manifest_write;
