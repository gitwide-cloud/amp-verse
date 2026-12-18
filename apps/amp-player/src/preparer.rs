//! Desktop preparation review and background library analysis.
use amp_core::{
    Library, Preparation, Track,
    preparation::{self, Cue},
};
use eframe::egui;
use std::{path::PathBuf, sync::mpsc};
type SavedStatsResult = (
    PathBuf,
    Result<Option<amp_core::analysis_queue::Stats>, String>,
);

struct Update {
    saved_revision: Option<Vec<u8>>,
    root: PathBuf,
    path: PathBuf,
    result: Result<Preparation, String>,
    selected: bool,
    skipped: bool,
}
#[derive(Default)]
pub struct Preparer {
    pub reanalysis: crate::reanalysis::Panel,
    structure_models: crate::structure_analysis::Models,
    structure_stop: Option<amp_structure_host::process::Control>,
    pub revision: u64,
    pub grid: crate::grid_editor::Editor,
    analysis_summary: Option<(PathBuf, std::time::Instant, usize, usize, usize)>,
    saved_stats_root: PathBuf,
    saved_stats_failures: usize,
    saved_stats_job: Option<mpsc::Receiver<SavedStatsResult>>,
    saved_stats_check: Option<std::time::Instant>,
    wave: crate::waveform::Lane,
    position: f64,
    zoom: Option<f64>,
    section: Option<String>,
    pub mix_section: Option<(PathBuf, String)>,
    stem_panel: crate::stems::Panel,
    stem_preview: Option<crate::mixer::Engine>,
    pub preview_blocked: bool,
    pub open: bool,
    pub preview: Option<(PathBuf, f64)>,
    review_selected: std::collections::HashSet<String>,
    editing_revision: Option<Vec<u8>>,
    library_id: String,
    root: PathBuf,
    path: PathBuf,
    selection_root: PathBuf,
    selection_path: PathBuf,
    title: String,
    draft: Preparation,
    job: Option<mpsc::Receiver<Update>>,
    job_library: Option<PathBuf>,
    queue: Option<amp_core::analysis_queue::Queue>,
    queue_init: Option<
        mpsc::Receiver<
            Result<
                (
                    amp_core::analysis_queue::Queue,
                    amp_core::analysis_queue::Stats,
                ),
                String,
            >,
        >,
    >,
    queue_discovery: Option<mpsc::Receiver<Result<amp_core::analysis_queue::Stats, String>>>,
    queue_root: PathBuf,
    refresh_only: bool,
    queue_retry_at: Option<std::time::Instant>,
    pub queue_enabled: bool,
    stop_queue: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub status: String,
    active_workers: usize,
    total: usize,
    done: usize,
    failures: usize,
    skipped: usize,
}
impl Preparer {
    fn dirty(&self) -> bool {
        self.editing_revision
            .as_deref()
            .and_then(|b| serde_json::from_slice::<Preparation>(b).ok())
            .unwrap_or_default()
            != self.draft
    }
    fn selected_track(&self, root: &std::path::Path, track: &Track) -> bool {
        !self.title.is_empty() && self.selection_root == root && self.selection_path == track.path
    }
    fn published_track_changed(&self, track: &Track) -> bool {
        if self.draft.extensions.contains_key("_amp_sync")
            || track.preparation.extensions.contains_key("_amp_sync")
        {
            return !crate::library_cache::keep_current_preparation(
                &self.draft,
                &track.preparation,
            ) && self.draft.extensions.get("_amp_sync")
                != track.preparation.extensions.get("_amp_sync");
        }
        let clean = |p: &Preparation| {
            let mut p = p.clone();
            for field in ["embedded_tags", "embedded_genres", "audio_properties"] {
                p.extensions.remove(field);
            }
            p
        };
        clean(&self.draft) != clean(&track.preparation)
    }
    pub fn prepare_panel(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        track: Option<&Track>,
        library: Option<&mut Library>,
    ) {
        let Some(track) = track else {
            ui.heading("Prepare music");
            ui.weak("Select a song below to prepare its waveform and energy sections.");
            return;
        };
        if ui
            .add_enabled(!self.busy(), egui::Button::new("Review beat grid…"))
            .clicked()
        {
            let batch = library
                .as_ref()
                .map(|l| l.tracks.iter().map(|t| t.path.clone()).collect())
                .unwrap_or_default();
            self.grid.select(root, track, batch);
        }
        if !self.busy()
            && !self.title.is_empty()
            && !self.selected_track(root, track)
            && self.dirty()
        {
            ui.heading(format!("Unsaved preparation: {}", self.title));
            ui.weak("Save or discard this draft before preparing another song. Select the original song below to keep editing.");
            ui.horizontal(|ui| {
                if ui.button("Save current draft").clicked() {
                    let same = self.selection_root == root;
                    self.save_inline(if same { library } else { None });
                }
                if ui.button("Discard draft").clicked() {
                    self.title.clear();
                }
            });
            return;
        }
        if !self.busy() && (!self.selected_track(root, track) || self.title.is_empty()) {
            self.edit(root, track);
            self.open = false;
            self.position = 0.;
            self.section = None;
        }
        if !self.busy()
            && self.selected_track(root, track)
            && !self.dirty()
            && self.published_track_changed(track)
        {
            self.edit(root, track);
            self.open = false;
        }
        if !self.selected_track(root, track) {
            ui.weak(if self.busy() {
                "Finish the current analysis before changing the prepared track."
            } else if self.status.is_empty() {
                "Could not prepare this song. Check that its music source is connected."
            } else {
                &self.status
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.heading(&self.title);
            ui.label(format!(
                "BPM {} · Key {}",
                self.draft.bpm.map_or("—".into(), |b| format!("{b:.1}")),
                self.draft.harmonic_key.as_deref().unwrap_or("—")
            ));
            if ui
                .add_enabled(!self.busy(), egui::Button::new("Analyze track"))
                .clicked()
            {
                self.total = 1;
                self.done = 0;
                self.failures = 0;
                self.start(
                    self.root.clone(),
                    vec![Track {
                        path: self.path.clone(),
                        title: self.title.clone(),
                        preparation: self.draft.clone(),
                    }],
                    true,
                );
            }
            if ui
                .add_enabled(!self.busy(), egui::Button::new("Save preparation"))
                .clicked()
            {
                self.save_inline(library);
            }
        });
        let structure_enabled = !self.busy() && !self.dirty();
        self.structure_models.show(ui, structure_enabled);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(structure_enabled && !self.structure_models.busy(), egui::Button::new("Suggest beat grid"))
                .on_hover_text("Run the explicitly installed optional model on this MP3; save an alternative without replacing the active grid or cues")
                .clicked() { self.start_structure(ui.ctx(), false); }
            if ui.add_enabled(structure_enabled && !self.structure_models.busy(), egui::Button::new("Suggest song sections"))
                .on_hover_text("Run the installed optional section model and Live stems engine; save reviewable suggestions without replacing active sections or cues. Requires current energy analysis and at least 4 GiB available memory.")
                .clicked() { self.start_structure(ui.ctx(), true); }
            if let Some(control) = &self.structure_stop
                && ui.button("Cancel optional analysis").on_hover_text("Stop the owned analysis process; keep the current grid and preparation").clicked() { control.cancel(); }
        });
        crate::structure_analysis::show_grid_proposals(ui, &self.draft);
        if self.structure_stop.is_some() {
            ui.label(&self.status);
            return;
        }
        crate::structure_analysis::show_section_proposals(ui, &mut self.draft, &mut self.status);
        ui.horizontal_wrapped(|ui| {
            ui.label("Content type:");
            let selected = amp_core::media_kind::kind(&self.path, &self.draft);
            for (label, kind) in [
                ("Music", amp_core::media_kind::Kind::Music),
                ("Audiobook", amp_core::media_kind::Kind::Audiobook),
                ("Speech", amp_core::media_kind::Kind::Speech),
                ("Podcast", amp_core::media_kind::Kind::Podcast),
            ] {
                if ui.selectable_label(selected == kind, label).clicked() {
                    self.draft
                        .extensions
                        .insert("media_kind".into(), serde_json::json!(kind.id()));
                }
            }
            ui.weak("Save preparation to keep this choice. Files stay in place.");
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Track categories:");
            for &category in amp_core::music_annotations::Category::ALL {
                let mut marked = amp_core::music_annotations::marked(&self.draft, category);
                if ui.checkbox(&mut marked, category.label()).changed() {
                    amp_core::music_annotations::set(&mut self.draft, category, marked);
                }
            }
        });
        ui.weak("Save preparation to keep these notes. Unmarked means unknown, not proof of human-made music. AI tracks and clips skip automatic web matching; local analysis still works.");
        let mut notes = self
            .draft
            .extensions
            .get("track_notes")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        if ui
            .add(egui::TextEdit::singleline(&mut notes).hint_text("Other track notes…"))
            .changed()
        {
            self.draft
                .extensions
                .insert("track_notes".into(), serde_json::json!(notes));
        }
        if amp_core::review::proposal(&self.draft)
            .is_some_and(|p| amp_core::energy_profile::read(&p).is_some())
            && ui
                .button("Use suggested energy profile (keep my other corrections)")
                .clicked()
        {
            match amp_core::review::decide(
                &self.draft,
                &[amp_core::energy_profile::FIELD.into()],
                true,
            ) {
                Ok(p) => self.draft = p,
                Err(e) => self.status = e,
            }
        }
        let profile = amp_core::energy_profile::read(&self.draft);
        if profile.as_ref().is_some_and(|p| p.version == 1) {
            ui.weak("Legacy loudness sections · review a new analysis for normalized energy.");
        }
        let duration = profile
            .as_ref()
            .map(|p| p.duration)
            .or(self.draft.analysis.as_ref().map(|a| a.duration))
            .or(self.draft.cue_out)
            .or_else(|| {
                track
                    .preparation
                    .extensions
                    .get("audio_properties")?
                    .get("duration")?
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.)
            })
            .unwrap_or(32.)
            .max(0.1);
        ui.horizontal_wrapped(|ui| {
            if self.draft.bpm.is_some() && self.draft.beat_offset.is_none() {
                ui.weak("Tempo estimated; align the beatgrid before beat-sensitive mixing.");
            }
            if ui.button("Full track").clicked() {
                self.zoom = None;
            }
            if ui.button("Mark phrase start at cursor").clicked() {
                self.draft
                    .extensions
                    .insert("mix_phrase_anchor".into(), serde_json::json!(self.position));
                self.draft
                    .extensions
                    .insert("mix_bar_anchor".into(), serde_json::json!(self.position));
                self.draft.beat_offset = self.draft.bpm.map(|b| self.position.rem_euclid(60. / b));
                self.draft.manual_override = true;
            }
            if ui
                .button("Mark bar 1 at cursor")
                .on_hover_text("Use this reviewed musical downbeat for next-bar scheduling")
                .clicked()
            {
                self.draft
                    .extensions
                    .insert("mix_bar_anchor".into(), serde_json::json!(self.position));
                self.draft.beat_offset = self.draft.bpm.map(|b| self.position.rem_euclid(60. / b));
                self.draft.manual_override = true;
            }
            if ui.button("Zoom to cursor").clicked() {
                self.zoom = Some(16.);
            }
            if ui
                .add_enabled(
                    self.draft.bpm.is_some(),
                    egui::Button::new("Align beat to cursor"),
                )
                .clicked()
                && let Some(bpm) = self.draft.bpm
            {
                self.draft.beat_offset = Some(self.position.rem_euclid(60. / bpm));
            }
        });
        self.wave.overview = self.zoom.is_none();
        self.wave.height = Some(100.);
        self.wave.show(
            ui,
            root,
            Some(&Track {
                path: self.path.clone(),
                title: self.title.clone(),
                preparation: self.draft.clone(),
            }),
            self.position,
            self.zoom.unwrap_or(duration),
            0,
        );
        if let Some(at) = self.wave.seek.take() {
            self.position = at.min(duration);
        }
        if let Some(mut p) = profile {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.), egui::Sense::click());
            for section in &p.sections {
                let r = egui::Rect::from_min_max(
                    egui::pos2(
                        rect.left() + rect.width() * (section.start / duration) as f32,
                        rect.top(),
                    ),
                    egui::pos2(
                        rect.left() + rect.width() * (section.end / duration) as f32,
                        rect.bottom(),
                    ),
                );
                let color = egui::Color32::from_rgb(
                    (70. + 180. * section.energy) as u8,
                    (90. + 70. * section.energy) as u8,
                    45,
                );
                let color = crate::section_colors::color(ui.ctx(), section, color);
                ui.painter().rect_filled(r.shrink(1.), 3., color);
                if response.hover_pos().is_some_and(|point| r.contains(point)) {
                    response
                        .clone()
                        .on_hover_text(crate::section_colors::details(section));
                }
                if r.width() > 25. {
                    ui.painter().with_clip_rect(r.shrink(2.)).text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        if section.label.is_some() {
                            format!(
                                "{}\n{:.0}/10",
                                crate::section_colors::caption(section),
                                1. + section.energy * 9.
                            )
                        } else {
                            format!("{:.0}", 1. + section.energy * 9.)
                        },
                        egui::FontId::proportional(13.),
                        crate::section_colors::text(color),
                    );
                }
                if self.section.as_deref() == Some(&section.id) {
                    ui.painter().rect_stroke(
                        r.shrink(1.),
                        3.,
                        egui::Stroke::new(2., crate::GOLD),
                        egui::StrokeKind::Inside,
                    );
                }
                if response.clicked()
                    && response
                        .interact_pointer_pos()
                        .is_some_and(|point| r.contains(point))
                {
                    self.section = Some(section.id.clone());
                    self.position = section.start;
                }
            }
            let mut changed = false;
            if let Some(section) = p
                .sections
                .iter_mut()
                .find(|s| Some(&s.id) == self.section.as_ref())
            {
                ui.horizontal_wrapped(|ui| {
                    changed |= ui
                        .add(egui::TextEdit::singleline(&mut section.name).desired_width(140.))
                        .changed();
                    ui.label(format!("{:.1}–{:.1}s", section.start, section.end));
                    let mut energy = 1. + section.energy * 9.;
                    if ui
                        .add(
                            egui::DragValue::new(&mut energy)
                                .range(1. ..=10.)
                                .speed(0.1)
                                .prefix("Energy "),
                        )
                        .changed()
                    {
                        section.energy = (energy - 1.) / 9.;
                        changed = true;
                    }
                    if ui
                        .add_enabled(!self.preview_blocked, egui::Button::new("Preview section"))
                        .clicked()
                    {
                        self.preview = Some((self.path.clone(), section.start));
                    }
                    let dirty = self.dirty() || changed;
                    if ui
                        .add_enabled(!dirty, egui::Button::new("Mix this section into DJ"))
                        .clicked()
                    {
                        self.mix_section = Some((
                            self.selection_path.clone(),
                            format!("energy-section:{}", section.id),
                        ));
                    }
                });
            } else {
                ui.weak("Click a section to select its entry point. Numbers show local energy from 1–10.");
            }
            let split = p
                .sections
                .iter()
                .position(|s| self.position > s.start + 0.25 && self.position < s.end - 0.25);
            if ui
                .add_enabled(
                    split.is_some(),
                    egui::Button::new("Split section at cursor"),
                )
                .clicked()
                && let Some(index) = split
            {
                let mut next = p.sections[index].clone();
                next.id = format!("section-{}", amp_core::coordination::token());
                next.name = "New section".into();
                next.start = self.position;
                p.sections[index].end = self.position;
                self.section = Some(next.id.clone());
                p.sections.insert(index + 1, next);
                changed = true;
            }
            if changed {
                // Hints depend on this section and its neighbors. Explicit profile
                // edits invalidate those generated observations, never saved cues.
                for section in &mut p.sections {
                    section.annotation = None;
                }
                self.draft.extensions.insert(
                    amp_core::energy_profile::FIELD.into(),
                    serde_json::to_value(p).unwrap(),
                );
            }
        } else {
            ui.weak("Analyze this song to build its energy curve and editable sections. Existing cues remain protected.");
        }
        ui.horizontal_wrapped(|ui| {
            let mut allowed = amp_core::energy_profile::mixing_allowed(&self.draft);
            if ui
                .checkbox(&mut allowed, "Auto DJ: use energy sections")
                .changed()
            {
                self.draft
                    .extensions
                    .insert("energy_section_mixing".into(), serde_json::json!(allowed));
            }
            let mut bpm = self.draft.bpm.unwrap_or(0.);
            if let Some(values) = self
                .draft
                .extensions
                .get("tempo_alternatives")
                .and_then(|v| v.as_array())
                .cloned()
            {
                ui.label("BPM pulse:");
                for value in values.iter().filter_map(|v| v.as_f64()) {
                    if ui.small_button(format!("{value:.1}")).clicked() {
                        self.draft.bpm = Some(value);
                        bpm = value;
                    }
                }
            }
            if ui
                .add(
                    egui::DragValue::new(&mut bpm)
                        .range(0. ..=300.)
                        .speed(0.1)
                        .prefix("BPM "),
                )
                .changed()
            {
                self.draft.bpm = (bpm > 0.).then_some(bpm);
            }
            let mut offset = self.draft.beat_offset.unwrap_or(0.);
            if ui
                .add(
                    egui::DragValue::new(&mut offset)
                        .range(0. ..=duration)
                        .speed(0.01)
                        .prefix("Beat offset ")
                        .suffix(" s"),
                )
                .changed()
            {
                self.draft.beat_offset = Some(offset);
            }
            if ui.button("More cue / stem edits…").clicked() {
                self.open = true;
            }
            ui.label(&self.status);
        });
    }
    fn save_inline(&mut self, library: Option<&mut Library>) {
        let allowed = amp_core::energy_profile::mixing_allowed(&self.draft);
        self.draft
            .extensions
            .insert("energy_section_mixing".into(), serde_json::json!(allowed));
        match self.publish_approved() {
            Ok(()) => match preparation::load_with_revision(&self.root.join(&self.path)) {
                Ok((p, revision)) => {
                    self.draft = p;
                    self.editing_revision = revision;
                    if let Some(t) = library
                        .and_then(|l| l.tracks.iter_mut().find(|t| t.path == self.selection_path))
                    {
                        t.preparation = self.draft.clone();
                        self.revision = self.revision.wrapping_add(1);
                    }
                    self.status =
                        "Preparation saved; playing decks keep their loaded snapshot.".into();
                }
                Err(e) => self.status = e,
            },
            Err(e) => {
                self.status =
                    format!("{e}. Draft retained here; reload/review before replacing shared data.")
            }
        }
    }
    /// Both preparation editors use the same explicit-save grid precedence.
    /// A cue/tag-only save must leave the active event timeline untouched.
    fn publish_approved(&mut self) -> Result<(), String> {
        let saved = preparation::save_approved_metadata_if_unchanged(
            &self.root,
            &self.path,
            &self.draft,
            self.editing_revision.as_deref(),
        )?;
        self.draft = saved;
        Ok(())
    }
    pub fn guard_preview(&mut self, blocked: bool) {
        self.preview_blocked = blocked;
        if blocked {
            self.grid.stop();
            self.stem_preview = None;
        }
    }
    pub fn analysis_counts(
        &mut self,
        root: &std::path::Path,
        library: Option<&Library>,
    ) -> (usize, usize, usize) {
        self.poll_saved_stats(root);
        let Some(library) = library else {
            self.analysis_summary = None;
            return (0, 0, 0);
        };
        if self
            .analysis_summary
            .as_ref()
            .is_none_or(|(key, at, len, _, _)| {
                key != root
                    || *len != library.tracks.len()
                    || at.elapsed() >= std::time::Duration::from_secs(1)
            })
        {
            let mut total = 0;
            let mut analyzed = 0;
            for t in &library.tracks {
                if amp_core::media_kind::is_music(&t.path, &t.preparation) {
                    total += 1;
                    analyzed += usize::from(t.preparation.analysis.is_some());
                }
            }
            self.analysis_summary = Some((
                root.into(),
                std::time::Instant::now(),
                library.tracks.len(),
                total,
                analyzed,
            ));
        }
        let (_, _, len, total, analyzed) = self.analysis_summary.as_ref().unwrap();
        (*total, *analyzed, *len - *total)
    }
    fn poll_saved_stats(&mut self, root: &std::path::Path) {
        if let Some(rx) = &self.saved_stats_job
            && let Ok((key, result)) = rx.try_recv()
        {
            self.saved_stats_job = None;
            if key == root {
                match result {
                    Ok(stats) => {
                        self.saved_stats_root = key;
                        let stats = stats.unwrap_or_default();
                        self.saved_stats_failures = stats.failed;
                        if self.queue.is_none() {
                            self.failures = stats.failed;
                            self.total = stats.total;
                            self.done = stats.done + stats.failed;
                        }
                    }
                    Err(e) => self.status = format!("Analysis status unavailable: {e}"),
                }
            }
        }
        if (self.queue.is_none() || self.queue_root != root)
            && self.saved_stats_job.is_none()
            && (self.saved_stats_root != root
                || self
                    .saved_stats_check
                    .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(10)))
        {
            self.saved_stats_check = Some(std::time::Instant::now());
            let root = root.to_path_buf();
            let (tx, rx) = mpsc::channel();
            self.saved_stats_job = Some(rx);
            std::thread::spawn(move || {
                let result = amp_core::analysis_queue::Queue::saved_stats(&root);
                let _ = tx.send((root, result));
            });
        }
    }
    pub fn saved_failures(&self, root: &std::path::Path) -> Option<usize> {
        if self.queue.is_some() && self.queue_root == root {
            Some(self.failures)
        } else if self.saved_stats_root == root {
            Some(self.saved_stats_failures)
        } else {
            None
        }
    }

    pub fn failed(&self) -> usize {
        self.failures
    }
    pub fn progress(&self) -> (usize, usize) {
        (self.done, self.total)
    }
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.queue_init.is_some() || self.queue_discovery.is_some()
    }
    pub fn edit(&mut self, root: &std::path::Path, track: &Track) {
        self.stem_preview = None;
        if self.busy() {
            return;
        }
        let (owner, relative) = match amp_core::music_sources::owner(root, &track.path) {
            Ok(value) => value,
            Err(error) => {
                self.status = error.to_string();
                return;
            }
        };
        self.root = owner;
        self.path = relative;
        self.title = track.title.clone();
        match preparation::load_with_revision(&amp_core::music_sources::audio_path(
            root,
            &track.path,
        )) {
            Ok((p, revision)) => {
                self.draft = p;
                self.editing_revision = revision;
            }
            Err(e) => {
                self.status = e;
                return;
            }
        }
        if let Some(title) = self.draft.extensions.get("title").and_then(|v| v.as_str()) {
            self.title = title.into();
        }
        self.library_id = amp_core::coordination::library_id(&self.root).unwrap_or_default();
        self.selection_root = root.into();
        self.selection_path = track.path.clone();
        self.review_selected.clear();
        self.open = true;
    }
    /// Keep a complete discovery in its result channel until initialization can accept it.
    pub fn accepts_discovery(&self) -> bool {
        self.queue_init.is_none() && self.queue_discovery.is_none()
    }
    /// A late discovery result must not undo a user's Stop request.
    pub fn batch_ref(&mut self, root: PathBuf, tracks: &[Track]) {
        if self.queue_enabled {
            self.queue_inputs(root, tracks, true);
        }
    }
    pub fn resume_cached(&mut self, root: PathBuf, tracks: &[Track]) {
        self.queue_inputs(root, tracks, false);
    }
    pub fn use_global_queue(&mut self) {
        if self.refresh_only && !self.busy() {
            self.queue = None;
            self.refresh_only = false;
        }
    }
    fn queue_inputs(&mut self, root: PathBuf, tracks: &[Track], verify: bool) {
        if self.refresh_only && self.queue_root == root {
            return;
        }
        if self.queue_init.is_some() || self.queue_discovery.is_some() {
            return;
        }
        if self.queue_root != root {
            self.refresh_only = false;
            // Until this library's saved queue opens, never display the previous
            // library's completed/failed counts as this library's progress.
            self.queue = None;
            self.total = 0;
            self.done = 0;
            self.failures = 0;
            self.skipped = 0;
        }
        let queue = if self.queue_root == root {
            self.queue.clone()
        } else {
            None
        };
        self.queue_retry_at = None;
        self.queue_root = root.clone();
        self.queue_enabled = true;
        if self.total == 0 {
            self.total = tracks
                .iter()
                .filter(|t| amp_core::media_kind::is_music(&t.path, &t.preparation))
                .count();
        }
        let discovered_paths =
            verify.then(|| tracks.iter().map(|t| t.path.clone()).collect::<Vec<_>>());
        let inputs: Vec<_> = tracks
            .iter()
            .map(|t| {
                let kind = amp_core::media_kind::kind(&t.path, &t.preparation);
                let music = kind == amp_core::media_kind::Kind::Music;
                let mut preparation = Preparation {
                    analysis: if music {
                        t.preparation.analysis.clone()
                    } else {
                        None
                    },
                    source_sha256: if music {
                        t.preparation.source_sha256.clone()
                    } else {
                        None
                    },
                    ..Default::default()
                };
                if let Some(kind) = t.preparation.extensions.get("media_kind") {
                    preparation
                        .extensions
                        .insert("media_kind".into(), kind.clone());
                } else if !music {
                    preparation
                        .extensions
                        .insert("media_kind_detected".into(), serde_json::json!(kind.id()));
                }
                if let Some(stat) = t.preparation.extensions.get("scan_source_stat") {
                    preparation
                        .extensions
                        .insert("scan_source_stat".into(), stat.clone());
                }
                if let Some(stat) = t.preparation.extensions.get("analysis_source_stat") {
                    preparation
                        .extensions
                        .insert("analysis_source_stat".into(), stat.clone());
                }
                Track {
                    path: t.path.clone(),
                    title: String::new(),
                    preparation,
                }
            })
            .collect();
        let (tx, rx) = mpsc::sync_channel(1);
        self.queue_init = Some(rx);
        let (discovered, discovery) = mpsc::sync_channel(1);
        self.queue_discovery = Some(discovery);
        self.status = "Opening the saved queue; folder discovery runs separately.".into();
        std::thread::spawn(move || {
            let opened = (|| {
                let q = match queue {
                    Some(q) => q,
                    None => amp_core::analysis_queue::Queue::for_library(&root, "desktop")?,
                };
                q.seed_known(&inputs)?;
                let stats = q.stats()?;
                Ok::<_, String>((q, stats))
            })();
            match opened {
                Ok((q, stats)) => {
                    if tx.send(Ok((q.clone(), stats))).is_err() {
                        return;
                    }
                    let result = if verify {
                        q.reconcile_discovered_paths(
                            discovered_paths.as_deref().unwrap_or_default(),
                        )
                        .and_then(|_| q.enqueue_tracks(&inputs))
                        .and_then(|_| q.stats())
                    } else {
                        q.stats()
                    };
                    let _ = discovered.send(result);
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                }
            }
        });
    }
    pub fn reanalyze(&mut self, root: &std::path::Path, paths: Vec<PathBuf>) {
        if self.busy() || paths.is_empty() {
            return;
        }
        if self.reanalysis.sections {
            self.suggest_sections(root.to_path_buf(), paths);
            return;
        }
        self.queue = None;
        self.queue_retry_at = None;
        let root = root.to_path_buf();
        self.queue_root = root.clone();
        self.refresh_only = true;
        self.queue_enabled = true;
        self.status = format!("Queuing {} songs for protected re-analysis…", paths.len());
        let (tx, rx) = mpsc::sync_channel(1);
        self.queue_init = Some(rx);
        std::thread::spawn(move || {
            let result = (|| {
                let queue = amp_core::analysis_queue::Queue::isolated_for_library(
                    &root,
                    "desktop-refresh",
                    &amp_core::coordination::library_id(&root)?,
                )?;
                queue.replace_refresh_scope(&paths)?;
                let stats = queue.stats()?;
                Ok((queue, stats))
            })();
            let _ = tx.send(result);
        });
    }
    fn suggest_sections(&mut self, root: PathBuf, paths: Vec<PathBuf>) {
        let (control, mut stop) = amp_structure_host::process::cancellation();
        let (tx, rx) = mpsc::sync_channel(2);
        self.structure_stop = Some(control);
        self.job = Some(rx);
        self.job_library = Some(root.clone());
        self.total = paths.len();
        self.done = 0;
        self.failures = 0;
        self.skipped = 0;
        self.status = format!("Checking the section engine for {} songs…", self.total);
        std::thread::spawn(move || {
            if let Err(error) = crate::structure_analysis::check_sections() {
                let _ = tx.send(Update {
                    root,
                    path: PathBuf::new(),
                    saved_revision: None,
                    selected: false,
                    skipped: false,
                    result: Err(error),
                });
                return;
            }
            for path in paths {
                if stop.flag.load(std::sync::atomic::Ordering::Acquire) {
                    break;
                }
                let mut skipped = false;
                let result = (|| {
                    let (owner, local) =
                        amp_core::music_sources::owner(&root, &path).map_err(|e| e.to_string())?;
                    let audio = amp_core::resolve(&owner, &local).map_err(|e| e.to_string())?;
                    let (_, revision) = preparation::load_with_revision(&audio)?;
                    crate::structure_analysis::run_sections(
                        &owner,
                        &local,
                        revision.as_deref(),
                        &mut stop,
                    )
                    .map(|(p, after)| {
                        skipped = after == revision;
                        p
                    })
                })();
                if tx
                    .send(Update {
                        root: root.clone(),
                        path,
                        result,
                        selected: false,
                        skipped,
                        saved_revision: None,
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
    }

    pub fn retry_failed(&mut self) {
        if self.queue_init.is_some() {
            return;
        }
        let Some(q) = self.queue.clone() else { return };
        let (tx, rx) = mpsc::sync_channel(1);
        self.queue_init = Some(rx);
        self.queue_enabled = true;
        std::thread::spawn(move || {
            let result = q
                .retry_failed()
                .and_then(|_| q.stats())
                .map(|stats| (q, stats));
            let _ = tx.send(result);
        });
    }
    pub fn stop_queue(&mut self) {
        if let Some(control) = &self.structure_stop {
            control.cancel();
        }
        self.queue_retry_at = None;
        self.queue_enabled = false;
        self.stop_queue
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.status = "Stopping analysis; unfinished songs remain queued.".into();
    }
    fn start_queue(&mut self) {
        if self.queue_init.is_some() || self.queue_discovery.is_some() || self.job.is_some() {
            return;
        }
        let root = self.queue_root.clone();
        self.queue_retry_at = None;
        let Some(q) = self.queue.clone() else { return };
        if crate::engine::path().is_none() {
            self.status =
                "Install the optional analysis engine to continue the saved queue.".into();
            return;
        }
        let (tx, rx) = mpsc::sync_channel(8);
        self.job = Some(rx);
        self.job_library = Some(root.clone());
        self.stop_queue = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop = self.stop_queue.clone();
        let workers = crate::preparation_speed::Mode::Fast
            .workers(amp_core::batch::cpu_count())
            .max(1);
        self.status = "Processing saved analysis queue; new songs append at the end.".into();
        std::thread::spawn(move || {
            std::thread::scope(|scope| {
                for _ in 0..workers {
                    let q = &q;
                    let stop = &stop;
                    let tx = &tx;
                    let root = &root;
                    scope.spawn(move || {
                        loop {
                            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                                break;
                            }
                            let Some(_permit) =
                                crate::preparation_speed::analysis_permit(Some(stop))
                            else {
                                break;
                            };
                            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                                break;
                            }
                            let job = match q.next() {
                                Ok(Some(job)) => job,
                                Ok(None) => break,
                                Err(e) => {
                                    let _ = tx.send(Update {
                                        saved_revision: None,
                                        root: root.clone(),
                                        path: PathBuf::new(),
                                        result: Err(e),
                                        selected: false,
                                        skipped: false,
                                    });
                                    for _ in 0..20 {
                                        if stop.load(std::sync::atomic::Ordering::Relaxed) {
                                            break;
                                        }
                                        std::thread::sleep(std::time::Duration::from_millis(100));
                                    }
                                    continue;
                                }
                            };
                            let _heartbeat = q.keep_alive(&job);
                            let mut skipped = false;
                            let analyzed = if job.force {
                                crate::engine::reanalyze_cancellable(root, &job.path, stop)
                            } else {
                                crate::engine::analyze_cancellable(root, &job.path, None, stop)
                            };
                            let result = match analyzed {
                                Ok(Some(p)) => Ok(p),
                                Ok(None) if job.force => Err("Re-analysis was not performed. Update the analysis engine or retry after the other device finishes.".into()),
                                Ok(None) => {
                                    skipped = true;
                                    preparation::load(&amp_core::music_sources::audio_path(
                                        root, &job.path,
                                    ))
                                }
                                Err(e) => Err(e),
                            };
                            let waiting = skipped
                                && result.as_ref().is_ok_and(|p| {
                                    !amp_core::analysis_queue::Queue::cached_complete(
                                        root,
                                        &Track {
                                            path: job.path.clone(),
                                            title: String::new(),
                                            preparation: p.clone(),
                                        },
                                    )
                                });
                            let cancelled =
                                stop.load(std::sync::atomic::Ordering::Relaxed) && result.is_err();
                            let recorded = if waiting || cancelled {
                                q.defer(&job)
                            } else {
                                q.finish(&job, result.as_ref().map(|_| ()).map_err(String::as_str))
                            };
                            if cancelled && recorded.is_ok() {
                                break;
                            }
                            let queue_failed = recorded.is_err();
                            let result = match recorded {
                                Ok(()) => result,
                                Err(e) => Err(e),
                            };
                            if tx
                                .send(Update {
                                    saved_revision: None,
                                    root: root.clone(),
                                    path: if queue_failed {
                                        PathBuf::new()
                                    } else {
                                        job.path
                                    },
                                    result,
                                    selected: false,
                                    skipped,
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    });
                }
            })
        });
    }
    fn start(&mut self, root: PathBuf, tracks: Vec<Track>, selected: bool) {
        if crate::engine::path().is_none() {
            self.status = "Analysis add-on is not installed. Open Plugin Manager; playback and manual edits remain available.".into();
            return;
        }

        let (tx, rx) = mpsc::sync_channel(8);
        self.job = Some(rx);
        self.job_library = Some(self.selection_root.clone());
        self.stop_queue = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop = self.stop_queue.clone();
        self.active_workers = amp_core::batch::workers(
            crate::preparation_speed::mode().workers(amp_core::batch::cpu_count()),
            tracks.len(),
        );
        let workers = crate::preparation_speed::Mode::Fast
            .workers(amp_core::batch::cpu_count())
            .min(tracks.len());
        self.status = format!(
            "Preparing {} tracks with up to {} parallel workers",
            tracks.len(),
            self.active_workers
        );
        std::thread::spawn(move || {
            amp_core::batch::for_each(&tracks, workers, |track| {
                let Some(_permit) = crate::preparation_speed::analysis_permit(Some(&stop)) else {
                    return false;
                };
                let mut skipped = false;
                let result = match crate::engine::analyze_cancellable(
                    &root,
                    &track.path,
                    selected.then_some(&track.preparation),
                    &stop,
                ) {
                    Ok(Some(p)) => Ok(p),
                    Ok(None) => {
                        skipped = true;
                        preparation::load(&amp_core::music_sources::audio_path(&root, &track.path))
                    }
                    Err(e) => Err(e),
                };
                tx.send(Update {
                    saved_revision: None,
                    root: root.clone(),
                    path: track.path.clone(),
                    result,
                    selected,
                    skipped,
                })
                .is_ok()
            });
        });
    }
    fn start_structure(&mut self, ctx: &egui::Context, sections: bool) {
        let (control, mut stop) = amp_structure_host::process::cancellation();
        let (tx, rx) = mpsc::channel();
        let root = self.root.clone();
        let path = self.path.clone();
        let revision = self.editing_revision.clone();
        let ctx = ctx.clone();
        self.structure_stop = Some(control);
        self.job = Some(rx);
        self.job_library = Some(self.selection_root.clone());
        self.total = 1;
        self.done = 0;
        self.failures = 0;
        self.skipped = 0;
        self.status = if sections {
            "Preparing song-section suggestions. This may take several minutes…"
        } else {
            "Preparing an optional beat-grid suggestion…"
        }
        .into();
        std::thread::spawn(move || {
            let analyze = if sections {
                crate::structure_analysis::run_sections
            } else {
                crate::structure_analysis::run
            };
            let (result, saved_revision) =
                match analyze(&root, &path, revision.as_deref(), &mut stop) {
                    Ok((preparation, revision)) => (Ok(preparation), revision),
                    Err(error) => (Err(error), None),
                };
            let skipped = sections && result.is_ok() && saved_revision == revision;
            let _ = tx.send(Update {
                saved_revision,
                root,
                path,
                result,
                selected: true,
                skipped,
            });
            ctx.request_repaint();
        });
    }
    pub fn poll(&mut self, root: &std::path::Path, library: Option<&mut Library>) {
        if (!self.queue_root.as_os_str().is_empty() && self.queue_root != root)
            || self.job_library.as_ref().is_some_and(|owner| owner != root)
        {
            // Queue claims and their relative paths belong to their original root.
            // A folder switch must not dispatch them against the new library.
            self.stop_queue();
            self.queue_init = None;
            self.queue_discovery = None;
            self.queue = None;
            self.job = None;
            self.job_library = None;
            self.structure_stop = None;
            self.queue_root.clear();
            self.refresh_only = false;
            self.total = 0;
            self.done = 0;
            self.failures = 0;
            self.skipped = 0;
            self.status = "Previous library analysis stopped; completed work was kept.".into();
        }
        let structure_job = self.structure_stop.is_some();
        let initialized = self.queue_init.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(value) => Some(value),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err(
                "Queue initialization interrupted; completed metadata was kept".into(),
            )),
        });
        if let Some(result) = initialized {
            self.queue_init = None;
            match result {
                Ok((q, stats)) => {
                    self.queue = Some(q);
                    self.total = stats.total;
                    self.done = stats.done + stats.failed;
                    self.failures = stats.failed;
                    if self.queue_enabled && self.job.is_none() && stats.pending > 0 {
                        self.start_queue();
                    }
                }
                Err(e) => {
                    self.status = e;
                    self.queue_discovery = None;
                    if self.refresh_only {
                        self.queue_enabled = false;
                    }
                }
            }
        }
        let discovered = self
            .queue_discovery
            .as_ref()
            .and_then(|rx| match rx.try_recv() {
                Ok(value) => Some(value),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(_) => Some(Err(
                    "Folder discovery interrupted; saved queue was retained".into(),
                )),
            });
        if let Some(result) = discovered {
            self.queue_discovery = None;
            match result {
                Ok(stats) => {
                    self.total = stats.total;
                    if self.job.is_none() {
                        self.done = stats.done + stats.failed;
                        self.failures = stats.failed;
                        if self.queue_enabled && stats.pending > 0 {
                            self.start_queue();
                        }
                    }
                }
                Err(e) => self.status = e,
            }
        }
        self.active_workers = crate::preparation_speed::mode()
            .workers(amp_core::batch::cpu_count())
            .min(self.total);
        if structure_job {
            self.active_workers = 1;
        }
        let mut updates = Vec::new();
        let mut finished = false;
        if let Some(rx) = &self.job {
            for _ in 0..8 {
                match rx.try_recv() {
                    Ok(update) => updates.push(update),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
        }
        let mut library = library;
        for update in updates {
            if update.path.as_os_str().is_empty() {
                if let Err(error) = update.result {
                    if structure_job {
                        self.status = error;
                        continue;
                    }
                    self.status = format!(
                        "Shared queue unavailable: {error}. Waiting and retrying; completed work is safe."
                    );
                }
                continue;
            }
            if !structure_job
                && update
                    .result
                    .as_ref()
                    .is_err_and(|e| amp_core::analysis_queue::Queue::temporary_failure(e))
            {
                self.status = format!(
                    "Shared metadata busy for {}. Song remains queued for retry.",
                    update.path.display()
                );
                continue;
            }
            if !structure_job
                && !update.selected
                && update.skipped
                && update.result.as_ref().is_ok_and(|p| {
                    !amp_core::analysis_queue::Queue::cached_preparation_complete(
                        &update.root,
                        &update.path,
                        p,
                    )
                })
            {
                self.status = format!(
                    "Waiting for another worker: {}. This attempt is not counted as finished.",
                    update.path.display()
                );
                continue;
            }
            self.done += 1;
            self.skipped += usize::from(update.skipped);
            match update.result {
                Ok(p) => {
                    if update.selected {
                        self.draft = p;
                        if structure_job {
                            self.editing_revision = update.saved_revision;
                            self.revision = self.revision.wrapping_add(1);
                            if self.selection_root == root
                                && let Some(lib) = library.as_mut()
                                && let Some(track) = lib
                                    .tracks
                                    .iter_mut()
                                    .find(|t| t.path == self.selection_path)
                            {
                                track.preparation = self.draft.clone();
                            }
                            self.status = if update.skipped {
                                "Sections already up to date. Nothing changed."
                            } else {
                                "Optional analysis saved as an alternative. Current grid, cues and preparation remain active."
                            }.into();
                            continue;
                        }
                        self.status =
                            "Analysis ready for review. Save to publish metadata beside the song."
                                .into();
                    } else {
                        if update.root == root
                            && let Some(lib) = library.as_mut()
                            && let Some(t) = lib.tracks.iter_mut().find(|t| t.path == update.path)
                        {
                            t.preparation = p;
                        }
                        self.status = format!(
                            "{} {}/{} ({} workers): {}",
                            if update.skipped {
                                "Reused completed analysis"
                            } else {
                                "Prepared"
                            },
                            self.done,
                            self.total,
                            self.active_workers,
                            update.path.display()
                        );
                    }
                }
                Err(e) => {
                    self.failures += 1;
                    self.status = format!("{}: {e}", update.path.display());
                }
            }
        }
        if finished {
            self.job_library = None;
            if structure_job {
                if self.total > 1 && self.done > 0 {
                    let detail = if self.failures == 0 {
                        String::new()
                    } else {
                        self.status.clone()
                    };
                    self.status = format!(
                        "Sections checked for {} of {} songs. {} new, {} already up to date, {} failed. {}",
                        self.done,
                        self.total,
                        self.done.saturating_sub(self.failures + self.skipped),
                        self.skipped,
                        self.failures,
                        detail
                    );
                }
                self.job = None;
                self.structure_stop = None;
                return;
            }
            if self.total > 1 {
                self.status = format!(
                    "Finished: {} prepared, {} reused/claimed, {} failed ({} tracks)",
                    self.done.saturating_sub(self.failures + self.skipped),
                    self.skipped,
                    self.failures,
                    self.total
                );
            }
            self.job = None;
            if !self.queue_enabled {
                self.status = "Analysis stopped. Completed results were kept; unfinished songs remain queued.".into();
            }
            if let Some(q) = &self.queue
                && let Ok(stats) = q.stats()
            {
                self.total = stats.total;
                self.done = stats.done + stats.failed;
                self.failures = stats.failed;
                if self.queue_enabled && stats.pending > 0 {
                    self.queue_retry_at =
                        Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
                } else if self.queue_enabled {
                    self.status = format!(
                        "Queue complete: {} done, {} failed. Watching folders for new songs.",
                        stats.done, stats.failed
                    );
                }
            }
        }
        if self.job.is_none()
            && self.queue_enabled
            && self
                .queue_retry_at
                .is_some_and(|at| std::time::Instant::now() >= at)
        {
            self.queue_retry_at = None;
            self.start_queue();
        }
    }
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        root: &std::path::Path,
        library: Option<&mut Library>,
    ) {
        if !self.open {
            self.stem_preview = None;
            return;
        }
        let mut open = true;
        let mut library = library;
        egui::Window::new("AMP Preparation / key, tempo and cues").open(&mut open).default_width(700.).default_height(650.).vscroll(true).show(ctx,|ui|{
        if self.structure_stop.is_some(){ui.label(&self.status);ui.label("Cancel the optional analysis before editing preparation.");if ui.button("Cancel optional analysis").on_hover_text("Stop the optional job without changing the active grid").clicked()&&let Some(control)=&self.structure_stop{control.cancel();}return;}
        ui.strong(&self.title);ui.label("Independent heuristic analyzer: review estimates before using them in a DJ set.");
        ui.add_enabled_ui(!self.busy(),|ui|{ui.horizontal(|ui|{
            if ui.button("Analyze track").clicked(){self.total=1;self.done=0;self.failures=0;let track=Track{path:self.path.clone(),title:self.title.clone(),preparation:self.draft.clone()};self.status="Analyzing decoded audio...".into();self.start(self.root.clone(),vec![track],true);}
            if ui.button("Save approved metadata").on_hover_text("Save this draft. A changed tempo, beat offset or bar/phrase anchor replaces the active variable grid with the corrected constant grid; the complete old grid is archived. Cue-only edits keep the active grid.").clicked(){
match self.publish_approved(){Ok(())=>{if let Ok(fresh)=preparation::load(&self.root.join(&self.path)){self.draft=fresh;}
if let Some(lib)=library.as_mut()&&let Some(t)=lib.tracks.iter_mut().find(|t|self.selection_root==root && t.path==self.selection_path){t.preparation=self.draft.clone();self.revision=self.revision.wrapping_add(1);if let Some(title)=self.draft.extensions.get("title").and_then(|v|v.as_str()){t.title=title.into();}}self.editing_revision=preparation::revision(&self.root.join(&self.path));self.status="Approved metadata saved in ampdj. Original audio unchanged.".into();},Err(e)=>{
let queued=(||{let base=if let Some(bytes)=&self.editing_revision{serde_json::from_slice(bytes).map_err(|e:serde_json::Error|e.to_string())?}else{Preparation::default()};amp_core::offline::Edit::new(self.library_id.clone(),self.path.clone(),base,self.draft.clone())?.queue()})();
self.status=match queued{Ok(path)=>format!("{e}. Draft kept locally at {}. Reconnection will not publish it automatically.",path.display()),Err(_)=>format!("{e}. Unsaved draft remains open; local queue unavailable.")};}}}
        });});
        let changes=amp_core::review::changes(&self.draft);
        if !changes.is_empty() {
            ui.separator();ui.strong("Analysis recommendations — review before applying");
            egui::ScrollArea::vertical().id_salt("review-changes").max_height(150.).show(ui,|ui|{
                for (field,before,after) in &changes {
                    let mut selected=self.review_selected.contains(field);
                    ui.horizontal(|ui|{if ui.checkbox(&mut selected,field).changed(){if selected{self.review_selected.insert(field.clone());}else{self.review_selected.remove(field);}}
                    ui.label(format!("{} → {}",before.to_string().chars().take(60).collect::<String>(),after.to_string().chars().take(60).collect::<String>()));});
                    egui::CollapsingHeader::new(format!("Exact {field} values")).show(ui,|ui|{ui.label("Existing");ui.code(serde_json::to_string_pretty(before).unwrap_or_default());ui.label("Suggested");ui.code(serde_json::to_string_pretty(after).unwrap_or_default());});
                }
            });
            ui.horizontal_wrapped(|ui|{
                for (label,accept,all) in [("Accept selected",true,false),("Accept all",true,true),("Reject selected",false,false),("Keep existing / dismiss all",false,true)] {
                    if ui.button(label).clicked(){let fields=if all {changes.iter().map(|c|c.0.clone()).collect()}else{self.review_selected.iter().cloned().collect::<Vec<_>>()};match amp_core::review::decide(&self.draft,&fields,accept){Ok(p)=>{self.draft=p;self.review_selected.clear();self.status="Review decision is staged. Save approved metadata to publish it.".into();},Err(e)=>self.status=e}}
                }
                if ui.button("Preview suggested IN").clicked()&&let Some(p)=amp_core::review::proposal(&self.draft){self.preview=Some((self.path.clone(),p.cue_in));}
            });
        }
        ui.add_enabled_ui(!self.busy(),|ui|{
        egui::CollapsingHeader::new("Library tags (portable metadata)").show(ui,|ui| {
            for field in ["title","artist","album","genre","comment"] {
                ui.horizontal(|ui| {
                    ui.label(field);
                    let mut value=self.draft.extensions.get(field).and_then(|v|v.as_str()).unwrap_or(if field=="title" {&self.title} else {""}).to_owned();
                    if ui.text_edit_singleline(&mut value).changed() {
                        if value.trim().is_empty() {self.draft.extensions.remove(field);} else {self.draft.extensions.insert(field.into(),serde_json::json!(value));}
                    }
                });
            }
        });
        self.stem_editor(ui);
        ui.weak("Saved and manually corrected values are protected. Use review decisions to approve replacements.");
        ui.horizontal(|ui|{ui.label("Cue IN (s)");if ui.add(egui::DragValue::new(&mut self.draft.cue_in).speed(0.01).range(0. ..=21600.)).changed(){self.draft.manual_override=true;}ui.label("Cue OUT (s)");let mut end=self.draft.cue_out.unwrap_or(0.);if ui.add(egui::DragValue::new(&mut end).speed(0.01).range(0. ..=21600.)).changed(){self.draft.cue_out=if end>0.{Some(end)}else{None};self.draft.manual_override=true;}});
        ui.horizontal(|ui|{ui.label("BPM");let mut bpm=self.draft.bpm.unwrap_or(0.);if ui.add(egui::DragValue::new(&mut bpm).speed(0.1).range(0. ..=300.)).changed(){self.draft.bpm=if bpm>0.{Some(bpm)}else{None};self.draft.manual_override=true;}ui.label("Grid offset (s)");let mut offset=self.draft.beat_offset.unwrap_or(0.);if ui.add(egui::DragValue::new(&mut offset).speed(0.01).range(0. ..=21600.)).changed(){self.draft.beat_offset=Some(offset);self.draft.manual_override=true;}});
        ui.horizontal(|ui|{ui.label("Key");let mut key=self.draft.key.clone().unwrap_or_default();if ui.add(egui::TextEdit::singleline(&mut key).desired_width(140.)).changed(){self.draft.key=if key.is_empty(){None}else{Some(key)};self.draft.extensions.insert("key_source".into(),"manual".into());self.draft.manual_override=true;}ui.label("Harmonic code");let mut code=self.draft.harmonic_key.clone().unwrap_or_default();if ui.add(egui::TextEdit::singleline(&mut code).desired_width(70.)).changed(){self.draft.harmonic_key=if code.is_empty(){None}else{Some(code)};self.draft.extensions.insert("key_source".into(),"manual".into());self.draft.manual_override=true;}});
        let name_hints = amp_core::content_advisory::name_hints(&self.title, &self.path);
        if !name_hints.is_empty() {
            ui.collapsing("Content suggestions from the song name", |ui| {
                ui.label("Name labels are suggestions. Listen before confirming a marking.");
                for hint in name_hints {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} suggests {}", hint.marker, hint.classification.label()));
                        if ui.button(format!("Mark {}", hint.classification.label())).clicked() {
                            amp_core::content_advisory::set_manual(&mut self.draft, hint.classification);
                        }
                    });
                }
                ui.weak("Save preparation to keep your choice. The MP3 tags stay unchanged.");
            });
        }
        ui.horizontal(|ui| {
            ui.label("Content advisory");
            let mut advisory = amp_core::content_advisory::classification(&self.draft);
            let before = advisory;
            egui::ComboBox::from_id_salt("content-advisory").selected_text(advisory.label()).show_ui(ui, |ui| {
                for value in [amp_core::content_advisory::Classification::Unknown, amp_core::content_advisory::Classification::Clean, amp_core::content_advisory::Classification::Explicit] {
                    ui.selectable_value(&mut advisory, value, value.label());
                }
            });
            if advisory != before { amp_core::content_advisory::set_manual(&mut self.draft, advisory); }
            ui.label("Rating");
            let mut rating = self.draft.extensions.get("rating").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            if ui.add(egui::Slider::new(&mut rating, 0..=5)).changed() { self.draft.extensions.insert("rating".into(), serde_json::json!(rating)); }
            let mut known = amp_core::smart::energy(&self.draft).is_some();
            if ui.checkbox(&mut known, "Energy known").changed() {
                self.draft.extensions.insert("energy_source".into(), serde_json::json!("manual"));
                if known { self.draft.extensions.insert("energy".into(), serde_json::json!(0.5)); }
                else { self.draft.extensions.remove("energy"); }
            }
            if known {
                let mut energy = amp_core::smart::energy(&self.draft).unwrap_or(0.5);
                if ui.add(egui::Slider::new(&mut energy, 0. ..=1.).text("Energy")).changed() { self.draft.extensions.insert("energy".into(), serde_json::json!(energy));self.draft.extensions.insert("energy_source".into(),serde_json::json!("manual")); }
            }
        });
        ui.horizontal(|ui|{
            let mut rate=self.draft.extensions.get("playback_rate").and_then(|v|v.as_f64()).unwrap_or(1.);
            if ui.add(egui::Slider::new(&mut rate,0.84..=1.16).text("Playback rate")).changed() {self.draft.extensions.insert("playback_rate".into(),serde_json::json!(rate));}
            ui.weak("Applied when loaded; changing speed also changes audible pitch (no key lock).");
        });
        ui.weak("Key edits correct saved metadata; they do not transpose the audio. Energy is a relative level estimate or your manual value.");
        if let Some(a)=&self.draft.analysis{ui.label(format!("{:.2}s / tempo score {:.2} / key margin {:.2} / {}",a.duration,a.tempo_confidence,a.key_confidence,a.engine));}
        ui.separator();ui.strong("Manual cues (preserved across re-analysis)");
        let mut remove=None;egui::ScrollArea::vertical().id_salt("manual-cues").max_height(160.).show(ui,|ui|{for(i,cue)in self.draft.manual_cues.iter_mut().enumerate(){ui.push_id(i,|ui|{ui.horizontal(|ui|{let mut number=cue.number.unwrap_or((i+1) as u16);if ui.add(egui::DragValue::new(&mut number).range(1..=128).prefix("Cue ")).changed(){cue.number=Some(number);}
ui.add(egui::TextEdit::singleline(&mut cue.label).desired_width(220.));ui.add(egui::DragValue::new(&mut cue.seconds).speed(0.01).range(0. ..=21600.).suffix(" s"));if ui.button("Remove").clicked(){remove=Some(i);}});});}});if let Some(i)=remove{self.draft.manual_cues.remove(i);}
        if ui.button("Add manual cue").clicked(){self.draft.manual_cues.push(Cue{id:format!("manual-{}",std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()),label:"Cue".into(),seconds:self.draft.cue_in,kind:"hotcue".into(),..Default::default()});}
        amp_core::preparation::assign_numbers(&mut self.draft);
        egui::CollapsingHeader::new(format!("Generated cue candidates ({})",self.draft.cues.len())).show(ui,|ui|{egui::ScrollArea::vertical().max_height(120.).show(ui,|ui|{for cue in &self.draft.cues{ui.label(format!("{:.2}s   {}",cue.seconds,cue.label));}});});
        });
        ui.label(&self.status);ui.weak(format!("Metadata: {}",amp_core::preparation::portable(&self.root.join(&self.path)).display()));
    });
        self.open = open;
        if !open {
            self.stem_preview = None;
        }
    }
    fn stem_editor(&mut self, ui: &mut egui::Ui) {
        if self.preview_blocked {
            self.stem_preview = None;
        }
        ui.separator();
        ui.strong("Default stem mix for this song");
        ui.weak("Left removes a part; center keeps it; right isolates it. Save approved metadata to use this mix whenever DJ loads this song.");
        let source = self.root.join(&self.path);
        let prepared = self.stem_panel.prepare_song(ui, &source);
        let mut knobs = amp_core::stem_mix::knobs(&self.draft).unwrap_or([0.; 3]);
        let previous = knobs;
        ui.horizontal_wrapped(|ui| {
            for (index, name) in ["Vocals", "Instruments", "Beat"].iter().enumerate() {
                ui.vertical(|ui| {
                    crate::dj_mixer::dial(ui, name, &mut knobs[index], -1. ..=1., crate::ORANGE);
                    ui.label(*name);
                });
            }
            if ui.button("Original mix").clicked() {
                knobs = [0.; 3];
            }
        });
        if knobs != previous {
            self.draft
                .extensions
                .insert("default_stem_mix".into(), serde_json::json!(knobs));
            self.draft.manual_override = true;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    prepared && !self.preview_blocked,
                    egui::Button::new("Preview stem mix"),
                )
                .clicked()
            {
                let result = (|| {
                    let mut audio = crate::mixer::Engine::new()?;
                    audio.load(
                        0,
                        &self.root,
                        &Track {
                            path: self.path.clone(),
                            title: self.title.clone(),
                            preparation: self.draft.clone(),
                        },
                        true,
                    )?;
                    audio.set_fader(0.);
                    self.stem_preview = Some(audio);
                    Ok::<(), String>(())
                })();
                if let Err(e) = result {
                    self.status = e;
                }
            }
            if ui.button("Stop preview").clicked() {
                self.stem_preview = None;
            }
        });
        if self.preview_blocked {
            ui.weak("Stop deck playback before previewing in Library.");
        }
        if let Some(audio) = &self.stem_preview {
            for (i, gain) in amp_core::stem_mix::gains(knobs).iter().enumerate() {
                audio.controls.stem_level[0][i]
                    .store(gain.to_bits(), std::sync::atomic::Ordering::Relaxed);
            }
        }
        ui.weak("Saved defaults apply on the next load; playing decks keep their current mix. Other computers need prepared stems too.");
    }
}

