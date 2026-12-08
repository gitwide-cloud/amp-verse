//! Explicit local pack, externally pinned by its manifest digest. No downloads.
use crate::{Result, digest, hash};
use serde::Deserialize;
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};

pub const CHECKPOINT: &str = "8c328b45f59d8dd3dff219253ff6a8d6482be57d0133a29140e2febbf8eb8331";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub file: String,
    pub bytes: usize,
    pub sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub protocol: u32,
    pub provider: String,
    pub os: String,
    pub arch: String,
    pub checkpoint_sha256: String,
    pub runtime_version: String,
    pub worker: Asset,
    pub model: Asset,
    pub runtime: Asset,
    pub notices: Vec<Asset>,
}
pub struct Pack {
    pub manifest: Manifest,
    pub model: Vec<u8>,
    pub runtime: PathBuf,
}
fn regular(path: &Path) -> Result<fs::Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() {
        return Err("Pack links are not allowed".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err("Pack reparse points are not allowed".into());
        }
    }
    Ok(metadata)
}
fn original_path(path: &Path) -> Result<()> {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut cursor = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => return Err("Pack parent traversal is not allowed".into()),
            Component::CurDir => (),
            _ => {
                cursor.push(component);
                regular(&cursor)?;
            }
        }
    }
    Ok(())
}
pub fn bounded(path: &Path, maximum: usize) -> Result<Vec<u8>> {
    let metadata = regular(path)?;
    if !metadata.is_file() || metadata.len() > maximum as u64 {
        return Err("Input type or byte limit differs".into());
    }
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(maximum as u64 + 1)
        .read_to_end(&mut data)?;
    if data.len() > maximum {
        return Err("Input grew beyond its byte limit".into());
    }
    Ok(data)
}
fn asset(root: &Path, entry: &Asset, maximum: usize) -> Result<(PathBuf, Vec<u8>)> {
    let path = Path::new(&entry.file);
    if !entry.file.is_ascii()
        || entry
            .file
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || entry.file.is_empty()
        || entry.file.len() > 256
        || entry.file.contains('\\')
        || entry.file.contains(':')
        || path
            .components()
            .any(|p| !matches!(p, Component::Normal(_)))
        || entry.bytes == 0
        || entry.bytes > maximum
        || !digest(&entry.sha256)
    {
        return Err("Pack asset identity or bound differs".into());
    }
    let mut absolute = root.to_owned();
    for part in path.components() {
        absolute.push(part);
        regular(&absolute)?;
    }
    let data = bounded(&absolute, entry.bytes)?;
    if data.len() != entry.bytes || hash(&data) != entry.sha256 {
        return Err("Pack asset size or checksum differs".into());
    }
    Ok((absolute.canonicalize()?, data))
}
fn inventory(
    root: &Path,
    folder: &Path,
    expected: &HashSet<String>,
    depth: usize,
    visited: &mut usize,
    identities: &mut HashSet<same_file::Handle>,
) -> Result<usize> {
    if depth > 8 {
        return Err("Pack directory nesting exceeds its bound".into());
    }
    let mut count = 0;
    for item in fs::read_dir(folder)? {
        let path = item?.path();
        *visited += 1;
        if *visited > 128 {
            return Err("Pack directory entry count exceeds its bound".into());
        }
        let metadata = regular(&path)?;
        if metadata.is_dir() {
            let prefix = path
                .strip_prefix(root)?
                .to_str()
                .ok_or("Pack directory is not Unicode")?
                .replace('\\', "/")
                .to_ascii_lowercase()
                + "/";
            if !expected.iter().any(|name| name.starts_with(&prefix)) {
                return Err("Unexpected pack directory".into());
            }
            count += inventory(root, &path, expected, depth + 1, visited, identities)?;
        } else if metadata.is_file() {
            if !identities.insert(same_file::Handle::from_path(&path)?) {
                return Err("Pack physical file aliases are not allowed".into());
            }
            let name = path
                .strip_prefix(root)?
                .to_str()
                .ok_or("Pack path is not Unicode")?
                .replace('\\', "/")
                .to_ascii_lowercase();
            if !expected.contains(&name) {
                return Err("Unexpected pack file".into());
            }
            count += 1;
        } else {
            return Err("Pack contains a nonregular member".into());
        }
        if count > 32 {
            return Err("Pack member count exceeds its bound".into());
        }
    }
    Ok(count)
}
pub fn load(path: &Path, expected: &str) -> Result<Pack> {
    if !digest(expected) {
        return Err("An external manifest SHA256 is required".into());
    }
    original_path(path)?;
    let bytes = bounded(path, 65536)?;
    if hash(&bytes) != expected {
        return Err("Selected pack manifest checksum differs".into());
    }
    let manifest: Manifest = serde_json::from_slice(&bytes)?;
    if manifest.protocol != 1
        || manifest.provider != "cpu"
        || manifest.os != std::env::consts::OS
        || manifest.arch != std::env::consts::ARCH
        || manifest.checkpoint_sha256 != CHECKPOINT
        || manifest.runtime_version != "1.22.1"
        || manifest.notices.is_empty()
        || manifest.notices.len() > 16
    {
        return Err("Selected pack protocol, model, runtime or platform differs".into());
    }
    let root = path
        .parent()
        .ok_or("Pack directory missing")?
        .canonicalize()?;
    let mut names = HashSet::new();
    for entry in [&manifest.worker, &manifest.model, &manifest.runtime]
        .into_iter()
        .chain(&manifest.notices)
    {
        if !names.insert(entry.file.to_ascii_lowercase()) {
            return Err("Duplicate pack asset path".into());
        }
    }
    let manifest_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Manifest filename is not Unicode")?
        .to_ascii_lowercase();
    if !names.insert(manifest_name) {
        return Err("Manifest overlaps a declared asset".into());
    }
    if inventory(&root, &root, &names, 0, &mut 0, &mut HashSet::new())? != names.len() {
        return Err("Pack inventory differs".into());
    }
    let (_, worker) = asset(&root, &manifest.worker, 32 * 1024 * 1024)?;
    if hash(&bounded(&std::env::current_exe()?, 32 * 1024 * 1024)?) != hash(&worker) {
        return Err("Worker differs from selected pack".into());
    }
    for notice in &manifest.notices {
        asset(&root, notice, 1024 * 1024)?;
    }
    let (_, model) = asset(&root, &manifest.model, 100 * 1024 * 1024)?;
    let (runtime, _) = asset(&root, &manifest.runtime, 100 * 1024 * 1024)?;
    Ok(Pack {
        manifest,
        model,
        runtime,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_and_bounds_are_checked_before_reading() {
        let root = tempfile::tempdir().unwrap();
        for file in ["../model", "/model", "C:model", "nested\\model", ""] {
            let item = Asset {
                file: file.into(),
                bytes: 1,
                sha256: "0".repeat(64),
            };
            assert!(asset(root.path(), &item, 1024).is_err());
        }
        let item = Asset {
            file: "missing".into(),
            bytes: usize::MAX,
            sha256: "0".repeat(64),
        };
        assert!(asset(root.path(), &item, 1024).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn linked_pack_root_is_rejected_before_canonicalization() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("real");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("manifest.json"), b"{}").unwrap();
        let alias = folder.path().join("alias");
        std::os::unix::fs::symlink(&root, &alias).unwrap();
        assert!(original_path(&alias.join("manifest.json")).is_err());
    }
    #[test]
    fn physical_file_aliases_are_rejected() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a"), b"same").unwrap();
        fs::hard_link(folder.path().join("a"), folder.path().join("b")).unwrap();
        let expected = ["a".to_string(), "b".to_string()].into_iter().collect();
        assert!(
            inventory(
                folder.path(),
                folder.path(),
                &expected,
                0,
                &mut 0,
                &mut HashSet::new()
            )
            .is_err()
        );
    }
    #[test]
    fn hashes_and_exact_sizes_are_required() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("item");
        fs::write(&path, b"fixture").unwrap();
        let mut item = Asset {
            file: "item".into(),
            bytes: 7,
            sha256: hash(b"fixture"),
        };
        assert!(asset(root.path(), &item, 1024).is_ok());
        item.bytes = 6;
        assert!(asset(root.path(), &item, 1024).is_err());
        item.bytes = 7;
        item.sha256 = "0".repeat(64);
        assert!(asset(root.path(), &item, 1024).is_err());
        assert!(bounded(&path, 6).is_err());
    }
}
