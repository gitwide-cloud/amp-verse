//! Library-only grid audition. Never borrows or changes the live DJ decks.
use amp_core::{Library, Preparation, Track, grid_review, preparation};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering::Relaxed,
    time::Instant,
};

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
    taps: Vec<Instant>,
    status: String,
    dirty: bool,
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
        if let Some(audio) = &mut self.audio {
            audio.load_original(0, &self.owner, &track, true)?;
            audio.set_fader(0.);
        }
        Ok(())
    }
    fn save(&mut self, root: &Path, library: &mut Library) -> Result<(), String> {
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
            track.preparation = grid_review::approve(&track.preparation, &saved)?;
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
                self.overview.overview = true;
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
                            grid_review::valid(&self.draft),
                            egui::Button::new("Grid looks right → mark reviewed"),
                        )
                        .clicked();
                    discard = ui
                        .add_enabled(self.dirty, egui::Button::new("Discard grid changes"))
                        .clicked();
                });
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
            audio
                .controls
                .grid_click
                .store(self.metronome && grid_review::valid(&self.draft), Relaxed);
        }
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