#[cfg(test)]
mod workflow_tests {
    use super::*;
    #[test]
    fn opening_another_library_does_not_display_the_previous_failure_counts() {
        let dir = tempfile::tempdir().unwrap();
        let mut preparer = Preparer {
            queue_root: dir.path().join("old"),
            total: 1,
            done: 1,
            failures: 1,
            ..Default::default()
        };
        preparer.resume_cached(dir.path().join("new"), &[]);
        assert_eq!(preparer.progress(), (0, 0));
        assert_eq!(preparer.failed(), 0);
        assert!(preparer.queue.is_none());
        assert!(preparer.status.starts_with("Opening the saved queue"));
    }
    #[test]
    fn stop_analysis_preserves_completed_work_selection_and_saved_folder_options() {
        let dir = tempfile::tempdir().unwrap();
        let index = dir.path().join("index.ampdb");
        std::fs::write(dir.path().join("done.wav"), b"completed").unwrap();
        std::fs::write(dir.path().join("pending.wav"), b"pending").unwrap();
        let queue = amp_core::analysis_queue::Queue::open(&index, dir.path()).unwrap();
        queue
            .enqueue([
                (PathBuf::from("done.wav"), true),
                (PathBuf::from("pending.wav"), false),
            ])
            .unwrap();
        let stats = queue.stats().unwrap();
        assert_eq!((stats.done, stats.pending), (1, 1));
        let saved = serde_json::json!({"main_path":"music","folders":["extra"],"completed":7,"cues":[12.5]});
        amp_core::catalog_db::save_local_record(&index, "saved-library", &saved).unwrap();
        let mut preparer = Preparer {
            queue_enabled: true,
            queue: Some(queue.clone()),
            queue_root: dir.path().into(),
            selection_root: dir.path().into(),
            selection_path: "song.mp3".into(),
            done: 7,
            total: 8,
            ..Default::default()
        };
        preparer.draft.bpm = Some(128.);
        let before = preparer.draft.clone();
        preparer.stop_queue();
        assert!(!preparer.queue_enabled);
        assert!(
            preparer
                .stop_queue
                .load(std::sync::atomic::Ordering::Relaxed)
        );
        assert_eq!(preparer.queue_root, dir.path());
        assert_eq!(preparer.selection_path, PathBuf::from("song.mp3"));
        assert_eq!(preparer.done, 7);
        assert_eq!(preparer.total, 8);
        assert_eq!(
            serde_json::to_value(&preparer.draft).unwrap(),
            serde_json::to_value(before).unwrap()
        );
        assert_eq!(
            amp_core::catalog_db::local_record(&index, "saved-library").unwrap(),
            Some(saved)
        );
        drop(preparer);
        drop(queue);
        let reopened = amp_core::analysis_queue::Queue::open(&index, dir.path()).unwrap();
        let stats = reopened.stats().unwrap();
        assert_eq!((stats.total, stats.done, stats.pending), (2, 1, 1));
    }
    #[test]
    fn preparation_uses_display_selection_and_saves_to_added_source_without_false_busy_or_reload() {
        let main = tempfile::tempdir().unwrap();
        let extra = tempfile::tempdir().unwrap();
        std::fs::write(extra.path().join("song.mp3"), b"fixture").unwrap();
        amp_core::music_sources::add(main.path(), extra.path()).unwrap();
        let mut library = amp_core::scan(main.path()).unwrap();
        library.tracks[0].preparation.extensions.insert(
            "embedded_tags".into(),
            serde_json::json!({"Artist":["Display tags"]}),
        );
        let track = library.tracks[0].clone();
        let mut editor = Preparer::default();
        editor.edit(main.path(), &track);
        assert!(editor.selected_track(main.path(), &track));
        assert!(!editor.busy());
        assert!(
            !editor.published_track_changed(&track),
            "derived tags must not reopen metadata every frame"
        );
        editor.draft.bpm = Some(127.);
        editor.save_inline(Some(&mut library));
        assert_eq!(library.tracks[0].preparation.bpm, Some(127.));
        assert_eq!(
            preparation::load(&extra.path().join("song.mp3"))
                .unwrap()
                .bpm,
            Some(127.)
        );
        assert!(editor.selected_track(main.path(), &track));
    }
}
#[cfg(test)]
mod queue_progress_tests {
    use super::*;
    fn check_waiting(path: PathBuf, error: &str) {
        let mut preparer = Preparer {
            total: 10,
            done: 3,
            failures: 1,
            ..Default::default()
        };
        let (tx, rx) = mpsc::channel();
        preparer.job = Some(rx);
        tx.send(Update {
            saved_revision: None,
            root: PathBuf::from("unused"),
            path,
            result: Err(error.into()),
            selected: false,
            skipped: false,
        })
        .unwrap();
        preparer.poll(std::path::Path::new("unused"), None);
        assert_eq!(preparer.done, 3);
        assert_eq!(preparer.failures, 1);
        assert!(!preparer.status.starts_with(':'));
        drop(tx);
    }
    #[test]
    fn queue_access_errors_are_not_failed_or_completed_songs() {
        check_waiting(PathBuf::new(), "Access is denied. (os error 5)");
    }
    #[test]
    fn metadata_contention_does_not_advance_song_progress() {
        check_waiting(
            PathBuf::from("song.mp3"),
            "Shared record busy; retry after reloading",
        );
    }
}

