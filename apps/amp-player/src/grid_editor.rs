//! Library-only grid audition. Never borrows or changes the live DJ decks.
use amp_core::{Library, Preparation, Track, grid_review, preparation};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering::Relaxed,
    time::Instant,
};

struct Comparison {
    label: String,
    grid: Result<std::sync::Arc<amp_core::beat_worker_protocol::Preview>, String>,
}
fn comparisons(preparation: &Preparation) -> Vec<Comparison> {
    let Some(records) = preparation
        .extensions
        .get("analysis_proposals")
        .and_then(|v| v.as_object())
    else {
        return Vec::new();
    };
    records
        .values()
        .filter(|v| v["analysis_type"] == "structure-proposal-1")
        .map(|record| {
            let grid = amp_core::beat_worker_protocol::Preview::from_proposal(
                &record["proposal"]["structure_grid"],
            )
            .map(std::sync::Arc::new);
            let generation = record["generation"]
                .as_u64()
                .map_or(String::new(), |n| format!(" {n}"));
            let label = match &grid {
                Ok(grid) => format!(
                    "Suggestion{generation} · {} beats · {} downbeats",
                    grid.beat_count(),
                    grid.downbeat_count()
                ),
                Err(_) => format!("Suggestion{generation}"),
            };
            Comparison { label, grid }
        })
        .collect()
}

#[derive(Default)]
pub struct Editor {
    pub open: bool,
    pub revision: u64,
    root: PathBuf,
    owner: PathBuf,
    relative: PathBuf,
    path: PathBuf,
    title: String,
    original: Preparation,
    draft: Preparation,
    saved_revision: Option<Vec<u8>>,
    batch: Vec<PathBuf>,
    cursor: f64,
    span: f64,
    wave: crate::waveform::Lane,
    overview: crate::waveform::Lane,
    audio: Option<crate::mixer::Engine>,
    metronome: bool,
    suggestion_click: bool,
    taps: Vec<Instant>,
    status: String,
    dirty: bool,
    comparisons: Vec<Comparison>,
    comparison: Option<usize>,
}

