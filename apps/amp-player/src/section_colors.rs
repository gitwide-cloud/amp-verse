//! Shared appearance preference for section strips; no audio or library writes.
use amp_core::{edm_sections::Hint, energy_profile::Section, functional_sections::Label};
use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};
use std::{io::Write, path::Path};

const MAX_BYTES: u64 = 4096;
// Schema-1 slot identities are stable; editor order comes from the descriptors.
#[derive(Clone, Copy)]
#[repr(usize)]
enum Key {
    Unknown = 0,
    Start = 1,
    End = 2,
    Intro = 3,
    Outro = 4,
    Break = 5,
    Bridge = 6,
    Inst = 7,
    Solo = 8,
    Verse = 9,
    Chorus = 10,
    Build = 11,
    Drop = 12,
    PreChorus = 13,
}
const COUNT: usize = 14;
const CATEGORIES: [(Key, &str, [u8; 3]); COUNT] = [
    (Key::Unknown, "Unknown", [145, 155, 165]),
    (Key::Start, "Start", [70, 175, 210]),
    (Key::End, "End", [145, 155, 165]),
    (Key::Intro, "Intro", [70, 150, 230]),
    (Key::Outro, "Outro", [145, 155, 165]),
    (Key::Break, "Break", [170, 110, 215]),
    (Key::Bridge, "Bridge", [95, 185, 160]),
    (Key::Inst, "Instrumental", [70, 185, 185]),
    (Key::Solo, "Solo", [195, 150, 85]),
    (Key::Verse, "Verse", [90, 185, 110]),
    (Key::Chorus, "Chorus", [255, 210, 40]),
    (Key::Build, "Build", [255, 145, 50]),
    (Key::Drop, "Drop", [235, 85, 170]),
    (Key::PreChorus, "Pre-chorus", [80, 200, 220]),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Palette {
    schema: u32,
    colors: [[u8; 3]; COUNT],
}
impl Default for Palette {
    fn default() -> Self {
        let mut colors = [[0; 3]; COUNT];
        for (key, _, rgb) in CATEGORIES {
            colors[key as usize] = rgb;
        }
        Self { schema: 1, colors }
    }
}
fn read(path: &Path) -> Result<Palette, String> {
    if !present(path)? {
        return Ok(Palette::default());
    }
    let bytes = crate::addon_root::bounded_read(path, MAX_BYTES)?;
    let palette: Palette = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if palette.schema != 1 {
        return Err("Unsupported section color settings version".into());
    }
    Ok(palette)
}
fn present(path: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(info) if info.is_file() && !info.file_type().is_symlink() => Ok(true),
        Ok(_) => Err("Section color settings must be a regular file".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}
fn write(path: &Path, palette: &Palette) -> Result<(), String> {
    let bytes = serde_json::to_vec(palette).map_err(|e| e.to_string())?;
    if palette.schema != 1 || bytes.len() as u64 > MAX_BYTES {
        return Err("Invalid section color settings".into());
    }
    present(path)?;
    let parent = path.parent().ok_or("Settings folder unavailable")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
#[derive(Clone, Default)]
enum Status {
    #[default]
    Idle,
    Saved,
    Error(String),
}
#[derive(Clone, Default)]
struct State {
    saved: Palette,
    draft: Palette,
    status: Status,
    expand_for_capture: bool,
}
impl State {
    fn edited(&mut self) {
        if matches!(self.status, Status::Saved) {
            self.status = Status::Idle;
        }
    }
}
fn key() -> egui::Id {
    egui::Id::unique("section-color-settings")
}
fn state(ctx: &egui::Context) -> State {
    if let Some(state) = ctx.data(|d| d.get_temp::<State>(key())) {
        return state;
    }
    // UI tests never consult the owner's real appearance preferences.
    let loaded = if cfg!(test) {
        Ok(Palette::default())
    } else {
        crate::theme::settings_path()
            .ok_or("Settings folder unavailable".into())
            .and_then(|p| read(&p.with_file_name("section-colors.json")))
    };
    let state = match loaded {
        Ok(palette) => State {
            saved: palette.clone(),
            draft: palette,
            status: Status::Idle,
            expand_for_capture: false,
        },
        Err(error) => State {
            status: Status::Error(format!(
                "Saved section colors could not be loaded: {error}. Reset and save to repair them."
            )),
            ..Default::default()
        },
    };
    ctx.data_mut(|d| d.insert_temp(key(), state.clone()));
    state
}
fn slot(section: &Section) -> Option<Key> {
    if let Some(hint) = &section.annotation {
        return Some(match hint.label {
            Hint::Build => Key::Build,
            Hint::Drop => Key::Drop,
            Hint::PreChorus => Key::PreChorus,
        });
    }
    section.label.map(|label| match label {
        Label::Unknown => Key::Unknown,
        Label::Start => Key::Start,
        Label::End => Key::End,
        Label::Intro => Key::Intro,
        Label::Outro => Key::Outro,
        Label::Break => Key::Break,
        Label::Bridge => Key::Bridge,
        Label::Inst => Key::Inst,
        Label::Solo => Key::Solo,
        Label::Verse => Key::Verse,
        Label::Chorus => Key::Chorus,
    })
}
pub fn color(ctx: &egui::Context, section: &Section, unlabeled: Color32) -> Color32 {
    let Some(index) = slot(section) else {
        return unlabeled;
    };
    let rgb = state(ctx).draft.colors[index as usize];
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}
pub fn text(color: Color32) -> Color32 {
    let [r, g, b, _] = color.to_array();
    if u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 > 140_000 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}
pub fn caption(section: &Section) -> String {
    section.bars.map_or_else(
        || section.display_name().into_owned(),
        |bars| format!("{} · {bars} bars", section.display_name()),
    )
}
pub fn details(section: &Section) -> String {
    let bars = section
        .bars
        .map_or("bar count unknown".into(), |n| format!("{n} bars"));
    format!(
        "{} · {bars}\n{:.1}–{:.1} s · energy {:.0}/10",
        section.display_name(),
        section.start,
        section.end,
        1. + section.energy * 9.
    )
}
fn repaint(ctx: &egui::Context) {
    ctx.request_repaint();
    let viewports = ctx.input(|input| input.raw.viewports.keys().copied().collect::<Vec<_>>());
    for viewport in viewports {
        ctx.request_repaint_of(viewport);
    }
    ctx.request_repaint_of(egui::ViewportId::ROOT);
}
pub fn settings(ui: &mut egui::Ui) {
    let mut state = state(ui.ctx());
    let mut header = egui::CollapsingHeader::new("Section colors");
    if state.expand_for_capture {
        header = header.open(Some(true));
    }
    header.show(ui, |ui| {
        ui.weak("Colors for analyzed section labels and hints. RGB waveforms stay available.");
        let mut changed = false;
        let columns = if ui.available_width() >= 480. { 2 } else { 1 };
        egui::Grid::new("section-color-pickers")
            .num_columns(columns * 2)
            .show(ui, |ui| {
                for (index, (key, name, _)) in CATEGORIES.iter().enumerate() {
                    if ui
                        .color_edit_button_srgb(&mut state.draft.colors[*key as usize])
                        .on_hover_text(format!("Change the {name} section color"))
                        .changed()
                    {
                        state.edited();
                        changed = true;
                    }
                    ui.label(*name);
                    if (index + 1) % columns == 0 {
                        ui.end_row();
                    }
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Reset colors")
                .on_hover_text("Preview the default section colors; save to keep them")
                .clicked()
            {
                state.draft = Palette::default();
                state.edited();
                changed = true;
            }
            if ui
                .button("Revert changes")
                .on_hover_text("Return to the last loaded or saved colors")
                .clicked()
            {
                state.draft = state.saved.clone();
                state.edited();
                changed = true;
            }
            if ui
                .button("Save colors")
                .on_hover_text("Save section colors for all AMP Verse windows")
                .clicked()
            {
                let result = crate::theme::settings_path()
                    .ok_or("Settings folder unavailable".into())
                    .and_then(|p| write(&p.with_file_name("section-colors.json"), &state.draft));
                state.status = match result {
                    Ok(()) => {
                        state.saved = state.draft.clone();
                        Status::Saved
                    }
                    Err(error) => Status::Error(format!("Colors were not saved: {error}")),
                };
                changed = true;
            }
        });
        if state.draft != state.saved {
            ui.label("Unsaved section colors");
        }
        match &state.status {
            Status::Idle => {}
            Status::Saved => {
                ui.label("Section colors saved");
            }
            Status::Error(error) => {
                ui.label(error);
            }
        }
        if changed {
            ui.ctx().data_mut(|d| d.insert_temp(key(), state));
            repaint(ui.ctx());
        }
    });
}
/// Used only by the existing explicit screenshot harness.
pub fn open_for_capture(ctx: &egui::Context) {
    let mut state = state(ctx);
    state.expand_for_capture = true;
    ctx.data_mut(|d| d.insert_temp(key(), state));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_colors_survive_reload_and_bad_update_keeps_previous_settings() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("colors.json");
        let mut palette = Palette::default();
        palette.colors[Key::Chorus as usize] = [12, 34, 56];
        write(&path, &palette).unwrap();
        assert_eq!(read(&path).unwrap(), palette);
        let before = std::fs::read(&path).unwrap();
        let mut state = State {
            saved: palette.clone(),
            draft: palette.clone(),
            status: Status::Saved,
            ..Default::default()
        };
        state.draft.colors[Key::Intro as usize] = [1, 2, 3];
        state.edited();
        assert!(!matches!(state.status, Status::Saved));
        assert_ne!(state.saved, state.draft);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        palette.schema = 2;
        assert!(write(&path, &palette).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
    #[test]
    fn malformed_or_oversized_saved_colors_are_reported() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("colors.json");
        std::fs::write(&path, b"{invalid").unwrap();
        assert!(read(&path).is_err());
        std::fs::write(&path, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert!(read(&path).is_err());
    }
    #[test]
    fn section_colors_share_one_context_and_unlabeled_sections_keep_their_color() {
        let ctx = egui::Context::default();
        let mut state = state(&ctx);
        state.draft.colors[Key::Chorus as usize] = [12, 34, 56];
        ctx.data_mut(|d| d.insert_temp(key(), state));
        let original = Color32::YELLOW;
        assert_eq!(color(&ctx, &Section::default(), original), original);
        let section = Section {
            label: Some(Label::Chorus),
            bars: Some(9),
            name: "Chorus".into(),
            ..Default::default()
        };
        assert_eq!(
            color(&ctx, &section, original),
            Color32::from_rgb(12, 34, 56)
        );
        assert_eq!(caption(&section), "Chorus · 9 bars");
        assert!(details(&section).contains("9 bars"));
        assert!(details(&Section::default()).contains("bar count unknown"));
        assert_eq!(text(Color32::WHITE), Color32::BLACK);
        assert_eq!(text(Color32::BLACK), Color32::WHITE);
    }
    #[test]
    fn descriptors_cover_each_stable_persisted_slot_once() {
        let mut slots = std::collections::BTreeSet::new();
        for (key, _, _) in CATEGORIES {
            assert!((key as usize) < COUNT);
            assert!(slots.insert(key as usize));
        }
        assert_eq!(slots.len(), COUNT);
    }
}
