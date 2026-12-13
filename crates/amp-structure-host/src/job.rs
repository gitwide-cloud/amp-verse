//! Explicit single-track beat proposal. The caller owns review/publication.
use crate::{Result, decoder::Decoder, digest, hash, native_decode, process, read};
use amp_core::beat_worker_protocol as wire;
use amp_structure::bundle;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
static ACTIVE: AtomicBool = AtomicBool::new(false);
const REQUIRED_MEMORY: u64 = 3 * 1024 * 1024 * 1024;
pub(crate) struct Permit;
impl Permit {
    fn claim(available: u64) -> Result<Self> {
        Self::claim_for(
            available,
            REQUIRED_MEMORY,
            "Beat analysis needs at least 3 GiB of available memory; playback is unchanged",
        )
    }
    pub(crate) fn sections() -> Result<Self> {
        Self::claim_for(
            available_memory()?,
            4 * 1024 * 1024 * 1024,
            "Detailed section analysis needs at least 4 GiB of available memory",
        )
    }
    fn claim_for(available: u64, required: u64, message: &str) -> Result<Self> {
        if available < required {
            return Err(message.into());
        }
        ACTIVE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "Another structure analysis job is running")?;
        Ok(Self)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
    }
}

pub struct Job {
    pub source: PathBuf,
    pub source_sha256: String,
    pub base_revision_sha256: String,
    pub job_id: String,
}
pub struct Candidate {
    pub grid: wire::Validated,
    pub preprocessing: Value,
}
/// The pack is explicitly selected; an absent/broken component is an error.
/// MP3 is the first qualified compressed source type. No preparation is written.
pub async fn analyze(
    bundle: &bundle::Bundle,
    mut decoder: Decoder,
    job: &Job,
    scratch: &Path,
    stop: &mut process::Stop,
) -> Result<Candidate> {
    if stop.flag.load(Ordering::Acquire) {
        return Err("Beat analysis cancelled before admission".into());
    }
    if !job.source.is_absolute()
        || !digest(&job.source_sha256)
        || !digest(&job.base_revision_sha256)
        || job.job_id.len() != 32
        || !job
            .job_id
            .bytes()
            .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
    {
        return Err("Beat analysis source/revision identity is invalid".into());
    }
    let _permit = Permit::claim(available_memory()?)?;
    if hash(&read(&job.source, 64 * 1024 * 1024)?) != job.source_sha256 {
        return Err("Selected music changed before beat analysis".into());
    }
    if stop.flag.load(Ordering::Acquire) {
        return Err("Beat analysis cancelled before native loading".into());
    }
    decoder.native = Some(native_decode::Selected::from_bundle(bundle)?);
    let (rate, channels) = decoder.probe(&job.source, stop).await?;
    let snapshot = decoder
        .prepare(
            &job.source,
            &job.source_sha256,
            rate,
            channels,
            scratch,
            stop,
        )
        .await?;
    let worker_manifest = bundle.worker_manifest_path();
    // Recheck all worker assets immediately before executing the selected worker.
    amp_structure::pack::inspect(&worker_manifest, bundle.worker_manifest_sha256())
        .map_err(|e| e.to_string())?;
    let request = json!({"protocol":1,"operation":"beat-events","job_id":job.job_id,"source_file":snapshot.file.path().canonicalize().map_err(|e|e.to_string())?,"source_sha256":snapshot.sha256,"pack_sha256":bundle.worker_manifest_sha256(),"base_revision_sha256":job.base_revision_sha256});
    let mut command = tokio::process::Command::new(bundle.worker().worker());
    command
        .arg(&worker_manifest)
        .arg(bundle.worker_manifest_sha256());
    let response = process::run(
        command,
        &serde_json::to_vec(&request).map_err(|e| e.to_string())?,
        stop,
        Duration::from_secs(130),
    )
    .await?;
    let expected = wire::Expected {
        job: wire::JobIdentity {
            job_id: job.job_id.clone(),
            source_sha256: snapshot.sha256.clone(),
            pack_sha256: bundle.worker_manifest_sha256().into(),
            base_revision_sha256: job.base_revision_sha256.clone(),
        },
        model: wire::ModelIdentity {
            model_sha256: bundle.worker().manifest().model.sha256.clone(),
            runtime_sha256: bundle.worker().manifest().runtime.sha256.clone(),
        },
        samples: snapshot.samples,
        channels: 1,
        memory_limit: if cfg!(windows) {
            wire::MemoryLimit::WindowsJobCommit
        } else {
            wire::MemoryLimit::LinuxAddressSpace
        },
    };
    let grid = wire::validate(&response, &expected)?;
    if stop.flag.load(Ordering::Acquire) {
        return Err("Beat analysis cancelled before proposal handoff".into());
    }
    if hash(&read(&job.source, 64 * 1024 * 1024)?) != job.source_sha256 {
        return Err("Music changed during beat analysis; proposal discarded".into());
    }
    Ok(Candidate {
        grid,
        preprocessing: json!({"engine":snapshot.provenance["recipe"],"original_source_sha256":job.source_sha256,"native_rate":snapshot.native_rate,"native_channels":snapshot.native_channels,"worker_input_sha256":snapshot.sha256,"worker_samples":snapshot.samples,"decoder":snapshot.provenance}),
    })
}