impl Editor {
    pub fn select(&mut self, root: &Path, track: &Track, batch: Vec<PathBuf>) {
        if self.dirty {
            self.open = true;
            if self.root == root && self.path == track.path {
                return;
            }
            self.status =
                "Save the grid or discard your changes before choosing another song.".into();
            return;
        }
        let result = (|| {
            let (owner, relative) =
                amp_core::music_sources::owner(root, &track.path).map_err(|e| e.to_string())?;
            let (original, revision) = preparation::load_with_revision(&owner.join(&relative))?;
            Ok::<_, String>((owner, relative, original, revision))
        })();
        match result {
            Ok((owner, relative, original, revision)) => {
                self.audio = None;
                self.root = root.into();
                self.owner = owner;
                self.relative = relative;
                self.path = track.path.clone();
                self.title = track.title.clone();
                // The scan may be older than another client's saved correction.
                // Its revision and editable fields must describe the same snapshot.
                self.draft = original.clone();
                if revision.is_none() {
                    self.draft.bpm = track.preparation.bpm;
                    self.draft.beat_offset = track.preparation.beat_offset;
                }
                for key in ["audio_properties", "embedded_tags", "embedded_genres"] {
                    if let Some(value) = track.preparation.extensions.get(key) {
                        self.draft
                            .extensions
                            .entry(key.into())
                            .or_insert_with(|| value.clone());
                    }
                }
                self.comparisons = comparisons(&original);
                self.comparison = None;
                self.suggestion_click = false;
                self.wave.comparison_grid = None;
                self.overview.comparison_grid = None;
                self.original = original;
                self.saved_revision = revision;
                self.batch = batch;
                self.cursor = 0.;
                self.span = 16.;
                self.taps.clear();
                self.status.clear();
                self.dirty = false;
                self.open = true;
            }
            Err(e) => {
                self.status = e;
                self.open = true;
            }
        }
    }
    fn compare(&mut self, index: Option<usize>) -> Result<(), String> {
        let grid = match index {
            Some(index) => Some(
                self.comparisons
                    .get(index)
                    .ok_or("Model suggestion is no longer available")?
                    .grid
                    .as_ref()
                    .map_err(Clone::clone)?
                    .clone(),
            ),
            None => None,
        };
        if self.suggestion_click && grid.as_ref().is_some_and(|grid| grid.beat_count() == 0) {
            return Err("Turn off suggestion ticks before selecting a grid with no beats".into());
        }
        if self.suggestion_click
            && let Some(audio) = &mut self.audio
        {
            audio.set_grid_click_preview(grid.clone())?;
        }
        self.suggestion_click &= grid.is_some();
        self.comparison = index;
        self.wave.comparison_grid = grid.clone();
        self.overview.comparison_grid = grid;
        Ok(())
    }
    fn suggestion_for_click(
        &self,
    ) -> Result<std::sync::Arc<amp_core::beat_worker_protocol::Preview>, String> {
        self.wave
            .comparison_grid
            .as_ref()
            .filter(|grid| grid.beat_count() > 0)
            .cloned()
            .ok_or_else(|| "Choose a suggestion with beats before auditioning its ticks".into())
    }
    fn set_suggestion_click(&mut self, enabled: bool) -> Result<(), String> {
        let grid = if enabled {
            Some(self.suggestion_for_click()?)
        } else {
            None
        };
        if let Some(audio) = &mut self.audio {
            audio.set_grid_click_preview(grid)?;
        }
        self.suggestion_click = enabled;
        self.sync_click_controls();
        Ok(())
    }
    fn sync_click_controls(&self) {
        if let Some(audio) = &self.audio {
            audio
                .controls
                .grid_click_bpm
                .store(self.draft.bpm.unwrap_or(120.).to_bits(), Relaxed);
            audio.controls.grid_click_anchor.store(
                self.draft
                    .extensions
                    .get("mix_bar_anchor")
                    .and_then(|v| v.as_f64())
                    .or(self.draft.beat_offset)
                    .unwrap_or(0.)
                    .to_bits(),
                Relaxed,
            );
            let valid = if self.suggestion_click {
                self.wave
                    .comparison_grid
                    .as_ref()
                    .is_some_and(|grid| grid.beat_count() > 0)
            } else {
                grid_review::valid(&self.draft)
            };
            audio
                .controls
                .grid_click
                .store(self.metronome && valid, Relaxed);
        }
    }
    pub fn stop(&mut self) {
        self.audio = None;
    }
    fn neighbor<'a>(&self, library: &'a Library, index: usize, forward: bool) -> Option<&'a Track> {
        let indices: Box<dyn Iterator<Item = usize>> = if forward {
            Box::new(index + 1..self.batch.len())
        } else {
            Box::new((0..index).rev())
        };
        indices
            .filter_map(|i| library.tracks.iter().find(|t| t.path == self.batch[i]))
            .next()
    }
    fn duration(&self) -> f64 {
        self.draft
            .analysis
            .as_ref()
            .map(|a| a.duration)
            .or_else(|| {
                self.draft
                    .extensions
                    .get("audio_properties")?
                    .get("duration")?
                    .as_f64()
            })
            .or(self.draft.cue_out)
            .filter(|v| v.is_finite() && *v > 0.)
            .unwrap_or(300.)
    }
    fn audition(&mut self) -> Result<(), String> {
        let grid = if self.suggestion_click {
            Some(self.suggestion_for_click()?)
        } else {
            None
        };
        let mut track = Track {
            path: self.relative.clone(),
            title: self.title.clone(),
            preparation: self.draft.clone(),
        };
        // Review the whole original recording, independently of saved cue/region bounds.
        track.preparation.cue_in = self.cursor;
        track.preparation.cue_out = None;
        track.preparation.extensions.remove("playback_rate");
        if self.audio.is_none() {
            self.audio = Some(crate::mixer::Engine::new()?);
        }
        self.sync_click_controls();
        if let Some(audio) = &mut self.audio {
            audio.set_grid_click_preview(grid)?;
            audio.load_original(0, &self.owner, &track, true)?;
            audio.set_fader(0.);
        }
        Ok(())
    }
    fn save(&mut self, root: &Path, library: &mut Library) -> Result<(), String> {
        if self.suggestion_click {
            return Err("Switch the metronome to the current gold grid before reviewing it".into());
        }
        if root != self.root {
            return Err("Return to this song's Library before saving its grid".into());
        }
        let approved = grid_review::approve(&self.original, &self.draft)?;
        preparation::save_grid_if_unchanged(
            &self.owner,
            &self.relative,
            &approved,
            self.saved_revision.as_deref(),
        )?;
        let (saved, revision) = preparation::load_with_revision(&self.owner.join(&self.relative))?;
        if let Some(track) = library.tracks.iter_mut().find(|t| t.path == self.path) {
            // Keep runtime-only metadata in the in-memory catalog too.
            track.preparation = grid_review::apply_saved(&track.preparation, &saved)?;
        }
        self.original = saved.clone();
        self.draft = saved;
        self.saved_revision = revision;
        self.dirty = false;
        self.revision = self.revision.wrapping_add(1);
        self.status = "Grid reviewed and saved. Cues and other preparation kept; playing decks are unchanged.".into();
        Ok(())
    }
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        library: Option<&mut Library>,
        blocked: bool,
    ) {
        if !self.open {
            self.stop();
            return;
        }
        if blocked {
            self.stop();
        }
        if root != self.root && !self.path.as_os_str().is_empty() {
            self.stop();
            egui::Window::new("Review beat grid")
                .open(&mut self.open)
                .show(ctx, |ui| {
                    ui.label("This grid belongs to another Library. Return there to keep editing.");
                    if ui.button("Discard grid draft and close").clicked() {
                        self.dirty = false;
                    }
                });
            if !self.dirty {
                self.open = false;
            }
            return;
        }
        if self.path.as_os_str().is_empty() {
            egui::Window::new("Review beat grid")
                .open(&mut self.open)
                .show(ctx, |ui| {
                    ui.label(&self.status);
                });
            return;
        }
        let mut open = true;
        let mut next = None;
        let mut save = false;
        let mut discard = false;
        let duration = self.duration();
        if let Some(audio) = &self.audio
            && audio.playing(0)
        {
            self.cursor = audio.source_position(0).min(duration);
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        egui::Window::new("Review beat grid")
            .open(&mut open)
            .default_size(egui::vec2(1040., 760.))
            .min_width(520.)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.heading(&self.title);
                ui.label(
                    "Line up beats with the music, set the first bar, then mark the grid reviewed.",
                );
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!(
                        "Grid: {}",
                        grid_review::status(&self.draft).label()
                    ));
                    if self.dirty {
                        ui.colored_label(egui::Color32::GOLD, "Unsaved grid changes");
                    }
                    let index = self.batch.iter().position(|p| p == &self.path);
                    if let Some(i) = index {
                        ui.label(format!("{} / {} songs", i + 1, self.batch.len()));
                        if ui
                            .add_enabled(i > 0 && !self.dirty, egui::Button::new("Previous song"))
                            .clicked()
                        {
                            next = Some((i, false));
                        }
                        if ui
                            .add_enabled(
                                i + 1 < self.batch.len() && !self.dirty,
                                egui::Button::new("Next song"),
                            )
                            .clicked()
                        {
                            next = Some((i, true));
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let playing = self.audio.as_ref().is_some_and(|a| a.playing(0));
                    if ui
                        .add_enabled(
                            !blocked,
                            egui::Button::new(if playing {
                                "Pause preview"
                            } else {
                                "Play preview"
                            }),
                        )
                        .clicked()
                    {
                        if playing {
                            if let Some(audio) = &mut self.audio {
                                audio.pause(0);
                            }
                        } else if let Err(e) = self.audition() {
                            self.status = e;
                        }
                    }
                    if ui.button("Stop preview").clicked() {
                        self.stop();
                    }
                    ui.checkbox(&mut self.metronome, "Metronome");
                    ui.label(format!("{:.3} s", self.cursor));
                    if blocked {
                        ui.weak("Pause Player/DJ and live casting before previewing here.");
                    }
                });
                let mut next_comparison = self.comparison;
                if !self.comparisons.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        if ui.selectable_label(self.comparison.is_none(), "Current grid only")
                            .on_hover_text("Hide model estimates; keep your current grid and preparation")
                            .clicked() {next_comparison=None;}
                        for (index, comparison) in self.comparisons.iter().enumerate() {
                            match &comparison.grid {
                                Ok(_) => {
                                    if ui.selectable_label(self.comparison==Some(index), &comparison.label)
                                        .on_hover_text("Overlay estimated beat and downbeat positions; never replaces the current grid")
                                        .clicked() {next_comparison=Some(index);}
                                }
                                Err(error) => {ui.colored_label(egui::Color32::RED,format!("{}: {error}",comparison.label));}
                            }
                        }
                    });
                    if next_comparison != self.comparison && let Err(error) = self.compare(next_comparison) {self.status=error;}
                    if self.comparison.is_some() {
                        let mut enabled = self.suggestion_click;
                        if ui.add_enabled(
                            self.wave.comparison_grid.as_ref().is_some_and(|grid| grid.beat_count() > 0),
                            egui::Checkbox::new(&mut enabled, "Audition suggestion ticks"),
                        ).on_hover_text("With Metronome enabled, hear the cyan beat estimates; stronger clicks are estimated downbeats. This does not apply the suggestion or change live decks.")
                            .changed() && let Err(error) = self.set_suggestion_click(enabled) { self.status = error; }
                        ui.weak(if self.suggestion_click {
                            "Metronome follows cyan suggestion ticks only; the saved gold grid is unchanged."
                        } else {
                            "Cyan ticks = model estimates; longer ticks = estimated downbeats. Metronome follows the current gold grid."
                        });
                    }
                }
                self.overview.overview = true;
                self.overview.constant_grid_preview = true;
                self.overview.height = Some(65.);
                self.overview.frequency_colors = true;
                self.overview.hide_caption = true;
                let track = Track {
                    path: self.path.clone(),
                    title: self.title.clone(),
                    preparation: self.draft.clone(),
                };
                self.overview
                    .show(ui, &self.root, Some(&track), self.cursor, duration, 0);
                let mut seek = self.overview.seek.take();
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Zoom in").clicked() {
                        self.span = (self.span / 2.).max(2.);
                    }
                    if ui.button("Zoom out").clicked() {
                        self.span = (self.span * 2.).min(256.);
                    }
                    if ui.button("← Earlier").clicked() {
                        seek = Some((self.cursor - self.span / 2.).max(0.));
                    }
                    if ui.button("Later →").clicked() {
                        seek = Some((self.cursor + self.span / 2.).min(duration));
                    }
                    ui.weak("Low = red · Mid = green · High = blue. Gold lines start bars.");
                });
                self.wave.height = Some(240.);
                self.wave.constant_grid_preview = true;
                self.wave.frequency_colors = true;
                self.wave.hide_caption = true;
                self.wave
                    .show(ui, &self.root, Some(&track), self.cursor, self.span, 0);
                if let Some(at) = self.wave.seek.take() {
                    seek = Some(at);
                }
                if let Some(delta) = self.wave.scrub.take().or(self.wave.drag.take()) {
                    seek = Some(self.cursor + delta);
                }
                if let Some(at) = seek {
                    let playing = self.audio.as_ref().is_some_and(|a| a.playing(0));
                    self.cursor = at.clamp(0., duration);
                    if playing && let Err(e) = self.audition() {
                        self.status = e;
                    }
                }
                let before = (
                    self.draft.bpm,
                    self.draft.beat_offset,
                    self.draft.extensions.get("mix_bar_anchor").cloned(),
                );
                ui.horizontal_wrapped(|ui| {
                    let mut bpm = self.draft.bpm.unwrap_or(120.);
                    if ui
                        .add(
                            egui::DragValue::new(&mut bpm)
                                .range(40. ..=300.)
                                .speed(0.1)
                                .prefix("BPM "),
                        )
                        .changed()
                        && let Err(e) = grid_review::tempo(&mut self.draft, bpm)
                    {
                        self.status = e;
                    }
                    for (label, scale) in [("BPM ×2", 2.), ("BPM ÷2", 0.5)] {
                        if ui.button(label).clicked()
                            && let Err(e) = grid_review::tempo(&mut self.draft, bpm * scale)
                        {
                            self.status = e;
                        }
                    }
                    if ui.button("Tap tempo").clicked() {
                        let now = Instant::now();
                        if self
                            .taps
                            .last()
                            .is_some_and(|t| now.duration_since(*t).as_secs_f64() > 2.)
                        {
                            self.taps.clear();
                        }
                        self.taps.push(now);
                        if self.taps.len() > 8 {
                            self.taps.remove(0);
                        }
                        if self.taps.len() >= 3 {
                            let elapsed = now.duration_since(self.taps[0]).as_secs_f64();
                            if let Err(e) = grid_review::tempo(
                                &mut self.draft,
                                60. * (self.taps.len() - 1) as f64 / elapsed,
                            ) {
                                self.status = e;
                            }
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Set bar 1 here").clicked()
                        && let Err(e) = grid_review::set_bar_one(&mut self.draft, self.cursor)
                    {
                        self.status = e;
                    }
                    for (label, step) in [
                        ("← 10 ms", -0.01),
                        ("← 1 ms", -0.001),
                        ("1 ms →", 0.001),
                        ("10 ms →", 0.01),
                    ] {
                        if ui.button(label).clicked()
                            && let Err(e) = grid_review::nudge(&mut self.draft, step)
                        {
                            self.status = e;
                        }
                    }
                });
                if before
                    != (
                        self.draft.bpm,
                        self.draft.beat_offset,
                        self.draft.extensions.get("mix_bar_anchor").cloned(),
                    )
                {
                    self.dirty = true;
                }
                ui.horizontal_wrapped(|ui| {
                    save = ui
                        .add_enabled(
                            grid_review::valid(&self.draft) && !self.suggestion_click,
                            egui::Button::new(if amp_core::beat_timeline::present(&self.original) {"Use this constant grid → mark reviewed"} else if self.comparison.is_some() {"Mark current gold grid reviewed"} else {"Grid looks right → mark reviewed"}),
                        )
                        .on_hover_text(if amp_core::beat_timeline::present(&self.original) {"Save the gold constant grid and replace the active variable grid. Its complete record is retained in preparation history. Cyan estimates remain an unreviewed comparison."} else {"Save only the current gold grid. Cyan model estimates remain an unreviewed comparison."})
                        .on_disabled_hover_text("Switch off suggestion ticks and review the current gold grid before saving it")
                        .clicked();
                    discard = ui
                        .add_enabled(self.dirty, egui::Button::new("Discard grid changes"))
                        .clicked();
                });
                if self.suggestion_click {
                    ui.weak("Switch off suggestion ticks to review and save the current gold grid.");
                }
                ui.label(&self.status);
            });
        if discard {
            self.draft = self.original.clone();
            self.dirty = false;
            self.taps.clear();
        }
        if let Some(library) = library {
            if save && let Err(e) = self.save(root, library) {
                self.status = format!("{e}. Your grid changes are still here.");
            }
            if let Some((i, forward)) = next {
                if let Some(track) = self.neighbor(library, i, forward) {
                    self.select(&self.root.clone(), track, self.batch.clone());
                } else {
                    self.status = "No more available songs in this batch. Reconnect missing music sources to review those songs.".into();
                }
            }
        }
        self.sync_click_controls();
        // A close never discards edits: they remain available on reopening.
        self.open = open;
        if !open {
            self.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, Library, Editor) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("one.wav"), b"audio fixture").unwrap();
        let mut p = Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.2),
            cue_in: 8.,
            cue_out: Some(90.),
            ..Default::default()
        };
        p.manual_cues.push(preparation::Cue {
            id: "owner-cue".into(),
            label: "Keep this cue".into(),
            seconds: 16.,
            ..Default::default()
        });
        p.extensions
            .insert("regions".into(), serde_json::json!([{"start":8,"end":12}]));
        preparation::save(dir.path(), Path::new("one.wav"), &p).unwrap();
        let lib = amp_core::scan(dir.path()).unwrap();
        let mut editor = Editor::default();
        editor.select(dir.path(), &lib.tracks[0], vec!["one.wav".into()]);
        (dir, lib, editor)
    }
    #[test]
    fn saving_adopts_committed_timeline_history_instead_of_stale_catalog_records() {
        let (dir, mut library, mut editor) = fixture();
        let mut disk = preparation::load(&dir.path().join("one.wav")).unwrap();
        let active = serde_json::json!({"version":999,"reviewed":true,"from":"disk"});
        disk.extensions
            .insert(amp_core::beat_timeline::FIELD.into(), active.clone());
        preparation::save(dir.path(), Path::new("one.wav"), &disk).unwrap();
        library.tracks[0].preparation.extensions.insert(
            amp_core::beat_timeline::FIELD.into(),
            serde_json::json!({"from":"old scan"}),
        );
        library.tracks[0].preparation.extensions.insert(
            "superseded_beat_timelines".into(),
            serde_json::json!({"malformed":"stale scan only"}),
        );
        library.tracks[0].preparation.extensions.insert(
            "embedded_tags".into(),
            serde_json::json!({"keep":"runtime"}),
        );
        editor.select(dir.path(), &library.tracks[0], vec!["one.wav".into()]);
        grid_review::tempo(&mut editor.draft, 128.).unwrap();
        editor.dirty = true;
        editor.save(dir.path(), &mut library).unwrap();
        let (saved, revision) =
            preparation::load_with_revision(&dir.path().join("one.wav")).unwrap();
        assert!(!amp_core::beat_timeline::present(
            &library.tracks[0].preparation
        ));
        assert_eq!(
            saved.extensions["superseded_beat_timelines"],
            serde_json::json!([active])
        );
        assert_eq!(
            library.tracks[0].preparation.extensions["superseded_beat_timelines"],
            saved.extensions["superseded_beat_timelines"]
        );
        assert_eq!(
            library.tracks[0].preparation.extensions["embedded_tags"]["keep"],
            "runtime"
        );
        assert!(!editor.dirty);
        assert_eq!(editor.saved_revision, revision);
    }
    #[test]
    fn review_persists_grid_without_cue_or_audio_changes() {
        let (dir, mut library, mut editor) = fixture();
        let before = preparation::load(&dir.path().join("one.wav")).unwrap();
        grid_review::set_bar_one(&mut editor.draft, 4.125).unwrap();
        editor.dirty = true;
        assert_eq!(
            preparation::load(&dir.path().join("one.wav")).unwrap(),
            before
        );
        editor.save(dir.path(), &mut library).unwrap();
        let saved = preparation::load(&dir.path().join("one.wav")).unwrap();
        assert_eq!(grid_review::status(&saved), grid_review::Status::Reviewed);
        assert_eq!(saved.manual_cues, before.manual_cues);
        assert_eq!(saved.cue_in, before.cue_in);
        assert_eq!(saved.cue_out, before.cue_out);
        assert_eq!(saved.extensions["regions"], before.extensions["regions"]);
        assert_eq!(
            std::fs::read(dir.path().join("one.wav")).unwrap(),
            b"audio fixture"
        );
        assert_eq!(
            grid_review::status(&library.tracks[0].preparation),
            grid_review::Status::Reviewed
        );
        assert!(!editor.dirty);
        assert!(editor.audio.is_none());
    }
    #[test]
    fn concurrent_preparation_save_is_not_overwritten() {
        let (dir, mut library, mut editor) = fixture();
        let mut other = editor.original.clone();
        other.cue_in = 22.;
        preparation::save(dir.path(), Path::new("one.wav"), &other).unwrap();
        grid_review::set_bar_one(&mut editor.draft, 3.).unwrap();
        editor.dirty = true;
        editor.save(dir.path(), &mut library).unwrap();
        assert_eq!(
            preparation::load(&dir.path().join("one.wav"))
                .unwrap()
                .cue_in,
            22.
        );
    }
    #[test]
    fn concurrent_tempo_change_cannot_merge_with_an_older_phase_edit() {
        let (dir, mut library, mut editor) = fixture();
        let mut other = editor.original.clone();
        grid_review::tempo(&mut other, 130.).unwrap();
        preparation::save(dir.path(), Path::new("one.wav"), &other).unwrap();
        grid_review::set_bar_one(&mut editor.draft, 3.).unwrap();
        editor.dirty = true;
        assert!(
            editor
                .save(dir.path(), &mut library)
                .unwrap_err()
                .contains("Beat grid changed")
        );
        assert!(editor.dirty);
        assert_eq!(
            preparation::load(&dir.path().join("one.wav")).unwrap().bpm,
            Some(130.)
        );
    }
    #[test]
    fn closing_and_reopening_retains_unsaved_grid() {
        let (dir, library, mut editor) = fixture();
        grid_review::set_bar_one(&mut editor.draft, 3.).unwrap();
        editor.dirty = true;
        editor.open = false;
        editor.select(dir.path(), &library.tracks[0], vec![]);
        assert!(editor.open && editor.dirty);
        assert_eq!(
            editor.draft.extensions["mix_bar_anchor"],
            serde_json::json!(3.)
        );
    }
    #[test]
    fn opening_after_another_clients_save_uses_the_fresh_grid() {
        let (dir, mut library, mut editor) = fixture();
        let mut fresh = editor.original.clone();
        grid_review::tempo(&mut fresh, 128.).unwrap();
        grid_review::set_bar_one(&mut fresh, 6.).unwrap();
        preparation::save(dir.path(), Path::new("one.wav"), &fresh).unwrap();
        editor.select(dir.path(), &library.tracks[0], vec![]);
        assert_eq!(editor.draft.bpm, Some(128.));
        assert_eq!(
            editor.draft.extensions["mix_bar_anchor"],
            serde_json::json!(6.)
        );
        editor.save(dir.path(), &mut library).unwrap();
        let saved = preparation::load(&dir.path().join("one.wav")).unwrap();
        assert_eq!(saved.bpm, Some(128.));
        assert_eq!(saved.extensions["mix_bar_anchor"], serde_json::json!(6.));
    }
    #[test]
    fn switching_libraries_cannot_write_the_previous_songs_grid() {
        let (dir, _, mut editor) = fixture();
        let (other, mut other_library, _) = fixture();
        let before = preparation::load(&dir.path().join("one.wav")).unwrap();
        let other_before = other_library.tracks[0].preparation.clone();
        grid_review::set_bar_one(&mut editor.draft, 9.).unwrap();
        assert!(editor.save(other.path(), &mut other_library).is_err());
        assert_eq!(
            preparation::load(&dir.path().join("one.wav")).unwrap(),
            before
        );
        assert_eq!(other_library.tracks[0].preparation, other_before);
    }
    #[test]
    fn playlist_navigation_skips_missing_entries() {
        let (_, mut library, mut editor) = fixture();
        let mut next = library.tracks[0].clone();
        next.path = "three.wav".into();
        library.tracks.push(next);
        editor.batch = vec!["one.wav".into(), "missing.wav".into(), "three.wav".into()];
        assert_eq!(
            editor.neighbor(&library, 0, true).unwrap().path,
            Path::new("three.wav")
        );
        assert_eq!(
            editor.neighbor(&library, 2, false).unwrap().path,
            Path::new("one.wav")
        );
        assert!(editor.neighbor(&library, 2, true).is_none());
    }
    #[test]
    fn review_view_exposes_controls_without_saving_or_starting_audio() {
        let (dir, mut library, mut editor) = fixture();
        let before = preparation::load(&dir.path().join("one.wav")).unwrap();
        let ctx = egui::Context::default();
        let mut texts = String::new();
        for _ in 0..3 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280., 900.),
                    )),
                    ..Default::default()
                },
                |ui| editor.show(ui.ctx(), dir.path(), Some(&mut library), true),
            );
            output.textures_delta.clear();
            for shape in output.shapes {
                if let egui::Shape::Text(text) = shape.shape {
                    texts.push_str(&text.galley.job.text);
                    texts.push('\n');
                }
            }
        }
        for action in [
            "Play preview",
            "Metronome",
            "Zoom in",
            "Zoom out",
            "Set bar 1 here",
            "Tap tempo",
            "BPM ×2",
            "Grid looks right",
        ] {
            assert!(texts.contains(action), "missing control {action}");
        }
        assert!(editor.audio.is_none());
        assert_eq!(
            preparation::load(&dir.path().join("one.wav")).unwrap(),
            before
        );
    }
}

