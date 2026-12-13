//! Optional structure-analysis pack metadata; no model inference in this crate.
pub mod bundle;
pub mod pack;
pub mod section_bundle;
pub mod section_pack;
#[cfg(feature = "installation")]
pub mod store;
use sha2::{Digest, Sha256};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
