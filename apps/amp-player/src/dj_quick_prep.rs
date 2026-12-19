//! DJ Library speed tools: quick match chips, the BEST NEXT pick, and the
//! Quick prep panel (IN/OUT, tap BPM, energy) for the selected song.
//! The DJ add-on keeps direct buttons here on purpose: speed first.

use super::*;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

/// What the songs are matched against: the deck playing now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reference {
    pub bpm: Option<f64>,
    pub key: Option<String>,
    pub energy: Option<u8>,
}

impl Reference {
    pub fn of(track: &amp_core::Track) -> Self {
        let p = &track.preparation;
        Self {
            bpm: p.bpm,
            key: p.harmonic_key.clone().or(p.key.clone()),
            energy: crate::library_music::energy10(track),
        }
    }
}

/// BPM ±6%, Key match, Energy up, Not played.
pub const CHIPS: [&str; 4] = ["BPM ±6%", "Key match", "Energy up", "Not played"];
const DEFAULT_CHIPS: [bool; 4] = [true, true, false, true];

fn chips_id() -> egui::Id {
    egui::Id::unique("dj-match-chips")
}

pub fn chips(ctx: &egui::Context) -> [bool; 4] {
    ctx.data_mut(|d| d.get_persisted::<[bool; 4]>(chips_id()))
        .unwrap_or(DEFAULT_CHIPS)
}

/// Draws the chip row and returns which chips are on. Without a playing
/// deck the chips that need one are shown but do nothing.
pub fn chips_row(ui: &mut egui::Ui, reference: bool) -> [bool; 4] {
    let mut on = chips(ui.ctx());
    let green = if ui.visuals().dark_mode {
        skin::GREEN
    } else {
        egui::Color32::from_rgb(20, 120, 50)
    };
    ui.horizontal_wrapped(|ui| {
        for (i, name) in CHIPS.iter().enumerate() {
            let fg = if on[i] {
                green
            } else {
                ui.visuals().weak_text_color()
            };
            let chip = ui.add(
                egui::Button::new(egui::RichText::new(*name).size(12.).color(fg))
                    .fill(if on[i] {
                        green.gamma_multiply(0.14)
                    } else {
                        egui::Color32::TRANSPARENT
                    })
                    .stroke(egui::Stroke::new(
                        1.,
                        if on[i] {
                            green.gamma_multiply(0.5)
                        } else {
                            ui.visuals().widgets.noninteractive.bg_stroke.color
                        },
                    ))
                    .corner_radius(13)
                    .min_size(egui::vec2(0., 26.)),
            );
            #[cfg(test)]
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::unique(("dj-match-chip", i)), chip.rect));
            if chip.clicked() {
                on[i] = !on[i];
            }
        }
        if !reference {
            ui.weak("Play a deck to match against it");
        }
    });
    ui.ctx().data_mut(|d| d.insert_persisted(chips_id(), on));
    on
}

fn bpm_ok(track: &amp_core::Track, reference: &Reference) -> Option<bool> {
    Some(crate::dj_match::bpm_matches(
        reference.bpm?,
        track.preparation.bpm?,
        0.06,
    ))
}

fn key_ok(track: &amp_core::Track, reference: &Reference) -> Option<bool> {
    let key = track
        .preparation
        .harmonic_key
        .as_ref()
        .or(track.preparation.key.as_ref())?;
    Some(crate::dj_match::keys_compatible(
        reference.key.as_ref()?,
        key,
    ))
}

/// Whether a song stays in the list with the chosen chips. A chip that
/// can't be judged (no deck playing, or the song isn't analysed) keeps it.
pub fn keep(
    track: &amp_core::Track,
    reference: Option<&Reference>,
    on: [bool; 4],
    played: &HashSet<PathBuf>,
) -> bool {
    if on[3] && played.contains(&track.path) {
        return false;
    }
    let Some(reference) = reference else {
        return true;
    };
    if on[0] && bpm_ok(track, reference) == Some(false) {
        return false;
    }
    if on[1] && key_ok(track, reference) == Some(false) {
        return false;
    }
    if on[2]
        && let (Some(now), Some(next)) = (reference.energy, crate::library_music::energy10(track))
        && next < now
    {
        return false;
    }
    true
}