#[cfg(test)]
mod comparison_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn comparing_never_changes_preparation_cues_or_audio() {
        let root = tempfile::tempdir().unwrap();
        let relative = Path::new("song.wav");
        let audio = root.path().join(relative);
        std::fs::write(&audio, b"generated comparison identity").unwrap();
        let mut preparation = Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.1),
            cue_in: 2.,
            cue_out: Some(7.),
            ..Default::default()
        };
        preparation.manual_cues.push(amp_core::preparation::Cue {
            id: "manual-keep".into(),
            kind: "hotcue".into(),
            label: "Keep my cue".into(),
            seconds: 3.,
            ..Default::default()
        });
        preparation.extensions.insert("analysis_proposals".into(),json!({"proposal":{"analysis_type":"structure-proposal-1","generation":1,"proposal":{"structure_grid":{"duration":8.,"beats":[0.,0.5,1.03,1.61,2.25,2.96,3.7,4.5,5.4],"downbeats":[0.,2.25,5.4]}}}}));
        preparation::save(root.path(), relative, &preparation).unwrap();
        let before = preparation::load_with_revision(&audio).unwrap();
        let track = Track {
            path: relative.into(),
            title: "Generated comparison".into(),
            preparation: before.0.clone(),
        };
        let mut editor = Editor::default();
        editor.select(root.path(), &track, vec![]);
        assert_eq!(editor.comparisons.len(), 1);
        editor.compare(Some(0)).unwrap();
        editor.set_suggestion_click(true).unwrap();
        assert!(editor.suggestion_click);
        assert!(!editor.metronome, "Choosing ticks must not enable sound");
        assert!(
            editor.audio.is_none(),
            "Choosing ticks must not open an output"
        );
        let mut library = amp_core::scan(root.path()).unwrap();
        assert!(
            editor.save(root.path(), &mut library).is_err(),
            "Listening to a suggestion must not mark the different gold grid reviewed"
        );
        assert_eq!(preparation::load_with_revision(&audio).unwrap(), before);
        assert!(!editor.dirty);
        assert_eq!(
            editor
                .wave
                .comparison_grid
                .as_ref()
                .unwrap()
                .visible_beats(1., 3.),
            [1.03, 1.61, 2.25, 2.96]
        );
        assert_eq!(
            editor
                .overview
                .comparison_grid
                .as_ref()
                .unwrap()
                .downbeat_count(),
            3
        );
        assert!(!editor.dirty);
        assert_eq!(editor.draft, before.0);
        assert!(editor.audio.is_none());
        assert!(editor.compare(Some(99)).is_err());
        assert_eq!(editor.comparison, Some(0));
        editor.compare(None).unwrap();
        assert!(!editor.suggestion_click);
        assert!(editor.set_suggestion_click(true).is_err());
        assert!(editor.wave.comparison_grid.is_none());
        assert!(editor.overview.comparison_grid.is_none());
        assert_eq!(preparation::load_with_revision(&audio).unwrap(), before);
        assert_eq!(
            std::fs::read(audio).unwrap(),
            b"generated comparison identity"
        );
        editor.compare(Some(0)).unwrap();
        std::fs::write(root.path().join("other.wav"), b"another generated source").unwrap();
        editor.select(
            root.path(),
            &Track {
                path: "other.wav".into(),
                title: "Another source".into(),
                preparation: Preparation::default(),
            },
            vec![],
        );
        assert!(editor.comparisons.is_empty());
        assert!(editor.comparison.is_none());
        assert!(editor.wave.comparison_grid.is_none());
        assert!(editor.overview.comparison_grid.is_none());
    }
    #[test]
    fn malformed_model_metadata_is_reported_without_using_it() {
        let mut preparation = Preparation::default();
        preparation.extensions.insert("analysis_proposals".into(),json!({"bad":{"analysis_type":"structure-proposal-1","proposal":{"structure_grid":{"duration":8.,"beats":[2.,1.],"downbeats":[]}}}}));
        let mut editor = Editor {
            comparisons: comparisons(&preparation),
            ..Default::default()
        };
        assert_eq!(editor.comparisons.len(), 1);
        assert!(editor.compare(Some(0)).unwrap_err().contains("unordered"));
        assert!(editor.wave.comparison_grid.is_none());
        assert!(editor.comparison.is_none());
        assert!(!editor.dirty);
    }
}