#[cfg(windows)]
fn available_memory() -> Result<u64> {
    // SDK MEMORYSTATUSEX layout. Keeping this one C binding local avoids enabling
    // the entire SystemInformation projection for the decoder/process host.
    #[repr(C)]
    struct MemoryStatus {
        length: u32,
        load: u32,
        total_physical: u64,
        available_physical: u64,
        total_page_file: u64,
        available_page_file: u64,
        total_virtual: u64,
        available_virtual: u64,
        available_extended_virtual: u64,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    }
    let mut status = MemoryStatus {
        length: std::mem::size_of::<MemoryStatus>() as u32,
        load: 0,
        total_physical: 0,
        available_physical: 0,
        total_page_file: 0,
        available_page_file: 0,
        total_virtual: 0,
        available_virtual: 0,
        available_extended_virtual: 0,
    };
    // SAFETY: structure matches the SDK layout, has its required length and is writable.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(status.available_physical)
}

#[cfg(target_os = "linux")]
fn available_memory() -> Result<u64> {
    let memory = std::fs::read_to_string("/proc/meminfo").map_err(|e| e.to_string())?;
    let mut available = memory
        .lines()
        .find_map(|line| {
            line.strip_prefix("MemAvailable:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
        .and_then(|n| n.checked_mul(1024))
        .ok_or("Available memory could not be measured")?;
    // Respect every cgroup-v2 ancestor with a finite memory limit.
    let membership = std::fs::read_to_string("/proc/self/cgroup").map_err(|e| e.to_string())?;
    let unified = membership.lines().find_map(|line| line.strip_prefix("0::"));
    if unified.is_none()
        && membership.lines().any(|line| {
            line.split(':')
                .nth(1)
                .is_some_and(|controllers| controllers.split(',').any(|name| name == "memory"))
        })
    {
        return Err(
            "Beat analysis in cgroup-v1 memory containers is not qualified; use a cgroup-v2 host"
                .into(),
        );
    }
    if let Some(relative) = unified {
        if !relative.starts_with('/') || relative.split('/').any(|p| p == "..") {
            return Err("Cgroup memory path is invalid".into());
        }
        let root = Path::new("/sys/fs/cgroup");
        let mut path = root.join(relative.trim_start_matches('/'));
        loop {
            let limit = path.join("memory.max");
            if limit.try_exists().map_err(|e| e.to_string())? {
                let value = std::fs::read_to_string(limit).map_err(|e| e.to_string())?;
                if value.trim() != "max" {
                    let max = value.trim().parse::<u64>().map_err(|e| e.to_string())?;
                    let used = std::fs::read_to_string(path.join("memory.current"))
                        .map_err(|e| e.to_string())?
                        .trim()
                        .parse::<u64>()
                        .map_err(|e| e.to_string())?;
                    available = available.min(max.saturating_sub(used));
                }
            }
            if path == root {
                break;
            }
            if !path.pop() {
                return Err("Cgroup memory root is invalid".into());
            }
        }
    }
    Ok(available)
}
#[cfg(not(any(windows, target_os = "linux")))]
fn available_memory() -> Result<u64> {
    Err("Beat analysis resource admission is unsupported on this platform".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_and_single_job_limits_release_after_failure() {
        assert!(Permit::claim(REQUIRED_MEMORY - 1).is_err());
        let first = Permit::claim(REQUIRED_MEMORY).unwrap();
        assert!(Permit::claim(REQUIRED_MEMORY).is_err());
        drop(first);
        assert!(Permit::claim(REQUIRED_MEMORY).is_ok());
        let sections = 4 * 1024 * 1024 * 1024;
        assert!(Permit::claim_for(sections - 1, sections, "section budget").is_err());
        let held = Permit::claim_for(sections, sections, "section budget").unwrap();
        assert!(Permit::claim(REQUIRED_MEMORY).is_err());
        drop(held);
        assert!(Permit::claim(REQUIRED_MEMORY).is_ok());
    }
}