#[cfg(test)]
mod structure_revision_tests {
    use super::*;
    #[test]
    fn running_optional_job_hides_mutable_review_of_older_sections() {
        let ctx = egui::Context::default();
        let root = PathBuf::from("disposable-ui-fixture");
        let path = PathBuf::from("song.mp3");
        let mut draft: Preparation = serde_json::from_str(include_str!(
            "../../../crates/amp-core/tests/fixtures/mix-sections-v1.json"
        ))
        .unwrap();
        let old = serde_json::to_value(&draft).unwrap();
        draft.extensions.insert(
            "analysis_proposals".into(),
            serde_json::json!({"old":{"analysis_type":"section-proposal-1","proposal":old}}),
        );
        let track = Track {
            path: path.clone(),
            title: "Generated UI song".into(),
            preparation: draft.clone(),
        };
        let (control, _stop) = amp_structure_host::process::cancellation();
        let (_sender, results) = mpsc::channel();
        let mut editor = Preparer {
            root: root.clone(),
            path: path.clone(),
            selection_root: root.clone(),
            selection_path: path,
            title: track.title.clone(),
            draft: draft.clone(),
            job: Some(results),
            structure_stop: Some(control),
            status: "Analysis active".into(),
            ..Default::default()
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280., 900.),
                )),
                ..Default::default()
            },
            |ui| editor.prepare_panel(ui, &root, Some(&track), None),
        );
        let text = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        output.textures_delta.clear();
        assert!(text.contains("Analysis active"));
        assert!(!text.contains("Section suggestion"));
        assert_eq!(editor.draft, draft);
    }
    #[test]
    fn late_suggestion_keeps_its_own_revision_and_cannot_overwrite_newer_cues() {
        let root = tempfile::tempdir().unwrap();
        let relative = std::path::Path::new("song.mp3");
        let audio = root.path().join(relative);
        std::fs::write(&audio, b"generated identity fixture").unwrap();
        let original = Preparation {
            cue_in: 1.,
            ..Default::default()
        };
        preparation::save(root.path(), relative, &original).unwrap();
        let (old, old_revision) = preparation::load_with_revision(&audio).unwrap();
        let mut newer = old.clone();
        newer.cue_in = 9.;
        preparation::save_if_unchanged(root.path(), relative, &newer, old_revision.as_deref())
            .unwrap();
        let new_revision = preparation::revision(&audio);
        let mut editor = Preparer::default();
        let (control, _stop) = amp_structure_host::process::cancellation();
        editor.structure_stop = Some(control);
        let (tx, rx) = mpsc::channel();
        editor.job = Some(rx);
        tx.send(Update {
            root: root.path().into(),
            path: relative.into(),
            result: Ok(old),
            saved_revision: old_revision.clone(),
            selected: true,
            skipped: false,
        })
        .unwrap();
        editor.poll(root.path(), None);
        assert_eq!(editor.editing_revision, old_revision);
        assert_ne!(editor.editing_revision, new_revision);
        // A compatible stale draft may merge, but must retain the newer cue.
        preparation::save_if_unchanged(
            root.path(),
            relative,
            &editor.draft,
            editor.editing_revision.as_deref(),
        )
        .unwrap();
        assert_eq!(preparation::load(&audio).unwrap().cue_in, 9.);
        assert_eq!(std::fs::read(audio).unwrap(), b"generated identity fixture");
    }
}

