//! Optional eight-fold section-worker integrity. No inference or preparation writes.
use crate::{Result, digest, hash, pack};
use serde::Deserialize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// Export identities qualified by PR177's original-reference ensemble comparison.
pub const MODELS: [&str; 8] = [
    "e14ba67972487c79224c0d7871d29f4caa69dbdd769b4f432534796849c8222d",
    "b5424a9012930c7a20ad66708f0512d4d0617838f9d30168ff27c0d558e73ef4",
    "ff7994672dbe16d8b8adbe55e6a7ac774a562ece8e467aae1b96f13cabf66ac9",
    "44df521d6dd6bc52d3e743e89607873eda6eb38d7116969c1a0bf5c119152e1c",
    "720a4e725cb38d28ecf06f595de552ceea9a5299a0d078bc73ceb6762a1e1174",
    "21c90e6fc53909f63ac5dbafd3810c91b2d999640345ffbb2aa9dda37144166c",
    "dd835c93adb7014e2d7c46a9951e00aeb16d0f8e8f571ae081079f8cb9b45c83",
    "74c16acb9f53d656e57d1ed36596b1295f5253d9318d3f5fdf1bb3ecabbcc8f8",
];
const MAX_MODEL: usize = 16 * 1024 * 1024;
pub const WINDOWS_SUPPORT_SHA256: &str =
    "f6223a3c9d3e39bb37fefb8dc69bc0b524deae4f45bb3e734c747d9ace6ea02d";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub protocol: u32,
    pub analysis: String,
    pub provider: String,
    pub os: String,
    pub arch: String,
    pub runtime_version: String,
    pub worker: pack::Asset,
    pub models: Vec<pack::Asset>,
    pub runtime: pack::Asset,
    #[serde(default)]
    pub runtime_support: Vec<pack::Asset>,
    pub notices: Vec<pack::Asset>,
}
impl Manifest {
    fn validate(&self) -> Result<()> {
        if self.protocol != 1
            || self.analysis != "allinone-sections"
            || self.provider != "cpu"
            || self.os != std::env::consts::OS
            || self.arch != std::env::consts::ARCH
            || self.runtime_version != "1.22.0"
            || self.models.len() != MODELS.len()
            || self.notices.is_empty()
            || self.notices.len() > 16
            || self
                .models
                .iter()
                .zip(MODELS)
                .any(|(asset, pin)| asset.sha256 != pin)
        {
            return Err("Section pack model order, protocol, runtime or platform differs".into());
        }
        if cfg!(windows) {
            if self.runtime_support.len() != 1 {
                return Err("Section runtime support library is missing".into());
            }
            let support = &self.runtime_support[0];
            let path = Path::new(&support.file);
            if support.sha256 != WINDOWS_SUPPORT_SHA256
                || support.bytes != 22088
                || path.file_name().and_then(|s| s.to_str())
                    != Some("onnxruntime_providers_shared.dll")
                || path.parent() != Path::new(&self.runtime.file).parent()
            {
                return Err("Section runtime support identity or location differs".into());
            }
        } else if !self.runtime_support.is_empty() {
            return Err("Unexpected section runtime support library".into());
        }
        Ok(())
    }
}
pub struct Index {
    root: PathBuf,
    manifest: Manifest,
    worker: PathBuf,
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
    /// Called by the child before accepting input; host inspection never executes code.
    pub fn verify_running_worker(&self) -> Result<()> {
        if hash(&pack::bounded(&std::env::current_exe()?, 32 * 1024 * 1024)?)
            != self.manifest.worker.sha256
        {
            return Err("Section worker differs from selected pack".into());
        }
        Ok(())
    }
    /// Load only the next fold, with fresh integrity checks, instead of retaining eight models.
    pub fn read_model(&self, fold: usize) -> Result<Vec<u8>> {
        let asset = self
            .manifest
            .models
            .get(fold)
            .ok_or("Invalid section fold")?;
        let path = pack::asset(&self.root, asset, MAX_MODEL)?;
        let bytes = pack::bounded(&path, asset.bytes)?;
        if bytes.len() != asset.bytes || hash(&bytes) != asset.sha256 {
            return Err("Section model changed after inspection".into());
        }
        Ok(bytes)
    }
    pub fn verify_runtime(&self) -> Result<()> {
        pack::asset(&self.root, &self.manifest.runtime, 100 * 1024 * 1024)?;
        for support in &self.manifest.runtime_support {
            pack::asset(&self.root, support, 1024 * 1024)?;
        }
        Ok(())
    }
}
/// Inspect the complete pack through the same filesystem/inventory checks as beat packs.
pub fn inspect(path: &Path, expected: &str) -> Result<Index> {
    if !digest(expected) {
        return Err("An external section manifest SHA256 is required".into());
    }
    pack::original_path(path)?;
    let bytes = pack::bounded(path, 65536)?;
    if hash(&bytes) != expected {
        return Err("Section manifest checksum differs".into());
    }
    let manifest: Manifest = serde_json::from_slice(&bytes)?;
    manifest.validate()?;
    let root = path
        .parent()
        .ok_or("Section pack directory missing")?
        .canonicalize()?;
    let mut names = HashSet::new();
    for asset in [&manifest.worker, &manifest.runtime]
        .into_iter()
        .chain(&manifest.models)
        .chain(&manifest.runtime_support)
        .chain(&manifest.notices)
    {
        if !names.insert(asset.file.to_ascii_lowercase()) {
            return Err("Duplicate section pack asset".into());
        }
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid section manifest filename")?;
    if !names.insert(name.to_ascii_lowercase()) {
        return Err("Section manifest overlaps an asset".into());
    }
    if pack::inventory(
        &root,
        &root,
        &names,
        0,
        &mut 0,
        &mut HashSet::new(),
        pack::InventoryLimits {
            files: 32,
            entries: 128,
        },
    )? != names.len()
    {
        return Err("Section pack inventory differs".into());
    }
    let worker = pack::asset(&root, &manifest.worker, 32 * 1024 * 1024)?;
    let runtime = pack::asset(&root, &manifest.runtime, 100 * 1024 * 1024)?;
    for support in &manifest.runtime_support {
        pack::asset(&root, support, 1024 * 1024)?;
    }
    for asset in &manifest.models {
        pack::asset(&root, asset, MAX_MODEL)?;
    }
    for asset in &manifest.notices {
        pack::asset(&root, asset, 1024 * 1024)?;
    }
    Ok(Index {
        root,
        manifest,
        worker,
        runtime,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn manifest() -> Manifest {
        serde_json::from_value(serde_json::json!({"protocol":1,"analysis":"allinone-sections","provider":"cpu","os":std::env::consts::OS,"arch":std::env::consts::ARCH,"runtime_version":"1.22.0","worker":{"file":"worker","bytes":1,"sha256":"a".repeat(64)},"runtime":{"file":"runtime","bytes":1,"sha256":"b".repeat(64)},"runtime_support":if cfg!(windows){vec![serde_json::json!({"file":"onnxruntime_providers_shared.dll","bytes":22088,"sha256":WINDOWS_SUPPORT_SHA256})]}else{vec![]},"models":MODELS.iter().enumerate().map(|(i,sha)|serde_json::json!({"file":format!("fold{i}.onnx"),"bytes":2490747,"sha256":sha})).collect::<Vec<_>>(),"notices":[{"file":"LICENSE","bytes":1,"sha256":"c".repeat(64)}]})).unwrap()
    }
    #[test]
    fn every_qualified_fold_is_required_in_its_original_order() {
        let mut m = manifest();
        m.validate().unwrap();
        m.models.pop();
        assert!(m.validate().is_err());
        let mut m = manifest();
        m.models.swap(0, 1);
        assert!(m.validate().is_err());
        let mut m = manifest();
        m.models[7].sha256 = MODELS[0].into();
        assert!(m.validate().is_err());
    }
    #[test]
    fn runtime_and_analysis_identity_are_not_interchangeable_with_beat_packs() {
        let mut m = manifest();
        m.analysis = "beat-events".into();
        assert!(m.validate().is_err());
        let mut m = manifest();
        m.runtime_version = "1.22.1".into();
        assert!(m.validate().is_err());
        let mut m = manifest();
        m.provider = "cuda".into();
        assert!(m.validate().is_err());
    }
    #[test]
    fn runtime_support_is_platform_specific_and_pinned() {
        let mut m = manifest();
        if cfg!(windows) {
            m.runtime_support.clear();
        } else {
            m.runtime_support.push(pack::Asset {
                file: "onnxruntime_providers_shared.dll".into(),
                bytes: 22088,
                sha256: WINDOWS_SUPPORT_SHA256.into(),
            });
        }
        assert!(m.validate().is_err());
        #[cfg(windows)]
        {
            let mut m = manifest();
            m.runtime_support[0].sha256 = "0".repeat(64);
            assert!(m.validate().is_err());
            let mut m = manifest();
            m.runtime_support[0].file = "elsewhere/onnxruntime_providers_shared.dll".into();
            assert!(m.validate().is_err());
        }
    }
    #[test]
    fn wrong_manifest_pin_and_foreign_files_do_not_load_native_code() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("section.json");
        let bytes = serde_json::to_vec(&serde_json::json!({"invalid":true})).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        assert!(inspect(&path, &"0".repeat(64)).is_err());
        assert!(inspect(&path, &hash(&bytes)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
}
