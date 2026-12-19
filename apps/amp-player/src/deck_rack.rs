//! Stable six-deck identities: interleaved by side, never selected by track index.
#[path = "deck_rack/cards.rs"]
mod cards;
mod center_mixer;
mod deck_card;
use super::*;
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Rack {
    pub live: [usize; 2],
    #[serde(skip)]
    pub(super) harmonic_cache: [std::cell::RefCell<amp_core::key_timeline::Cache>; 6],
    #[serde(skip)]
    pub(super) timing_cache: [std::cell::RefCell<amp_core::beat_timeline::Cache>; 6],
    #[serde(skip)]
    pub held_loops: [Option<(egui::ViewportId, bool)>; 6],
    pub expanded: bool,
    pub six: bool,
    #[serde(default)]
    pub overlay_waveforms: bool,
    #[serde(skip, default = "spectrum_palette")]
    pub spectrum_palette: SpectrumPalette,
    #[serde(default = "strip_ratios")]
    pub strip_ratios: [f32; 2],
}
impl Default for Rack {
    fn default() -> Self {
        Self {
            live: [0, 1],
            harmonic_cache: Default::default(),
            timing_cache: Default::default(),
            held_loops: [None; 6],
            expanded: false,
            // Side deck columns are off by default; each main deck shows its
            // stack (A1 A2 A3 / B1 B2 B3) as one row instead.
            six: false,
            strip_ratios: strip_ratios(),
            spectrum_palette: spectrum_palette(),
            overlay_waveforms: !cfg!(test)
                && waveform_preference()
                    .is_some_and(|p| std::fs::read_to_string(p).is_ok_and(|v| v == "overlay")),
        }
    }
}
fn strip_ratios() -> [f32; 2] {
    if !cfg!(test)
        && let Some(path) = strip_preference()
        && let Ok(bytes) = std::fs::read(path)
        && let Ok(values) = serde_json::from_slice::<[f32; 2]>(&bytes)
        && values
            .iter()
            .all(|v| v.is_finite() && (0.02..=0.45).contains(v))
    {
        return values;
    }
    [0.14; 2]
}
fn strip_preference() -> Option<PathBuf> {
    Some(
        theme::settings_path()?
            .parent()?
            .join("dj-deck-widths.json"),
    )
}
pub(super) fn waveform_preference() -> Option<PathBuf> {
    Some(
        theme::settings_path()?
            .parent()?
            .join("dj-waveform-view.txt"),
    )
}
pub const NAMES: [&str; 6] = ["A1", "B1", "A2", "B2", "A3", "B3"];
impl Player {
    /// UI/control path only; cached validation and binary source-time lookup.
    pub(super) fn deck_harmonic_key(&self, deck: usize) -> Result<Option<String>, String> {
        let Some(track) = self.loaded_track(deck) else {
            self.rack.harmonic_cache[deck].replace(Default::default());
            return Ok(None);
        };
        let position = self
            .audio
            .as_ref()
            .map_or(track.preparation.cue_in, |a| a.source_position(deck));
        let (code, _) = self.rack.harmonic_cache[deck]
            .borrow_mut()
            .at(&track.preparation, position)?;
        Ok((code > 0).then(|| {
            format!(
                "{}{}",
                if code > 12 { code - 12 } else { code },
                if code > 12 { "B" } else { "A" }
            )
        }))
    }
    pub(super) fn deck_rate(&self, d: usize) -> f64 {
        self.audio
            .as_ref()
            .map_or(1. + self.pitch[d] as f64 / 100., |a| {
                a.controls.effective_rate(d) as f64
            })
    }
    pub(super) fn pair(&self) -> [usize; 2] {
        self.audio
            .as_ref()
            .map_or([0, 1], |a| a.controls.pair_indices())
    }
    pub(super) fn other_deck(&self, d: usize) -> usize {
        self.pair()[1 - d % 2]
    }
}
use std::sync::atomic::Ordering::Relaxed;
fn accent(deck: usize) -> egui::Color32 {
    if deck.is_multiple_of(2) { ORANGE } else { CYAN }
}
// Track identity follows its waveform; transport, jog rings and frames retain their accents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpectrumPalette {
    #[default]
    RedBlue,
    DeckAccents,
}
impl SpectrumPalette {
    fn token(self) -> &'static str {
        match self {
            Self::RedBlue => "red-blue",
            Self::DeckAccents => "yellow-neon",
        }
    }
    fn read(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path).ok().as_deref().map(str::trim) {
            Some("yellow-neon") => Self::DeckAccents,
            _ => Self::RedBlue,
        }
    }
    fn write(self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, self.token())
    }
}
fn spectrum_palette_path() -> Option<PathBuf> {
    Some(
        theme::settings_path()?
            .parent()?
            .join("dj-spectrum-colors.txt"),
    )
}
fn spectrum_palette() -> SpectrumPalette {
    if cfg!(test) {
        return SpectrumPalette::default();
    }
    spectrum_palette_path().map_or(SpectrumPalette::default(), |p| SpectrumPalette::read(&p))
}
pub(super) fn save_spectrum_palette(palette: SpectrumPalette) -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }
    palette
        .write(&spectrum_palette_path().ok_or("Cannot find DJ color preferences")?)
        .map_err(|e| e.to_string())
}
fn spectrum_color(deck: usize, palette: SpectrumPalette) -> egui::Color32 {
    if palette == SpectrumPalette::DeckAccents {
        return accent(deck);
    }
    if deck.is_multiple_of(2) {
        egui::Color32::from_rgb(255, 75, 80)
    } else {
        egui::Color32::from_rgb(76, 140, 255)
    }
}
fn next_tempo_range(range: f32) -> f32 {
    if range < 8.5 {
        16.
    } else if range < 16.5 {
        50.
    } else {
        8.
    }
}
fn transport_button(
    ui: &mut egui::Ui,
    deck: usize,
    playing: bool,
    size: egui::Vec2,
) -> egui::Response {
    let color = accent(deck);
    let response = ui.add(
        egui::Button::new("")
            .min_size(size)
            .corner_radius(if theme::current(ui.ctx()).material() {
                20
            } else {
                7
            })
            .fill(color)
            .stroke(egui::Stroke::new(1., color)),
    );
    icons::draw(
        ui,
        egui::Rect::from_center_size(response.rect.center(), egui::vec2(20., 20.)),
        if playing {
            icons::Icon::Pause
        } else {
            icons::Icon::Play
        },
        egui::Color32::BLACK,
    );
    #[cfg(test)]
    if size.y >= 38. {
        let transform = ui
            .ctx()
            .layer_transform_to_global(ui.layer_id())
            .unwrap_or_default();
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(("rack-main-play", deck)),
                transform * response.rect,
            )
        });
    }
    response.on_hover_text(if playing {
        "Pause this deck"
    } else {
        "Play this deck"
    })
}
impl Player {
    pub(super) fn deck_workspace_ui(&mut self, ui: &mut egui::Ui) {
        for d in 0..6 {
            self.waveforms[d].loop_region = self.audio.as_ref().and_then(|a| a.loop_region(d));
        }
        let compact = ui.available_width() < 1280. || ui.available_height() < 900.;
        // In short windows, identity and tempo remain on the deck cards; lane
        // badges replace duplicate waveform captions to preserve browser space.
        let native_height = (ui
            .ctx()
            .layer_transform_to_global(ui.layer_id())
            .unwrap_or_default()
            * ui.clip_rect())
        .height();
        // Reserve the phase strip and its spacing before choosing the short-window layout.
        let short_window = native_height < 800.;
        let compact_wave_captions = short_window;
        let wave_id = egui::Id::unique("dj-wave-height");
        let maximum_wave_height =
            (ui.available_height().min(ui.clip_rect().height()) / 3.).max(28.);
        let mut wave_height = if self.rack.six {
            if compact {
                24.
            } else if self.rack.expanded {
                72.
            } else {
                56.
            }
        } else {
            ui.ctx()
                .data_mut(|data| data.get_persisted::<f32>(wave_id))
                .unwrap_or(if compact { 40. } else { 56. })
                .clamp(28., maximum_wave_height)
        };
        if compact_wave_captions && !self.rack.six {
            wave_height = wave_height.min(28.);
        }
        if native_height < 560. {
            wave_height = wave_height.min(16.);
        }
        ui.spacing_mut().item_spacing.y = if compact { 3. } else { 5. };
        let scope = self
            .audio
            .as_ref()
            .map(|a| {
                (0..a.controls.scope[0].len())
                    .map(|i| {
                        (0..6)
                            .map(|d| f32::from_bits(a.controls.scope[d][i].load(Relaxed)))
                            .sum::<f32>()
                            .clamp(0., 1.)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        ui.ctx()
            .data_mut(|data| data.insert_temp(egui::Id::unique("six-deck-header-scope"), scope));
        let lanes = self.energy_lanes(ui.ctx());
        ui.ctx()
            .data_mut(|data| data.insert_temp(egui::Id::unique("dj-header-energy"), lanes));
        self.header(ui, "AMP DJ", true);
        let waveform_visibility = egui::Id::unique("dj-waveforms-visible");
        let mut show_waveforms = ui.ctx().data_mut(|data| {
            data.get_persisted::<bool>(waveform_visibility)
                .unwrap_or(native_height >= 560.)
        });
        ui.horizontal_wrapped(|ui| {
            self.performance_controls(ui);
            if ui.checkbox(&mut show_waveforms, "Waveforms")
                .on_hover_text("Show the two scrolling waveform lanes; hide them to give the deck controls more room")
                .changed()
            {
                ui.ctx().data_mut(|data| data.insert_persisted(waveform_visibility, show_waveforms));
            }
        });
        ui.separator();
        let mut requested_wave_height = wave_height;
        if show_waveforms {
            // Spend the existing waveform budget on captions rather than
            // stealing height from the mixer/faders in small scaled windows.
            let caption_height = self.waveform_section_countdowns(
                ui,
                wave_height * 2. - ui.spacing().item_spacing.y * 2. - 2.,
            );
            wave_height = (wave_height - caption_height * 0.5).max(1.);
            for side in 0..2 {
                let d = self.rack.live[side];
                if ui.available_width() < 950. && !compact_wave_captions {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(NAMES[d])
                                .size(17.)
                                .strong()
                                .color(spectrum_color(d, self.rack.spectrum_palette)),
                        );
                        let title_width = (ui.available_width() - 190.).max(80.);
                        ui.allocate_ui_with_layout(
                            egui::vec2(title_width, 20.),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(title_width);
                                crate::scrolling_text::show(
                                    ui,
                                    ("waveform-title", d),
                                    self.title(d),
                                    title_width,
                                    egui::FontId::proportional(15.),
                                    spectrum_color(d, self.rack.spectrum_palette),
                                );
                            },
                        );
                        if let Some(track) = self.loaded_track(d) {
                            ui.colored_label(
                                accent(d),
                                format!(
                                    "{}  {}",
                                    track.preparation.bpm.map_or("--".into(), |b| format!(
                                        "{:.1}",
                                        b * self.deck_rate(d)
                                    )),
                                    self.deck_harmonic_key(d)
                                        .ok()
                                        .flatten()
                                        .as_deref()
                                        .unwrap_or("--")
                                ),
                            );
                        }
                        if let Some(a) = &self.audio {
                            ui.label(format!("−{:.0}s", a.remaining(d).unwrap_or(0.)));
                        }
                    });
                }
                if self.rack.overlay_waveforms {
                    continue;
                }
                self.waveforms[d].overlay = false;
                self.waveforms[d].ignore_seek = false;
                self.waveforms[d].tint = Some(spectrum_color(d, self.rack.spectrum_palette));
                let t = self.loaded_snapshot[d]
                    .as_ref()
                    .or_else(|| self.loaded[d].and_then(|i| self.library.as_ref()?.tracks.get(i)));
                self.waveforms[d].hide_caption = true;
                self.waveforms[d].overview = false;
                self.waveforms[d].height = Some(wave_height);
                self.waveforms[d].show(
                    ui,
                    self.loaded_origin[d].as_deref().unwrap_or(&self.root),
                    t,
                    self.audio.as_ref().map_or(0., |a| a.source_position(d)),
                    self.wave_span,
                    d,
                );
                if ui.available_width() >= 950. || compact_wave_captions {
                    let label = egui::Rect::from_min_size(
                        egui::pos2(
                            ui.min_rect().left(),
                            ui.next_widget_position().y - wave_height - ui.spacing().item_spacing.y,
                        ),
                        egui::vec2(28., wave_height),
                    );
                    ui.painter().rect_filled(label, 4, ui.visuals().panel_fill);
                    ui.painter().text(
                        label.center(),
                        egui::Align2::CENTER_CENTER,
                        if side == 0 { "A" } else { "B" },
                        egui::FontId::proportional(16.),
                        accent(d),
                    );
                }
                if let Some(delta) = self.waveforms[d].scrub.take() {
                    self.seek_deck_relative(d, delta);
                }
                if let Some(delta) = self.waveforms[d].drag.take() {
                    self.scrub_waveform(ui.ctx(), d, delta, false);
                }
                if let Some(at) = self.waveforms[d].seek.take() {
                    self.seek_waveform(ui.ctx(), d, at);
                }
            }
            if self.rack.overlay_waveforms {
                let height = wave_height * 2.;
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), height),
                    egui::Sense::click_and_drag(),
                );
                let response = response.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text(
                "Click: seek live B; Shift-click: live A. Drag: scrub that deck. Alt-click: timed section jump.",
            );
                let drag_id = response.id.with("scrub-deck");
                if response.drag_started() {
                    let d = self.rack.live[usize::from(!ui.input(|i| i.modifiers.shift))];
                    ui.ctx().data_mut(|data| data.insert_temp(drag_id, d));
                }
                if let Some(delta) = crate::waveform::pointer_drag(ui, &response, self.wave_span) {
                    let d = ui
                        .ctx()
                        .data(|data| data.get_temp::<usize>(drag_id))
                        .unwrap_or(self.rack.live[1]);
                    self.scrub_waveform(ui.ctx(), d, delta, false);
                }
                if let Some(delta) = crate::waveform::wheel_seek(ui, &response) {
                    let d = self.rack.live[usize::from(!ui.input(|i| i.modifiers.shift))];
                    self.seek_deck_relative(d, delta);
                }
                if response.clicked()
                    && let Some(pointer) = response.interact_pointer_pos()
                {
                    let d = self.rack.live[if ui.input(|i| i.modifiers.shift) {
                        0
                    } else {
                        1
                    }];
                    let delta = ((pointer.x - rect.left()) / rect.width()) as f64 * self.wave_span
                        - self.wave_span * crate::waveform::PLAYHEAD_FRACTION;
                    let position = self.audio.as_ref().map_or(0., |a| a.source_position(d));
                    self.seek_waveform(ui.ctx(), d, position + delta);
                }
                for side in 0..2 {
                    let d = self.rack.live[side];
                    let mut lane = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(("overlay-waveform", d))
                            .max_rect(rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    let track = self.loaded_snapshot[d].as_ref().or_else(|| {
                        self.loaded[d].and_then(|i| self.library.as_ref()?.tracks.get(i))
                    });
                    self.waveforms[d].overlay = side == 1;
                    self.waveforms[d].ignore_seek = true;
                    let color = spectrum_color(d, self.rack.spectrum_palette);
                    self.waveforms[d].tint = Some(egui::Color32::from_rgba_unmultiplied(
                        color.r(),
                        color.g(),
                        color.b(),
                        if side == 0 { 200 } else { 170 },
                    ));
                    self.waveforms[d].overview = false;
                    self.waveforms[d].hide_caption = true;
                    self.waveforms[d].height = Some(height);
                    self.waveforms[d].show(
                        &mut lane,
                        self.loaded_origin[d].as_deref().unwrap_or(&self.root),
                        track,
                        self.audio.as_ref().map_or(0., |a| a.source_position(d)),
                        self.wave_span,
                        d,
                    );
                    if let Some(at) = self.waveforms[d].seek.take() {
                        self.mix_to_waveform_section(ui.ctx(), d, at);
                    }
                }
            }
        }
        self.manual_mix_phase_strip(ui);
        if show_waveforms && !self.rack.six {
            let previous = requested_wave_height;
            window_layout::splitter(
                ui,
                "dj-wave-divider",
                &mut requested_wave_height,
                28. ..=maximum_wave_height,
                false,
                0.5,
                8.,
            );
            if requested_wave_height != previous {
                ui.ctx()
                    .data_mut(|data| data.insert_persisted(wave_id, requested_wave_height));
            }
        }
        ui.add_space(6.);
        let rack_width = ui.available_width();
        let card_breakpoint = if self.rack.six { 1100. } else { 950. };
        let narrow_cards = (640. ..card_breakpoint).contains(&rack_width);
        let minimum_rack = if self.rack.six {
            if narrow_cards { 568. } else { 400. }
        } else if narrow_cards {
            if self.rack.six {
                if native_height < 760. { 314. } else { 380. }
            } else {
                310.
            }
        } else if compact {
            278.
        } else {
            300.
        };
        let library_id = egui::Id::unique("dj-library-height");
        // Allocate the current viewport, not a fixed desktop-sized rack. Keep
        // the saved divider preference intact when a smaller window constrains it.
        let workspace_height = ui.available_height().min(ui.clip_rect().height());
        let footer_height = if self.rack.six { 64. } else { 52. };
        let measured_mixer = self
            .rack
            .live
            .into_iter()
            .filter_map(|deck| {
                ui.ctx().data(|data| {
                    data.get_temp::<f32>(egui::Id::unique(("compact-mixer-required-height", deck)))
                })
            })
            .fold(0f32, f32::max);
        let mixer_minimum = measured_mixer.max(ui.spacing().interact_size.y * 3. + 112.);
        let max_library = (workspace_height - footer_height - mixer_minimum).max(0.);
        let minimum_library = max_library.min(48.);
        let mut library_height = ui
            .ctx()
            .data_mut(|d| d.get_persisted::<f32>(library_id))
            .unwrap_or(if workspace_height < 400. {
                workspace_height * 0.23
            } else if rack_width >= 1300. {
                // Beside the centre mixer the deck cards need the room.
                (workspace_height * 0.27).max(220.)
            } else {
                (workspace_height * 0.35).max(220.)
            })
            .clamp(minimum_library, max_library);
        let height = (workspace_height
            - if self.dj_library_hidden {
                footer_height
            } else {
                library_height + footer_height
            })
        .max(80.);
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique("dj-requested-rack-height"), height)
        });
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique("native-dj-card-layout"),
                rack_width >= 640.,
            )
        });
        let mixer = if compact { 126. } else { 146. };
        let half = (rack_width
            - mixer
            - if self.rack.six {
                20. + ui.spacing().item_spacing.x * 6.
            } else {
                ui.spacing().item_spacing.x * 2.
            })
            / 2.;
        let minimum = if compact { 112. } else { 140. };
        let min_jog = 280f32.min((half - minimum).max(240.));
        let maximum = (half - min_jog).max(minimum);
        let mut strips = self
            .rack
            .strip_ratios
            .map(|ratio| (rack_width * ratio).clamp(minimum, maximum));
        let saved_id = egui::Id::unique("dj-deck-widths-saved");
        let saved = ui
            .ctx()
            .data_mut(|d| *d.get_temp_mut_or_insert_with(saved_id, || self.rack.strip_ratios));
        let rendered = if self.rack.six { strips } else { [0.; 2] };
        let viewport_height = height;
        if rack_width >= 600. || self.rack.six {
            // Keep full-size jog controls in a local vertical viewport when a
            // short window cannot fit the rack and the selectable browser.
            let rack = egui::ScrollArea::vertical()
                .id_salt("two-jogs-six-quick-tracks")
                .max_height(height.min(viewport_height))
                .auto_shrink([false, true])
                .show(ui, |ui| self.card_rack(ui, height.max(minimum_rack)));
            #[cfg(test)]
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    egui::Id::unique("quick-rack-viewport"),
                    // With auto_shrink the nominal scroll clip can extend past
                    // shorter content; verify the actual visible content area.
                    (
                        rack.inner_rect.intersect(egui::Rect::from_min_size(
                            rack.inner_rect.min,
                            rack.content_size,
                        )),
                        ui.layer_id(),
                    ),
                );
            });
            #[cfg(not(test))]
            let _ = rack;
        } else {
            // Below the native DJ window minimum, retain a reachable overflow
            // path rather than clipping the right bank or shrinking its controls.
            egui::ScrollArea::horizontal()
                .id_salt("dj-rack-overflow")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        if self.rack.six {
                            self.deck_strips(ui, 0, rendered[0], height, compact);
                            window_layout::splitter(
                                ui,
                                "dj-deck-left-divider",
                                &mut strips[0],
                                minimum..=maximum,
                                true,
                                1.,
                                height,
                            );
                        }
                        ui.push_id(("live-jog", self.rack.live[0]), |ui| {
                            self.jog_section(ui, self.rack.live[0], half - rendered[0], height)
                        });
                        self.rack_mixer(ui, mixer, height);
                        ui.push_id(("live-jog", self.rack.live[1]), |ui| {
                            self.jog_section(ui, self.rack.live[1], half - rendered[1], height)
                        });
                        if self.rack.six {
                            window_layout::splitter(
                                ui,
                                "dj-deck-right-divider",
                                &mut strips[1],
                                minimum..=maximum,
                                true,
                                -1.,
                                height,
                            );
                            self.deck_strips(ui, 1, rendered[1], height, compact);
                        }
                    })
                });
        }
        self.card_tool_windows(ui.ctx());
        // Only deliberate drags change the stored ratios; ordinary window resizing must not clamp them permanently.
        if rack_width < 640. {
            for (side, width) in strips.into_iter().enumerate() {
                let old = (rack_width * self.rack.strip_ratios[side]).clamp(minimum, maximum);
                if (old - width).abs() > 0.01 {
                    self.rack.strip_ratios[side] = width / rack_width;
                }
            }
        }
        if saved != self.rack.strip_ratios
            && ui.input(|i| i.pointer.any_released())
            && let Some(path) = strip_preference()
        {
            let result = if cfg!(test) {
                Ok(())
            } else {
                amp_core::coordination::atomic_write(&path, &self.rack.strip_ratios)
            };
            match result {
                Ok(()) => {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(saved_id, self.rack.strip_ratios);
                    });
                }
                Err(error) => self.status = format!("Could not remember deck widths: {error}"),
            }
        }
        ui.horizontal(|ui| {
            if ui
                .button(if self.dj_library_hidden {
                    "Show Library"
                } else {
                    "Hide Library"
                })
                .clicked()
            {
                self.dj_library_hidden = !self.dj_library_hidden;
            }
            ui.spacing_mut().slider_width = 100.;
            ui.add(egui::Slider::new(&mut self.volume, 0..=100).text("Master"));
            let pair = self.pair();
            ui.add(
                egui::Label::new(format!(
                    "{} · LIVE {} / {} · Crossfade {} / {}",
                    if self.rack.six {
                        "3+3 decks"
                    } else {
                        "2 decks"
                    },
                    NAMES[self.rack.live[0]],
                    NAMES[self.rack.live[1]],
                    NAMES[pair[0]],
                    NAMES[pair[1]]
                ))
                .truncate(),
            );
            ui.add(egui::Label::new(&self.status).truncate());
        });
        #[cfg(test)]
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::unique("six-deck-content-bounds"), ui.min_rect())
        });
        if !self.dj_library_hidden {
            let rendered_library_height = library_height;
            window_layout::splitter(
                ui,
                "dj-library-divider",
                &mut library_height,
                minimum_library..=max_library,
                false,
                -1.,
                12.,
            );
            // Window resizing may clamp the displayed browser; only an actual
            // splitter drag replaces the user's remembered browser height.
            if library_height != rendered_library_height {
                ui.ctx()
                    .data_mut(|d| d.insert_persisted(library_id, library_height));
            }
            #[cfg(test)]
            {
                let transform = ui
                    .ctx()
                    .layer_transform_to_global(ui.layer_id())
                    .unwrap_or_default();
                let top = transform * ui.next_widget_position();
                ui.ctx()
                    .data_mut(|data| data.insert_temp(egui::Id::unique("rack-library-top"), top.y));
            }
            if self.rack.six {
                ui.push_id("six-deck-compact-browser", |ui| {
                    ui.spacing_mut().button_padding.y = 2.;
                    ui.spacing_mut().interact_size.y = 24.;
                    ui.spacing_mut().item_spacing.y = 3.;
                    self.dj_library_ui(ui);
                });
            } else {
                self.dj_library_ui(ui);
            }
            #[cfg(test)]
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    egui::Id::unique("dj-browser-screen").with("screen"),
                    (ui.min_rect(), ui.layer_id()),
                );
            });
        }
    }
    /// Live decks' energy curves for the title-bar overview. The profile is
    /// parsed once per loaded track and cached; only the playhead moves.
    fn energy_lanes(&self, ctx: &egui::Context) -> Vec<skin::EnergyLane> {
        type Cached = (
            std::path::PathBuf,
            f32,
            Vec<f32>,
            Vec<(f32, f32, egui::Color32)>,
        );
        let mut lanes = Vec::new();
        for (side, d) in self.rack.live.into_iter().enumerate() {
            let Some(track) = self.loaded_track(d) else {
                continue;
            };
            let key = egui::Id::unique(("dj-energy-lane", d));
            let cached = ctx
                .data(|data| data.get_temp::<Cached>(key))
                .filter(|c| c.0 == track.path);
            let (_, duration, curve, sections) = cached.unwrap_or_else(|| {
                let profile = amp_core::energy_profile::read(&track.preparation);
                let duration = profile
                    .as_ref()
                    .map(|p| p.duration)
                    .or_else(|| track.preparation.analysis.as_ref().map(|a| a.duration))
                    .unwrap_or(0.) as f32;
                let (curve, sections) = profile.map_or((Vec::new(), Vec::new()), |p| {
                    let max = p.curve.iter().copied().fold(0f64, f64::max).max(1e-9);
                    let points = 240.min(p.curve.len());
                    let curve = (0..points)
                        .map(|i| {
                            let a = i * p.curve.len() / points;
                            let b = ((i + 1) * p.curve.len() / points).max(a + 1);
                            let slice = &p.curve[a..b.min(p.curve.len())];
                            (slice.iter().sum::<f64>() / slice.len().max(1) as f64 / max) as f32
                        })
                        .collect();
                    let total = p.duration.max(1e-6);
                    let sections = p
                        .sections
                        .iter()
                        .map(|s| {
                            (
                                (s.start / total) as f32,
                                (s.end / total) as f32,
                                skin::section_color(&s.name),
                            )
                        })
                        .collect();
                    (curve, sections)
                });
                let entry: Cached = (track.path.clone(), duration, curve, sections);
                ctx.data_mut(|data| data.insert_temp(key, entry.clone()));
                entry
            });
            let position = self.audio.as_ref().map_or(0., |a| a.source_position(d)) as f32;
            let remaining = self
                .audio
                .as_ref()
                .and_then(|a| a.remaining(d))
                .map_or_else(
                    || "--:--".to_owned(),
                    |r| format!("-{}:{:02}", (r as u64) / 60, (r as u64) % 60),
                );
            lanes.push(skin::EnergyLane {
                label: if side == 0 { "A" } else { "B" },
                color: spectrum_color(d, self.rack.spectrum_palette),
                curve,
                sections,
                position: if duration > 0. {
                    position / duration
                } else {
                    0.
                },
                remaining,
            });
        }
        lanes
    }
    pub(super) fn clock_settings(&mut self, ui: &mut egui::Ui) {
        let mut bpm = self.audio.as_ref().map_or(120., |a| {
            f32::from_bits(a.controls.master_bpm.load(Relaxed))
        });
        let mut q = self
            .audio
            .as_ref()
            .map_or(4, |a| a.controls.quantization.load(Relaxed));
        ui.label("BPM");
        let mut changed = ui
            .add(egui::DragValue::new(&mut bpm).range(40. ..=240.).speed(0.1))
            .changed();
        ui.label("Quantize controls to");
        ui.horizontal_wrapped(|ui| {
            for (beats, label) in [
                (0, "Off"),
                (1, "Beat"),
                (4, "1 bar"),
                (8, "2 bars"),
                (16, "4 bars"),
                (32, "8 bars"),
            ] {
                changed |= ui.selectable_value(&mut q, beats, label).changed();
            }
        });
        if changed
            && let Err(error) = self
                .ensure_audio()
                .and_then(|_| self.audio.as_ref().unwrap().set_clock(bpm, q))
        {
            self.status = error;
        }
        if ui.button("Sync All").clicked()
            && let Some(audio) = &self.audio
        {
            for deck in 0..6 {
                if audio.loaded(deck)
                    && let Err(error) = audio.sync(deck, true)
                {
                    self.status = error;
                }
            }
        }
    }
    fn deck_strips(
        &mut self,
        ui: &mut egui::Ui,
        side: usize,
        width: f32,
        height: f32,
        compact: bool,
    ) {
        ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            for d in (side..6).step_by(2) {
                ui.push_id(("strip", d), |ui| {
                    let selected = self.rack.live[side] == d;
                    let frame = skin::rack_panel(ui, selected.then_some(accent(d)), |ui| {
                        ui.set_width(width - 18.);
                        ui.set_min_height((height - 24.) / 3. - 18.);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(NAMES[d]).strong().color(spectrum_color(d, self.rack.spectrum_palette)));
                            if ui.add(egui::Button::new(egui::RichText::new("LIVE").size(11.).color(if selected {egui::Color32::BLACK} else {accent(d)}))
                                .fill(if selected {accent(d)} else {ui.visuals().widgets.inactive.bg_fill}))
                                .on_hover_text("Make this deck live on its crossfader side without pausing other decks.").clicked() { self.make_deck_live(d); }
                        if transport_button(ui, d, self.playing[d], egui::vec2(24.,24.)).on_hover_text(if self.playing[d] {"Pause deck"} else {"Play deck"}).clicked() { self.toggle_deck(d); }
                        });
                        ui.add(egui::Label::new(egui::RichText::new(self.title(d)).color(spectrum_color(d, self.rack.spectrum_palette))).truncate());
                        let track=self.loaded_snapshot[d].as_ref().or_else(||self.loaded[d].and_then(|i|self.library.as_ref()?.tracks.get(i)));
                        if let Some(at) = self.waveforms[d].thumbnail(ui,self.loaded_origin[d].as_deref().unwrap_or(&self.root),track,self.audio.as_ref().map_or(0.,|a|a.source_position(d)),spectrum_color(d, self.rack.spectrum_palette), ((height - 16.) / 3. - if compact { 68. } else { 130. }).max(26.)) {
                            ui.ctx().data_mut(|data| data.insert_temp(egui::Id::unique(("section-target", d)), at));
                            self.select_deck_section(d,at);
                        }
                        if let Some(delta) = self.waveforms[d].scrub.take() { self.seek_deck_relative(d,delta); }
                        if !compact {
                        ui.horizontal(|ui| {
                            if ui.small_button("LOOP").on_hover_text("Toggle a four-beat loop on this deck").clicked() { self.rack_loop(d); }
                            ui.menu_button("More", |ui| self.strip_options(ui,d));
                        });
                        ui.spacing_mut().slider_width = width - 28.;
                        if ui.add(egui::Slider::new(&mut self.channel_gain[d],0. ..=1.).show_value(false)).on_hover_text("This deck's volume").changed()
                            && let Some(a)=&self.audio { a.set_gain(d,self.channel_gain[d]); }
                        }
                    });
                    #[cfg(test)] ui.ctx().data_mut(|data|data.insert_temp(egui::Id::unique(("rack-strip-drop",d)),(frame.response.interact_rect,frame.response.layer_id)));
                    if let Some(path)=dragdrop::target(&frame.response,accent(d)) && let Err(e)=self.safe_load_path(d,path,None) {self.status=e;}
                });
            }
        });
    }
    fn strip_options(&mut self, ui: &mut egui::Ui, d: usize) {
        ui.label(format!("{} controls", NAMES[d]));
        if ui
            .add(egui::Slider::new(&mut self.channel_gain[d], 0. ..=1.).text("Volume"))
            .changed()
            && let Some(audio) = &self.audio
        {
            audio.set_gain(d, self.channel_gain[d]);
        }
        if ui.button("Toggle four-beat loop").clicked() {
            self.rack_loop(d);
        }
        if ui.button("Sync to master").clicked() {
            self.sync_deck(d);
        }
        if ui.button("Fade out this deck").clicked()
            && let Some(audio) = &self.audio
        {
            let _ = audio.fade_deck(d, 0., self.fade_seconds, true);
        }
        if ui.button("Load selected Library song").clicked() {
            if let Some(i) = self.selected {
                self.load_deck(d, i, false);
            }
            ui.close();
        }
        if ui.button("Stop this deck").clicked() {
            self.stop(d);
            ui.close();
        }
        ui.label("Stem preset");
        for (name, gains) in [
            ("Full", [1., 1., 1.]),
            ("Vocals", [1., 0., 0.]),
            ("Beats", [0., 0., 1.]),
            ("Instrumental", [0., 1., 0.]),
        ] {
            if ui.button(name).clicked()
                && let Some(a) = &self.audio
            {
                if a.controls.stem_controls_available(d) {
                    if a.controls.pair_indices().contains(&d) {
                        self.run.cancel_effects(a);
                    }
                    for (i, gain) in gains.into_iter().enumerate() {
                        a.controls.stem_level[d][i].store(f32::to_bits(gain), Relaxed);
                        a.controls.stem_knobs[d][i].store(f32::to_bits(gain - 1.), Relaxed);
                    }
                } else {
                    self.status =
                        "Load a song with the stem module installed before recalling a preset"
                            .into();
                }
            }
        }
    }
    fn rack_stem_knobs(&mut self, ui: &mut egui::Ui, d: usize) {
        if let Some(knobs) = self.stem_panel.live_knobs(ui, d, self.audio.as_ref())
            && let Some(audio) = &self.audio
        {
            if audio.controls.pair_indices().contains(&d) {
                self.run.cancel_effects(audio);
            }
            for (i, gain) in amp_core::stem_mix::gains(knobs).into_iter().enumerate() {
                audio.controls.stem_knobs[d][i].store(knobs[i].to_bits(), Relaxed);
                audio.controls.stem_level[d][i].store(gain.to_bits(), Relaxed);
            }
        }
    }
    pub(super) fn held_loop_button(
        &mut self,
        ui: &mut egui::Ui,
        d: usize,
        response: egui::Response,
    ) {
        if response.is_pointer_button_down_on() && self.rack.held_loops[d].is_none() {
            if let Some(audio) = &self.audio {
                let recording = !audio.controls.looping[d].load(Relaxed);
                let result = if recording {
                    audio.held_loop_start(d)
                } else {
                    audio.loop_stop(d);
                    Ok(())
                };
                match result {
                    Ok(()) => {
                        self.rack.held_loops[d] = Some((ui.ctx().viewport_id(), recording));
                        self.status = if recording { "Hold Loop through the section · release to blend back and repeat (up to 30 seconds)" } else { "Loop released · playback continues" }.into();
                    }
                    Err(error) => self.status = error,
                }
            }
        } else if response.clicked() && !ui.input(|i| i.pointer.any_released()) {
            self.rack_loop(d);
        }
        response.on_hover_text(
            "Hold to mark a section; release to blend back and repeat. Tap to release the loop.",
        );
    }
    pub(super) fn release_held_loops(&mut self, ctx: &egui::Context) {
        for deck in 0..6 {
            let Some((viewport, recording)) = self.rack.held_loops[deck] else {
                continue;
            };
            if viewport != ctx.viewport_id() {
                continue;
            }
            let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
            if focused && ctx.input(|i| i.pointer.primary_down()) {
                continue;
            }
            self.rack.held_loops[deck] = None;
            if recording && let Some(audio) = &self.audio {
                if focused {
                    if let Err(error) = audio.held_loop_finish(deck) {
                        self.status = error;
                    }
                } else {
                    audio.held_loop_abort(deck);
                }
            }
        }
    }
    pub(super) fn rack_loop(&mut self, d: usize) {
        let seconds = self
            .loaded_track(d)
            .and_then(|t| t.preparation.bpm)
            .map_or(2., |bpm| 240. / bpm) as f32;
        if let Some(a) = &self.audio
            && let Err(e) = a.loop_toggle(d, seconds)
        {
            self.status = e;
        }
    }
    pub(super) fn rack_platter(&mut self, ui: &mut egui::Ui, d: usize, size: f32) {
        let wheel = skin::vinyl_platter(
            ui,
            size,
            accent(d),
            self.playing[d],
            self.audio.as_ref().map_or(0., |a| a.source_position(d)) as f32,
        );
        #[cfg(test)]
        ui.ctx()
            .data_mut(|data| data.insert_temp(egui::Id::unique(("rack-wheel", d)), wheel.rect));
        self.jog_wheel(ui, d, &wheel);
        let wheel = wheel.on_hover_text(
            "Hold to pause · turn to scratch or rewind\nOuter ring nudges speed · scroll to seek",
        );
        let position = self.audio.as_ref().map_or(0., |a| a.source_position(d));
        if let Some((name, text)) = self.section_countdown_readout(d, position) {
            let text = text.split(" · ").last().unwrap_or(&text);
            let badge = egui::Rect::from_center_size(
                wheel.rect.center() + egui::vec2(0., size * 0.31),
                egui::vec2(size * 0.72, size * 0.12),
            );
            let painter = ui.painter_at(wheel.rect);
            painter.rect_filled(badge, size * 0.03, egui::Color32::BLACK);
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(size * 0.065),
                accent(d),
            );
            wheel.clone().on_hover_text(format!("{name} · {text}. ≈ means estimated bars; seconds mean the saved bar grid is unavailable."));
        }
    }
    fn rack_pitch(&mut self, ui: &mut egui::Ui, d: usize, size: f32) {
        // Tempo range cycles ±8 → ±16 → ±50 % and is remembered per deck.
        // A pitch already outside the range widens it, so nothing jumps.
        let range_id = egui::Id::unique(("tempo-range", d));
        let mut range = ui
            .ctx()
            .data_mut(|data| data.get_persisted::<f32>(range_id))
            .unwrap_or(16.);
        while self.pitch[d].abs() > range && range < 50. {
            range = next_tempo_range(range);
        }
        ui.allocate_ui_with_layout(
            egui::vec2(34., size),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                ui.small("PITCH");
                ui.spacing_mut().slider_width = (size - 92.).max(60.);
                if ui
                    .add(
                        egui::Slider::new(&mut self.pitch[d], -range..=range)
                            .vertical()
                            .show_value(false),
                    )
                    .on_hover_text("Tempo. Double-click the value below to reset to 0%.")
                    .changed()
                    && let Some(a) = &self.audio
                {
                    let _ = a.sync(d, false);
                    a.set_rate(d, 1. + self.pitch[d] / 100.);
                }
                if ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new(format!("{:+.1}%", self.pitch[d])).small(),
                        )
                        .sense(egui::Sense::click()),
                    )
                    .double_clicked()
                    && let Some(a) = &self.audio
                {
                    self.pitch[d] = 0.;
                    let _ = a.sync(d, false);
                    a.set_rate(d, 1.);
                }
                if ui
                    .small_button(format!("±{range:.0}"))
                    .on_hover_text("Tempo fader range: ±8%, ±16% or ±50%")
                    .clicked()
                {
                    range = next_tempo_range(range);
                    if self.pitch[d].abs() > range {
                        range = 50.;
                    }
                }
                if let Some(a) = &self.audio {
                    let mut locked = a.controls.key_lock[d].load(Relaxed);
                    let available = a.loaded(d) && a.controls.key_lock_available[d].load(Relaxed);
                    let label = egui::RichText::new("KEY").small().color(if locked {
                        accent(d)
                    } else {
                        ui.visuals().weak_text_color()
                    });
                    if ui
                        .add_enabled(available, egui::Button::new(label).small().selected(locked))
                        .on_hover_text("Key lock: the pitch stays the same when the tempo changes")
                        .clicked()
                    {
                        locked = !locked;
                        a.controls.key_lock[d].store(locked, Relaxed);
                    }
                }
            },
        );
        ui.ctx()
            .data_mut(|data| data.insert_persisted(range_id, range));
    }
    fn rack_knob_bank(&mut self, ui: &mut egui::Ui, d: usize, width: f32, height: f32) {
        let response = ui.allocate_ui_with_layout(
            egui::vec2(width, 1.),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(width);
                ui.spacing_mut().interact_size.y = ((height - 200.) / 5.).clamp(32., 44.);
                ui.columns(2, |columns| {
                    if let Some(knobs) =
                        self.stem_panel
                            .live_knobs_vertical(&mut columns[0], d, self.audio.as_ref())
                        && let Some(audio) = &self.audio
                    {
                        if audio.controls.pair_indices().contains(&d) {
                            self.run.cancel_effects(audio);
                        }
                        for (i, gain) in amp_core::stem_mix::gains(knobs).into_iter().enumerate() {
                            audio.controls.stem_knobs[d][i].store(knobs[i].to_bits(), Relaxed);
                            audio.controls.stem_level[d][i].store(gain.to_bits(), Relaxed);
                        }
                    }
                    for (band, name) in [(0, "LOW"), (1, "MID"), (2, "HIGH")] {
                        columns[1].vertical_centered(|ui| {
                            if dj_mixer::dial(
                                ui,
                                name,
                                &mut self.eq[d][band],
                                -24. ..=12.,
                                accent(d),
                            )
                            .changed()
                                && let Some(a) = &self.audio
                            {
                                a.set_eq(d, band, self.eq[d][band]);
                            }
                            ui.small(name);
                        });
                    }
                });
            },
        );
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique(("rack-knobs", d)), response.response.rect);
            data.insert_temp(
                egui::Id::unique(("rack-knobs", d)).with("screen"),
                (response.response.rect, ui.layer_id()),
            )
        });
        #[cfg(not(test))]
        let _ = response;
    }
    fn jog_section(&mut self, ui: &mut egui::Ui, d: usize, width: f32, height: f32) {
        let expanded_cues = (self.rack.expanded || self.dj_cues[d]) && height >= 440.;
        let full_bank = self.rack.expanded && width >= 380.;
        let area = ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                skin::rack_panel(ui, None, |ui| {
                    ui.set_width(width - 18.);
                    let room = width - 18.;
                    let bank_width = if width > 335. {
                        (room * 0.31).max(130.)
                    } else {
                        0.
                    };
                    let wheel_size =
                        (room - bank_width - 42. - if bank_width > 0. { 24. } else { 8. })
                            .min((height - if expanded_cues { 290. } else { 210. }).max(110.))
                            .max(110.);
                    ui.horizontal_top(|ui| {
                        if d.is_multiple_of(2) {
                            let cluster = wheel_size + 34. + bank_width
                                + ui.spacing().item_spacing.x * if bank_width > 0. { 2. } else { 1. };
                            ui.add_space((ui.available_width() - cluster - 8.).max(0.));
                            if bank_width > 0. {
                                self.rack_knob_bank(ui, d, bank_width, height);
                            }
                            self.rack_pitch(ui, d, wheel_size);
                            self.rack_platter(ui, d, wheel_size);
                        } else {
                            self.rack_platter(ui, d, wheel_size);
                            self.rack_pitch(ui, d, wheel_size);
                            if bank_width > 0. {
                                self.rack_knob_bank(ui, d, bank_width, height);
                            }
                        }
                    });
                    let transport = ui.horizontal(|ui| {
                        let button_width =
                            ((ui.available_width() - 92. - ui.spacing().item_spacing.x * 5.) / 4.)
                                .clamp(26., 60.);
                        if d.is_multiple_of(2) {
                            let controls = if width <= 335. { 28. } else { 72. };
                            let row = controls + button_width * 4. + 32. + ui.spacing().item_spacing.x * 5.;
                            ui.add_space((ui.available_width() - row - 8.).max(0.));
                        }
                        if !d.is_multiple_of(2) {
                            self.deck_monitor_controls(ui, d, accent(d), button_width);
                        }
                        let order=if d.is_multiple_of(2) {[0,1,2,3]} else {[3,2,1,0]};
                        for control in order {
                            match control {
                                0 => { if ui.button(if width <= 335. { "..." } else { "Controls" }).on_hover_text("Keep deck volume, filter, EQ, stems, headphone cue and Key Lock controls open").clicked(){self.card_open_tools(ui.ctx(),d,0);} }
                                1 => {if skin::deck_button(ui,"LOOP",accent(d),button_width,false).clicked(){self.rack_loop(d);}}
                                2 => {if skin::deck_button(ui,"SYNC",accent(d),button_width,false).clicked(){self.sync_deck(d);}}
                                _ => {if transport_button(ui,d,self.playing[d],egui::vec2(button_width,38.)).clicked(){self.toggle_deck(d);}}
                            }
                        }
                        if d.is_multiple_of(2) {
                            self.deck_monitor_controls(ui, d, accent(d), button_width);
                        }
                    });
                    #[cfg(test)] ui.ctx().data_mut(|data| { data.insert_temp(egui::Id::unique(("dj-transport", d)).with("screen"), (transport.response.rect, ui.layer_id())); });
                    #[cfg(not(test))] let _ = transport;
                });
                let cues = ui.scope(|ui| {
                ui.horizontal(|ui| {
                    ui.small(if expanded_cues {
                        "Hot Cues (1–8)"
                    } else {
                        "Hot Cues (1–4)"
                    });
                    if height < 440. {
                        let button = ui.button("8 cues");
                        egui::Popup::menu(&button).show(|ui| {
                            ui.set_width(310.);
                            self.main_hot_cues_count(ui, d, accent(d), 8);
                        });
                    } else if !self.rack.expanded {
                        ui.toggle_value(&mut self.dj_cues[d], "8 cues");
                    }
                });
                self.main_hot_cues_count(ui, d, accent(d), if expanded_cues { 8 } else { 4 });
                });
                #[cfg(test)] ui.ctx().data_mut(|data| { data.insert_temp(egui::Id::unique(("dj-cue-pads", d)).with("screen"), (cues.response.rect, ui.layer_id())); });
                #[cfg(not(test))] let _ = cues;
                if height<400. {
                    if ui.button("Sampler / Cue Deck").clicked(){self.card_open_tools(ui.ctx(),d,2);}
                    if d.is_multiple_of(2) {
                        if !self.sampler.started {self.sampler.started=true;if self.sampler.has_saved()&&self.ensure_audio().is_ok(){self.sampler.restore();}}
                    }else if !self.right_sampler.started {self.right_sampler.started=true;if self.right_sampler.has_saved()&&self.ensure_right_samples().is_ok(){self.right_sampler.restore();}}
                }else{
                ui.horizontal(|ui| {
                    ui.small(if full_bank {
                        "Sampler · full bank"
                    } else {
                        "Sampler · favorites"
                    });
                    ui.menu_button("Bank / Cue Deck", |ui| {
                        self.side_panel(ui, d % 2, width - 30., 300., true);
                    });
                });
                let actions = if d.is_multiple_of(2) {
                    if !self.sampler.started {
                        self.sampler.started = true;
                        if self.sampler.has_saved() && self.ensure_audio().is_ok() { self.sampler.restore(); }
                    }
                    self.sampler.inline_pads(ui, self.audio.as_ref(), full_bank)
                } else {
                    if !self.right_sampler.started {
                        self.right_sampler.started = true;
                        if self.right_sampler.has_saved() && self.ensure_right_samples().is_ok() { self.right_sampler.restore(); }
                    }
                    self.right_sampler
                        .inline_pads(ui, self.right_sample_audio.as_ref(), full_bank)
                };
                for action in actions {
                    self.side_sample_action(d % 2, action);
                }
                }
            },
        );
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(("rack-jog-drop", d)),
                (area.response.interact_rect, area.response.layer_id),
            )
        });
        if let Some(path) = dragdrop::target(&area.response, accent(d))
            && let Err(error) = self.safe_load_path(d, path, None)
        {
            self.status = error;
        }
    }
    fn rack_stem_preparation(&mut self, ui: &mut egui::Ui, d: usize) {
        let source = self.loaded_track(d).map(|track| {
            self.loaded_origin[d]
                .as_deref()
                .unwrap_or(&self.root)
                .join(&track.path)
        });
        if self.stem_panel.show(
            ui,
            d,
            source.as_deref(),
            self.audio.as_ref(),
            !self.run.auto && !self.playing[d],
        ) && let Err(error) = self.reload_deck_audio_mode(d)
        {
            self.status = error;
        }
        if let Some((deck, knobs)) = self.stem_panel.manual_change.take()
            && let Some(audio) = &self.audio
        {
            self.run.cancel_effects(audio);
            for (i, gain) in stems::remix_gains(knobs).into_iter().enumerate() {
                audio.controls.stem_knobs[deck][i].store(knobs[i].to_bits(), Relaxed);
                audio.controls.stem_level[deck][i].store(gain.to_bits(), Relaxed);
            }
        }
    }
    fn rack_deck_controls(&mut self, ui: &mut egui::Ui, d: usize, width: f32) {
        if self.pending_load[d].is_some() {
            ui.weak("A replacement track is staged. Pause this deck before applying it.");
            if ui
                .add_enabled(!self.playing[d], egui::Button::new("Apply staged track"))
                .clicked()
                && let Some((path, cue)) = self.pending_load[d].take()
                && let Err(error) = self.safe_load_path(d, path, cue)
            {
                self.status = error;
            }
        }
        self.deck_sections(ui, d);
        egui::CollapsingHeader::new("Stem preparation / controls")
            .show(ui, |ui| self.rack_stem_preparation(ui, d));
        if ui.button("Fade out this deck").clicked()
            && let Err(error) = self.execute_control(control::Action::Fade {
                deck: control::Deck::PHYSICAL[d],
                master: false,
                target: 0.,
                seconds: self.fade_seconds,
                stop_after: true,
            })
        {
            self.status = error;
        }
        if ui
            .add(egui::Slider::new(&mut self.channel_gain[d], 0. ..=1.).text("Deck volume"))
            .changed()
            && let Some(audio) = &self.audio
        {
            audio.set_gain(d, self.channel_gain[d]);
        }
        if self.mixer_panel.deck_tools(ui, d, accent(d))
            && let Some(audio) = &self.audio
        {
            if self.pair().contains(&d) {
                self.run.cancel_effects(audio);
            }
            self.mixer_panel.apply(audio);
        }
        if width <= 335. {
            self.rack_stem_knobs(ui, d);
            for (band, label) in [(0, "Low EQ"), (1, "Mid EQ"), (2, "High EQ")] {
                if ui
                    .add(egui::Slider::new(&mut self.eq[d][band], -24. ..=12.).text(label))
                    .changed()
                    && let Some(audio) = &self.audio
                {
                    if self.pair().contains(&d) {
                        self.run.cancel_effects(audio);
                    }
                    audio.set_eq(d, band, self.eq[d][band]);
                }
            }
        }
        if ui.button("Stop deck").clicked() {
            self.stop(d);
        }
        if let Some(a) = &self.audio {
            let mut enabled = a.controls.key_lock[d].load(Relaxed);
            if ui
                .add_enabled(
                    a.loaded(d) && a.controls.key_lock_available[d].load(Relaxed),
                    egui::Checkbox::new(&mut enabled, "Key Lock · preserve pitch"),
                )
                .changed()
            {
                a.controls.key_lock[d].store(enabled, Relaxed);
            }
            ui.small("Pitch stays fixed when tempo changes; scratching follows your hand.");
        }
        if let Some(a) = &self.audio {
            ui.small(format!(
                "Audio dropouts: {}",
                a.controls.underruns[d].load(Relaxed)
            ));
        }
    }
    fn rack_mixer(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let pair = self.pair();
        ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                skin::rack_panel(ui, None, |ui| {
                    ui.set_width(width - 18.);
                    ui.horizontal(|ui| {
                        for d in pair {
                            ui.vertical(|ui| {
                                ui.colored_label(skin::color(ui, accent(d)), NAMES[d]);
                                ui.horizontal(|ui| {
                                    skin::meter(
                                        ui,
                                        self.audio.as_ref().map_or(0., |a| a.peak(d)),
                                        egui::vec2(18., (height - 190.).max(90.)),
                                    );
                                    ui.spacing_mut().slider_width = (height - 190.).max(90.);
                                    if ui
                                        .add(
                                            egui::Slider::new(&mut self.channel_gain[d], 0. ..=1.)
                                                .vertical()
                                                .show_value(false),
                                        )
                                        .changed()
                                        && let Some(a) = &self.audio
                                    {
                                        a.set_gain(d, self.channel_gain[d]);
                                    }
                                });
                            });
                        }
                    });
                    let fade = ui.add_sized(
                        [width - 24., 52.],
                        egui::Button::new(
                            egui::RichText::new("Auto Crossfade").color(ORANGE).strong(),
                        )
                        .fill(egui::Color32::from_rgb(65, 48, 12))
                        .stroke(egui::Stroke::new(1., ORANGE)),
                    );
                    #[cfg(test)]
                    ui.ctx().data_mut(|data| {
                        data.insert_temp(
                            egui::Id::unique("dj-auto-fade-bounds").with("screen"),
                            (fade.rect, ui.layer_id()),
                        );
                    });
                    if fade.clicked() {
                        self.auto_crossfade();
                    }
                    ui.spacing_mut().slider_width = 90.;
                    if ui
                        .add(egui::Slider::new(&mut self.fader, 0. ..=1.).show_value(false))
                        .changed()
                        && let Some(a) = &self.audio
                    {
                        self.run.cancel_automation();
                        a.set_fader(self.fader);
                    }
                    let previous = self.fade_seconds;
                    ui.horizontal(|ui| {
                        if ui.small_button("−").clicked() {
                            self.fade_seconds -= 0.5;
                        }
                        ui.add(
                            egui::DragValue::new(&mut self.fade_seconds)
                                .range(0.5..=30.)
                                .suffix("s"),
                        );
                        if ui.small_button("+").clicked() {
                            self.fade_seconds += 0.5;
                        }
                    });
                    self.fade_seconds = self.fade_seconds.clamp(0.5, 30.);
                    if previous != self.fade_seconds {
                        let _ = crossfade_settings::save(self.fade_seconds);
                    }
                    ui.menu_button("Headphones", |ui| {
                        self.headphone_output(ui);
                    });
                });
            },
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn key_readout_uses_source_position_and_runtime_cache_is_not_saved() {
        let prepared: amp_core::Preparation = serde_json::from_str(include_str!(
            "../../../crates/amp-core/tests/fixtures/key-timeline-v1.json"
        ))
        .unwrap();
        let mut player = Player::default();
        player.loaded_snapshot[0] = Some(amp_core::Track {
            path: "fixture.wav".into(),
            title: "Key fixture".into(),
            preparation: prepared,
        });
        assert_eq!(player.deck_harmonic_key(0).unwrap().as_deref(), Some("8B"));
        player.loaded_snapshot[0]
            .as_mut()
            .unwrap()
            .preparation
            .cue_in = 24.;
        assert_eq!(player.deck_harmonic_key(0).unwrap().as_deref(), Some("3B"));
        assert!(
            serde_json::to_value(&player.rack)
                .unwrap()
                .get("harmonic_cache")
                .is_none()
        );
        player.loaded_snapshot[0] = None;
        assert!(player.deck_harmonic_key(0).unwrap().is_none());
    }

    use super::*;
    #[test]
    fn unavailable_library_load_and_cue_preserve_running_automation() {
        let dir = tempfile::tempdir().unwrap();
        let mut library = amp_core::scan(dir.path()).unwrap();
        library.tracks.push(amp_core::Track {
            path: "missing.wav".into(),
            title: "Missing".into(),
            preparation: Default::default(),
        });
        let mut player = Player {
            root: dir.path().into(),
            library: Some(library),
            auto: true,
            ..Default::default()
        };
        player.playback_owner = crate::playback_owner::Owner::Dj;
        player.run.auto = true;
        player.run.preloaded = Some((1, 0));
        for deck in 0..6 {
            player.load_deck(deck, 0, false);
            assert!(player.run.auto && player.auto);
            assert_eq!(player.run.preloaded, Some((1, 0)));
            player.play_cue(deck, 0, 2.);
            assert!(player.run.auto && player.auto);
            assert_eq!(player.run.preloaded, Some((1, 0)));
        }
    }

    #[test]
    #[ignore = "requires native audio and AMP_WAVEFORM_FIXTURE; muted"]
    fn native_auxiliary_seek_cue_and_scratch_preserve_active_crossfade() {
        let path = PathBuf::from(std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap())
            .canonicalize()
            .unwrap();
        let mut player = Player {
            volume: 0,
            channel_gain: [0.; 6],
            ..Default::default()
        };
        for deck in 0..6 {
            player.safe_load_path(deck, path.clone(), None).unwrap();
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while !(0..6).all(|d| player.audio.as_ref().unwrap().controls.ready[d].load(Relaxed)) {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        player.audio.as_ref().unwrap().toggle(0);
        player.audio.as_ref().unwrap().crossfade(10.).unwrap();
        while !player.audio.as_ref().unwrap().fading() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        player.playback_owner = crate::playback_owner::Owner::Dj;
        player.run.auto = true;
        player.auto = false;
        player.run.preloaded = Some((1, 0));
        let ctx = egui::Context::default();
        for deck in 2..6 {
            player.seek_deck_relative(deck, 2.);
            player.recue_deck(deck);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while !player.audio.as_ref().unwrap().controls.ready[deck].load(Relaxed) {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            player.begin_jog(deck, 0., egui::ViewportId::ROOT);
            assert!(!player.jog_auto[deck]);
            player.release_jog_wheels(&ctx);
            assert!(player.run.auto && !player.auto);
            assert_eq!(player.run.preloaded, Some((1, 0)));
            assert!(player.audio.as_ref().unwrap().fading());
        }
        let audio = player.audio.as_mut().unwrap();
        let mut invalid = player.loaded_snapshot[2].clone().unwrap();
        invalid.path = "unavailable-replacement.wav".into();
        invalid.preparation.cue_in = 9.;
        invalid.preparation.bpm = Some(90.);
        let origin = audio.source_position(2) - audio.position(2);
        let bpm = audio.controls.bpm[2].load(Relaxed);
        assert!(
            audio
                .load(2, path.parent().unwrap(), &invalid, false)
                .is_err()
        );
        assert_eq!(audio.source_position(2) - audio.position(2), origin);
        assert_eq!(audio.controls.bpm[2].load(Relaxed), bpm);
        assert!(audio.fading());
        audio.controls.play[0].store(false, Relaxed);
        audio.controls.play[1].store(false, Relaxed);
        audio.controls.play[2].store(true, Relaxed);
        player.run.auto = false;
        assert!(
            player.library_preview_blocked(),
            "A2 playback must block Library audition"
        );
    }
    #[test]
    fn invalid_deck_load_is_rejected_without_changing_playback() {
        let mut player = Player {
            playback_owner: crate::playback_owner::Owner::Dj,
            ..Default::default()
        };
        player.run.auto = true;
        assert!(
            player
                .safe_load_path(6, "missing.wav".into(), None)
                .is_err()
        );
        assert!(player.run.auto);
        assert!(player.pending_load.iter().all(Option::is_none));
    }

    #[test]
    #[ignore = "requires native audio and AMP_WAVEFORM_FIXTURE; muted"]
    fn native_background_deck_loading_preserves_playback_and_layout() {
        let path = PathBuf::from(std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap())
            .canonicalize()
            .unwrap();
        let mut player = Player {
            volume: 0,
            channel_gain: [0.; 6],
            ..Default::default()
        };
        player.safe_load_path(0, path.clone(), None).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        player.audio.as_ref().unwrap().toggle(0);
        player.auto = false;
        player.playback_owner = crate::playback_owner::Owner::Dj;
        player.run.auto = true;
        for (deck, name) in NAMES.iter().enumerate().skip(2) {
            player.safe_load_path(deck, path.clone(), None).unwrap();
            assert!(player.pending_load[deck].is_none());
            assert!(player.loaded_snapshot[deck].is_some());
            assert!(player.status.contains(name));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        let audio = player.audio.as_ref().unwrap();
        assert!(audio.playing(0));
        for deck in 2..6 {
            assert!(audio.load_current(deck));
            assert!(!audio.playing(deck));
        }
        assert!(!player.auto && player.run.auto);
        assert_eq!(player.pair(), [0, 1]);
        for deck in 2..6 {
            player.select_deck_section(deck, 8.);
            assert!(
                player.status.contains("Section selected"),
                "{}",
                player.status
            );
            assert!(!player.auto && player.run.auto);
            assert!(player.run.preloaded.is_none());
            assert_eq!(
                player.loaded_snapshot[deck]
                    .as_ref()
                    .unwrap()
                    .preparation
                    .cue_in,
                0.
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(player.audio.as_ref().unwrap().playing(0));
        player.fade_seconds = 0.1;
        player.run.transitions.timing = crate::mix_schedule::Timing::Immediate;
        player.audio.as_ref().unwrap().toggle(2);
        std::thread::sleep(std::time::Duration::from_millis(100));
        player.select_deck_section(2, 12.);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        loop {
            let audio = player.audio.as_mut().unwrap();
            audio.sample_maintenance();
            if audio.source_position(2) >= 12. && audio.controls.section_state[2].load(Relaxed) == 0
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Section jump timed out: {}",
                player.status
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(player.audio.as_ref().unwrap().source_position(2) >= 12.);
        assert!(player.audio.as_ref().unwrap().playing(0));
        assert!(player.run.auto && !player.auto);
        assert_eq!(player.pair(), [0, 1]);
        let ctx = egui::Context::default();
        let mut previous = None;
        for frame in 0..30 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1570., 1000.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    player.group_ui(ui, 2);
                    let bounds = ui.min_rect();
                    if frame > 3 {
                        assert_eq!(Some(bounds), previous);
                    }
                    previous = Some(bounds);
                },
            );
            output.textures_delta.clear();
        }
    }
    #[test]
    fn six_quick_tracks_keep_selected_pair_and_saved_widths() {
        let ctx = egui::Context::default();
        crate::skin::configure(&ctx);
        let mut player = Player::default();
        player.rack.six = true;
        player.rack.live = [4, 3];
        let ratios = player.rack.strip_ratios;
        for _ in 0..3 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280., 1100.),
                    )),
                    ..Default::default()
                },
                |ui| player.card_rack(ui, 470.),
            );
            output.textures_delta.clear();
        }
        let bounds = |name, deck| {
            let (r, l) = ctx
                .data(|d| d.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique((name, deck))))
                .unwrap();
            ctx.layer_transform_to_global(l).unwrap_or_default() * r
        };
        let left = bounds("rack-main-extent", 4);
        let right = bounds("rack-main-extent", 3);
        assert!(left.right() <= right.left());
        for deck in 0usize..6 {
            let slot = bounds("rack-aux-extent", deck);
            assert!(
                if deck.is_multiple_of(2) {
                    slot.right() <= left.left() + 1.
                } else {
                    slot.left() >= right.right() - 1.
                },
                "Quick track bank parity{deck} {slot:?}"
            );
            for name in [
                "deck-live-button",
                "rack-aux-play",
                "rack-aux-sync",
                "rack-aux-loop",
            ] {
                assert!(slot.expand(1.).contains_rect(bounds(name, deck)));
            }
            let has_jog = ctx
                .data(|d| {
                    d.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique((
                        "rack-jog-drop",
                        deck,
                    )))
                })
                .is_some();
            assert_eq!(has_jog, [4, 3].contains(&deck));
        }
        assert_eq!(player.rack.live, [4, 3]);
        assert_eq!(player.rack.strip_ratios, ratios);
        assert!(player.audio.is_none());
    }
    #[test]
    fn overlay_waveforms_share_the_same_full_width_rectangle() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: Rack {
                overlay_waveforms: true,
                ..Default::default()
            },
            ..Default::default()
        };
        for _ in 0..3 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1570., 1000.),
                    )),
                    ..Default::default()
                },
                |ui| player.group_ui(ui, 2),
            );
            output.textures_delta.clear();
        }
        let rect = |d| {
            ctx.data(|data| data.get_temp::<egui::Rect>(egui::Id::unique(("waveform-lane", d))))
                .unwrap()
        };
        let a = rect(0usize);
        let b = rect(1usize);
        assert_eq!(a, b);
        assert!(a.width() > 1500.);
        let legacy: Rack =
            serde_json::from_str(r#"{"live":[0,1],"expanded":false,"six":true}"#).unwrap();
        assert!(!legacy.overlay_waveforms);
    }
    #[test]
    fn short_large_text_layout_keeps_master_controls_inside_the_window() {
        // 1280x720 at 150% gives roughly 853x480 logical points.
        for six in [false, true] {
            let size = egui::vec2(853., 480.);
            let ctx = egui::Context::default();
            let mut player = Player::default();
            player.rack.six = six;
            for _ in 0..3 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| player.group_ui(ui, 2),
                );
                output.textures_delta.clear();
            }
            let layer = ctx
                .data(|d| d.get_temp::<egui::LayerId>(egui::Id::unique(("pane-layer", 2usize))))
                .unwrap();
            let bounds = ctx
                .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("six-deck-content-bounds")))
                .unwrap();
            let bounds = ctx.layer_transform_to_global(layer).unwrap_or_default() * bounds;
            assert!(
                bounds.bottom() <= size.y + 1.,
                "Master controls left the short window (six={six}): {bounds:?}"
            );
        }
    }
    #[test]
    fn native_deck_layout_keeps_vinyl_and_controls_readable_at_each_size() {
        // Two-deck readability stays unchanged. Six full cards have dedicated
        // parity, direct-control, LIVE-hit and bank-scroll coverage in cards.rs.
        for (size, six) in [
            (egui::vec2(1000., 760.), false),
            (egui::vec2(1280., 900.), false),
            (egui::vec2(1920., 1080.), false),
        ] {
            let ctx = egui::Context::default();
            let mut player = Player::default();
            player.rack.six = six;
            for _ in 0..3 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| player.group_ui(ui, 2),
                );
                output.textures_delta.clear();
            }
            let layer = ctx
                .data(|data| {
                    data.get_temp::<egui::LayerId>(egui::Id::unique(("pane-layer", 2usize)))
                })
                .unwrap();
            let transform = ctx.layer_transform_to_global(layer).unwrap_or_default();
            let rect = |kind: &str, d: usize| {
                transform
                    * ctx
                        .data(|data| data.get_temp::<egui::Rect>(egui::Id::unique((kind, d))))
                        .unwrap()
            };
            let wave_a = rect("waveform-lane", 0);
            let wave_b = rect("waveform-lane", 1);
            assert!(wave_a.bottom() <= wave_b.top());
            assert!((wave_a.left() - wave_b.left()).abs() < 1.);
            assert!((wave_a.width() - wave_b.width()).abs() < 1.);
            assert!(wave_a.width() > size.x * 0.9);
            let a = rect("rack-wheel", 0);
            let b = rect("rack-wheel", 1);
            let cards = ctx
                .data(|data| data.get_temp::<bool>(egui::Id::unique("native-dj-card-layout")))
                .unwrap_or(false);
            if cards {
                // Stacked (compact cards) or side by side (full cards beside
                // the centre mixer): never overlapping.
                let apart = |k: egui::Rect, w: egui::Rect| {
                    k.top() >= w.bottom() - 1.
                        || k.bottom() <= w.top() + 1.
                        || k.right() <= w.left() + 1.
                        || k.left() >= w.right() - 1.
                };
                assert!(
                    apart(rect("rack-knobs", 0), a),
                    "Mixer controls and vinyl must not overlap in either responsive order"
                );
                assert!(
                    apart(rect("rack-knobs", 1), b),
                    "Both cards keep the same control hierarchy"
                );
                assert!(
                    a.width() >= 130. && b.width() >= 130.,
                    "Vinyl must remain usable at {size:?}: {a:?} {b:?}"
                );
            } else {
                assert!(rect("rack-knobs", 0).right() <= a.left());
                assert!(rect("rack-knobs", 1).left() >= b.right());
                assert!(
                    b.left() - a.right() < 250.,
                    "Wheels drifted away from mixer: {a:?} {b:?}"
                );
            }
            assert!(a.width() <= 340. && b.width() <= 340.);
            if !six {
                assert!(
                    a.width() >= 140. && b.width() >= 140.,
                    "Two-deck wheels were squeezed: {a:?} {b:?}"
                );
                assert!(
                    (a.width() - b.width()).abs() < 1.,
                    "A/B wheels must scale equally"
                );
            }
            assert!(
                a.right() < size.x && b.right() < size.x,
                "wheel bounds at {size:?}, six={six}: {a:?} {b:?}"
            );
        }
    }
    #[test]
    fn remote_background_stop_leaves_auto_dj_enabled() {
        let mut player = Player {
            playback_owner: crate::playback_owner::Owner::Dj,
            ..Default::default()
        };
        player.run.auto = true;
        player
            .execute_control(control::Action::Stop {
                deck: control::Deck::A2,
            })
            .unwrap();
        assert!(player.run.auto);
    }
    #[test]
    fn live_selection_does_not_change_crossfade_assignment_or_other_decks() {
        let mut player = Player {
            loaded: [Some(1), Some(2), Some(3), Some(4), Some(5), Some(6)],
            ..Default::default()
        };
        let before = player.loaded;
        player
            .execute_control(control::Action::SelectLive {
                deck: control::Deck::A2,
            })
            .unwrap();
        player
            .execute_control(control::Action::SelectLive {
                deck: control::Deck::B3,
            })
            .unwrap();
        assert_eq!(player.rack.live, [2, 5]);
        assert_eq!(player.pair(), [0, 1]);
        assert_eq!(player.loaded, before);
    }
    #[test]
    fn six_deck_layout_stays_inside_resized_viewport() {
        let ctx = egui::Context::default();
        let mut player = Player::default();
        player.rack.six = true;
        for (size, expanded) in [
            (egui::vec2(1570., 1000.), false),
            (egui::vec2(1570., 1000.), true),
            (egui::vec2(1000., 700.), false),
            (egui::vec2(740., 480.), false),
        ] {
            player.rack.expanded = expanded;
            for _ in 0..3 {
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(raw, |ui| {
                    player.group_ui(ui, 2);
                    for deck in 0usize..6 {
                        let (slot,layer)=ui.ctx().data(|d|d.get_temp::<(egui::Rect,egui::LayerId)>(egui::Id::unique(("rack-aux-extent",deck)))).expect("All six compact quick tracks must exist");
                        let slot=ui.ctx().layer_transform_to_global(layer).unwrap_or_default()*slot;
                        let library=ui.ctx().data(|d|d.get_temp::<f32>(egui::Id::unique("rack-library-top"))).unwrap();
                        assert!(slot.left()>=-1. && slot.right()<=size.x+1.,"Quick track horizontal bounds at{size:?}: {deck} {slot:?}");
                        let (viewport,layer)=ui.ctx().data(|d|d.get_temp::<(egui::Rect,egui::LayerId)>(egui::Id::unique("quick-rack-viewport"))).unwrap();
                        let viewport=ui.ctx().layer_transform_to_global(layer).unwrap_or_default()*viewport;
                        assert!(viewport.top()>=-1. && viewport.bottom()<=library && viewport.bottom()<=size.y,"Rack viewport must preserve browser{size:?}: {viewport:?},library{library}");
                        if size.y>=1000. {assert!(viewport.expand(1.).contains_rect(slot),"Wide quick track must be initially visible {deck}: {slot:?} viewport{viewport:?}");}
                    }
                    assert!(
                        ui.min_rect().right() <= size.x + 1.
                            && ui.min_rect().bottom() <= size.y + 1.,
                        "{size:?} {:?}",
                        ui.min_rect()
                    );
                });
                output.textures_delta.clear();
            }
        }
    }
    #[test]
    fn reduced_window_keeps_readable_transport_and_a_visible_library() {
        let ctx = egui::Context::default();
        theme::apply(&ctx, theme::Theme::ModernDark);
        let mut player = Player::default();
        // This regression originally covered the default SIX-deck workspace.
        player.rack.six = true;
        for (size, expanded, locked) in [
            (egui::vec2(1000., 700.), false, false),
            (egui::vec2(1000., 700.), false, true),
            (egui::vec2(1000., 700.), true, false),
            (egui::vec2(1280., 800.), false, false),
            (egui::vec2(1570., 1000.), false, false),
            (egui::vec2(1570., 1000.), true, false),
        ] {
            player.rack.expanded = expanded;
            let _ = locked;
            for _ in 0..3 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| player.group_ui(ui, 2),
                );
                output.textures_delta.clear();
            }
            let play = ctx
                .data(|data| {
                    data.get_temp::<egui::Rect>(egui::Id::unique(("rack-main-play", 0usize)))
                })
                .unwrap();
            let library = ctx
                .data(|data| data.get_temp::<f32>(egui::Id::unique("rack-library-top")))
                .unwrap();
            assert!(
                play.height() >= 37.,
                "Transport was shrunk at {size:?}: {play:?}"
            );
            assert!(
                library <= size.y - 140.,
                "The music browser was pushed out at {size:?}: {library}; requested rack height {:?}",
                ctx.data(|data| data.get_temp::<f32>(egui::Id::unique("dj-requested-rack-height")))
            );
            for deck in [0usize, 1] {
                let rect = |name| {
                    ctx.data(|data| data.get_temp::<egui::Rect>(egui::Id::unique((name, deck))))
                        .unwrap()
                };
                let cue = rect("deck-cue-bounds");
                let phones = rect("deck-phones-bounds");
                let play = rect("rack-main-play");
                assert!(
                    ctx.data(
                        |data| data.get_temp::<bool>(egui::Id::unique("native-dj-card-layout"))
                    )
                    .unwrap_or(false),
                    "Six-deck workspace must render full cards"
                );
                // Deck B mirrors deck A, so its CUE sits to the right of PLAY.
                let together = if deck.is_multiple_of(2) {
                    cue.right() <= play.left() + 1.
                } else {
                    play.right() <= cue.left() + 1.
                };
                assert!(
                    together,
                    "Cue and Play stay together in every full-card transport"
                );
                let (main, layer) = ctx
                    .data(|data| {
                        data.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique((
                            "rack-main-extent",
                            deck,
                        )))
                    })
                    .unwrap();
                let main = ctx.layer_transform_to_global(layer).unwrap_or_default() * main;
                let (knobs, layer) = ctx
                    .data(|data| {
                        data.get_temp::<(egui::Rect, egui::LayerId)>(
                            egui::Id::unique(("rack-knobs", deck)).with("screen"),
                        )
                    })
                    .unwrap();
                let knobs = ctx.layer_transform_to_global(layer).unwrap_or_default() * knobs;
                assert!(
                    play.height() >= 37.,
                    "Full-card transport must retain its physical target size at{size:?}: {play:?}"
                );
                assert!(
                    phones.height() >= 37.
                        && main.expand(1.).contains_rect(phones)
                        && (knobs.expand(1.).contains_rect(phones)
                            || phones.left() >= play.right() - 1.
                            // Mirrored deck B: phones sit on the outer (left) edge.
                            || (!deck.is_multiple_of(2) && phones.right() <= play.left() + 1.)),
                    "Six-card private monitoring stays full size in its lower knob row: phones={phones:?}, play={play:?}, card={main:?}, knobs={knobs:?}"
                );
                assert!(phones.right() <= size.x && phones.bottom() <= size.y);
            }
        }
    }
    #[test]
    fn every_jog_deck_accepts_drag_over_platter_without_interrupting_reserved_audio() {
        for (deck, name) in NAMES.iter().enumerate() {
            for strip in [false, true] {
                for scale in [1., 0.65] {
                    let ctx = egui::Context::default();
                    let mut player = Player::default();
                    player.run.auto = true;
                    player.run.preloaded = Some((deck, 0));
                    let mut source = egui::Pos2::ZERO;
                    let mut destination = egui::Pos2::ZERO;
                    let path = PathBuf::from("drop-fixture.mp3");
                    for frame in 0..7 {
                        let position = if frame < 3 { source } else { destination };
                        let mut raw = egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(900., 700.),
                            )),
                            ..Default::default()
                        };
                        raw.events.push(egui::Event::PointerMoved(position));
                        if frame == 2 || frame == 5 {
                            raw.events.push(egui::Event::PointerButton {
                                pos: position,
                                button: egui::PointerButton::Primary,
                                pressed: frame == 2,
                                modifiers: Default::default(),
                            });
                        }
                        let mut output = ctx.run_ui(raw, |ui| {
                            let row = ui.add(
                                egui::Button::new("Library song")
                                    .sense(egui::Sense::click_and_drag()),
                            );
                            source = row.rect.center();
                            crate::dragdrop::source(&row, path.clone());
                            crate::window_layout::fitted_content(
                                ui,
                                "drop-deck",
                                egui::vec2(600., 600.),
                                scale,
                                |ui| {
                                    if strip {
                                        player.deck_strips(ui, deck % 2, 170., 430., true);
                                    } else {
                                        player.jog_section(ui, deck, 470., 430.);
                                    }
                                    if !strip {
                                        let wheel = ctx
                                            .data(|data| {
                                                data.get_temp::<egui::Rect>(egui::Id::unique((
                                                    "rack-wheel",
                                                    deck,
                                                )))
                                            })
                                            .unwrap();
                                        destination = ctx
                                            .layer_transform_to_global(ui.layer_id())
                                            .unwrap_or_default()
                                            * wheel.center();
                                    }
                                    if strip {
                                        let (rect, layer) = ctx
                                            .data(|data| {
                                                data.get_temp::<(egui::Rect, egui::LayerId)>(
                                                    egui::Id::unique(("rack-strip-drop", deck)),
                                                )
                                            })
                                            .unwrap();
                                        destination = ctx
                                            .layer_transform_to_global(layer)
                                            .unwrap_or_default()
                                            * rect.center();
                                    }
                                },
                            );
                        });
                        output.textures_delta.clear();
                    }
                    assert_eq!(
                        player.pending_load[deck],
                        Some((path, None)),
                        "{} at scale {scale}",
                        name
                    );
                    assert!(player.run.auto);
                }
            }
        }
    }
}

