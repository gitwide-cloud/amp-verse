//! Library choices made on first start and changeable later in Library > Sources.
//!
//! Nothing here moves or uploads music by itself being saved: organising still
//! goes through the review-first organiser, and copying only happens while the
//! matching option is on.
use amp_core::consolidate::Layout;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LibrarySetup {
    /// The first-start window has been answered.
    pub completed: bool,
    /// Keep files where they are (false) or let AMP rename and file them.
    pub organize: bool,
    pub layout: Layout,
    /// Copy songs that exist only on this computer to the connected server.
    pub copy_local_to_server: bool,
    /// Keep a copy of the library in another folder (NAS share or local disk).
    pub backup_enabled: bool,
    pub backup_folder: Option<PathBuf>,
    /// Open the server's music folder directly when this computer can reach it;
    /// otherwise stream from the server.
    pub use_server_music_folder: bool,
}
impl Default for LibrarySetup {
    fn default() -> Self {
        Self {
            completed: false,
            organize: false,
            layout: Layout::ArtistAlbum,
            copy_local_to_server: false,
            backup_enabled: false,
            backup_folder: None,
            use_server_music_folder: false,
        }
    }
}
fn path() -> Result<PathBuf, String> {
    crate::theme::settings_path()
        .map(|p| p.with_file_name("library-setup.json"))
        .ok_or_else(|| "Settings folder unavailable".into())
}
pub(crate) fn load() -> LibrarySetup {
    path().and_then(|p| load_from(&p)).unwrap_or_default()
}
fn load_from(path: &Path) -> Result<LibrarySetup, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(LibrarySetup::default()),
        Err(e) => Err(e.to_string()),
    }
}
pub(crate) fn save(value: &LibrarySetup) -> Result<(), String> {
    save_to(&path()?, value)
}
fn save_to(path: &Path, value: &LibrarySetup) -> Result<(), String> {
    use std::io::Write;
    let parent = path.parent().ok_or("Settings folder unavailable")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(&serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Shared controls for the first-start window and Library > Sources.
/// Returns true when a value changed.
pub(crate) fn controls(ui: &mut eframe::egui::Ui, setup: &mut LibrarySetup) -> bool {
    let before = setup.clone();
    ui.strong("Your music folders");
    ui.radio_value(
        &mut setup.organize,
        false,
        "Keep my folders as they are (one big folder is fine)",
    );
    ui.radio_value(
        &mut setup.organize,
        true,
        "Let AMP Verse organize them for me",
    );
    if setup.organize {
        ui.indent("organize-layout", |ui| {
            ui.radio_value(&mut setup.layout, Layout::ArtistAlbum, "Artist / Album / Title");
            ui.radio_value(
                &mut setup.layout,
                Layout::GenreArtistAlbum,
                "Genre / Artist / Album / Title",
            );
            ui.weak(
                "Names come from reviewed Genius and MusicBrainz details, then the files' own tags. \
                 Library > Organise library always shows a preview, and nothing moves until you confirm.",
            );
        });
    }
    ui.add_space(6.);
    ui.strong("Server and backups");
    ui.checkbox(
        &mut setup.copy_local_to_server,
        "Copy songs that are only on this computer to the connected server",
    );
    ui.weak("Songs the server already has are never sent again. Originals stay on this computer.");
    ui.checkbox(
        &mut setup.use_server_music_folder,
        "Open the server's music folder directly when this computer can reach it",
    );
    ui.weak("Otherwise songs stream from the server or desktop that is sharing them.");
    ui.checkbox(
        &mut setup.backup_enabled,
        "Keep a backup copy of my library in another folder",
    );
    if setup.backup_enabled {
        ui.horizontal(|ui| {
            if ui.button("Choose backup folder…").clicked()
                && let Some(folder) = rfd::FileDialog::new()
                    .set_title("Choose a NAS share or local folder for the backup")
                    .pick_folder()
            {
                setup.backup_folder = Some(folder);
            }
            ui.label(
                setup
                    .backup_folder
                    .as_ref()
                    .map_or("No folder chosen".into(), |p| p.display().to_string()),
            );
        });
        ui.weak("New and changed songs are copied. Nothing in the backup is ever deleted.");
    }
    *setup != before
}

impl crate::Player {
    /// First-start window: asked once, then changeable in Library > Sources.
    pub(crate) fn library_setup_window(&mut self, ctx: &eframe::egui::Context) {
        use eframe::egui;
        if self.library_setup.completed
            || cfg!(test)
            || std::env::var_os("AMP_SCREENSHOT_VIEW").is_some()
        {
            return;
        }
        let mut setup = self.library_setup.clone();
        let name_id = egui::Id::unique("first-run-computer-name");
        let mut name = ctx
            .data(|data| data.get_temp::<String>(name_id))
            .unwrap_or_else(amp_core::device_auth::device_name);
        let mut done = false;
        egui::Window::new("Set up your library")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                ui.strong("Name this computer");
                ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .char_limit(amp_core::device_auth::MAX_NAME),
                );
                ui.weak("Your playlists appear under this name on other devices.");
                ui.separator();
                ui.label("Choose how AMP Verse treats your music. You can change these later in Library > Sources.");
                ui.separator();
                controls(ui, &mut setup);
                ui.separator();
                if !self.library_setup_note.is_empty() {
                    ui.colored_label(ui.visuals().warn_fg_color, &self.library_setup_note);
                }
                done = ui.button("Save and continue").clicked();
            });
        ctx.data_mut(|data| data.insert_temp(name_id, name.clone()));
        self.library_setup = setup;
        if done {
            if let Err(error) = crate::device_pairing::rename(&name) {
                self.library_setup_note = error;
                return;
            }
            self.library_setup.completed = true;
            self.library_setup_note = match save(&self.library_setup) {
                Ok(()) => String::new(),
                Err(e) => {
                    self.library_setup.completed = false;
                    format!("Could not save these choices: {e}")
                }
            };
        }
    }
    /// The same choices inside Library > Sources.
    pub(crate) fn library_setup_section(&mut self, ui: &mut eframe::egui::Ui) {
        ui.heading("Library setup");
        if controls(ui, &mut self.library_setup) {
            self.library_setup_note = save(&self.library_setup)
                .err()
                .map(|e| format!("Could not save: {e}"))
                .unwrap_or_default();
        }
        if !self.library_setup_note.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, &self.library_setup_note);
        }
        for status in [&self.music_upload.status, &self.music_backup.status] {
            let text = status.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if !text.is_empty() {
                ui.label(text);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_keep_music_untouched_and_choices_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library-setup.json");
        let fresh = load_from(&path).unwrap();
        assert!(!fresh.completed);
        assert!(!fresh.organize);
        assert!(!fresh.copy_local_to_server);
        assert!(!fresh.backup_enabled);
        assert!(!fresh.use_server_music_folder);
        let chosen = LibrarySetup {
            completed: true,
            organize: true,
            layout: Layout::GenreArtistAlbum,
            copy_local_to_server: true,
            backup_enabled: true,
            backup_folder: Some(dir.path().join("backup")),
            use_server_music_folder: true,
        };
        save_to(&path, &chosen).unwrap();
        assert_eq!(load_from(&path).unwrap(), chosen);
    }
    #[test]
    fn older_files_without_new_fields_still_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library-setup.json");
        std::fs::write(&path, br#"{"completed":true}"#).unwrap();
        let loaded = load_from(&path).unwrap();
        assert!(loaded.completed);
        assert!(!loaded.organize);
    }
}
