//! Shared appearance preference for section strips; no audio or library writes.
use amp_core::{edm_sections::Hint, energy_profile::Section, functional_sections::Label};
use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};
use std::{io::Write, path::Path};

const MAX_BYTES: u64 = 4096;
const NAMES: [&str; 14] = [
    "Unknown",
    "Start",
    "End",
    "Intro",
    "Outro",
    "Break",
    "Bridge",
    "Instrumental",
    "Solo",
    "Verse",
    "Chorus",
    "Build",
    "Drop",
    "Pre-chorus",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Palette {
    schema: u32,
    colors: [[u8; 3]; 14],
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            schema: 1,
            colors: [
                [145, 155, 165],
                [70, 175, 210],
                [145, 155, 165],
                [70, 150, 230],
                [145, 155, 165],
                [170, 110, 215],
                [95, 185, 160],
                [70, 185, 185],
                [195, 150, 85],
                [90, 185, 110],
                [255, 210, 40],
                [255, 145, 50],
                [235, 85, 170],
                [80, 200, 220],
            ],
        }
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
struct State {
    saved: Palette,
    draft: Palette,
    status: String,
    expand_for_capture: bool,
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
            status: String::new(),
            expand_for_capture: false,
        },
        Err(error) => State {
            status: format!(
                "Saved section colors could not be loaded: {error}. Reset and save to repair them."
            ),
            ..Default::default()
        },
    };
    ctx.data_mut(|d| d.insert_temp(key(), state.clone()));
    state
}
fn slot(section: &Section) -> Option<usize> {
    if let Some(hint) = &section.annotation {
        return Some(match hint.label {
            Hint::Build => 11,
            Hint::Drop => 12,
            Hint::PreChorus => 13,
        });
    }
    section.label.map(|label| match label {
        Label::Unknown => 0,
        Label::Start => 1,
        Label::End => 2,
        Label::Intro => 3,
        Label::Outro => 4,
        Label::Break => 5,
        Label::Bridge => 6,
        Label::Inst => 7,
        Label::Solo => 8,
        Label::Verse => 9,
        Label::Chorus => 10,
    })
}
pub fn color(ctx: &egui::Context, section: &Section, unlabeled: Color32) -> Color32 {
    let Some(index) = slot(section) else {
        return unlabeled;
    };
    let rgb = state(ctx).draft.colors[index];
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
fn repaint(ctx: &egui::Context) {
    ctx.request_repaint();
    for name in ["amp-library", "amp-dj", "amp-cast"] {
        ctx.request_repaint_of(egui::ViewportId::from_hash_of(name));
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
                for (index, name) in NAMES.iter().enumerate() {
                    changed |= ui
                        .color_edit_button_srgb(&mut state.draft.colors[index])
                        .on_hover_text(format!("Change the {name} section color"))
                        .changed();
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
                changed = true;
            }
            if ui
                .button("Revert changes")
                .on_hover_text("Return to the last loaded or saved colors")
                .clicked()
            {
                state.draft = state.saved.clone();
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
                        "Section colors saved".into()
                    }
                    Err(error) => format!("Colors were not saved: {error}"),
                };
                changed = true;
            }
        });
        if state.draft != state.saved {
            ui.label("Unsaved section colors");
        }
        if !state.status.is_empty() {
            ui.label(&state.status);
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
        palette.colors[10] = [12, 34, 56];
        write(&path, &palette).unwrap();
        assert_eq!(read(&path).unwrap(), palette);
        let before = std::fs::read(&path).unwrap();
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
        state.draft.colors[10] = [12, 34, 56];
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
        assert_eq!(text(Color32::WHITE), Color32::BLACK);
        assert_eq!(text(Color32::BLACK), Color32::WHITE);
    }
}