#[cfg(test)]
mod spectrum_palette_tests {
    use super::*;
    #[test]
    fn spectrum_palette_survives_restart_and_missing_or_invalid_preferences_are_red_blue() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings/colors.txt");
        assert_eq!(SpectrumPalette::read(&path), SpectrumPalette::RedBlue);
        for palette in [SpectrumPalette::DeckAccents, SpectrumPalette::RedBlue] {
            palette.write(&path).unwrap();
            assert_eq!(SpectrumPalette::read(&path), palette);
        }
        std::fs::write(&path, "unknown old preference").unwrap();
        assert_eq!(SpectrumPalette::read(&path), SpectrumPalette::RedBlue);
    }
    #[test]
    fn spectrum_palette_keeps_six_slot_identity_and_does_not_change_control_accents() {
        for deck in 0..6 {
            assert_eq!(
                spectrum_color(deck, SpectrumPalette::DeckAccents),
                accent(deck)
            );
            assert_eq!(
                spectrum_color(deck, SpectrumPalette::RedBlue),
                spectrum_color(deck % 2, SpectrumPalette::RedBlue)
            );
            assert_ne!(spectrum_color(deck, SpectrumPalette::RedBlue), accent(deck));
        }
        let rack = Rack {
            spectrum_palette: SpectrumPalette::DeckAccents,
            ..Default::default()
        };
        let saved = serde_json::to_value(&rack).unwrap();
        assert!(
            saved.get("spectrum_palette").is_none(),
            "Session recovery must not override the saved UI color preference"
        );
    }
}
