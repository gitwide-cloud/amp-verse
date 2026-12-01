//! Optional source plugin package. Host supplies UI and the existing audio engine.
use serde::{Deserialize, Serialize};
use std::{io::Write, path::PathBuf};

pub const FILE: &str = "amp-podcasts.ampplugin";

#[derive(Clone, Serialize, Deserialize)]
pub struct Package {
    pub id: String,
    pub version: String,
    pub host_api: u32,
}

#[derive(Debug)]
pub enum PackageError {
    Unreadable(String),
    Invalid(String),
}
impl std::fmt::Display for PackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable(e) => write!(f, "Installed package could not be read: {e}"),
            Self::Invalid(e) => write!(f, "Installed package is invalid: {e}"),
        }
    }
}

/// Read the selected installation once. Invalid or unreadable user packages
/// are reported without selecting a different portable copy.
fn package_in(roots: &crate::addon_root::Roots) -> Result<Option<Package>, PackageError> {
    let Some(path) = roots.winner(FILE) else {
        return Ok(None);
    };
    let bytes = crate::addon_root::bounded_read(&path, 65536).map_err(PackageError::Unreadable)?;
    validate(&bytes).map(Some).map_err(PackageError::Invalid)
}

pub fn package() -> Result<Option<Package>, PackageError> {
    package_in(crate::addon_root::roots())
}

pub fn installed() -> bool {
    matches!(package(), Ok(Some(_)))
}

fn preferences() -> Option<PathBuf> {
    crate::theme::settings_path().map(|p| p.with_file_name("podcast-plugin-enabled.txt"))
}
pub fn enabled() -> bool {
    installed() && preference_enabled()
}
pub fn preference_enabled() -> bool {
    preferences()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_none_or(|s| s.trim() != "disabled")
}
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let p = preferences().ok_or("Settings unavailable")?;
    std::fs::create_dir_all(p.parent().ok_or("Settings unavailable")?)
        .map_err(|e| e.to_string())?;
    std::fs::write(p, if enabled { "enabled" } else { "disabled" }).map_err(|e| e.to_string())
}
fn validate(bytes: &[u8]) -> Result<Package, String> {
    if bytes.len() > 65536 {
        return Err("Podcast package exceeds the supported size".into());
    }
    let package: Package = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if package.id != "amp-podcasts"
        || package.host_api != 1
        || amp_updater::release::version(&package.version).is_err()
    {
        return Err("Unsupported AMP Podcasts package. Update AMP Verse first.".into());
    }
    Ok(package)
}
pub fn install(bytes: &[u8]) -> Result<(), String> {
    install_file(&crate::addon_root::write(FILE)?, bytes)?;
    crate::addon_root::reactivate(FILE)?;
    set_enabled(true)
}
fn install_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    validate(bytes)?;
    let directory = path.parent().ok_or("Missing add-on directory")?;
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(directory).map_err(|e| e.to_string())?;
    temp.write_all(bytes).map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Disable the package and hide any portable copy with a persistent user marker.
/// Removal does not require writing into a shared, possibly read-only installation.
pub fn uninstall() -> Result<(), String> {
    set_enabled(false)?;
    crate::addon_root::roots().remove(FILE)
}

const RELEASES: &str = "https://api.github.com/repos/gitwide-cloud/amp-verse/releases?per_page=20";
const DOWNLOADS: &str = "https://github.com/gitwide-cloud/amp-verse/releases/download/";

/// Exact, tag-pinned URL for one asset. `None` for a duplicate name, an
/// unpublished asset, or a URL outside this repository and tag.
fn release_asset(release: &serde_json::Value, name: &str) -> Option<String> {
    let tag = release["tag_name"].as_str()?;
    let mut matching = release["assets"]
        .as_array()?
        .iter()
        .filter(|a| a["name"].as_str() == Some(name));
    let asset = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    if asset["state"].as_str() != Some("uploaded") {
        return None;
    }
    let expected = format!("{DOWNLOADS}{tag}/{name}");
    (asset["browser_download_url"].as_str() == Some(expected.as_str())).then_some(expected)
}