/// The best song to mix next: tempo and key both match, not played yet,
/// and closest in energy (one step up preferred). Ties keep list order.
pub fn best_next(
    rows: &[usize],
    library: &amp_core::Library,
    reference: Option<&Reference>,
    played: &HashSet<PathBuf>,
) -> Option<usize> {
    let reference = reference?;
    rows.iter()
        .copied()
        .filter(|i| {
            let t = &library.tracks[*i];
            !played.contains(&t.path)
                && bpm_ok(t, reference) == Some(true)
                && key_ok(t, reference) == Some(true)
        })
        .min_by_key(|i| {
            let energy = crate::library_music::energy10(&library.tracks[*i]);
            match (reference.energy, energy) {
                (Some(now), Some(next)) => (i32::from(next) - i32::from(now) - 1).abs(),
                _ => 5,
            }
        })
}

#[derive(Default)]
pub struct QuickPrep {
    /// Songs heard on a deck this session ("Not played").
    pub played: HashSet<PathBuf>,
    path: Option<PathBuf>,
    cue_in: f64,
    cue_out: Option<f64>,
    bpm: Option<f64>,
    energy: Option<u8>,
    dirty: bool,
    taps: Vec<Instant>,
    status: String,
}

impl QuickPrep {
    fn load(&mut self, track: &amp_core::Track) {
        let p = &track.preparation;
        let played = std::mem::take(&mut self.played);
        *self = Self {
            played,
            path: Some(track.path.clone()),
            cue_in: p.cue_in,
            cue_out: p.cue_out,
            bpm: p.bpm,
            energy: crate::library_music::energy10(track),
            ..Default::default()
        };
    }

