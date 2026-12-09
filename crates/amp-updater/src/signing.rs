//! Update manifest signatures.
//!
//! A release's `amp-update.json` lists the fingerprint of every package, so a
//! valid signature on it covers all packages. The private key stays on the
//! publisher's own computer; GitHub only ever holds the signature file
//! `amp-update.json.sig`. Until a public key is placed in
//! `assets/update-signing-key.pub`, signatures are not required.
use base64::Engine;

/// Asset name of the detached signature for `manifest`.
pub fn signature_asset(manifest: &str) -> String {
    format!("{manifest}.sig")
}

const KEY_FILE: &str = include_str!("../../../assets/update-signing-key.pub");

/// DER header of a P-256 SubjectPublicKeyInfo, followed by the 65-byte point.
const P256_SPKI_PREFIX: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

/// The built-in public key, or `None` while signing is not yet configured.
pub fn configured_key() -> Option<&'static str> {
    key_line(KEY_FILE)
}

fn key_line(file: &str) -> Option<&str> {
    file.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
}

/// Checks `signature` (base64 DER ECDSA) over `data` with a base64 SPKI key.
pub fn verify(public_key: &str, data: &[u8], signature: &[u8]) -> Result<(), String> {
    let engine = base64::engine::general_purpose::STANDARD;
    let spki = engine
        .decode(public_key.trim())
        .map_err(|_| "Update signing key is not valid base64")?;
    if spki.len() != P256_SPKI_PREFIX.len() + 65 || spki[..P256_SPKI_PREFIX.len()] != P256_SPKI_PREFIX
    {
        return Err("Update signing key is not an ECDSA P-256 public key".into());
    }
    let text = std::str::from_utf8(signature).map_err(|_| "Update signature is unreadable")?;
    let signature = engine
        .decode(text.trim())
        .map_err(|_| "Update signature is unreadable")?;
    ring::signature::UnparsedPublicKey::new(
        &ring::signature::ECDSA_P256_SHA256_ASN1,
        &spki[P256_SPKI_PREFIX.len()..],
    )
    .verify(data, &signature)
    .map_err(|_| "Update signature does not match AMP Verse's signing key".into())
}

/// Verifies `manifest` when a key is configured. `fetch_signature` is only
/// called when a signature is required.
pub fn check_manifest(
    manifest: &[u8],
    fetch_signature: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    check_with(configured_key(), manifest, fetch_signature)
}

fn check_with(
    key: Option<&str>,
    manifest: &[u8],
    fetch_signature: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let Some(key) = key else {
        return Ok(());
    };
    let signature = fetch_signature()
        .map_err(|_| "This update is not signed. Installed version kept.".to_string())?;
    verify(key, manifest, &signature)
        .map_err(|e| format!("{e}. Installed version kept."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair},
    };

    fn new_pair() -> (EcdsaKeyPair, String) {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let pair =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
                .unwrap();
        let mut spki = P256_SPKI_PREFIX.to_vec();
        spki.extend_from_slice(pair.public_key().as_ref());
        let key = base64::engine::general_purpose::STANDARD.encode(spki);
        (pair, key)
    }

    fn sign(pair: &EcdsaKeyPair, data: &[u8]) -> Vec<u8> {
        let signature = pair.sign(&SystemRandom::new(), data).unwrap();
        base64::engine::general_purpose::STANDARD
            .encode(signature.as_ref())
            .into_bytes()
    }

    #[test]
    fn accepts_matching_signature_and_rejects_tampering() {
        let (pair, key) = new_pair();
        let manifest = br#"{"schema":1,"version":"1.1.0"}"#;
        let signature = sign(&pair, manifest);
        assert!(verify(&key, manifest, &signature).is_ok());
        assert!(verify(&key, br#"{"schema":1,"version":"6.6.6"}"#, &signature).is_err());
        let (_, other) = new_pair();
        assert!(verify(&other, manifest, &signature).is_err());
        assert!(verify(&key, manifest, b"not base64!").is_err());
    }

    #[test]
    fn unsigned_releases_pass_only_until_a_key_is_configured() {
        let (pair, key) = new_pair();
        let manifest = b"{}";
        assert!(check_with(None, manifest, || panic!("not fetched")).is_ok());
        assert!(check_with(Some(&key), manifest, || Err("404".into())).is_err());
        assert!(check_with(Some(&key), manifest, || Ok(sign(&pair, manifest))).is_ok());
    }

    #[test]
    fn key_file_comments_are_ignored() {
        assert_eq!(key_line("# note\n\n  # more\n"), None);
        assert_eq!(key_line("# note\nABC=\n"), Some("ABC="));
        // The shipped file must be comments only or one valid P-256 key.
        if let Some(key) = configured_key() {
            assert!(verify(key, b"", b"").unwrap_err().contains("signature"));
        }
    }
}