#[cfg(test)]
mod deferred_progress_regressions {
    use super::*;
    #[test]
    fn another_workers_claim_is_not_counted_as_finished_analysis() {
        let mut p = Preparer {
            total: 10,
            done: 3,
            failures: 1,
            ..Default::default()
        };
        let (tx, rx) = mpsc::channel();
        p.job = Some(rx);
        tx.send(Update {
            saved_revision: None,
            root: "unused".into(),
            path: "waiting.mp3".into(),
            result: Ok(Preparation::default()),
            selected: false,
            skipped: true,
        })
        .unwrap();
        p.poll(std::path::Path::new("unused"), None);
        assert_eq!(p.done, 3, "A deferred claim is not a completed job");
        assert_eq!(p.failures, 1);
        drop(tx);
    }
}

#[cfg(test)]
mod cancelled_discovery_regressions {
    use super::*;
    #[test]
    fn late_complete_scan_does_not_restart_a_stopped_queue() {
        let root = tempfile::tempdir().unwrap();
        let mut preparer = Preparer::default();
        preparer.batch_ref(root.path().into(), &[]);
        assert!(
            !preparer.queue_enabled,
            "A completed scan must respect Stop"
        );
        assert!(preparer.queue_init.is_none());
        assert!(preparer.queue_discovery.is_none());
        assert!(preparer.job.is_none());
    }
}

