//! Explicit, tag-pinned updates from host-owned publisher locations.
use super::Installed;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::Read;

const REPOSITORY: &str = "gitwide-cloud/amp-downloader";
const ASSET: &str = "amp-downloader-windows-x64.ampplugin";
const MAX_PACKAGE: u64 = 64 * 1024 * 1024;

#[derive(Clone)]
pub(super) struct Update {
    pub version: String,
    pub notes: String,
    pub size: u64,
    pub page: String,
    url: String,
    checksum_url: String,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    #[serde(default)]
    body: Option<String>,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    browser_download_url: String,
}
fn read(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    read_progress(url, limit, &mut |_, _| {})
}
fn read_progress(
    url: &str,
    limit: u64,
    progress: &mut impl FnMut(u64, u64),
) -> Result<Vec<u8>, String> {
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
    let mut block = [0u8; 65536];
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
fn asset<'a>(release: &'a Release, name: &str) -> Result<&'a Asset, String> {
    let mut matches = release.assets.iter().filter(|a| a.name == name);
    let found = matches
        .next()
        .ok_or_else(|| format!("{} publishes no {name}", release.tag_name))?;
    let expected = format!(
        "https://github.com/{REPOSITORY}/releases/download/{}/{name}",
        release.tag_name
    );
    if matches.next().is_some()
        || found.state != "uploaded"
        || found.browser_download_url != expected
    {
        return Err(format!(
            "{} has an ambiguous or invalid {name}; installed add-on retained",
            release.tag_name
        ));
    }
    Ok(found)
}
fn select(mut releases: Vec<Release>, installed: &str) -> Result<Option<Update>, String> {
    let current = amp_updater::release::version(installed)?;
    releases.retain(|r| !r.draft && amp_updater::release::version(&r.tag_name).is_ok());
    releases.sort_by_key(|r| std::cmp::Reverse(amp_updater::release::version(&r.tag_name).ok()));
    for release in releases {
        if amp_updater::release::version(&release.tag_name)? <= current {
            return Ok(None);
        }
        if !release.assets.iter().any(|a| a.name == ASSET) {
            continue;
        }
        let binary = asset(&release, ASSET)?;
        let checksum = asset(&release, &format!("{ASSET}.sha256"))?;
        if binary.size == 0 || binary.size > MAX_PACKAGE {
            return Err("Invalid add-on package size".into());
        }
        return Ok(Some(Update {
            version: release.tag_name.trim_start_matches('v').into(),
            notes: release.body.clone().unwrap_or_default(),
            size: binary.size,
            page: format!(
                "https://github.com/{REPOSITORY}/releases/tag/{}",
                release.tag_name
            ),
            url: binary.browser_download_url.clone(),
            checksum_url: checksum.browser_download_url.clone(),
        }));
    }
    Ok(None)
}
pub(super) fn check(installed: &Installed) -> Result<Option<Update>, String> {
    if installed.manifest.id != "amp-downloader" || !cfg!(all(windows, target_arch = "x86_64")) {
        return Ok(None);
    }
    let bytes = read(
        &format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=100"),
        4 * 1024 * 1024,
    )?;
    select(
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
        &installed.manifest.version,
    )
}
pub(super) fn download(
    update: &Update,
    installed: &Installed,
    mut progress: impl FnMut(u64, u64),
) -> Result<super::package::Pending, String> {
    let checksum = read(&update.checksum_url, 1024)?;
    let checksum = std::str::from_utf8(&checksum).map_err(|e| e.to_string())?;
    let mut fields = checksum.split_whitespace();
    let expected = fields.next().ok_or("Empty add-on checksum")?;
    if expected.len() != 64
        || !expected.bytes().all(|b| b.is_ascii_hexdigit())
        || fields.next().map(|s| s.trim_start_matches('*')) != Some(ASSET)
        || fields.next().is_some()
    {
        return Err("Invalid add-on checksum receipt; installed version retained".into());
    }
    let bytes = read_progress(&update.url, update.size, &mut progress)?;
    if bytes.len() as u64 != update.size
        || !format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(expected)
    {
        return Err("Add-on checksum verification failed; installed version retained".into());
    }
    let mut pending = super::package::inspect_bytes(bytes)?;
    if pending.manifest.id != installed.manifest.id
        || pending.manifest.version != update.version
        || pending.manifest.publisher.name != installed.manifest.publisher.name
        || pending.manifest.publisher.key != installed.manifest.publisher.key
    {
        return Err(
            "Update identity does not match the installed add-on; installed version retained"
                .into(),
        );
    }
    // Additional capabilities always go through the existing permission review.
    if pending.manifest.capabilities == installed.manifest.capabilities {
        pending.grants = installed.grants.clone();
        pending.trusted = installed.trusted;
    }
    Ok(pending)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release() -> Release {
        Release {
            tag_name: "v0.1.2".into(),
            draft: false,
            body: None,
            assets: [ASSET, &format!("{ASSET}.sha256")]
                .into_iter()
                .map(|name| Asset {
                    name: name.into(),
                    state: "uploaded".into(),
                    size: 1024,
                    browser_download_url: format!(
                        "https://github.com/{REPOSITORY}/releases/download/v0.1.2/{name}"
                    ),
                })
                .collect(),
        }
    }
    #[test]
    fn rejects_duplicate_and_cross_tag_assets() {
        let mut r = release();
        r.assets[0].browser_download_url =
            r.assets[0].browser_download_url.replace("v0.1.2", "v0.1.1");
        assert!(select(vec![r], "0.1.0").is_err());
        let mut r = release();
        r.assets.push(Asset {
            name: ASSET.into(),
            state: "uploaded".into(),
            size: 1,
            browser_download_url: String::new(),
        });
        assert!(select(vec![r], "0.1.0").is_err());
    }
    #[test]
    fn missing_checksum_stops_at_the_newest_release() {
        let mut r = release();
        r.assets.pop();
        let error = select(vec![r, release()], "0.1.0").err().unwrap();
        assert!(error.contains("v0.1.2"));
        assert!(error.contains("sha256"));
    }
    #[test]
    fn installed_release_is_not_reinstalled() {
        assert!(select(vec![release()], "0.1.2").unwrap().is_none());
    }
}
