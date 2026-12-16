//! Device keys and signed requests (pairing).
//!
//! Every device makes one ECDSA P-256 key pair the first time it runs. The
//! private half never leaves the device. The server keeps each paired
//! device's public key and checks the signature on its requests, so a paired
//! device can sync and send music without the server password.
//!
//! A request is signed over [`message`]: the method, path and query, device
//! ID, time and a one-time nonce. The phone app signs the same text with its
//! Android Keystore key.
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const DEVICE: &str = "x-amp-device";
pub const TIME: &str = "x-amp-device-time";
pub const NONCE: &str = "x-amp-device-nonce";
pub const SIGNATURE: &str = "x-amp-device-signature";
/// How far a request's clock may drift from the server's.
pub const MAX_SKEW_SECONDS: u64 = 300;

/// DER header of a P-256 SubjectPublicKeyInfo, followed by the 65-byte point.
const P256_SPKI_PREFIX: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

/// The text a device signs for one request.
pub fn message(method: &str, path_and_query: &str, device: &str, time: u64, nonce: &str) -> String {
    format!(
        "AMP-DEVICE-1\n{}\n{path_and_query}\n{device}\n{time}\n{nonce}",
        method.to_ascii_uppercase()
    )
}

/// The signed target for Remote binds the route, receiver session and exact request bytes.
pub fn control_target(path: &str, session: &str, body: &[u8]) -> String {
    let digest = b64().encode(Sha256::digest(body));
    format!("AMP-CONTROL-1\n{path}\n{session}\n{digest}")
}

/// A device ID, nonce or name piece that is safe to put in headers and files.
pub fn safe_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

/// Checks a base64 DER signature with a base64 SubjectPublicKeyInfo key.
pub fn verify(public_key: &str, message: &str, signature: &str) -> bool {
    let (Ok(spki), Ok(signature)) = (b64().decode(public_key), b64().decode(signature)) else {
        return false;
    };
    valid_spki(&spki)
        && ring::signature::UnparsedPublicKey::new(
            &ring::signature::ECDSA_P256_SHA256_ASN1,
            &spki[P256_SPKI_PREFIX.len()..],
        )
        .verify(message.as_bytes(), &signature)
        .is_ok()
}

fn valid_spki(spki: &[u8]) -> bool {
    spki.len() == P256_SPKI_PREFIX.len() + 65 && spki[..P256_SPKI_PREFIX.len()] == P256_SPKI_PREFIX
}

/// True for a base64 P-256 public key in the shared format.
pub fn valid_public_key(public_key: &str) -> bool {
    public_key.len() <= 256 && b64().decode(public_key).is_ok_and(|k| valid_spki(&k))
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    pkcs8: String,
}

/// This device's key pair.
pub struct DeviceKey {
    id: String,
    pair: ring::signature::EcdsaKeyPair,
    public_key: String,
}

impl DeviceKey {
    /// Loads this device's key, making it on first use.
    pub fn load() -> Result<Self, String> {
        let dir = crate::coordination::device_config_dir()?;
        Self::load_from(&dir, crate::coordination::device_id()?)
    }

    pub fn load_from(dir: &Path, id: String) -> Result<Self, String> {
        crate::coordination::directory(dir)?;
        let path = dir.join("device-key.json");
        let pkcs8 = match read(&path)? {
            Some(key) => key,
            None => {
                let _lock = crate::coordination::Lock::acquire(&path)?;
                match read(&path)? {
                    Some(key) => key,
                    None => {
                        let rng = ring::rand::SystemRandom::new();
                        let doc = ring::signature::EcdsaKeyPair::generate_pkcs8(
                            &ring::signature::ECDSA_P256_SHA256_ASN1_SIGNING,
                            &rng,
                        )
                        .map_err(|_| "Could not make this device's key")?;
                        let bytes = doc.as_ref().to_vec();
                        crate::coordination::atomic_write(
                            &path,
                            &Stored {
                                version: 1,
                                pkcs8: b64().encode(&bytes),
                            },
                        )?;
                        restrict(&path);
                        bytes
                    }
                }
            }
        };
        Self::from_pkcs8(id, &pkcs8)
    }

