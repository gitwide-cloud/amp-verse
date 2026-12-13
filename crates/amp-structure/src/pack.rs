//! Explicit local pack, externally pinned by its manifest digest. No downloads.
use crate::{Result, digest, hash};
use serde::Deserialize;
use sha2::{Digest, Sha256};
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
/// Check the original ancestor chain before a worker opens an explicitly selected input.
pub fn original_path(path: &Path) -> Result<()> {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    };
    if !absolute.is_absolute() {
        return Err("Pack path could not be resolved absolutely".into());
    }
    let mut cursor = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => return Err("Pack parent traversal is not allowed".into()),
            Component::CurDir => (),
            // A verbatim drive prefix is not itself a filesystem path. Check it
            // together with RootDir, then check every actual ancestor as before.
            Component::Prefix(_) => cursor.push(component),
            _ => {
                cursor.push(component);
                regular(&cursor)?;
            }
        }
    }
    Ok(())
}
pub fn bounded(path: &Path, maximum: usize) -> Result<Vec<u8>> {
    if maximum > isize::MAX as usize {
        return Err("Invalid input bound".into());
    }
    let metadata = regular(path)?;
    if !metadata.is_file() || metadata.len() > maximum as u64 {
        return Err("Input type or byte limit differs".into());
    }
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(
            (maximum as u64)
                .checked_add(1)
                .ok_or("Invalid input bound")?,
        )
        .read_to_end(&mut data)?;
    if data.len() > maximum {
        return Err("Input grew beyond its byte limit".into());
    }
    Ok(data)
}
fn asset_path(root: &Path, entry: &Asset, maximum: usize) -> Result<PathBuf> {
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
    Ok(absolute.canonicalize()?)
}
/// Verify a declared relative file's bounded length and checksum without loading code.
pub fn asset(root: &Path, entry: &Asset, maximum: usize) -> Result<PathBuf> {
    let path = asset_path(root, entry, maximum)?;
    let (bytes, actual) = fingerprint(&path, entry.bytes)?;
    if bytes != entry.bytes || actual != entry.sha256 {
        return Err("Pack asset size or checksum differs".into());
    }
    Ok(path)
}