#[cfg(test)]
mod constant_grid_save_regressions {
    use super::*;
    use serde_json::json;

    fn editor() -> (tempfile::TempDir, Preparer, Preparation) {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("song.mp3"), b"private audio fixture").unwrap();
        let mut saved = Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.2),
            cue_in: 1.25,
            ..Preparation::default()
        };
        // Preserve opaque/future fields without interpreting or enabling them.
        saved.extensions.insert(
            amp_core::beat_timeline::FIELD.into(),
            json!({
                "version":99,"reviewed":true,"future":{"beats":[0.2,0.7,1.23]}
            }),
        );
        preparation::save(root.path(), std::path::Path::new("song.mp3"), &saved).unwrap();
        let track = Track {
            path: "song.mp3".into(),
            title: "Fixture".into(),
            preparation: saved.clone(),
        };
        let mut editor = Preparer::default();
        editor.edit(root.path(), &track);
        (root, editor, saved)
    }

    #[test]
    fn inline_tempo_save_archives_events_and_preserves_audio_and_cues() {
        let (root, mut editor, original) = editor();
        editor.draft.bpm = Some(126.);
        editor.save_inline(None);
        let saved = preparation::load(&root.path().join("song.mp3")).unwrap();
        assert!(!amp_core::beat_timeline::present(&saved));
        assert_eq!(
            saved.extensions["superseded_beat_timelines"],
            json!([original.extensions[amp_core::beat_timeline::FIELD].clone()])
        );
        assert_eq!(saved.bpm, Some(126.));
        assert_eq!(saved.cue_in, original.cue_in);
        assert_eq!(
            std::fs::read(root.path().join("song.mp3")).unwrap(),
            b"private audio fixture"
        );
    }

    #[test]
    fn full_cue_only_save_keeps_event_grid_even_with_unreadable_history() {
        let (root, mut editor, original) = editor();
        editor.draft.cue_in = 2.;
        editor
            .draft
            .extensions
            .insert("superseded_beat_timelines".into(), json!({"future":true}));
        editor.publish_approved().unwrap();
        let saved = preparation::load(&root.path().join("song.mp3")).unwrap();
        assert_eq!(
            saved.extensions[amp_core::beat_timeline::FIELD],
            original.extensions[amp_core::beat_timeline::FIELD]
        );
        assert_eq!(saved.cue_in, 2.);
    }

    #[test]
    fn full_anchor_save_replaces_grid_but_stale_grid_save_is_refused() {
        let (root, mut editor, original) = editor();
        let mut newer = original.clone();
        newer
            .extensions
            .insert("mix_phrase_anchor".into(), json!(4.2));
        preparation::save_if_unchanged(
            root.path(),
            std::path::Path::new("song.mp3"),
            &newer,
            editor.editing_revision.as_deref(),
        )
        .unwrap();
        editor
            .draft
            .extensions
            .insert("mix_bar_anchor".into(), json!(2.2));
        assert!(
            editor
                .publish_approved()
                .unwrap_err()
                .contains("Beat grid changed")
        );
        let saved = preparation::load(&root.path().join("song.mp3")).unwrap();
        assert!(amp_core::beat_timeline::present(&saved));
        assert_eq!(saved.extensions["mix_phrase_anchor"], json!(4.2));
        assert!(!saved.extensions.contains_key("mix_bar_anchor"));
        assert!(
            amp_core::beat_timeline::present(&editor.draft),
            "Failed publication keeps the editable timeline"
        );
        editor.draft.extensions.remove("mix_bar_anchor");
        editor.draft.cue_in = 3.;
        editor.publish_approved().unwrap();
        let saved = preparation::load(&root.path().join("song.mp3")).unwrap();
        assert!(
            amp_core::beat_timeline::present(&saved),
            "Reverting the rejected grid edit leaves a cue-only save"
        );
        assert_eq!(saved.extensions["mix_phrase_anchor"], json!(4.2));
        assert_eq!(saved.cue_in, 3.);
    }

    #[test]
    fn full_anchor_save_archives_timeline_on_success() {
        let (root, mut editor, original) = editor();
        editor
            .draft
            .extensions
            .insert("mix_bar_anchor".into(), json!(2.2));
        editor.publish_approved().unwrap();
        let saved = preparation::load(&root.path().join("song.mp3")).unwrap();
        assert!(!amp_core::beat_timeline::present(&saved));
        assert_eq!(saved.extensions["mix_bar_anchor"], json!(2.2));
        assert_eq!(
            saved.extensions["superseded_beat_timelines"],
            json!([original.extensions[amp_core::beat_timeline::FIELD].clone()])
        );
        assert_eq!(saved.cue_in, original.cue_in);
    }

    #[test]
    fn damaged_history_refuses_grid_save_and_keeps_previous_installation() {
        let (root, mut editor, original) = editor();
        editor
            .draft
            .extensions
            .insert("superseded_beat_timelines".into(), json!({"future":true}));
        editor.draft.beat_offset = Some(0.25);
        assert!(editor.publish_approved().unwrap_err().contains("history"));
        let saved = preparation::load(&root.path().join("song.mp3")).unwrap();
        assert_eq!(saved.beat_offset, original.beat_offset);
        assert_eq!(
            saved.extensions[amp_core::beat_timeline::FIELD],
            original.extensions[amp_core::beat_timeline::FIELD]
        );
    }
}