/// The newest release that publishes a package is authoritative. Defects in it
/// are fatal; only releases publishing nothing are skipped.
fn select(releases: &[&serde_json::Value]) -> Result<(String, String), String> {
    for release in releases {
        let tag = release["tag_name"].as_str().unwrap_or("unknown release");
        let names: Vec<&str> = release["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|asset| asset["name"].as_str())
            .filter(|name| name.starts_with("amp-podcasts-") && name.ends_with(".ampplugin"))
            .collect();
        let name = match names.as_slice() {
            [] => continue,
            [name] => *name,
            _ => {
                return Err(format!(
                    "Release {tag} publishes ambiguous podcast packages ({}); installation cancelled.",
                    names.join(", ")
                ));
            }
        };
        let Some(asset) = release_asset(release, name) else {
            return Err(format!(
                "Release {tag} publishes {name} as a duplicate, unpublished or mis-sourced asset; installation cancelled."
            ));
        };
        let checksum = format!("{name}.sha256");
        let Some(checksum_url) = release_asset(release, &checksum) else {
            return Err(format!(
                "Release {tag} publishes {name} without {checksum}; installation cancelled."
            ));
        };
        return Ok((asset, checksum_url));
    }
    Err("No AMP Podcasts package has been published. Use Install downloaded package or open GitHub Releases.".into())
}

pub fn download() -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let listing = crate::media_lookup::bytes(RELEASES, 2 * 1024 * 1024)?;
    let value: serde_json::Value = serde_json::from_slice(&listing).map_err(|e| e.to_string())?;
    let mut releases = value
        .as_array()
        .ok_or("Invalid GitHub release response")?
        .iter()
        .filter(|r| {
            r["draft"] == false
                && r["tag_name"]
                    .as_str()
                    .zip(r["prerelease"].as_bool())
                    .is_some_and(|(tag, pre)| {
                        amp_updater::release::channel_accepts(tag, pre, env!("CARGO_PKG_VERSION"))
                    })
        })
        .collect::<Vec<_>>();
    releases.sort_by_key(|r| {
        std::cmp::Reverse(
            amp_updater::release::version(r["tag_name"].as_str().unwrap_or_default()).ok(),
        )
    });
    let (asset, checksum) = select(&releases)?;
    let data = crate::media_lookup::bytes(&asset, 65536)?;
    let sum = crate::media_lookup::bytes(&checksum, 1024)?;
    let text = std::str::from_utf8(&sum).map_err(|e| e.to_string())?;
    if text.split_whitespace().next() != Some(&format!("{:x}", Sha256::digest(&data))) {
        return Err("Podcast package checksum mismatch; previous installation retained".into());
    }
    install(&data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn write(dir: &Path, version: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(FILE);
        std::fs::write(
            &path,
            format!(r#"{{"id":"amp-podcasts","version":"{version}","host_api":1}}"#),
        )
        .unwrap();
        path
    }

    #[test]
    fn user_copy_wins_even_when_the_shared_copy_is_newer() {
        let local = tempfile::tempdir().unwrap();
        let shared = tempfile::tempdir().unwrap();
        write(local.path(), "1.0.16");
        write(&shared.path().join("addons"), "1.0.17");
        let roots =
            crate::addon_root::Roots::new(Some(shared.path().into()), Some(local.path().into()));
        assert_eq!(package_in(&roots).unwrap().unwrap().version, "1.0.16");
    }

    #[test]
    fn damaged_user_copy_is_an_error_not_a_fallback() {
        let local = tempfile::tempdir().unwrap();
        let shared = tempfile::tempdir().unwrap();
        std::fs::write(local.path().join(FILE), b"{not json").unwrap();
        write(&shared.path().join("addons"), "1.0.17");
        let roots =
            crate::addon_root::Roots::new(Some(shared.path().into()), Some(local.path().into()));
        assert!(matches!(package_in(&roots), Err(PackageError::Invalid(_))));
    }

    #[test]
    fn absent_user_copy_reads_portable_until_removed_and_reinstalled() {
        let local = tempfile::tempdir().unwrap();
        let shared = tempfile::tempdir().unwrap();
        let portable = write(&shared.path().join("addons"), "1.0.17");
        let roots =
            crate::addon_root::Roots::new(Some(shared.path().into()), Some(local.path().into()));
        assert_eq!(package_in(&roots).unwrap().unwrap().version, "1.0.17");
        roots.remove(FILE).unwrap();
        assert!(package_in(&roots).unwrap().is_none());
        assert!(portable.is_file());
        install_file(
            &roots.write(FILE).unwrap(),
            br#"{"id":"amp-podcasts","version":"1.0.18","host_api":1}"#,
        )
        .unwrap();
        std::fs::remove_file(local.path().join(format!("{FILE}.disabled"))).unwrap();
        assert_eq!(package_in(&roots).unwrap().unwrap().version, "1.0.18");
    }

    #[test]
    fn absent_everywhere_is_none() {
        let empty = tempfile::tempdir().unwrap();
        for user in [None, Some(empty.path().join("user"))] {
            let roots = crate::addon_root::Roots::new(Some(empty.path().into()), user);
            assert!(package_in(&roots).unwrap().is_none());
        }
    }

    #[test]
    fn wrong_id_and_wrong_api_are_invalid_not_absent() {
        let directory = tempfile::tempdir().unwrap();
        let roots = crate::addon_root::Roots::new(None, Some(directory.path().into()));
        for body in [
            br#"{"id":"other","version":"1","host_api":1}"#.as_slice(),
            br#"{"id":"amp-podcasts","version":"1","host_api":2}"#,
            br#"{"id":"amp-podcasts","version":"","host_api":1}"#,
        ] {
            std::fs::write(directory.path().join(FILE), body).unwrap();
            assert!(matches!(package_in(&roots), Err(PackageError::Invalid(_))));
        }
    }

    #[test]
    fn failed_install_preserves_the_existing_package() {
        let directory = tempfile::tempdir().unwrap();
        let addon = write(directory.path(), "1.0.16");
        let prior = std::fs::read(&addon).unwrap();
        assert!(install_file(&addon, b"broken package").is_err());
        assert_eq!(std::fs::read(&addon).unwrap(), prior);
        assert!(install_file(&addon, br#"{"id":"other","version":"1","host_api":1}"#).is_err());
        assert_eq!(std::fs::read(&addon).unwrap(), prior);
        assert!(
            install_file(
                &addon,
                br#"{"id":"amp-podcasts","version":"1.0.17","host_api":1}"#
            )
            .is_ok()
        );
        assert_eq!(
            std::fs::read(&addon).unwrap(),
            br#"{"id":"amp-podcasts","version":"1.0.17","host_api":1}"#
        );
    }

    const NAME: &str = "amp-podcasts-1.0.17.ampplugin";
    const SUM: &str = "amp-podcasts-1.0.17.ampplugin.sha256";
    fn url(tag: &str, name: &str) -> String {
        format!("{DOWNLOADS}{tag}/{name}")
    }
    fn release(tag: &str, assets: &[(&str, &str, String)]) -> serde_json::Value {
        serde_json::json!({
            "tag_name": tag,
            "draft": false,
            "prerelease": true,
            "assets": assets.iter().map(|(name, state, url)| serde_json::json!({
                "name": name, "state": state, "browser_download_url": url
            })).collect::<Vec<_>>(),
        })
    }
    fn complete(tag: &str) -> serde_json::Value {
        release(
            tag,
            &[
                (NAME, "uploaded", url(tag, NAME)),
                (SUM, "uploaded", url(tag, SUM)),
            ],
        )
    }

    #[test]
    fn selection_rejects_duplicates_and_tag_mismatched_urls() {
        let duplicate = release(
            "v1.1.0-rc.22",
            &[
                (NAME, "uploaded", url("v1.1.0-rc.22", NAME)),
                (NAME, "uploaded", url("v1.1.0-rc.22", NAME)),
                (SUM, "uploaded", url("v1.1.0-rc.22", SUM)),
            ],
        );
        assert!(release_asset(&duplicate, NAME).is_none());
        let mismatched = release(
            "v1.1.0-rc.22",
            &[
                (NAME, "uploaded", url("v0.3.1", NAME)),
                (SUM, "uploaded", url("v1.1.0-rc.22", SUM)),
            ],
        );
        assert!(release_asset(&mismatched, NAME).is_none());
        let unpublished = release("v1.1.0-rc.22", &[(NAME, "new", url("v1.1.0-rc.22", NAME))]);
        assert!(release_asset(&unpublished, NAME).is_none());
        assert_eq!(
            release_asset(&complete("v1.1.0-rc.22"), NAME).as_deref(),
            Some(url("v1.1.0-rc.22", NAME).as_str())
        );
    }

    #[test]
    fn newest_release_with_a_defect_stops_instead_of_falling_back() {
        let newest = release(
            "v1.1.0-rc.22",
            &[
                (NAME, "uploaded", url("v1.1.0-rc.22", NAME)),
                (NAME, "uploaded", url("v1.1.0-rc.22", NAME)),
            ],
        );
        let older = complete("v1.1.0-rc.21");
        let error = select(&[&newest, &older]).unwrap_err();
        assert!(error.contains("v1.1.0-rc.22"), "{error}");
        assert!(error.contains(NAME), "{error}");
    }

    #[test]
    fn different_candidate_package_names_are_rejected() {
        let other = "amp-podcasts-1.0.18.ampplugin";
        let ambiguous = release(
            "v1.1.0-rc.22",
            &[
                (NAME, "uploaded", url("v1.1.0-rc.22", NAME)),
                (other, "uploaded", url("v1.1.0-rc.22", other)),
                (SUM, "uploaded", url("v1.1.0-rc.22", SUM)),
            ],
        );
        let error = select(&[&ambiguous]).unwrap_err();
        assert!(error.contains("ambiguous"), "{error}");
        assert!(error.contains(NAME), "{error}");
        assert!(error.contains(other), "{error}");
        assert!(error.contains("v1.1.0-rc.22"), "{error}");
    }

    #[test]
    fn missing_checksum_names_release_and_asset_and_stops() {
        let newest = release(
            "v1.1.0-rc.22",
            &[(NAME, "uploaded", url("v1.1.0-rc.22", NAME))],
        );
        let older = complete("v1.1.0-rc.21");
        let error = select(&[&newest, &older]).unwrap_err();
        assert!(error.contains("v1.1.0-rc.22"), "{error}");
        assert!(error.contains(NAME), "{error}");
        assert!(error.contains("without"), "{error}");
    }

    #[test]
    fn release_publishing_nothing_is_skipped() {
        let android_only = release("v0.3.1", &[]);
        let older = complete("v1.1.0-rc.21");
        let (asset, checksum) = select(&[&android_only, &older]).unwrap();
        assert!(asset.contains("v1.1.0-rc.21"), "{asset}");
        assert!(checksum.contains("v1.1.0-rc.21"), "{checksum}");
    }

    #[test]
    fn no_published_package_reports_that_rather_than_a_defect() {
        let error = select(&[&release("v0.3.1", &[])]).unwrap_err();
        assert!(error.contains("has been published"), "{error}");
    }
}
