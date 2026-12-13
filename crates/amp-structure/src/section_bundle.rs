//! Section-model package metadata. Installation never loads or executes a model.
use crate::{Result, bundle, digest, hash, pack, section_pack};
use serde::Deserialize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
pub const RECIPE: &str = "amp-stems-mono44100-logbands81-1";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    component: String,
    version: String,
    source_revision: String,
    os: String,
    arch: String,
    worker_manifest: String,
    worker_manifest_sha256: String,
    preprocessing: String,
    qualification: String,
    files: Vec<pack::Asset>,
}
/// Operational evidence, not evidence of beat/section accuracy on music.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Qualification {
    schema: u32,
    status: String,
    os: String,
    worker_sha256: String,
    runtime_sha256: String,
    model_sha256: Vec<String>,
    recipe: String,
    feature_cases: usize,
    inference_frames: Vec<usize>,
    atol: f64,
    rtol: f64,
    peak_rss_bytes: u64,
    elapsed_seconds: f64,
    inputs_unchanged: bool,
    preparation_written: bool,
    musical_accuracy_qualified: bool,
}
impl Qualification {
    fn validate(&self, worker: &section_pack::Manifest) -> Result<()> {
        if self.schema != 1
            || self.status != "passed"
            || self.os != worker.os
            || self.worker_sha256 != worker.worker.sha256
            || self.runtime_sha256 != worker.runtime.sha256
            || self
                .model_sha256
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                != section_pack::MODELS
            || self.recipe != RECIPE
            || !(4..=128).contains(&self.feature_cases)
            || self.inference_frames.len() > 128
            || ![65, 10241]
                .iter()
                .all(|v| self.inference_frames.contains(v))
            || self
                .inference_frames
                .iter()
                .any(|v| !(1..=32768).contains(v))
            || self.inference_frames.windows(2).any(|v| v[0] >= v[1])
            || self.atol != 1e-4
            || self.rtol != 1e-4
            || !(1..=2 * 1024 * 1024 * 1024).contains(&self.peak_rss_bytes)
            || !self.elapsed_seconds.is_finite()
            || !(0. ..=240.).contains(&self.elapsed_seconds)
            || !self.inputs_unchanged
            || self.preparation_written
            || self.musical_accuracy_qualified
        {
            return Err("Section package operational qualification differs".into());
        }
        Ok(())
    }
}
pub struct Bundle {
    root: PathBuf,
    manifest: Manifest,
    worker: section_pack::Index,
    qualified_frames: Vec<usize>,
}
impl Bundle {
    /// Tested inference lengths are evidence, not an assertion of musical accuracy.
    pub fn qualified_frames(&self) -> &[usize] {
        &self.qualified_frames
    }
    pub fn version(&self) -> &str {
        &self.manifest.version
    }
    pub fn source_revision(&self) -> &str {
        &self.manifest.source_revision
    }
    pub fn worker(&self) -> &section_pack::Index {
        &self.worker
    }
    pub fn header_path(&self) -> PathBuf {
        self.root.join(bundle::HEADER)
    }
    pub fn worker_manifest_path(&self) -> PathBuf {
        self.root.join(&self.manifest.worker_manifest)
    }
    pub fn worker_manifest_sha256(&self) -> &str {
        &self.manifest.worker_manifest_sha256
    }
}
pub fn inspect(header: &Path, expected: &str) -> Result<Bundle> {
    if !digest(expected) || header.file_name().and_then(|p| p.to_str()) != Some(bundle::HEADER) {
        return Err("Section package header SHA256 is required".into());
    }
    pack::original_path(header)?;
    let bytes = pack::bounded(header, 65536)?;
    if hash(&bytes) != expected {
        return Err("Section package header checksum differs".into());
    }
    let manifest: Manifest = serde_json::from_slice(&bytes)?;
    if manifest.schema != 1
        || manifest.component != "amp-structure-sections"
        || !bundle::version(&manifest.version)
        || !bundle::source_revision(&manifest.source_revision)
        || manifest.os != std::env::consts::OS
        || manifest.arch != "x86_64"
        || std::env::consts::ARCH != "x86_64"
        || !["windows", "linux"].contains(&manifest.os.as_str())
        || manifest.worker_manifest != "worker/manifest.json"
        || !digest(&manifest.worker_manifest_sha256)
        || manifest.preprocessing != RECIPE
        || manifest.qualification != "qualification.json"
        || manifest.files.is_empty()
        || manifest.files.len() > 40
    {
        return Err("Section package component, recipe, version or platform differs".into());
    }
    let root = header
        .parent()
        .ok_or("Missing section package directory")?
        .canonicalize()?;
    let mut names = HashSet::from([bundle::HEADER.to_owned()]);
    let mut total = 0usize;
    for asset in &manifest.files {
        total = total
            .checked_add(asset.bytes)
            .ok_or("Section package size overflow")?;
        if !names.insert(asset.file.to_ascii_lowercase()) || total > 256 * 1024 * 1024 {
            return Err("Duplicate or oversized section package".into());
        }
        pack::asset(&root, asset, 100 * 1024 * 1024)?;
    }
    if pack::inventory(
        &root,
        &root,
        &names,
        0,
        &mut 0,
        &mut HashSet::new(),
        pack::InventoryLimits {
            files: 41,
            entries: 256,
        },
    )? != names.len()
    {
        return Err("Section package inventory differs".into());
    }
    let find = |name: &str| -> Result<&pack::Asset> {
        manifest
            .files
            .iter()
            .find(|a| a.file == name)
            .ok_or_else(|| format!("Section package is missing {name}").into())
    };
    if find(&manifest.worker_manifest)?.sha256 != manifest.worker_manifest_sha256 {
        return Err("Section worker manifest identity differs".into());
    }
    let worker = section_pack::inspect(
        &root.join(&manifest.worker_manifest),
        &manifest.worker_manifest_sha256,
    )?;
    let qualification: Qualification =
        bundle::read_metadata(&root, find(&manifest.qualification)?)?;
    qualification.validate(worker.manifest())?;
    Ok(Bundle {
        root,
        manifest,
        worker,
        qualified_frames: qualification.inference_frames,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn worker() -> section_pack::Manifest {
        serde_json::from_value(json!({"protocol":1,"analysis":"allinone-sections","provider":"cpu","os":std::env::consts::OS,"arch":std::env::consts::ARCH,"runtime_version":"1.22.0","worker":{"file":"worker","bytes":1,"sha256":"a".repeat(64)},"runtime":{"file":"runtime","bytes":1,"sha256":"b".repeat(64)},"models":section_pack::MODELS.iter().enumerate().map(|(i,sha)|json!({"file":format!("fold{i}.onnx"),"bytes":2490747,"sha256":sha})).collect::<Vec<_>>(),"notices":[{"file":"LICENSE","bytes":1,"sha256":"c".repeat(64)}]})).unwrap()
    }
    fn evidence() -> Qualification {
        serde_json::from_value(json!({"schema":1,"status":"passed","os":std::env::consts::OS,"worker_sha256":"a".repeat(64),"runtime_sha256":"b".repeat(64),"model_sha256":section_pack::MODELS,"recipe":RECIPE,"feature_cases":4,"inference_frames":[65,10241],"atol":1e-4,"rtol":1e-4,"peak_rss_bytes":850042880u64,"elapsed_seconds":40.,"inputs_unchanged":true,"preparation_written":false,"musical_accuracy_qualified":false})).unwrap()
    }
    #[test]
    fn operational_metadata_cannot_misstate_identity_resources_or_accuracy() {
        let w = worker();
        evidence().validate(&w).unwrap();
        let mut q = evidence();
        q.worker_sha256 = "d".repeat(64);
        assert!(q.validate(&w).is_err());
        let mut q = evidence();
        q.model_sha256.swap(0, 1);
        assert!(q.validate(&w).is_err());
        let mut q = evidence();
        q.peak_rss_bytes = 2 * 1024 * 1024 * 1024 + 1;
        assert!(q.validate(&w).is_err());
        let mut q = evidence();
        q.elapsed_seconds = f64::NAN;
        assert!(q.validate(&w).is_err());
        let mut q = evidence();
        q.atol = 1e-3;
        assert!(q.validate(&w).is_err());
        let mut q = evidence();
        q.musical_accuracy_qualified = true;
        assert!(q.validate(&w).is_err());
        let mut q = evidence();
        q.inference_frames = vec![65];
        assert!(q.validate(&w).is_err());
        let mut q = evidence();
        q.inference_frames = vec![65, 65, 10241];
        assert!(q.validate(&w).is_err());
    }
    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    #[test]
    fn a_legacy_pack_cannot_be_installed_as_a_section_pack() {
        let (_root, header, pin) = bundle::tests::fixture();
        let before = std::fs::read(&header).unwrap();
        assert!(inspect(&header, &pin).is_err());
        assert_eq!(std::fs::read(&header).unwrap(), before);
    }
}