#[cfg(test)]
mod library_scope_tests {
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;

    #[test]
    fn switching_libraries_discards_pending_queue_initialization_and_discovery() {
        let old = tempfile::tempdir().unwrap();
        let new = tempfile::tempdir().unwrap();
        let q = amp_core::analysis_queue::Queue::open(&old.path().join("queue.ampdb"), old.path())
            .unwrap();
        let (initialized, init) = mpsc::sync_channel(1);
        initialized
            .send(Ok((q, amp_core::analysis_queue::Stats::default())))
            .unwrap();
        let (discovered, discovery) = mpsc::sync_channel(1);
        discovered
            .send(Ok(amp_core::analysis_queue::Stats::default()))
            .unwrap();
        let mut preparer = Preparer {
            queue_root: old.path().into(),
            queue_init: Some(init),
            queue_discovery: Some(discovery),
            queue_enabled: true,
            total: 12,
            done: 3,
            ..Default::default()
        };
        let stop = preparer.stop_queue.clone();
        preparer.poll(new.path(), None);
        assert!(stop.load(Relaxed));
        assert!(preparer.queue.is_none());
        assert!(preparer.queue_init.is_none());
        assert!(preparer.queue_discovery.is_none());
        assert!(!preparer.queue_enabled);
        assert_eq!(preparer.progress(), (0, 0));
        assert!(std::fs::read_dir(new.path()).unwrap().next().is_none());
    }

