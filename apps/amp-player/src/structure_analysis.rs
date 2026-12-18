//! Explicit optional-model controls and proposal-only single-track analysis.
use amp_core::{
    Preparation,
    coordination::{Claimed, Lease},
    preparation,
};
use amp_structure::store::Store;
use amp_structure_host::{
    decoder::{Decoder, Tool},
    job::{self, Job},
    process,
};
use eframe::egui;
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path, time::Duration};
type Result<T> = std::result::Result<T, String>;

mod sections;
pub use sections::{run as run_sections, show as show_section_proposals};

pub fn check_sections() -> Result<()> {
    store()?
        .selected_sections()
        .map_err(|e| e.to_string())?
        .ok_or("Install the section pack in song preparation first.")?;
    crate::addon_root::winner("stems-live")
        .ok_or("Install Live stems before requesting section suggestions.")?;
    tool("ffmpeg")?;
    tool("ffprobe")?;
    Ok(())
}

fn store() -> Result<Store> {
    Store::open(&crate::addon_root::write("structure-models")?).map_err(|e| e.to_string())
}
fn fingerprint(path: &Path, maximum: u64) -> Result<String> {
    let metadata = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > maximum {
        return Err("Selected file type/size is unsupported".into());
    }
    let mut file = std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(maximum + 1);
    let mut hash = Sha256::new();
    let mut bytes = 0;
    let mut buffer = [0; 65536];
    loop {
        let count = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        if bytes > maximum {
            return Err("Selected file grew beyond its size limit".into());
        }
        hash.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
fn tool(name: &str) -> Result<Tool> {
    #[cfg(windows)]
    let path = {
        let executable = std::env::current_exe().map_err(|e| e.to_string())?;
        executable
            .parent()
            .ok_or("App folder unavailable")?
            .join(format!("{name}.exe"))
    };
    #[cfg(not(windows))]
    let path = Path::new("/usr/bin").join(name);
    let hash = fingerprint(&path, 512 * 1024 * 1024)
        .map_err(|e| format!("The installed {name} audio tool is required: {e}"))?;
    Tool::selected(path, hash)
}

#[cfg(all(test, target_os = "linux"))]
mod decoder_tests {
    use super::*;

    #[test]
    #[ignore = "requires the supported Linux system ffmpeg/ffprobe installation"]
    fn installed_system_tools_probe_generated_mp3() {
        let scratch = tempfile::tempdir().unwrap();
        let source = scratch.path().join("generated.mp3");
        assert!(
            amp_core::command("ffmpeg")
                .args([
                    "-nostdin",
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-n",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=1",
                    "-ar",
                    "44100",
                    "-ac",
                    "2",
                    "-c:a",
                    "libmp3lame",
                ])
                .arg(&source)
                .status()
                .unwrap()
                .success()
        );
        let before = std::fs::read(&source).unwrap();
        let decoder = Decoder {
            ffmpeg: tool("ffmpeg").unwrap(),
            ffprobe: tool("ffprobe").unwrap(),
            native: None,
        };
        let (_control, mut stop) = process::cancellation();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        assert_eq!(
            runtime
                .block_on(decoder.probe_mp3(&source, &mut stop))
                .unwrap(),
            (44100, 2)
        );
        assert_eq!(std::fs::read(source).unwrap(), before);
    }
}

mod models;
pub use models::Models;

pub fn run(
    root: &Path,
    relative: &Path,
    expected: Option<&[u8]>,
    stop: &mut process::Stop,
) -> Result<(Preparation, Option<Vec<u8>>)> {
    if stop.flag.load(std::sync::atomic::Ordering::Acquire) {
        return Err("Beat suggestion cancelled".into());
    }
    let bundle = store()?
        .selected()
        .map_err(|e| e.to_string())?
        .ok_or("Install an optional beat-model pack first")?;
    let audio = amp_core::resolve(root, relative).map_err(|e| e.to_string())?;
    let (base, revision) = preparation::load_with_revision(&audio)?;
    if revision.as_deref() != expected {
        return Err(
            "Song preparation changed; reopen it before requesting a beat suggestion".into(),
        );
    }
    let source_sha = fingerprint(&audio, 64 * 1024 * 1024)?;
    let device = amp_core::coordination::device_id()?;
    let lease = match Lease::claim(
        root,
        relative,
        "structure-proposal-1",
        &device,
        Duration::from_secs(300),
    )? {
        Claimed::Owned(lease) => lease,
        _ => return Err("Another device is already preparing this song".into()),
    };
    let attempt = (|| -> Result<()> {
        let decoder = Decoder {
            ffmpeg: tool("ffmpeg")?,
            ffprobe: tool("ffprobe")?,
            native: None,
        };
        let scratch = tempfile::Builder::new()
            .prefix("amp-beat-job-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        let job = Job {
            source: audio.clone(),
            source_sha256: source_sha.clone(),
            base_revision_sha256: format!("{:x}", Sha256::digest(expected.unwrap_or_default())),
            job_id: amp_core::coordination::token().replace('-', ""),
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let result =
            runtime.block_on(job::analyze(&bundle, decoder, &job, scratch.path(), stop))?;
        let mut candidate = base;
        candidate.source_sha256 = Some(source_sha);
        candidate
            .extensions
            .insert("structure_grid".into(), result.grid.proposal()?);
        candidate
            .extensions
            .insert("structure_preprocessing".into(), result.preprocessing);
        preparation::publish_proposal_claimed_cancellable(
            root, relative, &candidate, expected, &lease, &stop.flag,
        )
    })();
    finish_attempt(&lease, attempt)?;
    preparation::load_with_revision(&audio)
}

// Successful publication already completes the lease under the commit lock.
// Failed/cancelled work must release only its own still-current claim for retry.
fn finish_attempt(lease: &Lease, result: Result<()>) -> Result<()> {
    match result {
        Ok(()) => Ok(()),
        Err(failure) => match lease.release() {
            Ok(()) => Err(failure),
            Err(cleanup) => Err(format!("{failure}; analysis claim cleanup: {cleanup}")),
        },
    }
}

pub fn show_grid_proposals(ui: &mut egui::Ui, preparation: &Preparation) {
    let Some(records) = preparation
        .extensions
        .get("analysis_proposals")
        .and_then(|v| v.as_object())
    else {
        return;
    };
    for (key, record) in records
        .iter()
        .filter(|(_, v)| v["analysis_type"] == "structure-proposal-1")
    {
        let grid = &record["proposal"]["structure_grid"];
        let Some(beats) = grid["beats"].as_array() else {
            continue;
        };
        let downbeats = grid["downbeats"].as_array().map_or(0, Vec::len);
        egui::CollapsingHeader::new(format!(
            "Alternative beat grid · {} beats · {downbeats} downbeats",
            beats.len()
        ))
        .id_salt(key)
        .show(ui, |ui| {
            ui.label("The current grid remains active. This suggestion is not reviewed.");
            if let Some(bpm) = grid["median_bpm"].as_f64() {
                ui.label(format!("Estimated median tempo: {bpm:.2} BPM"));
            }
            egui::ScrollArea::vertical().max_height(180.).show_rows(
                ui,
                ui.text_style_height(&egui::TextStyle::Body),
                beats.len(),
                |ui, range| {
                    for i in range {
                        if let Some(seconds) = beats[i].as_f64() {
                            ui.label(format!("Beat {} · {seconds:.3} s", i + 1));
                        }
                    }
                },
            );
        });
    }
}

#[cfg(test)]
mod claim_tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, Lease) {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("song.mp3"), b"generated claim identity").unwrap();
        let lease = claim(root.path(), "one");
        (root, lease)
    }
    fn claim(root: &Path, device: &str) -> Lease {
        match Lease::claim(
            root,
            Path::new("song.mp3"),
            "structure-proposal-1",
            device,
            Duration::from_secs(300),
        )
        .unwrap()
        {
            Claimed::Owned(lease) => lease,
            _ => panic!("claim must be immediately available"),
        }
    }
    #[test]
    fn failure_or_cancellation_allows_immediate_retry() {
        for failure in ["Beat suggestion cancelled", "Decoder failed"] {
            let (root, lease) = fixture();
            assert_eq!(
                finish_attempt(&lease, Err(failure.into())).unwrap_err(),
                failure
            );
            let retry = claim(root.path(), "retry");
            retry.renew().unwrap();
            assert_eq!(
                std::fs::read(root.path().join("song.mp3")).unwrap(),
                b"generated claim identity"
            );
        }
    }
    #[test]
    fn stale_cleanup_does_not_release_another_devices_new_claim() {
        let (root, first) = fixture();
        first.finish().unwrap();
        let current = claim(root.path(), "second");
        assert!(
            finish_attempt(&first, Err("cancelled".into()))
                .unwrap_err()
                .starts_with("cancelled;")
        );
        current.renew().unwrap();
        assert!(matches!(
            Lease::claim(
                root.path(),
                Path::new("song.mp3"),
                "structure-proposal-1",
                "third",
                Duration::from_secs(300)
            )
            .unwrap(),
            Claimed::Skipped(_)
        ));
    }
    #[test]
    fn completed_claim_cleanup_is_idempotent() {
        let (root, lease) = fixture();
        lease.finish().unwrap();
        assert_eq!(
            finish_attempt(&lease, Err("read interrupted".into())).unwrap_err(),
            "read interrupted"
        );
        let retry = claim(root.path(), "retry");
        retry.renew().unwrap();
    }
}
