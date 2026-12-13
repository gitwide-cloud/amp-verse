//! Shared explicit model controls; opening a panel never starts analysis.
use super::{Result, fingerprint, store};
use eframe::egui;
use std::{path::PathBuf, sync::mpsc};

#[derive(Clone, Copy)]
enum Kind {
    Beats,
    Sections,
}
impl Kind {
    fn title(self) -> &'static str {
        match self {
            Self::Beats => "Optional beat model",
            Self::Sections => "Optional section model",
        }
    }
    fn selected(self) -> Result<String> {
        let store = store()?;
        match self {
            Self::Beats => store.selected().map(|v| v.map(|b| b.version().to_owned())),
            Self::Sections => store
                .selected_sections()
                .map(|v| v.map(|b| b.version().to_owned())),
        }
        .map(|version| version.unwrap_or_default())
        .map_err(|e| e.to_string())
    }
    fn install(self, path: PathBuf) -> Result<String> {
        let pin = fingerprint(&path, 128 * 1024 * 1024)?;
        let store = store()?;
        match self {
            Self::Beats => store.install(&path, &pin).map(|b| b.version().to_owned()),
            Self::Sections => store
                .install_sections(&path, &pin)
                .map(|b| b.version().to_owned()),
        }
        .map_err(|e| e.to_string())
    }
    fn rollback(self) -> Result<String> {
        let store = store()?;
        match self {
            Self::Beats => store.rollback().map(|b| b.version().to_owned()),
            Self::Sections => store.rollback_sections().map(|b| b.version().to_owned()),
        }
        .map_err(|e| e.to_string())
    }
}

#[derive(Default)]
pub struct Models {
    beats: Panel,
    sections: Panel,
}
impl Models {
    pub fn show(&mut self, ui: &mut egui::Ui, enabled: bool) {
        self.beats
            .show(ui, enabled && self.sections.job.is_none(), Kind::Beats);
        self.sections
            .show(ui, enabled && self.beats.job.is_none(), Kind::Sections);
    }
    pub fn busy(&self) -> bool {
        self.beats.job.is_some() || self.sections.job.is_some()
    }
}

#[derive(Default)]
struct Panel {
    refreshed: bool,
    version: Option<String>,
    status: String,
    selected: Option<PathBuf>,
    job: Option<mpsc::Receiver<Result<String>>>,
}
impl Panel {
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
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }
    fn receive(&mut self) {
        let result = self.job.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(v) => Some(v),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err(
                "Model operation interrupted; previous selection retained".into(),
            )),
        });
        if let Some(result) = result {
            self.job = None;
            match result {
                Ok(version) => {
                    self.version = (!version.is_empty()).then_some(version);
                    self.status = "Model files verified".into();
                }
                Err(error) => self.status = error,
            }
        }
    }
    fn show(&mut self, ui: &mut egui::Ui, enabled: bool, kind: Kind) {
        self.receive();
        egui::CollapsingHeader::new(kind.title()).show(ui, |ui| {
            ui.label(self.version.as_ref().map_or("No verified model selected".into(), |v| format!("Installed model {v}")));
            ui.weak("Local suggestions only. Existing grids, cues and preparation stay active until review.");
            if matches!(kind, Kind::Sections) {
                ui.weak("Use Suggest song sections below. Requires Live stems and current track analysis. MP3 songs up to 5 minutes 27 seconds are supported; installing a pack never starts analysis.");
            }
            if !self.refreshed && enabled {
                self.refreshed = true;
                self.start(ui.ctx(), move || kind.selected());
            }
            ui.add_enabled_ui(enabled && self.job.is_none(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Choose model pack…").on_hover_text("Choose an .ampmodel from a publisher you trust; model packs contain executable code").clicked() {
                        self.selected = rfd::FileDialog::new().add_filter("AMP model", &["ampmodel"]).pick_file();
                    }
                    if ui.button("Refresh").on_hover_text("Verify this saved model without starting analysis").clicked() {
                        self.start(ui.ctx(), move || kind.selected());
                    }
                    if ui.button("Roll back model").on_hover_text("Verify and select this model's previous version; never changes songs").clicked() {
                        self.start(ui.ctx(), move || kind.rollback());
                    }
                });
                if let Some(path) = self.selected.clone() {
                    ui.label(format!("Selected: {}", path.file_name().unwrap_or_default().to_string_lossy()));
                    ui.weak("Install only a pack you trust. Its worker and native library run locally when you request analysis.");
                    if ui.button("Install selected pack").on_hover_text("Verify the archive and install it; retain this model's previous version for rollback").clicked() {
                        self.start(ui.ctx(), move || kind.install(path));
                    }
                }
            });
            if self.job.is_some() { ui.spinner(); }
            if !self.status.is_empty() { ui.label(&self.status); }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_section_update_preserves_both_displayed_versions_and_allows_retry() {
        let (tx, rx) = mpsc::channel();
        let mut models = Models::default();
        models.beats.version = Some("1.0.0".into());
        models.sections.version = Some("2.0.0".into());
        models.sections.job = Some(rx);
        assert!(models.busy());
        tx.send(Err("Archive checksum differs".into())).unwrap();
        models.sections.receive();
        assert!(!models.busy());
        assert_eq!(models.beats.version.as_deref(), Some("1.0.0"));
        assert_eq!(models.sections.version.as_deref(), Some("2.0.0"));
        assert_eq!(models.sections.status, "Archive checksum differs");
    }
    #[test]
    fn interrupted_section_operation_does_not_report_success() {
        let (tx, rx) = mpsc::channel();
        let mut panel = Panel {
            job: Some(rx),
            version: Some("1.0.0".into()),
            ..Default::default()
        };
        drop(tx);
        panel.receive();
        assert!(panel.job.is_none());
        assert_eq!(panel.version.as_deref(), Some("1.0.0"));
        assert!(panel.status.contains("interrupted"));
    }
}