    #[test]
    fn switching_libraries_ignores_old_queue_results_and_keeps_unsaved_draft() {
        let (sender, results) = mpsc::sync_channel(1);
        sender
            .send(Update {
                root: PathBuf::from("old-library"),
                path: PathBuf::from("same-name.mp3"),
                result: Ok(Preparation {
                    cue_in: 99.,
                    ..Default::default()
                }),
                selected: true,
                skipped: false,
                saved_revision: None,
            })
            .unwrap();
        let mut preparer = Preparer {
            job_library: Some(PathBuf::from("old-library")),
            job: Some(results),
            draft: Preparation {
                cue_in: 7.,
                ..Default::default()
            },
            ..Default::default()
        };
        preparer.poll(std::path::Path::new("new-library"), None);
        assert!(preparer.job.is_none());
        assert_eq!(preparer.draft.cue_in, 7.);
        assert!(preparer.stop_queue.load(Relaxed));
    }
    #[test]
    fn completed_sections_are_counted_separately_from_new_suggestions() {
        let root = tempfile::tempdir().unwrap();
        let (control, _stop) = amp_structure_host::process::cancellation();
        let (tx, rx) = mpsc::channel();
        let mut editor = Preparer {
            job_library: Some(root.path().into()),
            job: Some(rx),
            structure_stop: Some(control),
            total: 2,
            ..Default::default()
        };
        for skipped in [true, false] {
            tx.send(Update {
                root: root.path().into(),
                path: if skipped { "saved.mp3" } else { "new.mp3" }.into(),
                result: Ok(Default::default()),
                saved_revision: None,
                selected: false,
                skipped,
            })
            .unwrap();
        }
        drop(tx);
        editor.poll(root.path(), None);
        assert!(
            editor
                .status
                .contains("1 new, 1 already up to date, 0 failed"),
            "{}",
            editor.status
        );
    }
    #[test]
    fn switching_libraries_cancels_standalone_structure_job_without_a_queue() {
        let (control, _stop) = amp_structure_host::process::cancellation();
        let (_sender, results) = mpsc::channel();
        let mut preparer = Preparer {
            job_library: Some(PathBuf::from("old-library")),
            job: Some(results),
            structure_stop: Some(control),
            total: 1,
            ..Default::default()
        };
        assert!(preparer.queue_root.as_os_str().is_empty());
        preparer.poll(std::path::Path::new("new-library"), None);
        assert!(preparer.structure_stop.is_none());
        assert!(preparer.job.is_none());
        assert!(preparer.job_library.is_none());
        assert_eq!(preparer.progress(), (0, 0));
    }
    #[test]
    fn refresh_detaches_previous_global_queue_and_retry_before_initializing() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("global.wav"), b"fixture").unwrap();
        let queue =
            amp_core::analysis_queue::Queue::open(&root.path().join("old.ampdb"), root.path())
                .unwrap();
        queue.enqueue([("global.wav".into(), false)]).unwrap();
        let mut preparer = Preparer {
            queue: Some(queue.clone()),
            queue_root: root.path().into(),
            queue_retry_at: Some(std::time::Instant::now()),
            ..Default::default()
        };
        preparer.reanalyze(root.path(), vec!["missing.wav".into()]);
        assert!(preparer.queue.is_none());
        assert!(preparer.queue_retry_at.is_none());
        assert!(preparer.queue_init.is_some());
        preparer.start_queue();
        assert!(preparer.job.is_none());
        assert!(
            preparer
                .queue_init
                .take()
                .unwrap()
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap()
                .is_err()
        );
        assert_eq!(queue.stats().unwrap().pending, 1);
    }
}
