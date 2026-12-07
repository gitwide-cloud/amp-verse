//! Updates use the same pinned catalog as installation, with a second receipt check.
use super::{Installed, catalog, package};
use sha2::{Digest, Sha256};
use std::io::Read;
const ASSET: &str = "amp-downloader-windows-x64.ampplugin";
#[derive(Clone)]
pub(super) struct Update {
    pub version: String,
    pub notes: String,
    pub size: u64,
    pub page: String,
    url: String,
    sha256: String,
}
impl Update {
    pub(super) fn from_catalog(entry: &catalog::Entry) -> Result<Self, String> {
        catalog::validate(entry)?;
        Ok(Self {
            version: entry.version.clone(),
            notes: entry.release_notes.clone(),
            size: entry.size,
            page: format!(
                "https://github.com/gitwide-cloud/amp-downloader/releases/tag/v{}",
                entry.version
            ),
            url: entry.url.clone(),
            sha256: entry.sha256.clone(),
        })
    }
}
fn read(url: &str, limit: u64, progress: &mut impl FnMut(u64, u64)) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header("User-Agent", "AMPVerse-Plugin-Updater")
        .call()
        .map_err(|e| format!("Could not download add-on update: {e}"))?;
    let mut bytes = Vec::new();
    let mut input = response.body_mut().as_reader().take(limit + 1);
    let mut block = [0; 65536];
    loop {
        let n = input.read(&mut block).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&block[..n]);
        progress(bytes.len() as u64, limit);
    }
    if bytes.len() as u64 > limit {
        return Err("Add-on download exceeds its size limit".into());
    }
    Ok(bytes)
}
fn receipt(bytes: &[u8], pinned: &str) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "Invalid add-on checksum receipt")?;
    let mut fields = text.split_whitespace();
    let hash = fields.next().ok_or("Empty add-on checksum receipt")?;
    if hash.len() != 64
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        || !hash.eq_ignore_ascii_case(pinned)
        || fields.next().map(|s| s.trim_start_matches('*')) != Some(ASSET)
        || fields.next().is_some()
    {
        return Err(
            "Add-on checksum receipt does not match the pinned release; installed version kept"
                .into(),
        );
    }
    Ok(())
}
pub(super) fn download(
    update: &Update,
    installed: &Installed,
    mut progress: impl FnMut(u64, u64),
) -> Result<package::Pending, String> {
    let checksum = read(&format!("{}.sha256", update.url), 1024, &mut |_, _| {})?;
    receipt(&checksum, &update.sha256)?;
    let bytes = read(
        &update.url,
        if update.size == 0 {
            package::MAX_PACKAGE
        } else {
            update.size
        },
        &mut progress,
    )?;
    if (update.size != 0 && bytes.len() as u64 != update.size)
        || !format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(&update.sha256)
    {
        return Err("Add-on checksum verification failed; installed version kept".into());
    }
    progress(bytes.len() as u64, bytes.len() as u64);
    let mut pending = package::inspect_bytes(bytes)?;
    if pending.manifest.id != installed.manifest.id
        || pending.manifest.version != update.version
        || pending.manifest.publisher.name != installed.manifest.publisher.name
        || pending.manifest.publisher.key != installed.manifest.publisher.key
    {
        return Err(
            "Update identity does not match the installed add-on; installed version kept".into(),
        );
    }
    if pending.manifest.capabilities == installed.manifest.capabilities {
        pending.grants = installed.grants.clone();
        pending.trusted = installed.trusted;
    }
    Ok(pending)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receipt_must_match_both_the_exact_asset_and_catalog_hash() {
        let pinned = "a".repeat(64);
        assert!(receipt(format!("{pinned}  {ASSET}\n").as_bytes(), &pinned).is_ok());
        assert!(receipt(format!("{}  {ASSET}", "b".repeat(64)).as_bytes(), &pinned).is_err());
        assert!(receipt(format!("{pinned} other.ampplugin").as_bytes(), &pinned).is_err());
        assert!(
            receipt(
                format!("{pinned} {ASSET}\n{pinned} {ASSET}").as_bytes(),
                &pinned
            )
            .is_err()
        );
    }
}
