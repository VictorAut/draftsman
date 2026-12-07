//! SHA-256 content hashing for the manifest (architecture §12.2): all
//! content hashes are SHA-256 over the exact file bytes as read — no
//! normalisation — encoded as lowercase hexadecimal.

/// Computes the SHA-256 digest of `bytes` as exactly 64 lowercase
/// hexadecimal characters.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_empty_is_e3b0c442() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn sha256_known_vector_abc() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_output_is_64_lowercase_hex() {
        let hex = sha256_hex(b"the quick brown fox jumps over the lazy dog");
        assert_eq!(hex.len(), 64);
        assert!(
            hex.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "the digest must encode as lowercase hex: {hex}"
        );
    }
}
