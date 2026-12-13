//! Read-only optional-package validation. No installation or native-code loading.
use crate::{Result, digest, hash, pack};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
pub const HEADER: &str = "structure-package.json";
pub const RECIPE: &str = "amp-native-f32-mean-f64-external-hq-1";
const MAX_FILE: usize = 100 * 1024 * 1024;
const MAX_TOTAL: usize = 256 * 1024 * 1024;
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
    preprocessing: Preprocessing,
    files: Vec<pack::Asset>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preprocessing {
    recipe: String,
    library: String,
    attestation: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Attestation {
    schema: u32,
    library_sha256: String,
    source_archive_sha256: String,
    source_commit: String,
    abi_receipt_sha256: String,
    source_build_receipt_sha256: String,
    probe_source_sha256: String,
    header_sha256: String,
    compiler_sha256: String,
    probe_sha256: String,
    abi: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceBuild {
    status: String,
    source_commit: String,
    source_archive_sha256: String,
    library_sha256: String,
    compiler_sha256: String,
    probe_sha256: String,
    probe_source_sha256: String,
    unmodified_source: bool,
    tests_passed: u32,
    tests_failed: u32,
    configuration: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Qualification {
    cases: u32,
    max_event_error_ms: f64,
    audio_unchanged: bool,
    active_preparation_unchanged: bool,
    owner_media_touched: bool,
    host_report_sha256: String,
}
/// Metadata is private and immutable; this is not a lock against later file edits.
pub struct Bundle {
    root: PathBuf,
    manifest: Manifest,
    worker: pack::Index,
    native: NativeSpec,
}
/// Selected, hash-verified native metadata; no library has been loaded.
#[derive(Clone)]
pub struct NativeSpec {
    path: PathBuf,
    sha256: String,
    abi: Value,
}
impl NativeSpec {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
    pub fn abi(&self) -> &Value {
        &self.abi
    }
}
impl Bundle {
    pub fn header_path(&self) -> PathBuf {
        self.root.join(HEADER)
    }
    pub fn worker_manifest_path(&self) -> PathBuf {
        self.root.join(&self.manifest.worker_manifest)
    }
    pub fn version(&self) -> &str {
        &self.manifest.version
    }
    pub fn source_revision(&self) -> &str {
        &self.manifest.source_revision
    }
    pub fn worker(&self) -> &pack::Index {
        &self.worker
    }
    pub fn worker_manifest_sha256(&self) -> &str {
        &self.manifest.worker_manifest_sha256
    }
    pub fn native(&self) -> &NativeSpec {
        &self.native
    }
}
pub(crate) fn source_revision(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub(crate) fn version(value: &str) -> bool {
    let parts: Vec<_> = value.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u32>().is_ok()
        })
}
fn entry<'a>(manifest: &'a Manifest, name: &str) -> Result<&'a pack::Asset> {
    manifest
        .files
        .iter()
        .find(|a| a.file == name)
        .ok_or_else(|| format!("Required model package asset missing: {name}").into())
}
fn read_json<T: serde::de::DeserializeOwned>(
    root: &Path,
    manifest: &Manifest,
    name: &str,
) -> Result<T> {
    let asset = entry(manifest, name)?;
    read_metadata(root, asset)
}
pub(crate) fn read_metadata<T: serde::de::DeserializeOwned>(
    root: &Path,
    asset: &pack::Asset,
) -> Result<T> {
    let bytes = pack::bounded(&root.join(&asset.file), 65536)?;
    if bytes.len() != asset.bytes || hash(&bytes) != asset.sha256 {
        return Err("Model package metadata changed during inspection".into());
    }
    Ok(serde_json::from_slice(&bytes)?)
}
/// The external header pin must come from verified archive/activation metadata.
/// This validates integrity and pipeline-record consistency, not remote attestation.
pub fn inspect(header: &Path, expected: &str) -> Result<Bundle> {
    if !digest(expected) || header.file_name().and_then(|p| p.to_str()) != Some(HEADER) {
        return Err("Expected model package header and SHA256".into());
    }
    pack::original_path(header)?;
    let bytes = pack::bounded(header, 65536)?;
    if hash(&bytes) != expected {
        return Err("Model package header checksum differs".into());
    }
    let manifest: Manifest = serde_json::from_slice(&bytes)?;
    if manifest.schema != 1
        || manifest.component != "amp-structure"
        || !version(&manifest.version)
        || !source_revision(&manifest.source_revision)
        || manifest.os != std::env::consts::OS
        || manifest.arch != "x86_64"
        || std::env::consts::ARCH != "x86_64"
        || !["windows", "linux"].contains(&manifest.os.as_str())
        || manifest.worker_manifest != "worker/manifest.json"
        || !digest(&manifest.worker_manifest_sha256)
        || manifest.preprocessing.recipe != RECIPE
        || manifest.preprocessing.attestation != "preprocess/attestation.json"
        || manifest.files.is_empty()
        || manifest.files.len() > 40
    {
        return Err("Model package component, version, protocol or platform differs".into());
    }
    let native_name = if cfg!(windows) {
        "preprocess/soxr.dll"
    } else {
        "preprocess/libsoxr.so.0"
    };
    if manifest.preprocessing.library != native_name {
        return Err("Model preprocessing library path differs".into());
    }
    let root = header
        .parent()
        .ok_or("Model package root missing")?
        .canonicalize()?;
    let mut names = HashSet::from([HEADER.to_owned()]);
    let mut total = 0usize;
    for asset in &manifest.files {
        total = total
            .checked_add(asset.bytes)
            .ok_or("Model package size overflow")?;
        if !names.insert(asset.file.to_ascii_lowercase()) || total > MAX_TOTAL {
            return Err("Duplicate or oversized model package".into());
        }
        pack::asset(&root, asset, MAX_FILE)?;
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
        return Err("Model package inventory differs".into());
    }
    if entry(&manifest, &manifest.worker_manifest)?.sha256 != manifest.worker_manifest_sha256 {
        return Err("Worker manifest pin differs".into());
    }
    for name in [
        "sources/soxr-0.1.3.zip",
        "sources/soxr_abi_probe.c",
        "licenses/soxr-LICENCE",
        "licenses/soxr-COPYING.LGPL",
        "licenses/soxr-AUTHORS",
        "licenses/AMP-Verse-MIT.txt",
        "REBUILD.md",
    ] {
        entry(&manifest, name)?;
    }
    let attestation: Attestation =
        read_json(&root, &manifest, &manifest.preprocessing.attestation)?;
    let build: SourceBuild = read_json(&root, &manifest, "preprocess/source-build.json")?;
    let qualification: Qualification = read_json(&root, &manifest, "qualification.json")?;
    let expected_abi = json!({"io_size":32,"io_align":8,"io_offsets":[0,4,8,16,24],"quality_size":48,"quality_align":8,"quality_offsets":[0,8,16,24,32,40],"enum_size":4,"ulong_size":if cfg!(windows){4}else{8},"float64_split":5,"hq":4,"version":"libsoxr-0.1.3"});
    if attestation.schema != 1
        || attestation.abi != expected_abi
        || [
            &attestation.library_sha256,
            &attestation.source_archive_sha256,
            &attestation.abi_receipt_sha256,
            &attestation.source_build_receipt_sha256,
            &attestation.probe_source_sha256,
            &attestation.header_sha256,
            &attestation.compiler_sha256,
            &attestation.probe_sha256,
        ]
        .iter()
        .any(|v| !digest(v))
        || !source_revision(&attestation.source_commit)
        || attestation.library_sha256 != entry(&manifest, native_name)?.sha256
        || attestation.source_archive_sha256 != entry(&manifest, "sources/soxr-0.1.3.zip")?.sha256
        || attestation.probe_source_sha256 != entry(&manifest, "sources/soxr_abi_probe.c")?.sha256
    {
        return Err("Native source/ABI package evidence differs".into());
    }
    let configuration = json!({"shared":true,"openmp":false,"lsr_bindings":false,"avfft":false,"dev_trace":false,"build_type":"Release"});
    if build.status != "passed"
        || !build.unmodified_source
        || build.tests_passed != 9
        || build.tests_failed != 0
        || build.configuration != configuration
        || build.source_commit != attestation.source_commit
        || build.source_archive_sha256 != attestation.source_archive_sha256
        || build.library_sha256 != attestation.library_sha256
        || build.compiler_sha256 != attestation.compiler_sha256
        || build.probe_sha256 != attestation.probe_sha256
        || build.probe_source_sha256 != attestation.probe_source_sha256
    {
        return Err("Native completed-build evidence differs".into());
    }
    if qualification.cases != 9
        || !qualification.max_event_error_ms.is_finite()
        || !(0. ..=10.).contains(&qualification.max_event_error_ms)
        || !qualification.audio_unchanged
        || !qualification.active_preparation_unchanged
        || qualification.owner_media_touched
        || !digest(&qualification.host_report_sha256)
    {
        return Err("Model package qualification record differs".into());
    }
    let worker = pack::inspect(
        &root.join(&manifest.worker_manifest),
        &manifest.worker_manifest_sha256,
    )?;
    let native = NativeSpec {
        path: root.join(native_name),
        sha256: attestation.library_sha256,
        abi: attestation.abi,
    };
    Ok(Bundle {
        root,
        manifest,
        worker,
        native,
    })
}

#[cfg(all(
    test,
    target_arch = "x86_64",
    any(target_os = "windows", target_os = "linux")
))]
#[path = "bundle_tests.rs"]
pub(crate) mod tests;
