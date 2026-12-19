//! The cue & energy editor (Library › Analyze › a song). One ☰ holds the
//! song's tools; the page shows the waveform, energy sections, hot cues,
//! sections and the tempo/key/limits a mix depends on.

use super::*;
use crate::menu_sheet::{self, Header, Item};
use egui::{Color32, RichText};

const PAD_COLORS: [Color32; 8] = [
    Color32::from_rgb(0xef, 0x44, 0x44),
    Color32::from_rgb(0xf5, 0x9e, 0x0b),
    Color32::from_rgb(0xfa, 0xcc, 0x15),
    Color32::from_rgb(0x3d, 0xdc, 0x84),
    Color32::from_rgb(0x22, 0xd3, 0xee),
    Color32::from_rgb(0x3b, 0x82, 0xf6),
    Color32::from_rgb(0xa7, 0x8b, 0xfa),
    Color32::from_rgb(0xf4, 0x72, 0xb6),
];

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Analysis cues the user hasn't set while their own cues are in charge.
pub(super) fn new_analysis_cues(p: &Preparation) -> Vec<Cue> {
    if !p.manual_override {
        return Vec::new();
    }
    // A cue at (almost) the same spot as one of theirs isn't new, whatever
    // pad number the analysis gave it.
    let near = |s: f64| p.manual_cues.iter().any(|c| (c.seconds - s).abs() < 0.5);
    p.cues
        .iter()
        .filter(|c| !near(c.seconds))
        .cloned()
        .collect()
}

/// Copies analysis cues onto the pads the user left empty, in time order.
pub(super) fn add_to_empty_pads(p: &mut Preparation, cues: &[Cue]) -> usize {
    let mut cues = cues.to_vec();
    cues.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    let mut added = 0;
    for cue in cues {
        let used: Vec<u16> = p.manual_cues.iter().filter_map(|c| c.number).collect();
        let Some(number) = (1..=8u16).find(|n| !used.contains(n)) else {
            break;
        };
        p.manual_cues.push(Cue {
            id: format!("manual-hot-cue-{number}"),
            kind: "hot_cue".into(),
            number: Some(number),
            ..cue
        });
        added += 1;
    }
    p.manual_override = true;
    added
}

impl Preparer {
    pub fn prepare_panel(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        track: Option<&Track>,
        mut library: Option<&mut Library>,
    ) {
        let Some(track) = track else {
            ui.heading("Cue and energy editor");
            ui.weak("Pick a song to edit its cues, sections and energy.");
            return;
        };
        if !self.busy()
            && !self.title.is_empty()
            && !self.selected_track(root, track)
            && self.dirty()
        {
            ui.heading(format!("Unsaved changes: {}", self.title));
            ui.weak("Save or discard them before editing another song. Pick the original song to keep editing.");
            ui.horizontal(|ui| {
                if ui.button("Save changes").clicked() {
                    let same = self.selection_root == root;
                    self.save_inline(if same { library } else { None });
                }
                if ui.button("Discard changes").clicked() {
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
                "Finish the current analysis before changing songs."
            } else if self.status.is_empty() {
                "Could not open this song. Check that its music source is connected."
            } else {
                &self.status
            });
            return;
        }
        let profile = amp_core::energy_profile::read(&self.draft);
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

        if self.editor_header(ui, track, duration) {
            self.save_inline(library.as_deref_mut());
        }
        self.song_menu(ui, root, library.as_deref());
        self.new_cues_banner(ui);
        crate::structure_analysis::show_grid_proposals(ui, &self.draft);
        if self.structure_stop.is_some() {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                if let Some(control) = &self.structure_stop
                    && ui.button("Cancel optional analysis").clicked()
                {
                    control.cancel();
                }
            });
            return;
        }
        crate::structure_analysis::show_section_proposals(ui, &mut self.draft, &mut self.status);
        if profile.as_ref().is_some_and(|p| p.version == 1) {
            ui.weak("Older loudness sections. Re-analyze for the new energy curve.");
        }
        if self.draft.bpm.is_some() && self.draft.beat_offset.is_none() {
            ui.weak("Tempo is estimated. Line up the beat grid before beat-matched mixes.");
        }

