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
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};
type Result<T> = std::result::Result<T, String>;

mod sections;
pub use sections::{run as run_sections, show as show_section_proposals};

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
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let path = executable
        .parent()
        .ok_or("App folder unavailable")?
        .join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.into()
        });
    let hash = fingerprint(&path, 512 * 1024 * 1024)
        .map_err(|e| format!("The installed {name} audio tool is required: {e}"))?;
    Tool::selected(path, hash)
}

#[derive(Default)]
pub struct Models {
    refreshed: bool,
    version: Option<String>,
    status: String,
    selected: Option<PathBuf>,
    job: Option<mpsc::Receiver<Result<String>>>,
}
impl Models {
    fn start(
        &mut self,
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<String> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.status = "Checking model files…".into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = work();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub fn show(&mut self, ui: &mut egui::Ui, enabled: bool) {
        if let Some(result) = self.job.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(v) => Some(v),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err(
                "Model operation interrupted; previous selection retained".into(),
            )),
        }) {
            self.job = None;
            match result {
                Ok(version) => {
                    self.version = (!version.is_empty()).then_some(version);
                    self.status = "Model files verified".into();
                }
                Err(error) => self.status = error,
            }
        }
        egui::CollapsingHeader::new("Optional beat model").show(ui,|ui|{
            ui.label(self.version.as_ref().map_or("No verified model selected".into(),|v|format!("Installed model {v}")));
            ui.weak("Local beat suggestions only. Existing grids, cues and preparation stay active until review.");
            if !self.refreshed {self.refreshed=true;self.start(ui.ctx(),||Ok(store()?.selected().map_err(|e|e.to_string())?.map_or(String::new(),|b|b.version().into())));}
            ui.add_enabled_ui(enabled&&self.job.is_none(),|ui|{
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Choose model pack…").on_hover_text("Choose an .ampmodel from a publisher you trust; model packs contain executable code").clicked() {self.selected=rfd::FileDialog::new().add_filter("AMP model",&["ampmodel"]).pick_file();}
                    if ui.button("Refresh").on_hover_text("Verify the saved model without starting analysis").clicked(){self.start(ui.ctx(),||Ok(store()?.selected().map_err(|e|e.to_string())?.map_or(String::new(),|b|b.version().into())));}
                    if ui.button("Roll back model").on_hover_text("Verify and select the previous model version; never changes songs").clicked(){self.start(ui.ctx(),||Ok(store()?.rollback().map_err(|e|e.to_string())?.version().into()));}
                });
                if let Some(path)=self.selected.clone() {
                    ui.label(format!("Selected: {}",path.file_name().unwrap_or_default().to_string_lossy()));
                    ui.weak("Install only a pack you trust. Its worker and native library run locally when you request analysis.");
                    if ui.button("Install selected pack").on_hover_text("Verify the archive and install it; retain the previous model for rollback").clicked(){self.start(ui.ctx(),move||{let pin=fingerprint(&path,128*1024*1024)?;Ok(store()?.install(&path,&pin).map_err(|e|e.to_string())?.version().into())});}
                }
            });
            if self.job.is_some(){ui.spinner();}
            if !self.status.is_empty(){ui.label(&self.status);}
        });
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
}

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