#[derive(Clone, Copy)]
pub(crate) struct InventoryLimits {
    pub files: usize,
    pub entries: usize,
}
const WORKER_LIMITS: InventoryLimits = InventoryLimits {
    files: 32,
    entries: 128,
};
pub(crate) fn inventory(
    root: &Path,
    folder: &Path,
    expected: &HashSet<String>,
    depth: usize,
    visited: &mut usize,
    identities: &mut HashSet<same_file::Handle>,
    limits: InventoryLimits,
) -> Result<usize> {
    if depth > 8 {
        return Err("Pack directory nesting exceeds its bound".into());
    }
    let mut count = 0;
    for item in fs::read_dir(folder)? {
        let path = item?.path();
        *visited += 1;
        if *visited > limits.entries {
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
            count += inventory(
                root,
                &path,
                expected,
                depth + 1,
                visited,
                identities,
                limits,
            )?;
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
        if count > limits.files {
            return Err("Pack member count exceeds its bound".into());
        }
    }
    Ok(count)
}
fn open_index(path: &Path, expected: &str) -> Result<Index> {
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
    if inventory(
        &root,
        &root,
        &names,
        0,
        &mut 0,
        &mut HashSet::new(),
        WORKER_LIMITS,
    )? != names.len()
    {
        return Err("Pack inventory differs".into());
    }
    let worker = asset(&root, &manifest.worker, 32 * 1024 * 1024)?;
    for notice in &manifest.notices {
        asset(&root, notice, 1024 * 1024)?;
    }
    let model = asset_path(&root, &manifest.model, 100 * 1024 * 1024)?;
    let runtime = asset_path(&root, &manifest.runtime, 100 * 1024 * 1024)?;
    Ok(Index {
        root,
        manifest,
        worker,
        model,
        runtime,
    })
}

/// Read-only verified metadata. Inspection never loads a model or native library.
pub struct Index {
    root: PathBuf,
    manifest: Manifest,
    worker: PathBuf,
    model: PathBuf,
    runtime: PathBuf,
}
impl Index {
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    pub fn worker(&self) -> &Path {
        &self.worker
    }
    pub fn runtime(&self) -> &Path {
        &self.runtime
    }
    pub fn read_model(&self) -> Result<Vec<u8>> {
        let data = bounded(&self.model, self.manifest.model.bytes)?;
        if data.len() != self.manifest.model.bytes || hash(&data) != self.manifest.model.sha256 {
            return Err("Model changed after pack inspection".into());
        }
        Ok(data)
    }
}

/// Validate a pack without loading model bytes or executing any native code.
pub fn inspect(path: &Path, expected: &str) -> Result<Index> {
    let index = open_index(path, expected)?;
    asset(&index.root, &index.manifest.model, 100 * 1024 * 1024)?;
    asset(&index.root, &index.manifest.runtime, 100 * 1024 * 1024)?;
    Ok(index)
}

/// Worker entry: host inspection alone never grants permission to run another binary.
pub fn load(path: &Path, expected: &str) -> Result<Pack> {
    let index = open_index(path, expected)?;
    let (_, worker_hash) = fingerprint(&std::env::current_exe()?, 32 * 1024 * 1024)?;
    if worker_hash != index.manifest.worker.sha256 {
        return Err("Worker differs from selected pack".into());
    }
    let model = index.read_model()?;
    asset(&index.root, &index.manifest.runtime, 100 * 1024 * 1024)?;
    Ok(Pack {
        manifest: index.manifest,
        model,
        runtime: index.runtime,
    })
}

fn fingerprint(path: &Path, maximum: usize) -> Result<(usize, String)> {
    if maximum > isize::MAX as usize {
        return Err("Invalid input bound".into());
    }
    let meta = regular(path)?;
    if !meta.is_file() || meta.len() > maximum as u64 {
        return Err("Input type or byte limit differs".into());
    }
    let mut file = fs::File::open(path)?.take(
        (maximum as u64)
            .checked_add(1)
            .ok_or("Invalid input bound")?,
    );
    let mut digest = Sha256::new();
    let mut count = 0;
    let mut block = [0; 65536];
    loop {
        let n = file.read(&mut block)?;
        if n == 0 {
            break;
        }
        count += n;
        if count > maximum {
            return Err("Input grew beyond its byte limit".into());
        }
        digest.update(&block[..n]);
    }
    Ok((count, format!("{:x}", digest.finalize())))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, PathBuf, String) {
        let root = tempfile::tempdir().unwrap();
        let entry = |name: &str, value: &[u8]| {
            fs::write(root.path().join(name), value).unwrap();
            serde_json::json!({"file":name,"bytes":value.len(),"sha256":hash(value)})
        };
        let value = serde_json::json!({"protocol":1,"provider":"cpu","os":std::env::consts::OS,"arch":std::env::consts::ARCH,"checkpoint_sha256":CHECKPOINT,"runtime_version":"1.22.1",
          "worker":entry("worker.bin",b"not executed"),"model":entry("model.onnx",b"model fixture"),"runtime":entry("runtime.bin",b"not loaded"),"notices":[entry("LICENSE",b"test notice")]});
        let bytes = serde_json::to_vec(&value).unwrap();
        let path = root.path().join("manifest.json");
        fs::write(&path, &bytes).unwrap();
        (root, path, hash(&bytes))
    }
    #[test]
    fn host_inspection_is_read_only_and_worker_identity_stays_mandatory() {
        let (_root, path, sha) = fixture();
        let index = inspect(&path, &sha).unwrap();
        assert!(index.worker().ends_with("worker.bin"));
        assert!(index.runtime().ends_with("runtime.bin"));
        assert_eq!(index.manifest().checkpoint_sha256, CHECKPOINT);
        assert_eq!(index.read_model().unwrap(), b"model fixture");
        assert!(
            load(&path, &sha).is_err(),
            "An inspected pack never authorizes this unrelated test binary"
        );
    }
    #[test]
    fn model_changes_after_inspection_are_rejected_before_loading() {
        let (root, path, sha) = fixture();
        let index = inspect(&path, &sha).unwrap();
        fs::write(root.path().join("model.onnx"), b"changed bytes").unwrap();
        assert!(index.read_model().is_err());
        assert!(inspect(&path, &sha).is_err());
    }
    #[cfg(windows)]
    #[test]
    fn canonical_verbatim_paths_preserve_validation() {
        let (root, path, sha) = fixture();
        let path = path.canonicalize().unwrap();
        assert!(inspect(&path, &sha).is_ok());
        fs::write(root.path().join("model.onnx"), b"changed bytes").unwrap();
        assert!(inspect(&path, &sha).is_err());
    }
    #[test]
    fn inspection_requires_the_manifest_pin_and_exact_inventory() {
        let (root, path, sha) = fixture();
        assert!(inspect(&path, &"0".repeat(64)).is_err());
        fs::write(root.path().join("extra"), b"unexpected").unwrap();
        assert!(inspect(&path, &sha).is_err());
    }
    #[test]
    fn streamed_hash_covers_the_last_block_and_rejects_truncation_or_overflow() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("bytes");
        let bytes: Vec<_> = (0..200_003).map(|i| (i % 251) as u8).collect();
        fs::write(&path, &bytes).unwrap();
        assert_eq!(
            fingerprint(&path, bytes.len()).unwrap(),
            (bytes.len(), hash(&bytes))
        );
        assert!(fingerprint(&path, bytes.len() - 1).is_err());
        assert!(fingerprint(&path, usize::MAX).is_err());
        assert!(bounded(&path, usize::MAX).is_err());
    }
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
                &mut HashSet::new(),
                WORKER_LIMITS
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