        self.wave.overview = self.zoom.is_none();
        self.wave.height = Some(110.);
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
        match profile {
            Some(p) => self.energy_sections(ui, p, duration),
            None => {
                ui.weak("Re-analyze this song to build its energy curve and sections. Your cues stay as they are.");
            }
        }
        ui.add_space(8.);
        ui.columns(3, |cols| {
            self.hot_cue_list(&mut cols[0]);
            self.section_list(&mut cols[1]);
            self.tempo_key_limits(&mut cols[2], duration);
        });
        ui.add_space(6.);
        egui::CollapsingHeader::new("Song details: type, categories, notes")
            .id_salt("cue-editor-details")
            .show(ui, |ui| self.song_details(ui));
        egui::CollapsingHeader::new("Optional analysis models")
            .id_salt("cue-editor-models")
            .show(ui, |ui| {
                let enabled = !self.busy() && !self.dirty();
                self.structure_models.show(ui, enabled);
            });
        if !self.status.is_empty() {
            ui.weak(&self.status);
        }
    }

    /// Title, artist line, save state and the ☰. Returns true when Save is pressed.
    fn editor_header(&mut self, ui: &mut egui::Ui, track: &Track, duration: f64) -> bool {
        let mut save = false;
        ui.horizontal(|ui| {
            let right = 230.;
            ui.allocate_ui_with_layout(
                egui::vec2((ui.available_width() - right).max(160.), 48.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.add(egui::Label::new(RichText::new(&self.title).heading()).truncate());
                    let artist = crate::track_columns::cell(track, "artist");
                    ui.weak(format!(
                        "{}{} · {} BPM · {}",
                        if artist.is_empty() {
                            String::new()
                        } else {
                            format!("{artist} · ")
                        },
                        clock(duration),
                        self.draft.bpm.map_or("—".into(), |b| format!("{b:.1}")),
                        self.draft
                            .harmonic_key
                            .as_deref()
                            .or(self.draft.key.as_deref())
                            .unwrap_or("no key"),
                    ));
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                menu_sheet::button(ui, egui::Id::unique("cue-editor-menu"), "Song options", 36.);
                if self.dirty() {
                    let button = ui.add_enabled(
                        !self.busy(),
                        egui::Button::new(RichText::new("Save").strong().color(Color32::BLACK))
                            .fill(crate::GOLD)
                            .min_size(egui::vec2(72., 32.)),
                    );
                    #[cfg(test)]
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::unique("cue-editor-save"), button.rect)
                    });
                    save = button.clicked();
                    ui.colored_label(crate::GOLD, "Unsaved changes");
                } else {
                    ui.colored_label(crate::skin::GREEN, "Saved");
                }
            });
        });
        save
    }

    fn song_menu(&mut self, ui: &mut egui::Ui, root: &std::path::Path, library: Option<&Library>) {
        let id = egui::Id::unique("cue-editor-menu");
        if !menu_sheet::is_open(ui.ctx(), id) {
            return;
        }
        let busy = self.busy();
        let models = !busy && !self.dirty() && !self.structure_models.busy();
        let has_bpm = self.draft.bpm.is_some();
        let suggested = amp_core::review::proposal(&self.draft)
            .is_some_and(|p| amp_core::energy_profile::read(&p).is_some());
        let items = [
            Item::new("Play from the start")
                .enabled(!self.preview_blocked, "Stop the deck preview first"),
            Item::new("Play from the cursor")
                .hint(clock(self.position))
                .enabled(!self.preview_blocked, "Stop the deck preview first"),
            Item::new("Re-analyze")
                .divider()
                .enabled(!busy, "Analysis is running"),
            Item::new("Review beat grid").enabled(!busy, "Analysis is running"),
            Item::new("Suggest beat grid")
                .hint("Optional model")
                .enabled(models, "Save first, and install the optional models"),
            Item::new("Suggest song sections")
                .hint("Optional model")
                .enabled(models, "Save first, and install the optional models"),
            Item::new("Mark bar 1 at the cursor").divider(),
            Item::new("Mark phrase start at the cursor"),
            Item::new("Line up the beat at the cursor").enabled(has_bpm, "Needs a BPM"),
            Item::new(if self.zoom.is_some() {
                "Show the full song"
            } else {
                "Zoom in at the cursor"
            }),
            Item::new("Use the suggested energy curve")
                .hint("Keeps your other changes")
                .enabled(suggested, "No suggestion waiting"),
            Item::new("More cue and stem edits…").divider(),
            Item::new("Undo all changes since opening").divider(),
            Item::new("Reset to the analysis cues").danger(),
        ];
        let header = Header {
            title: self.title.clone(),
            subtitle: format!(
                "{} BPM · {}",
                self.draft.bpm.map_or("—".into(), |b| format!("{b:.1}")),
                self.draft.harmonic_key.as_deref().unwrap_or("no key")
            ),
            swatch: crate::library_music::art_color(&self.selection_path),
        };
        let Some(pick) = menu_sheet::show(ui.ctx(), id, &header, &items) else {
            return;
        };
        match pick {
            0 => self.preview = Some((self.path.clone(), 0.)),
            1 => self.preview = Some((self.path.clone(), self.position)),
            2 => {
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
            3 => {
                let batch = library
                    .map(|l| l.tracks.iter().map(|t| t.path.clone()).collect())
                    .unwrap_or_default();
                let track = Track {
                    path: self.selection_path.clone(),
                    title: self.title.clone(),
                    preparation: self.draft.clone(),
                };
                self.grid.select(root, &track, batch);
            }
            4 => self.start_structure(ui.ctx(), false),
            5 => self.start_structure(ui.ctx(), true),
            6 | 7 => {
                if pick == 7 {
                    self.draft
                        .extensions
                        .insert("mix_phrase_anchor".into(), serde_json::json!(self.position));
                }
                self.draft
                    .extensions
                    .insert("mix_bar_anchor".into(), serde_json::json!(self.position));
                self.draft.beat_offset = self.draft.bpm.map(|b| self.position.rem_euclid(60. / b));
                self.draft.manual_override = true;
            }
            8 => {
                if let Some(bpm) = self.draft.bpm {
                    self.draft.beat_offset = Some(self.position.rem_euclid(60. / bpm));
                }
            }
            9 => self.zoom = if self.zoom.is_some() { None } else { Some(16.) },
            10 => match amp_core::review::decide(
                &self.draft,
                &[amp_core::energy_profile::FIELD.into()],
                true,
            ) {
                Ok(p) => self.draft = p,
                Err(e) => self.status = e,
            },
            11 => self.open = true,
            12 => {
                let track = Track {
                    path: self.selection_path.clone(),
                    title: self.title.clone(),
                    preparation: self.draft.clone(),
                };
                let root = self.selection_root.clone();
                self.edit(&root, &track);
                self.open = false;
                self.status = "Changes undone".into();
            }
            13 => {
                self.draft.manual_cues.clear();
                self.draft.manual_override = false;
                self.status = "Using the analysis cues. Save to keep this.".into();
            }
            _ => {}
        }
    }

    fn new_cues_banner(&mut self, ui: &mut egui::Ui) {
        let new = new_analysis_cues(&self.draft);
        if new.is_empty() {
            return;
        }
        let mine = self.draft.manual_cues.len();
        let id = egui::Id::unique("cue-editor-new-cues");
        egui::Frame::new()
            .fill(Color32::from_rgb(0x2a, 0x22, 0x0c))
            .stroke(egui::Stroke::new(1., Color32::from_rgb(0x8a, 0x6d, 0x12)))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "The new analysis found {} cue{} you didn't set. Your {mine} cue{} are kept until you choose.",
                            new.len(),
                            if new.len() == 1 { "" } else { "s" },
                            if mine == 1 { " is" } else { "s" },
                        ))
                        .color(Color32::from_rgb(0xfd, 0xe6, 0x8a)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        menu_sheet::button(ui, id, "Choose what to do with the new cues", 32.);
                    });
                });
            });
        let free = 8usize.saturating_sub(mine);
        let items = [
            Item::new("Keep only my cues"),
            Item::new("Add the new cues to empty pads")
                .hint(format!("{free} empty"))
                .enabled(free > 0, "All 8 pads are set"),
            Item::new("Use the analysis cues instead")
                .divider()
                .danger(),
        ];
        let header = Header {
            title: format!(
                "{} new cue{} from the analysis",
                new.len(),
                if new.len() == 1 { "" } else { "s" }
            ),
            subtitle: format!("Your {mine} cues are kept until you choose"),
            swatch: crate::GOLD,
        };
        match menu_sheet::show(ui.ctx(), id, &header, &items) {
            Some(0) => {
                let keep: Vec<String> = new.iter().map(|c| c.id.clone()).collect();
                self.draft.cues.retain(|c| !keep.contains(&c.id));
            }
            Some(1) => {
                let added = add_to_empty_pads(&mut self.draft, &new);
                self.status = format!(
                    "Added {added} cue{}. Save to keep them.",
                    if added == 1 { "" } else { "s" }
                );
            }
            Some(2) => {
                self.draft.manual_cues.clear();
                self.draft.manual_override = false;
            }
            _ => {}
        }
    }

    fn energy_sections(
        &mut self,
        ui: &mut egui::Ui,
        mut p: amp_core::energy_profile::Profile,
        duration: f64,
    ) {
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
            let color = Color32::from_rgb(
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
        ui.weak("ENERGY · click a section to pick it. Auto Mix uses these numbers to choose the next song and where to mix.");
        let mut changed = false;
        let dirty = self.dirty();
        let menu = egui::Id::unique("cue-editor-section-menu");
        let split = p
            .sections
            .iter()
            .position(|s| self.position > s.start + 0.25 && self.position < s.end - 0.25);
        let mut pick = None;
        if let Some(section) = p
            .sections
            .iter_mut()
            .find(|s| Some(&s.id) == self.section.as_ref())
        {
            ui.horizontal(|ui| {
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut section.name).desired_width(140.))
                    .changed();
                ui.weak(format!("{} – {}", clock(section.start), clock(section.end)));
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
                menu_sheet::button(ui, menu, "Section options", 30.);
            });
            let items = [
                Item::new("Preview this section")
                    .enabled(!self.preview_blocked, "Stop the deck preview first"),
                Item::new("Mix this section into the DJ").enabled(!dirty && !changed, "Save first"),
                Item::new("Split the section at the cursor")
                    .hint(clock(self.position))
                    .divider()
                    .enabled(split.is_some(), "Move the cursor inside a section"),
            ];
            let header = Header {
                title: section.name.clone(),
                subtitle: format!("Energy {:.0}", 1. + section.energy * 9.),
                swatch: crate::GOLD,
            };
            pick = menu_sheet::show(ui.ctx(), menu, &header, &items)
                .map(|i| (i, section.id.clone(), section.start));
        }
        match pick {
            Some((0, _, start)) => self.preview = Some((self.path.clone(), start)),
            Some((1, id, _)) => {
                self.mix_section =
                    Some((self.selection_path.clone(), format!("energy-section:{id}")))
            }
            Some((2, _, _)) => {
                if let Some(index) = split {
                    let mut next = p.sections[index].clone();
                    next.id = format!("section-{}", amp_core::coordination::token());
                    next.name = "New section".into();
                    next.start = self.position;
                    p.sections[index].end = self.position;
                    self.section = Some(next.id.clone());
                    p.sections.insert(index + 1, next);
                    changed = true;
                }
            }
            _ => {}
        }
        if changed {
            // Hints depend on this section and its neighbours. Explicit profile
            // edits invalidate those generated notes, never saved cues.
            for section in &mut p.sections {
                section.annotation = None;
            }
            self.draft.extensions.insert(
                amp_core::energy_profile::FIELD.into(),
                serde_json::to_value(p).unwrap(),
            );
        }
    }

    fn hot_cue_list(&mut self, ui: &mut egui::Ui) {
        ui.strong("Hot cues");
        for n in 1..=8u16 {
            let cue = crate::hot_cues::slot(&self.draft, n).cloned();
            let row = ui
                .horizontal(|ui| {
                    let (square, _) =
                        ui.allocate_exact_size(egui::vec2(22., 22.), egui::Sense::hover());
                    let fill = if cue.is_some() {
                        PAD_COLORS[n as usize - 1]
                    } else {
                        ui.visuals().faint_bg_color
                    };
                    ui.painter().rect_filled(square, 5., fill);
                    ui.painter().text(
                        square.center(),
                        egui::Align2::CENTER_CENTER,
                        n.to_string(),
                        egui::FontId::proportional(12.),
                        if cue.is_some() {
                            Color32::BLACK
                        } else {
                            ui.visuals().weak_text_color()
                        },
                    );
                    match &cue {
                        Some(cue) => {
                            ui.label(if cue.label.is_empty() {
                                format!("Cue {n}")
                            } else {
                                cue.label.clone()
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| ui.weak(clock(cue.seconds)),
                            );
                        }
                        None => {
                            ui.weak("Empty · set it from a deck pad");
                        }
                    }
                })
                .response;
            if let Some(cue) = &cue
                && ui
                    .interact(
                        row.rect,
                        egui::Id::unique(("cue-editor-cue", n)),
                        egui::Sense::click(),
                    )
                    .clicked()
            {
                self.position = cue.seconds;
            }
        }
    }

    fn section_list(&mut self, ui: &mut egui::Ui) {
        ui.strong("Sections");
        let Some(p) = amp_core::energy_profile::read(&self.draft) else {
            ui.weak("No sections yet");
            return;
        };
        for section in &p.sections {
            let selected = self.section.as_deref() == Some(&section.id);
            let text = format!(
                "{}   {}   Energy {:.0}",
                if section.name.is_empty() {
                    "Section"
                } else {
                    &section.name
                },
                clock(section.start),
                1. + section.energy * 9.
            );
            if ui.selectable_label(selected, text).clicked() {
                self.section = Some(section.id.clone());
                self.position = section.start;
            }
        }
    }

    fn tempo_key_limits(&mut self, ui: &mut egui::Ui, duration: f64) {
        ui.strong("Tempo, key and limits");
        ui.horizontal(|ui| {
            let mut bpm = self.draft.bpm.unwrap_or(0.);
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
            if let Some(values) = self
                .draft
                .extensions
                .get("tempo_alternatives")
                .and_then(|v| v.as_array())
                .cloned()
            {
                for value in values.iter().filter_map(|v| v.as_f64()) {
                    if ui
                        .small_button(format!("{value:.1}"))
                        .on_hover_text("Use this pulse")
                        .clicked()
                    {
                        self.draft.bpm = Some(value);
                    }
                }
            }
        });
        ui.label(format!(
            "Key  {}",
            self.draft
                .harmonic_key
                .as_deref()
                .or(self.draft.key.as_deref())
                .unwrap_or("—")
        ));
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
        ui.label(format!(
            "Cue in · out  {} · {}",
            clock(self.draft.cue_in),
            self.draft.cue_out.map_or("end".into(), clock)
        ));
        ui.weak("Mixes never start before the In cue or play past the Out cue.");
        let mut allowed = amp_core::energy_profile::mixing_allowed(&self.draft);
        if ui
            .checkbox(&mut allowed, "Auto Mix may start in any section")
            .changed()
        {
            self.draft
                .extensions
                .insert("energy_section_mixing".into(), serde_json::json!(allowed));
        }
    }

    fn song_details(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Type:");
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
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Categories:");
            for &category in amp_core::music_annotations::Category::ALL {
                let mut marked = amp_core::music_annotations::marked(&self.draft, category);
                if ui.checkbox(&mut marked, category.label()).changed() {
                    amp_core::music_annotations::set(&mut self.draft, category, marked);
                }
            }
        });
        ui.weak("Unmarked means unknown. AI tracks and clips skip web matching; local analysis still works.");
        let mut notes = self
            .draft
            .extensions
            .get("track_notes")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        if ui
            .add(egui::TextEdit::singleline(&mut notes).hint_text("Notes about this song…"))
            .changed()
        {
            self.draft
                .extensions
                .insert("track_notes".into(), serde_json::json!(notes));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(id: &str, n: Option<u16>, seconds: f64) -> Cue {
        Cue {
            id: id.into(),
            label: id.into(),
            seconds,
            kind: "hot_cue".into(),
            number: n,
            ..Default::default()
        }
    }

    #[test]
    fn new_analysis_cues_fill_only_empty_pads() {
        let mut p = Preparation {
            manual_override: true,
            manual_cues: (1..=6)
                .map(|n| cue(&format!("mine-{n}"), Some(n), n as f64 * 10.))
                .collect(),
            cues: vec![
                cue("same-spot", Some(1), 10.2),
                cue("late", Some(2), 200.),
                cue("early", None, 5.),
            ],
            ..Default::default()
        };
        let new = new_analysis_cues(&p);
        assert_eq!(
            new.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            ["late", "early"]
        );
        assert_eq!(add_to_empty_pads(&mut p, &new), 2);
        let pads: Vec<_> = p
            .manual_cues
            .iter()
            .map(|c| (c.number, c.seconds))
            .collect();
        assert_eq!(
            pads[6..],
            [(Some(7), 5.), (Some(8), 200.)],
            "time order onto pads 7 and 8"
        );
        assert!(new_analysis_cues(&p).is_empty());
        assert!(
            new_analysis_cues(&Preparation::default()).is_empty(),
            "no own cues, no banner"
        );
    }

    #[test]
    fn editor_shows_three_panels_and_its_menu_resets_cues() {
        let ctx = egui::Context::default();
        let root = PathBuf::from("disposable-ui-fixture");
        let path = PathBuf::from("song.mp3");
        let mut draft: Preparation = serde_json::from_str(include_str!(
            "../../../../crates/amp-core/tests/fixtures/mix-sections-v1.json"
        ))
        .unwrap();
        draft.manual_override = true;
        draft.manual_cues = vec![cue("mine", Some(1), 12.)];
        let track = Track {
            path: path.clone(),
            title: "Fixture song".into(),
            preparation: draft.clone(),
        };
        let mut editor = Preparer {
            root: root.clone(),
            path: path.clone(),
            selection_root: root.clone(),
            selection_path: path,
            title: track.title.clone(),
            draft,
            ..Default::default()
        };
        let frame = |editor: &mut Preparer, events: Vec<egui::Event>| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280., 900.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::ScrollArea::vertical()
                        .show(ui, |ui| editor.prepare_panel(ui, &root, Some(&track), None));
                },
            );
            out.textures_delta.clear();
            let mut text = Vec::new();
            fn collect(shape: &egui::Shape, text: &mut Vec<String>) {
                match shape {
                    egui::Shape::Text(t) => text.push(t.galley.text().into()),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, text)),
                    _ => {}
                }
            }
            out.shapes.iter().for_each(|s| collect(&s.shape, &mut text));
            text
        };
        let text = frame(&mut editor, vec![]);
        for label in [
            "Hot cues",
            "Sections",
            "Tempo, key and limits",
            "Fixture song",
        ] {
            assert!(text.iter().any(|t| t == label), "missing {label}: {text:?}");
        }
        assert!(
            !text.iter().any(|t| t == "Save preparation"),
            "old button row is gone"
        );
        menu_sheet::open(&ctx, egui::Id::unique("cue-editor-menu"));
        for _ in 0..8 {
            frame(&mut editor, vec![]);
        }
        let reset = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("menu-sheet-item", 13usize))))
            .expect("menu drawn");
        let click = |pressed| egui::Event::PointerButton {
            pos: reset.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(
            &mut editor,
            vec![
                egui::Event::PointerMoved(reset.center()),
                click(true),
                click(false),
            ],
        );
        assert!(editor.draft.manual_cues.is_empty());
        assert!(!editor.draft.manual_override);
        assert!(
            frame(&mut editor, vec![])
                .iter()
                .any(|t| t == "Unsaved changes")
        );
    }
}
