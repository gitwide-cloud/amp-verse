//! Shared optional structure-worker process and decoder orchestration.
//! No model inference, download, installation or preparation publication.
pub mod decoder;
pub mod job;
pub mod native_decode;
pub mod native_hq;
pub mod process;
pub mod section_audio;
pub mod section_decode;
pub mod section_inference;
pub mod section_job;
pub mod section_stems;
pub mod separator;
pub mod stem_window;
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};
pub type Result<T> = std::result::Result<T, String>;
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
}
fn read(path: &Path, maximum: usize) -> Result<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("Structure input cannot be a reparse point".into());
        }
    }
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > maximum as u64 {
        return Err("Structure input type/size differs".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > maximum {
        return Err("Structure input grew beyond its bound".into());
    }
    Ok(bytes)
}