    /// Records a tap and returns the tempo once there are four taps
    /// less than two seconds apart.
    pub fn tap(&mut self, now: Instant) -> Option<f64> {
        if self
            .taps
            .last()
            .is_some_and(|last| now.duration_since(*last).as_secs_f64() > 2.)
        {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 8 {
            self.taps.remove(0);
        }
        if self.taps.len() < 4 {
            return None;
        }
        let span = now.duration_since(*self.taps.first()?).as_secs_f64();
        let bpm = 60. * (self.taps.len() - 1) as f64 / span;
        (bpm.is_finite() && (40. ..=250.).contains(&bpm)).then(|| (bpm * 10.).round() / 10.)
    }
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Player {
    /// Mark songs on a playing deck as played for the "Not played" chip.
    pub(super) fn note_played_decks(&mut self) {
        for d in 0..6 {
            if self.playing[d]
                && let Some(path) = self.loaded_track(d).map(|t| t.path.clone())
            {
                self.quick_prep.played.insert(path);
            }
        }
    }

    pub(super) fn dj_reference(&self) -> Option<Reference> {
        let deck = crate::dj_match::reference_deck(self.rack.live, &self.playing);
        self.loaded_track(deck).map(Reference::of)
    }

    /// The Quick prep panel beside the DJ song list.
    pub(super) fn dj_quick_prep(
        &mut self,
        ui: &mut egui::Ui,
        track: Option<amp_core::Track>,
        width: f32,
        height: f32,
    ) {
        if let Some(track) = &track
            && self.quick_prep.path.as_ref() != Some(&track.path)
            && !self.quick_prep.dirty
        {
            self.quick_prep.load(track);
        }
        ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .corner_radius(10)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_width(width - 20.);
                        ui.set_min_height(height - 20.);
                        ui.horizontal(|ui| {
                            ui.strong("Quick prep");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| ui.weak("Saved to the song"),
                            );
                        });
                        let Some(track) = track else {
                            ui.weak("Click a song to prep it.");
                            return;
                        };
                        self.quick_prep_body(ui, &track);
                    });
            },
        );
    }

    fn quick_prep_body(&mut self, ui: &mut egui::Ui, track: &amp_core::Track) {
        if self.quick_prep.path.as_ref() != Some(&track.path) {
            // Unsaved changes to another song are still showing.
            let other = self
                .quick_prep
                .path
                .as_ref()
                .and_then(|p| p.file_stem())
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            ui.label(format!("Unsaved changes for {other}."));
            ui.horizontal(|ui| {
                if ui.button("Save them").clicked() {
                    self.quick_prep_save();
                }
                if ui.button("Discard").clicked() {
                    self.quick_prep.dirty = false;
                    self.quick_prep.load(track);
                }
            });
            return;
        }
        ui.add(egui::Label::new(egui::RichText::new(&track.title).strong()).truncate());
        let deck = (0..6).find(|d| self.loaded_track(*d).is_some_and(|t| t.path == track.path));
        let position = deck.and_then(|d| self.audio.as_ref().map(|a| a.source_position(d)));
        ui.add_space(4.);
        ui.horizontal(|ui| {
            let reason = "Load it on a deck to set IN and OUT at the playhead";
            let set_in = ui
                .add_enabled(
                    position.is_some(),
                    egui::Button::new("Set IN").min_size(egui::vec2(96., 30.)),
                )
                .on_disabled_hover_text(reason);
            let set_out = ui
                .add_enabled(
                    position.is_some(),
                    egui::Button::new("Set OUT").min_size(egui::vec2(96., 30.)),
                )
                .on_disabled_hover_text(reason);
            if let Some(at) = position {
                if set_in.clicked() {
                    self.quick_prep.cue_in = at;
                    self.quick_prep.dirty = true;
                }
                if set_out.clicked() {
                    self.quick_prep.cue_out = Some(at);
                    self.quick_prep.dirty = true;
                }
            }
        });
        ui.weak(format!(
            "IN {} · OUT {}",
            clock(self.quick_prep.cue_in),
            self.quick_prep.cue_out.map_or("end".into(), clock)
        ));
        ui.add_space(6.);
        ui.horizontal(|ui| {
            let tap = ui.add(
                egui::Button::new(egui::RichText::new("TAP BPM").strong())
                    .min_size(egui::vec2(96., 30.)),
            );
            #[cfg(test)]
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::unique("quick-prep-tap"), tap.rect));
            if tap.clicked()
                && let Some(bpm) = self.quick_prep.tap(Instant::now())
            {
                self.quick_prep.bpm = Some(bpm);
                self.quick_prep.dirty = true;
            }
            for (label, factor) in [("½", 0.5), ("×2", 2.)] {
                if ui
                    .add_enabled(
                        self.quick_prep.bpm.is_some(),
                        egui::Button::new(label).min_size(egui::vec2(36., 30.)),
                    )
                    .clicked()
                {
                    self.quick_prep.bpm = self.quick_prep.bpm.map(|b| b * factor);
                    self.quick_prep.dirty = true;
                }
            }
            ui.label(
                egui::RichText::new(
                    self.quick_prep
                        .bpm
                        .map_or("— BPM".into(), |b| format!("{b:.1} BPM")),
                )
                .monospace()
                .strong(),
            );
        });
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.label(format!(
                "Energy {}",
                self.quick_prep.energy.map_or("—".into(), |e| e.to_string())
            ));
            for (label, step) in [("−", -1i8), ("+", 1)] {
                if ui
                    .add(egui::Button::new(label).min_size(egui::vec2(32., 28.)))
                    .clicked()
                {
                    let now = self.quick_prep.energy.unwrap_or(5) as i8;
                    self.quick_prep.energy = Some((now + step).clamp(1, 10) as u8);
                    self.quick_prep.dirty = true;
                }
            }
        });
        ui.add_space(8.);
        let save = ui.add_enabled(
            self.quick_prep.dirty,
            egui::Button::new(egui::RichText::new("Save").strong())
                .min_size(egui::vec2(ui.available_width(), 32.)),
        );
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("quick-prep-save"), save.rect));
        if save.clicked() {
            self.quick_prep_save();
        }
        if !self.quick_prep.status.is_empty() {
            ui.weak(&self.quick_prep.status);
        }
    }

    /// Writes IN/OUT, BPM and energy into the song's analysis file. Other
    /// fields (cues, tags) are kept; a change made elsewhere since the song
    /// was read is not overwritten.
    fn quick_prep_save(&mut self) {
        let Some(path) = self.quick_prep.path.clone() else {
            return;
        };
        let result = (|| -> Result<amp_core::Track, String> {
            let (owner, relative) =
                amp_core::music_sources::owner(&self.root, &path).map_err(|e| e.to_string())?;
            let audio = amp_core::music_sources::audio_path(&self.root, &path);
            let (mut p, revision) = amp_core::preparation::load_with_revision(&audio)?;
            p.cue_in = self.quick_prep.cue_in;
            p.cue_out = self.quick_prep.cue_out;
            p.bpm = self.quick_prep.bpm;
            if let Some(energy) = self.quick_prep.energy {
                p.extensions
                    .insert("energy".into(), serde_json::json!(f64::from(energy) / 10.));
            }
            p.validate()?;
            amp_core::preparation::save_if_unchanged(&owner, &relative, &p, revision.as_deref())?;
            let mut track = self
                .library
                .as_ref()
                .and_then(|l| l.tracks.iter().find(|t| t.path == path))
                .cloned()
                .ok_or("That song is no longer in the library")?;
            track.preparation = p;
            Ok(track)
        })();
        match result {
            Ok(track) => {
                if let Some(library) = &mut self.library
                    && let Some(slot) = library.tracks.iter_mut().find(|t| t.path == track.path)
                {
                    *slot = track.clone();
                }
                self.dj_browser.update_track(&track);
                self.quick_prep.dirty = false;
                self.quick_prep.status = "Saved".into();
            }
            Err(error) => self.quick_prep.status = error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(path: &str, bpm: Option<f64>, key: &str, energy: f64) -> amp_core::Track {
        let mut t = amp_core::Track {
            path: path.into(),
            title: path.into(),
            preparation: Default::default(),
        };
        t.preparation.bpm = bpm;
        t.preparation.harmonic_key = Some(key.into());
        t.preparation
            .extensions
            .insert("energy".into(), serde_json::json!(energy));
        t
    }

    #[test]
    fn chips_filter_and_best_next_pick() {
        let now = track("now.mp3", Some(128.), "9A", 0.7);
        let reference = Reference::of(&now);
        let library = amp_core::Library {
            tracks: vec![
                track("far.mp3", Some(100.), "9A", 0.8),
                track("clash.mp3", Some(128.), "3B", 0.8),
                track("same.mp3", Some(127.), "9A", 0.7),
                track("up.mp3", Some(64.5), "8A", 0.8),
                track("played.mp3", Some(128.), "9A", 0.8),
                track("new.mp3", None, "9A", 0.5),
            ],
            tree: amp_core::Folder {
                name: "Music".into(),
                folders: Vec::new(),
                tracks: Vec::new(),
            },
        };
        let played: HashSet<PathBuf> = [PathBuf::from("played.mp3")].into();
        let on = [true, true, false, true];
        let kept: Vec<_> = (0..6)
            .filter(|i| keep(&library.tracks[*i], Some(&reference), on, &played))
            .map(|i| library.tracks[i].title.as_str())
            .collect();
        assert_eq!(
            kept,
            ["same.mp3", "up.mp3", "new.mp3"],
            "unanalysed songs stay"
        );
        let rows: Vec<usize> = (0..6).collect();
        assert_eq!(
            best_next(&rows, &library, Some(&reference), &played),
            Some(3),
            "half-time, compatible key, one energy step up"
        );
        assert!(
            keep(&library.tracks[0], None, on, &played),
            "no deck playing: keep all"
        );
        let up = [false, false, true, false];
        assert!(!keep(
            &track("low.mp3", Some(128.), "9A", 0.3),
            Some(&reference),
            up,
            &played
        ));
    }

    #[test]
    fn tap_bpm_needs_four_steady_taps() {
        let mut prep = QuickPrep::default();
        let start = Instant::now();
        let at = |ms: u64| start + std::time::Duration::from_millis(ms);
        assert_eq!(prep.tap(at(0)), None);
        assert_eq!(prep.tap(at(500)), None);
        assert_eq!(prep.tap(at(1000)), None);
        assert_eq!(prep.tap(at(1500)), Some(120.));
        assert_eq!(prep.tap(at(5000)), None, "a long pause starts over");
    }

    #[test]
    fn save_writes_in_out_bpm_and_energy_and_keeps_cues() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("song.mp3"), b"fixture").unwrap();
        let mut keep = amp_core::Preparation::default();
        keep.manual_cues.push(amp_core::preparation::Cue {
            id: "manual-hot-cue-1".into(),
            number: Some(1),
            seconds: 4.,
            ..Default::default()
        });
        amp_core::preparation::save(dir.path(), std::path::Path::new("song.mp3"), &keep).unwrap();
        let library = amp_core::scan(dir.path()).unwrap();
        let track = library.tracks[0].clone();
        let mut player = Player {
            root: dir.path().into(),
            library: Some(library),
            ..Default::default()
        };
        player.quick_prep.load(&track);
        player.quick_prep.cue_in = 8.;
        player.quick_prep.cue_out = Some(200.);
        player.quick_prep.bpm = Some(126.);
        player.quick_prep.energy = Some(8);
        player.quick_prep.dirty = true;
        player.quick_prep_save();
        assert_eq!(player.quick_prep.status, "Saved");
        let saved = amp_core::preparation::load(&dir.path().join("song.mp3")).unwrap();
        assert_eq!(
            (saved.cue_in, saved.cue_out, saved.bpm),
            (8., Some(200.), Some(126.))
        );
        assert_eq!(saved.extensions["energy"], serde_json::json!(0.8));
        assert_eq!(saved.manual_cues.len(), 1, "cues are kept");
        assert_eq!(
            player.library.unwrap().tracks[0].preparation.bpm,
            Some(126.)
        );
    }

    #[test]
    fn dj_library_puts_best_next_on_top_and_hides_played_songs() {
        let dir = tempfile::tempdir().unwrap();
        let songs = [
            ("a-far", 100., "9A"),
            ("b-match", 128., "9A"),
            ("c-played", 128., "9A"),
        ];
        for (name, bpm, key) in songs {
            std::fs::write(dir.path().join(format!("{name}.mp3")), b"fixture").unwrap();
            let p = amp_core::Preparation {
                bpm: Some(bpm),
                harmonic_key: Some(key.into()),
                ..Default::default()
            };
            amp_core::preparation::save(
                dir.path(),
                std::path::Path::new(&format!("{name}.mp3")),
                &p,
            )
            .unwrap();
        }
        let library = amp_core::scan(dir.path()).unwrap();
        let mut now = library.tracks[1].clone();
        now.path = "now-playing.mp3".into();
        let mut player = Player {
            root: dir.path().into(),
            library: Some(library),
            ..Default::default()
        };
        player.loaded_snapshot[0] = Some(now);
        player.playing[0] = true;
        player.quick_prep.played.insert("c-played.mp3".into());
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1600., 900.),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| player.dj_library_ui(ui));
        out.textures_delta.clear();
        assert_eq!(
            ctx.data(|d| d.get_temp::<PathBuf>(egui::Id::unique("dj-best-next"))),
            Some(PathBuf::from("b-match.mp3"))
        );
        let mut text = Vec::new();
        fn collect(shape: &egui::Shape, text: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => text.push(t.galley.text().into()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, text)),
                _ => {}
            }
        }
        out.shapes.iter().for_each(|s| collect(&s.shape, &mut text));
        assert!(text.iter().any(|t| t == "Quick prep"));
        assert!(
            !text.iter().any(|t| t.contains("c-played")),
            "played songs are hidden"
        );
        assert!(
            !text.iter().any(|t| t.contains("a-far")),
            "BPM ±6% hides far tempos"
        );
    }
}