    fn from_pkcs8(id: String, pkcs8: &[u8]) -> Result<Self, String> {
        let pair = ring::signature::EcdsaKeyPair::from_pkcs8(
            &ring::signature::ECDSA_P256_SHA256_ASN1_SIGNING,
            pkcs8,
            &ring::rand::SystemRandom::new(),
        )
        .map_err(|_| "This device's key is damaged")?;
        let mut spki = P256_SPKI_PREFIX.to_vec();
        spki.extend_from_slice(ring::signature::KeyPair::public_key(&pair).as_ref());
        Ok(Self {
            id,
            pair,
            public_key: b64().encode(spki),
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// Base64 SubjectPublicKeyInfo, the form the server stores.
    pub fn public_key(&self) -> &str {
        &self.public_key
    }

    pub fn sign(&self, message: &str) -> String {
        let signature = self
            .pair
            .sign(&ring::rand::SystemRandom::new(), message.as_bytes())
            .expect("ECDSA signing");
        b64().encode(signature.as_ref())
    }

    /// Headers that sign one request. `path_and_query` starts with `/`.
    pub fn headers(&self, method: &str, path_and_query: &str) -> [(&'static str, String); 4] {
        let time = crate::coordination::now().unwrap_or(0);
        let nonce = crate::coordination::token();
        let signature = self.sign(&message(method, path_and_query, &self.id, time, &nonce));
        [
            (DEVICE, self.id.clone()),
            (TIME, time.to_string()),
            (NONCE, nonce),
            (SIGNATURE, signature),
        ]
    }
}

#[derive(Serialize, Deserialize)]
struct Name {
    version: u32,
    name: String,
}

/// Longest device name, in characters.
pub const MAX_NAME: usize = 64;

/// Trims a device name and drops control characters.
pub fn clean_name(name: &str) -> Option<String> {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_NAME)
        .collect();
    (!name.is_empty()).then_some(name)
}

/// The computer's own name, offered as the first device name.
pub fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .and_then(|name| clean_name(&name))
        .filter(|name| !name.contains("://"))
        .unwrap_or_else(|| "AMP Verse computer".into())
}

/// This device's chosen name, if the person has named it.
pub fn saved_name() -> Option<String> {
    let dir = crate::coordination::device_config_dir().ok()?;
    let bytes = std::fs::read(dir.join("device-name.json")).ok()?;
    let stored: Name = serde_json::from_slice(&bytes).ok()?;
    clean_name(&stored.name)
}

/// This device's name: the chosen one, or the computer's own name.
pub fn device_name() -> String {
    saved_name().unwrap_or_else(computer_name)
}

pub fn set_device_name(name: &str) -> Result<String, String> {
    let name = clean_name(name).ok_or("Give this device a name.")?;
    let dir = crate::coordination::device_config_dir()?;
    crate::coordination::directory(&dir)?;
    crate::coordination::atomic_write(
        &dir.join("device-name.json"),
        &Name {
            version: 1,
            name: name.clone(),
        },
    )?;
    Ok(name)
}

/// The path and query of a full URL, as signed.
pub fn path_and_query(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    match rest.find('/') {
        Some(i) => rest[i..].split('#').next().unwrap_or("/").to_owned(),
        None => "/".into(),
    }
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let stored: Stored =
                serde_json::from_slice(&bytes).map_err(|_| "This device's key is damaged")?;
            if stored.version != 1 {
                return Err("This device's key is from a newer version".into());
            }
            b64()
                .decode(stored.pkcs8)
                .map(Some)
                .map_err(|_| "This device's key is damaged".into())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn restrict(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_requests_verify_and_tampering_fails() {
        let dir = tempfile::tempdir().unwrap();
        let key = DeviceKey::load_from(dir.path(), "phone-1".into()).unwrap();
        let again = DeviceKey::load_from(dir.path(), "phone-1".into()).unwrap();
        assert_eq!(key.public_key(), again.public_key(), "key is kept");
        assert!(valid_public_key(key.public_key()));
        let headers = key.headers("post", "/api/sync?x=1");
        let value = |name| headers.iter().find(|(n, _)| *n == name).unwrap().1.clone();
        let time: u64 = value(TIME).parse().unwrap();
        let signed = message("POST", "/api/sync?x=1", "phone-1", time, &value(NONCE));
        assert!(verify(key.public_key(), &signed, &value(SIGNATURE)));
        let other = message("POST", "/api/sync?x=2", "phone-1", time, &value(NONCE));
        assert!(!verify(key.public_key(), &other, &value(SIGNATURE)));
        let stranger =
            DeviceKey::load_from(tempfile::tempdir().unwrap().path(), "x".into()).unwrap();
        assert!(!verify(stranger.public_key(), &signed, &value(SIGNATURE)));
        assert!(!verify("not a key", &signed, &value(SIGNATURE)));
    }

    #[test]
    fn device_names_are_cleaned_and_kept() {
        assert_eq!(
            clean_name("  Pedro's\u{7} PC \n"),
            Some("Pedro's PC".into())
        );
        assert_eq!(clean_name(" \t"), None);
        assert_eq!(clean_name(&"x".repeat(100)).unwrap().len(), MAX_NAME);
        let id = crate::coordination::device_id().unwrap();
        assert_eq!(set_device_name("Studio PC").unwrap(), "Studio PC");
        assert_eq!(device_name(), "Studio PC");
        assert!(set_device_name("  ").is_err());
        assert_eq!(device_name(), "Studio PC");
        assert_eq!(crate::coordination::device_id().unwrap(), id);
    }

    #[test]
    fn signed_path_ignores_host_and_fragment() {
        assert_eq!(path_and_query("http://h:1/a/b?c=1#x"), "/a/b?c=1");
        assert_eq!(path_and_query("http://h:1"), "/");
        assert_eq!(path_and_query("/a"), "/a");
    }
}
