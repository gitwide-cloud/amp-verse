//! Explicit catalog checks and verified package staging. Never executes a download.
use super::package;
use serde::Deserialize;
use sha2::{Digest, Sha256};

const CATALOG: &str =
    "https://raw.githubusercontent.com/gitwide-cloud/amp-downloader/main/plugin/catalog.json";
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub release_notes: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub platform: String,
    pub host_api: u32,
    pub url: String,
    pub sha256: String,
}
pub(super) fn validate(entry: &Entry) -> Result<(), String> {
    if entry.id != "amp-downloader"
        || entry.host_api != amp_plugin::HOST_API
        || entry.platform != "windows-x86_64"
        || entry.name.len() > 128
        || amp_updater::release::version(&entry.version).is_err()
        || entry.size > super::package::MAX_PACKAGE
        || entry.release_notes.len() > 65536
        || entry.sha256.len() != 64
        || !entry.sha256.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Incompatible or invalid downloader catalog entry".into());
    }
    let expected = format!(
        "https://github.com/gitwide-cloud/amp-downloader/releases/download/v{}/amp-downloader-windows-x64.ampplugin",
        entry.version
    );
    if entry.url != expected {
        return Err("Catalog download must match its exact release tag and package".into());
    }
    Ok(())
}
pub(super) fn fetch() -> Result<Vec<Entry>, String> {
    let entries: Vec<Entry> = serde_json::from_slice(&crate::media_lookup::bytes(CATALOG, 65536)?)
        .map_err(|e| e.to_string())?;
    if entries.len() > 1 {
        return Err("Unexpected catalog size".into());
    }
    for entry in &entries {
        validate(entry)?;
    }
    Ok(entries)
}
pub(super) fn download(entry: &Entry) -> Result<package::Pending, String> {
    validate(entry)?;
    let bytes = crate::media_lookup::bytes(&entry.url, 64 * 1024 * 1024)?;
    if format!("{:x}", Sha256::digest(&bytes)) != entry.sha256 {
        return Err("Downloaded package checksum does not match the catalog".into());
    }
    let mut file = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut file, &bytes).map_err(|e| e.to_string())?;
    let pending = package::inspect(file.path())?;
    if pending.manifest.id != entry.id || pending.manifest.version != entry.version {
        return Err("Package identity does not match the catalog".into());
    }
    Ok(pending)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_requires_exact_tag_platform_api_and_digest() {
        let mut entry=Entry {size:0,release_notes:String::new(),id:"amp-downloader".into(),name:"AMP Downloader".into(),version:"0.1.1".into(),platform:"windows-x86_64".into(),host_api:amp_plugin::HOST_API,url:"https://github.com/gitwide-cloud/amp-downloader/releases/download/v0.1.1/amp-downloader-windows-x64.ampplugin".into(),sha256:"a".repeat(64)};
        assert!(validate(&entry).is_ok());
        let good = entry.clone();
        entry.url.push_str("?other=release");
        assert!(validate(&entry).is_err());
        entry = good.clone();
        entry.host_api = 1;
        assert!(validate(&entry).is_err());
        entry = good.clone();
        entry.platform = "android".into();
        assert!(validate(&entry).is_err());
        entry = good;
        entry.sha256 = "not-a-checksum".into();
        assert!(validate(&entry).is_err());
    }
}
