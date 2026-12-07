use super::{Capability, Installed, Manifest, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
    path::{Path, PathBuf},
};
pub(super) const MAX_PACKAGE: u64 = 64 * 1024 * 1024;
#[derive(Clone)]
pub(super) struct Pending {
    pub manifest: Manifest,
    pub grants: Vec<Capability>,
    pub trusted: bool,
    bytes: Vec<u8>,
    files: BTreeMap<String, String>,
}
fn root() -> Result<PathBuf, String> {
    crate::addon_root::write("modules")
}
fn registry() -> Result<PathBuf, String> {
    Ok(root()?.join("registry.json"))
}
fn registry_lock() -> Result<std::fs::File, String> {
    let base = root()?;
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(base.join("registry.lock"))
        .map_err(|e| e.to_string())?;
    fs2::FileExt::try_lock_exclusive(&file).map_err(|_| {
        "Another AMP Verse window is changing plug-ins. Try again when it finishes.".to_owned()
    })?;
    Ok(file)
}
pub(super) fn directory(p: &Installed) -> Result<PathBuf, String> {
    directory_at(&root()?, p)
}
fn directory_at(base: &Path, p: &Installed) -> Result<PathBuf, String> {
    if !amp_plugin::relative(&p.manifest.id)
        || p.digest.len() != 64
        || !p.digest.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Invalid installed package location".into());
    }
    Ok(base.join(&p.manifest.id).join(&p.digest))
}
pub(super) fn load_registry() -> Result<Vec<Installed>, String> {
    let path = registry()?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = crate::addon_root::bounded_read(&path, 1024 * 1024)?;
    let records: Vec<Installed> =
        serde_json::from_slice(&bytes).map_err(|e| format!("Cannot read plug-in registry: {e}"))?;
    if records.len() > 64 {
        return Err("Too many installed modules".into());
    }
    let mut ids = BTreeSet::new();
    for p in &records {
        amp_plugin::validate(&serde_json::to_vec(&p.manifest).map_err(|e| e.to_string())?)?;
        if !p.trusted
            || !ids.insert(&p.manifest.id)
            || p.grants
                .iter()
                .any(|c| !p.manifest.capabilities.contains(c))
        {
            return Err("Invalid stored plug-in permissions".into());
        }
        directory(p)?;
    }
    Ok(records)
}
fn save_registry(records: &[Installed]) -> Result<(), String> {
    crate::addon_root::atomic_write(
        &registry()?,
        &serde_json::to_vec_pretty(records).map_err(|e| e.to_string())?,
    )
}
fn archive(bytes: &[u8]) -> Result<(Manifest, BTreeMap<String, String>), String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if zip.len() > 128 {
        return Err("Package contains too many files".into());
    }
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    let mut manifest = None;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = file.name().trim_end_matches('/').to_owned();
        if !amp_plugin::relative(&name)
            || file.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000)
        {
            return Err("Package contains an unsafe path or symbolic link".into());
        }
        if file.is_dir() {
            continue;
        }
        if files.keys().any(|n: &String| n.eq_ignore_ascii_case(&name)) {
            return Err("Package contains duplicate file paths".into());
        }
        let remaining = MAX_PACKAGE
            .checked_sub(total)
            .ok_or("Expanded package exceeds 64 MiB")?;
        let mut data = Vec::new();
        file.by_ref()
            .take(remaining + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        total += data.len() as u64;
        if total > MAX_PACKAGE {
            return Err("Expanded package exceeds 64 MiB".into());
        }
        if name == "plugin.json" {
            manifest = Some(amp_plugin::validate(&data)?);
        }
        files.insert(name, format!("{:x}", Sha256::digest(&data)));
    }
    let manifest = manifest.ok_or("Package must contain plugin.json at its root")?;
    if let amp_plugin::Runtime::Process { exec, .. } = &manifest.runtime
        && !files.contains_key(exec)
    {
        return Err("Package executable is missing".into());
    }
    Ok((manifest, files))
}
pub(super) fn inspect(path: &Path) -> Result<Pending, String> {
    let bytes = crate::addon_root::bounded_read(path, MAX_PACKAGE)?;
    inspect_bytes(bytes)
}
pub(super) fn inspect_bytes(bytes: Vec<u8>) -> Result<Pending, String> {
    if bytes.len() as u64 > MAX_PACKAGE {
        return Err("Plug-in package exceeds its size limit".into());
    }
    let (manifest, files) = archive(&bytes)?;
    Ok(Pending {
        manifest,
        bytes,
        files,
        grants: Vec::new(),
        trusted: false,
    })
}
pub(super) fn install(p: &Pending, _records: &[Installed]) -> Result<Vec<Installed>, String> {
    let _lock = registry_lock()?;
    install_at(p, &load_registry()?, &root()?)
}
pub(super) fn install_update(p: Pending, expected: &Installed) -> Result<Vec<Installed>, String> {
    let _lock = registry_lock()?;
    let records = load_registry()?;
    install_update_at(p, expected, &records, &root()?)
}
fn install_update_at(
    p: Pending,
    expected: &Installed,
    records: &[Installed],
    base: &Path,
) -> Result<Vec<Installed>, String> {
    let current = records
        .iter()
        .find(|r| r.manifest.id == expected.manifest.id)
        .ok_or("Add-on was removed while updating; download retained for review")?;
    if serde_json::to_vec(current).map_err(|e| e.to_string())?
        != serde_json::to_vec(expected).map_err(|e| e.to_string())?
    {
        return Err("Installed add-on or permissions changed while updating. Check updates again; current installation kept.".into());
    }
    install_at(&p, records, base)
}
fn install_at(p: &Pending, records: &[Installed], base: &Path) -> Result<Vec<Installed>, String> {
    if !p.trusted
        || p.grants
            .iter()
            .any(|c| !p.manifest.capabilities.contains(c))
    {
        return Err("Plug-in trust and permissions must be reviewed".into());
    }
    if records.len() >= 64 && !records.iter().any(|r| r.manifest.id == p.manifest.id) {
        return Err("Module installation limit reached".into());
    }
    let record = Installed {
        manifest: p.manifest.clone(),
        grants: p.grants.clone(),
        trusted: true,
        digest: format!("{:x}", Sha256::digest(&p.bytes)),
        files: p.files.clone(),
    };
    let destination = directory_at(base, &record)?;
    let parent = destination.parent().ok_or("Missing module directory")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let staging = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(Cursor::new(&p.bytes)).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| e.to_string())?;
        if file.is_dir() {
            continue;
        }
        let target = staging.path().join(file.name());
        std::fs::create_dir_all(target.parent().ok_or("Invalid package path")?)
            .map_err(|e| e.to_string())?;
        let mut output = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| e.to_string())?;
        std::io::copy(&mut file, &mut output).map_err(|e| e.to_string())?;
        output.sync_all().map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if let amp_plugin::Runtime::Process { exec, .. } = &record.manifest.runtime
            && exec == file.name()
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
    }
    if !destination.exists() {
        std::fs::rename(staging.path(), &destination).map_err(|e| e.to_string())?;
    }
    verified_at(base, &record)?;
    let mut updated = records
        .iter()
        .filter(|r| r.manifest.id != record.manifest.id)
        .cloned()
        .collect::<Vec<_>>();
    updated.push(record);
    updated.sort_by_key(|r| r.manifest.entry.order);
    // Commit registry last. Until here, the old install is untouched and authoritative.
    crate::addon_root::atomic_write(
        &base.join("registry.json"),
        &serde_json::to_vec_pretty(&updated).map_err(|e| e.to_string())?,
    )?;
    Ok(updated)
}
pub(super) fn verified(p: &Installed) -> Result<(), String> {
    verified_at(&root()?, p)
}
fn verified_at(base: &Path, p: &Installed) -> Result<(), String> {
    let dir = directory_at(base, p)?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let manifest =
        crate::addon_root::bounded_read(&dir.join("plugin.json"), amp_plugin::MAX_MANIFEST as u64)?;
    let parsed = amp_plugin::validate(&manifest)?;
    if serde_json::to_value(parsed).map_err(|e| e.to_string())?
        != serde_json::to_value(&p.manifest).map_err(|e| e.to_string())?
    {
        return Err("Installed manifest changed; reinstall and review the plug-in".into());
    }
    for (name, digest) in &p.files {
        if !amp_plugin::relative(name) {
            return Err("Invalid installed path".into());
        }
        let path = dir.join(name).canonicalize().map_err(|e| e.to_string())?;
        if !path.starts_with(&dir) {
            return Err("Installed path escapes package".into());
        }
        let data = crate::addon_root::bounded_read(&path, MAX_PACKAGE)?;
        if format!("{:x}", Sha256::digest(&data)) != *digest {
            return Err("Installed plug-in files changed; reinstall before opening".into());
        }
    }
    Ok(())
}
pub(super) fn remove(id: &str, _records: &[Installed]) -> Result<Vec<Installed>, String> {
    let _lock = registry_lock()?;
    let records = load_registry()?;
    // Registry removal disables all versions; user state remains, no lower copy reappears.
    let updated = records
        .iter()
        .filter(|r| r.manifest.id != id)
        .cloned()
        .collect::<Vec<_>>();
    if let Some(record) = records.iter().find(|r| r.manifest.id == id) {
        let path = directory(record)?;
        if path.exists() {
            let base = root()?.canonicalize().map_err(|e| e.to_string())?;
            let resolved = path.canonicalize().map_err(|e| e.to_string())?;
            let expected = base.join(&record.manifest.id).join(&record.digest);
            if resolved != expected || !resolved.starts_with(&base) {
                return Err("Cannot remove a package outside managed storage".into());
            }
            // Rename out of the executable location, commit registration, then remove.
            let staging = tempfile::tempdir_in(&base).map_err(|e| e.to_string())?;
            let retired = staging.path().join("retired");
            std::fs::rename(&resolved, &retired).map_err(|e| e.to_string())?;
            if let Err(error) = save_registry(&updated) {
                std::fs::rename(&retired, &resolved)
                    .map_err(|e| format!("{error}; package restoration failed: {e}"))?;
                return Err(error);
            }
            // TempDir owns only the verified, managed package moved above.
            return Ok(updated);
        }
    }
    save_registry(&updated)?;
    Ok(updated)
}
fn state_path(id: &str) -> Result<PathBuf, String> {
    if !amp_plugin::relative(id) {
        return Err("Invalid module state id".into());
    }
    let settings = crate::theme::settings_path().ok_or("Settings unavailable")?;
    Ok(settings
        .with_file_name("module-state")
        .join(format!("{id}.json")))
}
pub(super) fn save_state(id: &str, schema: u32, state: &Value) -> Result<(), String> {
    let bytes =
        serde_json::to_vec(&json!({"schema":schema,"state":state})).map_err(|e| e.to_string())?;
    if bytes.len() > amp_plugin::MAX_MESSAGE {
        return Err("Module state exceeds 1 MiB".into());
    }
    crate::addon_root::atomic_write(&state_path(id)?, &bytes)
}
pub(super) fn load_state(id: &str, schema: u32) -> Result<Value, String> {
    let path = state_path(id)?;
    if !path.exists() {
        return Ok(json!({}));
    }
    let bytes = crate::addon_root::bounded_read(&path, amp_plugin::MAX_MESSAGE as u64)?;
    decode_state(&bytes, schema)
}
fn decode_state(bytes: &[u8], schema: u32) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if v["schema"].as_u64() != Some(schema as u64) {
        return Err(
            "Plug-in settings require migration by its developer; existing settings were kept"
                .into(),
        );
    }
    Ok(v["state"].clone())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn a_running_old_module_cannot_relabel_its_state_as_a_new_schema() {
        let bytes = serde_json::to_vec(&json!({"schema":1,"state":{"query":"kept"}})).unwrap();
        assert_eq!(decode_state(&bytes, 1).unwrap()["query"], "kept");
        assert!(decode_state(&bytes, 2).is_err());
        assert_eq!(decode_state(&bytes, 1).unwrap()["query"], "kept");
    }
    fn zip_files(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    #[test]
    fn rejects_unsafe_duplicate_and_missing_manifest_packages() {
        for bytes in [
            zip_files(&[("../escape", b"x")]),
            zip_files(&[("A", b"x"), ("a", b"y")]),
            zip_files(&[("bin/program", b"x")]),
        ] {
            assert!(archive(&bytes).is_err());
        }
    }
    fn pending(version: &str) -> Pending {
        let mut manifest: Value = serde_json::from_str(include_str!(
            "../../../../plugins/amp-community-tuner/plugin.json"
        ))
        .unwrap();
        manifest["version"] = version.into();
        let manifest = serde_json::to_vec(&manifest).unwrap();
        let bytes = zip_files(&[("plugin.json", &manifest), ("bin/tuner", b"fixture bytes")]);
        let (manifest, files) = archive(&bytes).unwrap();
        Pending {
            manifest,
            files,
            bytes,
            grants: Vec::new(),
            trusted: true,
        }
    }
    #[test]
    fn delayed_update_cannot_restore_removed_or_replace_changed_installation() {
        let directory = tempfile::tempdir().unwrap();
        let base = directory.path();
        let first = install_at(&pending("0.1.0"), &[], base).unwrap();
        let before = std::fs::read(base.join("registry.json")).unwrap();
        assert!(install_update_at(pending("0.2.0"), &first[0], &[], base).is_err());
        let mut changed = first.clone();
        changed[0].trusted = false;
        assert!(install_update_at(pending("0.2.0"), &first[0], &changed, base).is_err());
        assert_eq!(std::fs::read(base.join("registry.json")).unwrap(), before);
        let newer = install_at(&pending("0.3.0"), &first, base).unwrap();
        assert!(install_update_at(pending("0.2.0"), &first[0], &newer, base).is_err());
        verified_at(base, &newer[0]).unwrap();
    }
    #[test]
    fn install_update_and_failed_verification_preserve_registered_package() {
        let directory = tempfile::tempdir().unwrap();
        let base = directory.path();
        let first = install_at(&pending("0.1.0"), &[], base).unwrap();
        let original =
            crate::addon_root::bounded_read(&base.join("registry.json"), 1024 * 1024).unwrap();
        let mut rejected = pending("0.2.0");
        rejected
            .files
            .insert("bin/tuner".into(), "invalid hash".into());
        assert!(install_at(&rejected, &first, base).is_err());
        assert_eq!(std::fs::read(base.join("registry.json")).unwrap(), original);
        verified_at(base, &first[0]).unwrap();
        let second = install_at(&pending("0.3.0"), &first, base).unwrap();
        assert_eq!(second[0].manifest.version, "0.3.0");
        assert_ne!(
            directory_at(base, &first[0]).unwrap(),
            directory_at(base, &second[0]).unwrap()
        );
        std::fs::write(
            directory_at(base, &second[0]).unwrap().join("bin/tuner"),
            b"changed",
        )
        .unwrap();
        assert!(verified_at(base, &second[0]).is_err());
        verified_at(base, &first[0]).unwrap();
    }
    #[test]
    fn failed_install_can_retry_the_same_reviewed_download() {
        let directory = tempfile::tempdir().unwrap();
        let base = directory.path();
        let package = pending("0.1.0");
        let blocker = base.join(&package.manifest.id);
        std::fs::write(&blocker, b"temporary fixture blocker").unwrap();
        assert!(install_at(&package, &[], base).is_err());
        assert!(!package.bytes.is_empty() && package.trusted);
        std::fs::remove_file(blocker).unwrap();
        let installed = install_at(&package, &[], base).unwrap();
        verified_at(base, &installed[0]).unwrap();
    }
}
