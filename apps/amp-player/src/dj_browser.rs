use super::*;
use crate::library_search::Search;

#[derive(Default, PartialEq, Clone, Copy)]
enum Source {
    Smart,
    Playlists,
    #[default]
    Folders,
}
#[derive(Default)]
pub struct Browser {
    source: Source,
    path_index: std::collections::HashMap<PathBuf, usize>,
    folder: PathBuf,
    smart: String,
    search: String,
    search_cache: Search,
    pub(super) playlists: Vec<(PathBuf, Playlist)>,
    playlist: Option<usize>,
    destination: usize,
    columns: track_columns::Layout,
    details: Option<amp_core::Track>,
    stem_status: std::collections::HashMap<PathBuf, (std::time::Instant, bool)>,
    stem_rx: Option<std::sync::mpsc::Receiver<Vec<(PathBuf, bool)>>>,
    membership: Membership,
    snapshot: Option<std::sync::Arc<Library>>,
    snapshot_root: PathBuf,
    settings_snapshot: Option<std::sync::Arc<amp_core::show::Settings>>,
    queue_snapshot: Vec<usize>,
    selected_path: Option<PathBuf>,
    refresh_generation: u64,
}
#[derive(Clone, PartialEq, Eq)]
struct MatchKey {
    rules: Vec<u8>,
    generation: u64,
}
struct MatchResult {
    key: MatchKey,
    indices: Vec<usize>,
}
#[derive(Default)]
struct Membership {
    cached: Option<MatchResult>,
    job: Option<std::sync::mpsc::Receiver<MatchResult>>,
}
impl Membership {
    fn indices(
        &mut self,
        profile: &amp_core::show::SmartPlaylist,
        library: &std::sync::Arc<Library>,
        generation: u64,
    ) -> Option<Vec<usize>> {
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(result) => {
                    self.cached = Some(result);
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.job = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let key = MatchKey {
            rules: serde_json::to_vec(profile).unwrap_or_default(),
            generation,
        };
        let matching = self.cached.as_ref().filter(|result| result.key == key);
        let ready = matching.map(|result| result.indices.clone());
        if self.job.is_none() && matching.is_none() {
            let snapshot = std::sync::Arc::clone(library);
            let profile = profile.clone();
            let (tx, rx) = mpsc::channel();
            self.job = Some(rx);
            std::thread::spawn(move || {
                let indices = snapshot
                    .tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, track)| amp_core::show::eligible(&profile, track))
                    .map(|(index, _)| index)
                    .collect();
                let _ = tx.send(MatchResult { key, indices });
            });
        }
        ready
    }
}

fn playlist_key(path: &Path) -> String {
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    if text.starts_with(r"\\")
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/'))
    {
        let text = text.replace('/', "\\");
        let folded = text.to_ascii_lowercase();
        let text = if folded.starts_with(r"\\?\unc\") {
            format!(r"\\{}", &text[8..])
        } else if folded.starts_with(r"\\?\") {
            text[4..].to_owned()
        } else {
            text
        };
        if let Some(tail) = text.strip_prefix(r"\\") {
            let mut parts = tail.splitn(3, '\\');
            return format!(
                r"\\{}\{}\{}",
                parts.next().unwrap_or_default().to_ascii_lowercase(),
                parts.next().unwrap_or_default().to_ascii_lowercase(),
                parts.next().unwrap_or_default()
            );
        }
        if text.as_bytes().get(1) == Some(&b':') {
            format!("{}{}", text[..1].to_ascii_lowercase(), &text[1..])
        } else {
            text
        }
    } else {
        text.into_owned()
    }
}
impl Browser {
    pub(super) fn replace_library_playlists(&mut self, playlists: Vec<(PathBuf, Playlist)>) {
        let selected = self
            .playlist
            .and_then(|i| self.playlists.get(i))
            .map(|(path, _)| playlist_key(path));
        self.playlists = playlists;
        self.playlist = selected.and_then(|selected| {
            self.playlists
                .iter()
                .position(|(path, _)| playlist_key(path) == selected)
        });
        self.membership = Membership::default();
        self.search_cache = Search::default();
        self.settings_snapshot = None;
    }
    pub(super) fn refresh_sync_saved(
        &mut self,
        view: crate::playlist_sync::SavedView,
        settings: &mut amp_core::show::Settings,
        editor: &mut crate::show_editor::Editor,
    ) {
        if let Some(fresh) = view.settings
            && crate::library_cache::accept_settings(settings, &fresh)
        {
            editor.refresh_saved(&fresh);
            *settings = fresh.clone();
            self.settings_snapshot = Some(std::sync::Arc::new(fresh));
            self.membership = Membership::default();
        }
        for (path, playlist) in view.normal {
            self.upsert_playlist(path, playlist);
        }
    }
    pub(super) fn remove_playlist(&mut self, path: &Path) {
        let key = playlist_key(path);
        self.playlists.retain(|(old, _)| playlist_key(old) != key);
    }
    pub(super) fn upsert_playlist(&mut self, path: PathBuf, playlist: Playlist) -> usize {
        let key = playlist_key(&path);
        if let Some(index) = self
            .playlists
            .iter()
            .position(|(old, _)| playlist_key(old) == key)
        {
            let old = &mut self.playlists[index].1;
            let accept = match (&old.sync, &playlist.sync) {
                (Some(old), Some(new)) if old.library_id == new.library_id => {
                    new.revision >= old.revision
                }
                (Some(_), None) => false,
                _ => true,
            };
            if accept {
                *old = playlist;
            }
            index
        } else {
            self.playlists.push((path, playlist));
            self.playlists.len() - 1
        }
    }
    fn capture(
        &mut self,
        root: &Path,
        library: &Library,
        settings: &amp_core::show::Settings,
        queue: &[usize],
    ) {
        self.path_index = track_positions(library);
        self.snapshot_root = root.to_path_buf();
        self.snapshot = Some(std::sync::Arc::new(library.clone()));
        self.settings_snapshot = Some(std::sync::Arc::new(settings.clone()));
        self.queue_snapshot = queue.to_vec();
        self.refresh_generation = self.refresh_generation.wrapping_add(1);
        self.membership = Membership::default();
        self.search_cache = Search::default();
        self.stem_status.clear();
        self.stem_rx = None;
    }
    // Explicit handoff refreshes the browser only; the performance owns its
    // separate rule snapshot and loaded decks.
    pub(super) fn select_saved_smart(
        &mut self,
        id: &str,
        root: &Path,
        library: &Library,
        settings: &amp_core::show::Settings,
        queue: &[usize],
    ) {
        self.capture(root, library, settings, queue);
        self.select_smart(id);
    }
    #[cfg(test)]
    pub(super) fn selected_smart(&self) -> Option<&str> {
        (self.source == Source::Smart && !self.smart.is_empty()).then_some(self.smart.as_str())
    }
    pub(super) fn select_smart(&mut self, id: &str) {
        self.source = Source::Smart;
        self.smart = id.into();
    }
}
pub(super) fn smart_playlist_name<'a>(
    profile: &'a amp_core::show::SmartPlaylist,
    saved: &'a amp_core::show::Settings,
) -> &'a str {
    saved
        .playlists
        .iter()
        .find(|p| p.id == profile.id)
        .map_or(profile.name.as_str(), |p| p.name.as_str())
}
fn track_positions(library: &Library) -> std::collections::HashMap<PathBuf, usize> {
    let mut index = std::collections::HashMap::new();
    for (i, track) in library.tracks.iter().enumerate() {
        index.entry(track.path.clone()).or_insert(i);
    }
    index
}
fn playlist_indices(
    index: &std::collections::HashMap<PathBuf, usize>,
    playlist: &Playlist,
) -> Vec<usize> {
    playlist
        .tracks
        .iter()
        .filter_map(|path| index.get(path).copied())
        .collect()
}
impl Player {
    fn use_browser_smart_source(&mut self) {
        // The control action validates the saved source before committing choice.
        // A rejected draft or empty source must leave the current session intact.
        if let Err(error) = self.execute_control(control::Action::LoadSmartPlaylist {
            playlist: self.dj_browser.smart.clone(),
            execution: control::Execution::LoadOnly,
            style: None,
            energy: None,
        }) {
            self.status = error;
        }
    }

    pub(super) fn dj_library_ui(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().interact_size.y = 26.;
        ui.spacing_mut().item_spacing.y = 3.;
        if self.dj_browser.snapshot.is_none()
            && let Some(library) = &self.library
        {
            self.dj_browser
                .capture(&self.root, library, &self.run.settings, &self.queue);
        }
        let library_snapshot = self.dj_browser.snapshot.clone();
        let snapshot_root = self.dj_browser.snapshot_root.clone();
        let settings_snapshot = self.dj_browser.settings_snapshot.clone();
        // BPM and key turn green when a song mixes with the deck playing now.
        let reference = {
            let deck = crate::dj_match::reference_deck(self.rack.live, &self.playing);
            self.loaded_track(deck).map(|t| {
                let p = &t.preparation;
                (p.bpm, p.harmonic_key.clone().or(p.key.clone()))
            })
        };
        let match_color = if ui.visuals().dark_mode {
            crate::skin::GREEN
        } else {
            egui::Color32::from_rgb(20, 120, 50)
        };
        let mut refresh = false;
        if let Some(rx) = &self.dj_browser.stem_rx
            && let Ok(results) = rx.try_recv()
        {
            for (path, complete) in results {
                self.dj_browser
                    .stem_status
                    .insert(path, (std::time::Instant::now(), complete));
            }
            self.dj_browser.stem_rx = None;
        }
        let mut stem_checks = Vec::new();
        let mut save_columns = false;
        if let Some(track) = self.dj_browser.details.clone() {
            let mut open = true;
            egui::Window::new("Track metadata and analysis")
                .id(egui::Id::unique("dj-track-details"))
                .open(&mut open)
                .resizable(true)
                .default_width(620.)
                .show(ui.ctx(), |ui| {
                    ui.heading(&track.title);
                    ui.label(
                        amp_core::music_sources::audio_path(&snapshot_root, &track.path)
                            .display()
                            .to_string(),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(600.)
                        .show(ui, |ui| {
                            for (key, label, _, _) in track_columns::FIELDS {
                                if *key != "stems" {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.strong(*label);
                                        ui.label(track_columns::cell(&track, key));
                                    });
                                }
                            }
                            let path =
                                amp_core::music_sources::audio_path(&snapshot_root, &track.path);
                            ui.label(format!(
                                "Stems: {}",
                                self.dj_browser.stem_status.get(&path).map_or(
                                    "Checking…",
                                    |(_, ready)| if *ready { "Complete" } else { "Not prepared" }
                                )
                            ));
                            if !self.dj_browser.stem_status.contains_key(&path) {
                                stem_checks.push(path);
                            }
                            ui.separator();
                            ui.strong("All stored tags and analysis fields");
                            fn fields(ui: &mut egui::Ui, name: &str, value: &serde_json::Value) {
                                match value {
                                    serde_json::Value::Object(map) => {
                                        egui::CollapsingHeader::new(name)
                                            .id_salt(name)
                                            .default_open(name == "Metadata")
                                            .show(ui, |ui| {
                                                for (key, value) in map {
                                                    fields(ui, key, value);
                                                }
                                            });
                                    }
                                    _ => {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.strong(name);
                                            ui.label(track_columns::display(value));
                                        });
                                    }
                                }
                            }
                            if let Ok(value) = serde_json::to_value(&track.preparation) {
                                fields(ui, "Metadata", &value);
                            }
                        });
                });
            if !open {
                self.dj_browser.details = None;
            }
        }

        let height = ui
            .available_height()
            .max(if self.rack.six { 80. } else { 180. });
        let sidebar_id = egui::Id::unique("dj-source-width");
        let sidebar_max = (ui.available_width() * 0.35).clamp(150., 400.);
        let mut sidebar_width = ui
            .ctx()
            .data_mut(|d| d.get_persisted::<f32>(sidebar_id))
            .unwrap_or(195.)
            .clamp(150., sidebar_max);

        let mut queue_drop = None;
        let mut open_playlist = false;
        let mut load = None;
        let mut request = None;
        let requests = ui
            .horizontal(|ui| {
                skin::label(ui, "DJ Library");
                self.remote_access_button(ui);
                ui.menu_button("Columns", |ui| {
                    save_columns |= self.dj_browser.columns.menu(ui);
                });

                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "Song requests ({}) · click to view",
                            self.run.requests.len()
                        ))
                        .weak(),
                    )
                    .sense(egui::Sense::click_and_drag()),
                )
            })
            .inner;
        let mut cancel_request = None;
        egui::Popup::menu(&requests).show(|ui| {
            if let Some(control) = &self.control {
                let address = control
                    .address
                    .replace("0.0.0.0", "127.0.0.1")
                    .replace("[::]", "127.0.0.1");
                ui.hyperlink_to(
                    "Open song-request web page",
                    format!("http://{address}/requests"),
                );
                ui.weak(
                    "On your phone, use this PC’s LAN address with the same port and /requests.",
                );
                ui.separator();
            }
            if self.run.requests.is_empty() {
                ui.label("No pending requests. Right-click a song to request it.");
            }
            for (slot, id) in self.run.requests.iter().enumerate() {
                let title = self
                    .library
                    .as_ref()
                    .and_then(|l| l.tracks.iter().find(|t| amp_core::show::song_id(t) == *id))
                    .map_or(id.as_str(), |t| t.title.as_str());
                let prepared = self.run.preloaded.is_some_and(|(_, index)| {
                    self.library
                        .as_ref()
                        .and_then(|l| l.tracks.get(index))
                        .is_some_and(|t| amp_core::show::song_id(t) == *id)
                });
                ui.horizontal(|ui| {
                    ui.label(format!("{} · {title}", slot + 1));
                    if ui
                        .add_enabled(!prepared, egui::Button::new("Remove request"))
                        .on_hover_text("An already prepared handoff is kept intact")
                        .clicked()
                    {
                        cancel_request = Some(id.clone());
                    }
                });
            }
        });
        if let Some(id) = cancel_request {
            self.run.requests.retain(|s| *s != id);
        }
        let mut load_smart = false;
        let mut matching_smart = false;
        let mut edit_smart = false;
        let mut new_playlist = false;
        let mut context_edit = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(sidebar_width, height - 30.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(sidebar_width);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    ui.strong("My Playlists & Sources");
                    new_playlist = ui
                        .add_sized([sidebar_width, 34.], egui::Button::new("+ New Playlist"))
                        .on_hover_text("Create a playlist in Library")
                        .clicked();
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("dj-source-sidebar")
                        .max_height((height - 110.).max(0.))
                        .show(ui, |ui| {
                    ui.selectable_value(
                        &mut self.dj_browser.source,
                        Source::Smart,
                        "Smart Playlists",
                    );
                    ui.selectable_value(
                        &mut self.dj_browser.source,
                        Source::Playlists,
                        "Playlists",
                    );
                    ui.selectable_value(&mut self.dj_browser.source, Source::Folders, "Folders");
                    ui.separator();
                            match self.dj_browser.source {
                            Source::Smart => {
                                for profile in settings_snapshot
                                    .as_ref()
                                    .map(|settings| settings.playlists.as_slice())
                                    .unwrap_or(&[])
                                {
                                    let row = organized_library::cards::collection(
                                        ui,
                                        &snapshot_root,
                                        None,
                                        smart_playlist_name(profile, &self.run.settings),
                                        &format!("{} · smart rules", show_editor::source_summary(profile)),
                                        self.dj_browser.smart == profile.id,
                                        sidebar_width,
                                    );
                                    if row.clicked() {
                                        self.dj_browser.smart = profile.id.clone();
                                    }
                                    if let Some(action) = show_editor::playlist_menu(&row) {
                                        context_edit = Some((profile.id.clone(), action));
                                    }
                                }
                            }
                            Source::Playlists => {
                                if ui
                                    .add(egui::Button::new("Current playlist / queue")
                                        .selected(self.dj_browser.playlist.is_none())
                                        .min_size(egui::vec2(sidebar_width, 34.)))
                                    .clicked()
                                {
                                    self.dj_browser.playlist = None;
                                }
                                for (i, (_, list)) in self.dj_browser.playlists.iter().enumerate() {
                                    let track = library_snapshot.as_ref().and_then(|lib| {
                                        list.tracks.iter().find_map(|path| {
                                            self.dj_browser.path_index.get(path).and_then(|&index| lib.tracks.get(index))
                                        })
                                    });
                                    if organized_library::cards::collection(
                                        ui,
                                        &snapshot_root,
                                        track,
                                        &list.name,
                                        &format!("{} tracks", list.tracks.len()),
                                        self.dj_browser.playlist == Some(i),
                                        sidebar_width,
                                    ).clicked()
                                    {
                                        self.dj_browser.playlist = Some(i);
                                    }
                                }
                                open_playlist = ui.button("Open saved playlist...").clicked();
                            }
                            Source::Folders => {
                                if ui
                                    .selectable_label(
                                        self.dj_browser.folder.as_os_str().is_empty(),
                                        "All music",
                                    )
                                    .clicked()
                                {
                                    self.dj_browser.folder.clear();
                                }
                                if let Some(lib) = &library_snapshot {
                                    Self::folder_tree(
                                        ui,
                                        &lib.tree,
                                        Path::new(""),
                                        &mut self.dj_browser.folder,
                                    );
                                }
                            }
                            }
                        });
                },
            );
            window_layout::splitter(
                ui,
                "dj-source-divider",
                &mut sidebar_width,
                150. ..=sidebar_max,
                true,
                1.,
                height - 30.,
            );
            ui.ctx()
                .data_mut(|d| d.insert_persisted(sidebar_id, sidebar_width));
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::TextEdit::singleline(&mut self.dj_browser.search)
                        .desired_width(ui.available_width())
                        .hint_text("Search this source"),
                );
                ui.horizontal_wrapped(|ui| {
                    let selected = self.dj_browser.selected_path.clone();
                    for (deck, label) in [(0, "Load A"), (1, "Load B")] {
                        if ui
                            .add_enabled(selected.is_some(), egui::Button::new(label))
                            .clicked()
                            && let Some(path) = &selected
                        {
                            load = Some((deck, path.clone()));
                        }
                    }
                    if ui
                        .add_enabled(selected.is_some(), egui::Button::new("Add to Queue"))
                        .clicked()
                        && let Some(path) = &selected
                    {
                        queue_drop =
                            Some(amp_core::music_sources::audio_path(&snapshot_root, path));
                    }
                    if ui
                        .add_enabled(selected.is_some(), egui::Button::new("Track details"))
                        .clicked()
                        && let Some(path) = &selected
                    {
                        self.dj_browser.details = library_snapshot
                            .as_ref()
                            .and_then(|l| l.tracks.iter().find(|t| &t.path == path))
                            .cloned();
                    }
                });
                let Some(lib) = &library_snapshot else {
                    ui.weak(if self.scan.is_some() {
                        "Scanning your music folders. Tracks will appear when the scan finishes."
                    } else {
                        "Add music sources in AMP Library."
                    });
                    return;
                };
                if self.dj_browser.source != Source::Smart {
                    ui.horizontal(|ui| {
                        edit_smart = ui.button("Edit sources / rules in Library").clicked();
                        refresh |= ui
                            .button("Refresh")
                            .on_hover_text("Update this list from saved library data")
                            .clicked();
                    });
                }
                let mut indices: Vec<usize> = match self.dj_browser.source {
                    Source::Folders => lib
                        .tracks
                        .iter()
                        .enumerate()
                        .filter(|(_, t)| t.path.starts_with(&self.dj_browser.folder))
                        .map(|(i, _)| i)
                        .collect(),
                    Source::Playlists => self
                        .dj_browser
                        .playlist
                        .and_then(|i| self.dj_browser.playlists.get(i))
                        .map(|(_, p)| playlist_indices(&self.dj_browser.path_index, p))
                        .unwrap_or_else(|| self.dj_browser.queue_snapshot.clone()),
                    Source::Smart => {
                        if let Some(profile) = settings_snapshot.as_ref().and_then(|settings| {
                            settings
                                .playlists
                                .iter()
                                .find(|p| p.id == self.dj_browser.smart)
                        }) {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [(ui.available_width() - 485.).max(40.), 26.],
                                    egui::Label::new(
                                        egui::RichText::new(smart_playlist_name(
                                            profile,
                                            &self.run.settings,
                                        ))
                                        .strong(),
                                    )
                                    .truncate(),
                                );
                                load_smart = ui
                                    .button("Use for Auto Mix")
                                    .on_hover_text("Select this source for Auto Mix. Turn Auto Mix ON to load and play songs; current decks keep their songs.")
                                    .clicked();
                                edit_smart = ui.button("Edit sources / rules in Library").clicked();
                                refresh |= ui
                                    .button("Refresh")
                                    .on_hover_text(
                                        "Update this list from saved rules and library data",
                                    )
                                    .clicked();
                            });
                            if self.show_editor.playlist_unsaved(&profile.id) {
                                ui.colored_label(
                                    ORANGE,
                                    "Unsaved source changes: DJ uses the saved version.",
                                );
                                if ui.button("Open draft in Library to save").clicked() {
                                    edit_smart = true;
                                }
                            }
                            match self.dj_browser.membership.indices(
                                profile,
                                lib,
                                self.dj_browser.refresh_generation,
                            ) {
                                Some(indices) => indices,
                                None => {
                                    matching_smart = true;
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label("Matching saved playlist rules…");
                                    });
                                    Vec::new()
                                }
                            }
                        } else {
                            ui.weak("Choose a saved Smart Playlist on the left.");
                            ui.horizontal(|ui| {
                                edit_smart = ui.button("Edit sources / rules in Library").clicked();
                                refresh |= ui.button("Refresh").clicked();
                            });
                            Vec::new()
                        }
                    }
                };
                let query = self.dj_browser.search.to_lowercase();
                indices = self.dj_browser.search_cache.filter_music(indices, &query, lib);
                if !matching_smart {
                    ui.weak(format!("{} tracks", indices.len()));
                }
                let base_width = self
                    .dj_browser
                    .columns
                    .columns
                    .iter()
                    .filter(|c| c.visible)
                    .map(|c| c.width + ui.spacing().item_spacing.x)
                    .sum::<f32>()
                    + 120.;
                let extra = (ui.available_width() - base_width - 12.).max(0.);
                let grow = |key: &str| {
                    if key == "title" {
                        extra * 0.65
                    } else if key == "artist" {
                        extra * 0.35
                    } else {
                        0.
                    }
                };
                egui::ScrollArea::horizontal()
                    .id_salt("dj-columns-horizontal")
                    .show(ui, |ui| {
                        let width: f32 = self
                            .dj_browser
                            .columns
                            .columns
                            .iter()
                            .filter(|c| c.visible)
                            .map(|c| c.width + ui.spacing().item_spacing.x)
                            .sum::<f32>()
                            + 120.;
                        ui.set_min_width(width);
                        ui.horizontal(|ui| {
                            crate::track_sort::button(ui,"dj-browser","#","#",28.);
                            for column in self
                                .dj_browser
                                .columns
                                .columns
                                .iter_mut()
                                .filter(|c| c.visible)
                            {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(column.width + grow(&column.key), 24.),
                                    egui::Sense::hover(),
                                );
                                ui.painter_at(rect).text(
                                    rect.left_center(),
                                    egui::Align2::LEFT_CENTER,
                                    track_columns::label(&column.key),
                                    egui::FontId::proportional(14.),
                                    ui.visuals().text_color(),
                                );
                                let clickable=egui::Rect::from_min_max(rect.min,egui::pos2(rect.right()-6.,rect.bottom()));
                                crate::track_sort::header(ui,"dj-browser",&column.key,track_columns::label(&column.key),clickable);
                                let edge = egui::Rect::from_min_max(
                                    egui::pos2(rect.right() - 5., rect.top()),
                                    rect.right_bottom(),
                                );
                                let handle = ui
                                    .interact(
                                        edge,
                                        ui.scope_id().with((&column.key, "resize")),
                                        egui::Sense::drag(),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                                ui.painter().line_segment(
                                    [edge.center_top(), edge.center_bottom()],
                                    egui::Stroke::new(1., ui.visuals().weak_text_color()),
                                );
                                if handle.dragged() {
                                    column.width = (column.width
                                        + ui.input(|i| i.pointer.delta().x))
                                    .clamp(45., 800.);
                                }
                                save_columns |= handle.drag_stopped();
                            }
                            ui.label("Load");
                        });
                        ui.separator();
                        let order=crate::track_sort::rows_with_display(ui.ctx(),"dj-browser",self.dj_browser.refresh_generation,lib,&indices,|track,key| {
     (key=="stems").then(|| {
         let path=amp_core::music_sources::audio_path(&snapshot_root,&track.path);
         self.dj_browser.stem_status.get(&path).map_or("Checking…",|(_,ready)|if *ready {"Complete"} else {"Not prepared"}).to_owned()
     })
 });
                        let indices:Vec<_>=order.iter().map(|row|indices[*row]).collect();
                        egui::ScrollArea::vertical()
                            .id_salt("dj-source-tracks")
                            .max_height((height - if self.rack.six { 110. } else { 155. }).max(34.))
                            .show_rows(ui, 31., indices.len(), |ui, range| {
                                for row in range {
                                    let i = indices[row];
                                    let t = &lib.tracks[i];
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            [28., 28.],
                                            egui::Label::new((row + 1).to_string()),
                                        );
                                        for column in self
                                            .dj_browser
                                            .columns
                                            .columns
                                            .iter()
                                            .filter(|c| c.visible)
                                        {
                                            let value = if column.key == "stems" {
                                                let path = amp_core::music_sources::audio_path(
                                                    &snapshot_root,
                                                    &t.path,
                                                );
                                                let cached = self.dj_browser.stem_status.get(&path);
                                                if cached.is_none() {
                                                    stem_checks.push(path);
                                                }
                                                cached
                                                    .map_or("Checking…", |(_, ready)| {
                                                        if *ready {
                                                            "Complete"
                                                        } else {
                                                            "Not prepared"
                                                        }
                                                    })
                                                    .into()
                                            } else {
                                                track_columns::cell(t, &column.key)
                                            };
                                            let cell_width = column.width + grow(&column.key);
                                            let (rect, response) = ui.allocate_exact_size(
                                                egui::vec2(cell_width, 28.),
                                                egui::Sense::click_and_drag(),
                                            );
                                            let selected = self.dj_browser.selected_path.as_ref()
                                                == Some(&t.path);
                                            if selected
                                                || response.hovered()
                                                || row.is_multiple_of(2)
                                            {
                                                ui.painter().rect_filled(
                                                    rect,
                                                    3.,
                                                    if selected {
                                                        GOLD.gamma_multiply(0.16)
                                                    } else {
                                                        ui.visuals().faint_bg_color
                                                    },
                                                );
                                            }
                                            ui.painter()
                                                .with_clip_rect(rect.intersect(ui.clip_rect()))
                                                .text(
                                                    rect.left_center() + egui::vec2(4., 0.),
                                                    egui::Align2::LEFT_CENTER,
                                                    &value,
                                                    egui::FontId::proportional(14.),
                                                    match (column.key.as_str(), &reference) {
                                                        ("bpm", Some((Some(bpm), _)))
                                                            if t.preparation.bpm.is_some_and(|c| {
                                                                crate::dj_match::bpm_matches(
                                                                    *bpm, c, 0.06,
                                                                )
                                                            }) =>
                                                        {
                                                            match_color
                                                        }
                                                        ("key", Some((_, Some(key))))
                                                            if crate::dj_match::keys_compatible(
                                                                key, &value,
                                                            ) =>
                                                        {
                                                            match_color
                                                        }
                                                        _ => ui.visuals().text_color(),
                                                    },
                                                );
                                            let response = response.on_hover_text(&value);
                                            #[cfg(test)]
                                            if row == 0 && column.key == "title" {
                                                ui.ctx().data_mut(|data| {
                                                    data.insert_temp(
                                                        egui::Id::unique("dj-browser-first-track"),
                                                        (response.interact_rect, response.layer_id),
                                                    )
                                                });
                                            }
                                            {
                                                crate::dragdrop::source(
                                                    &response,
                                                    amp_core::music_sources::audio_path(
                                                        &snapshot_root,
                                                        &t.path,
                                                    ),
                                                );
                                            }
                                            if response.clicked() {
                                                self.dj_browser.selected_path =
                                                    Some(t.path.clone());
                                                self.selected =
                                                    self.library.as_ref().and_then(|library| {
                                                        library
                                                            .tracks
                                                            .iter()
                                                            .position(|track| track.path == t.path)
                                                    });
                                            }
                                            if response.double_clicked() {
                                                load = Some((
                                                    self.dj_browser.destination,
                                                    t.path.clone(),
                                                ));
                                            }
                                            response.context_menu(|ui| {
                                                if ui.button("Genius / lyrics…").clicked(){self.genius.open_for(&t.path);ui.close();}
                                                if ui
                                                    .button("Track details / all metadata…")
                                                    .clicked()
                                                {
                                                    self.dj_browser.details = Some(t.clone());
                                                    ui.close();
                                                }
                                                ui.separator();
                                                ui.label("Request in this live Smart Playlist");
                                                for within in 1..=5 {
                                                    if ui
                                                        .button(format!(
                                                            "Play within {within} songs"
                                                        ))
                                                        .clicked()
                                                    {
                                                        request = Some((
                                                            amp_core::show::song_id(t),
                                                            within,
                                                        ));
                                                        ui.close();
                                                    }
                                                }
                                            });
                                        }
                                        ui.horizontal(|ui| {
                                            ui.set_min_width(68.);
                                            for (deck, label, color) in
                                                [(0, "A", ORANGE), (1, "B", CYAN)]
                                            {
                                                if ui
                                                    .add_sized(
                                                        [30., 24.],
                                                        egui::Button::new(
                                                            egui::RichText::new(label)
                                                                .strong()
                                                                .color(color),
                                                        ),
                                                    )
                                                    .clicked()
                                                {
                                                    self.dj_browser.destination = deck;
                                                    load = Some((deck, t.path.clone()));
                                                }
                                            }
                                        });
                                    });
                                }
                            });
                    });
                let target = ui.add_sized(
                    [ui.available_width(), 24.],
                    egui::Button::new(if self.run.auto {
                        "Drop music here > Auto Mix candidates"
                    } else {
                        "Drop music here > Playlist queue"
                    })
                    .sense(egui::Sense::hover()),
                );
                queue_drop = dragdrop::target(&target, GOLD).or(queue_drop.take());
                if indices.is_empty() && !matching_smart {
                    ui.weak("No tracks in this source. Prepare and edit playlists in AMP Library.");
                }
            });
        });
        if refresh {
            match amp_core::show::Settings::load(&self.root) {
                Ok(settings) => {
                    self.run.settings = settings;
                    for (path, playlist) in &mut self.dj_browser.playlists {
                        if let Ok(saved) = Playlist::load(path, &self.root) {
                            *playlist = saved;
                        }
                    }
                    stem_checks.clear();
                    if let Some(library) = &self.library {
                        self.dj_browser.capture(
                            &self.root,
                            library,
                            &self.run.settings,
                            &self.queue,
                        );
                    }
                    self.status =
                        "DJ list refreshed. Loaded decks and playback are unchanged.".into();
                }
                Err(error) => self.status = format!("Could not refresh DJ list: {error}"),
            }
        }
        if save_columns && let Err(error) = self.dj_browser.columns.save() {
            self.status = format!("Could not save columns: {error}");
        }
        if self.dj_browser.stem_rx.is_none() && !stem_checks.is_empty() {
            stem_checks.sort();
            stem_checks.dedup();
            let (tx, rx) = std::sync::mpsc::channel();
            self.dj_browser.stem_rx = Some(rx);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let result = stem_checks
                    .into_iter()
                    .map(|path| {
                        let ready = stems::ready(&path).is_some();
                        (path, ready)
                    })
                    .collect();
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        }
        if let Some(path) = queue_drop {
            self.add_dropped_to_queue(path);
        }
        if open_playlist
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("AMP playlist", &["json"])
                .pick_file()
        {
            match Playlist::load(&path, &self.root) {
                Ok(list) => {
                    self.dj_browser.playlist = Some(self.dj_browser.upsert_playlist(path, list));
                }
                Err(e) => self.status = e.to_string(),
            }
        }
        if new_playlist {
            self.workspace.pane = 1;
            self.library_open = true;
            if self.dj_browser.source == Source::Smart {
                self.library_page = 1;
                self.show_editor
                    .new_playlist(&self.root, &self.run.settings);
            } else {
                self.library_page = 2;
                self.new_playlist_name = Some(String::new());
            }
        }
        if edit_smart && self.dj_browser.source != Source::Smart {
            self.workspace.pane = 1;
            self.library_open = true;
            self.library_page = 5;
        } else if edit_smart {
            context_edit = Some((
                self.dj_browser.smart.clone(),
                show_editor::PlaylistAction::Edit,
            ));
        }
        if let Some((id, action)) = context_edit {
            self.smart_playlist_action(ui, &id, action);
        }
        if load_smart {
            self.use_browser_smart_source();
        }
        if let Some((song, within)) = request
            && let Err(error) = self.execute_control(control::Action::RequestSong { song, within })
        {
            self.status = error;
        }
        if let Some((deck, track_path)) = load {
            self.selected = self.library.as_ref().and_then(|library| {
                library
                    .tracks
                    .iter()
                    .position(|track| track.path == track_path)
            });
            let path = amp_core::music_sources::audio_path(&snapshot_root, &track_path);
            if let Err(error) = self.safe_load_path(self.rack.live[deck], path, None) {
                self.status = error;
            }
            self.dj_tab = 0;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playlist_aliases_do_not_merge_distinct_case_sensitive_files() {
        assert_ne!(
            playlist_key(Path::new(r"\\nas\share\music\A.json")),
            playlist_key(Path::new(r"\\NAS\SHARE\music\a.json"))
        );
        assert_ne!(
            playlist_key(Path::new("/music/A.json")),
            playlist_key(Path::new("/music/a.json"))
        );
        assert_ne!(
            playlist_key(Path::new(r"C:\Music\p.json")),
            playlist_key(Path::new(r"c:\Music2\p.json"))
        );
        assert_eq!(
            playlist_key(Path::new(r"\\?\C:\Music\p.json")),
            playlist_key(Path::new("c:/Music/p.json"))
        );
        assert_eq!(playlist_key(Path::new(r"\\?\")), "");
    }
    #[test]
    fn aliased_playlist_sync_keeps_a_newer_revision_and_song_order() {
        let mut browser = Browser::default();
        let fresh = Playlist {
            song_references: Vec::new(),
            version: 1,
            name: "Same name".into(),
            tracks: vec!["b.mp3".into(), "a.mp3".into(), "b.mp3".into()],
            companion_available: false,
            sync: Some(amp_core::coordination::Revision {
                library_id: "library".into(),
                revision: 5,
                ..Default::default()
            }),
        };
        browser.upsert_playlist(
            PathBuf::from(r"\\?\UNC\nas\share\music\one.json"),
            fresh.clone(),
        );
        let mut stale = fresh.clone();
        stale.sync.as_mut().unwrap().revision = 4;
        stale.tracks.clear();
        browser.upsert_playlist(PathBuf::from(r"\\NAS\SHARE\music\one.json"), stale);
        assert_eq!(browser.playlists.len(), 1);
        assert_eq!(browser.playlists[0].1.tracks, fresh.tracks);
        browser.upsert_playlist(PathBuf::from(r"\\nas\share\music\two.json"), fresh);
        assert_eq!(
            browser.playlists.len(),
            2,
            "same title is not the same saved playlist"
        );
    }

    #[test]
    fn saved_sync_updates_the_existing_windows_playlist_card() {
        let mut browser = Browser::default();
        let old = Playlist {
            song_references: Vec::new(),
            version: 1,
            name: "Kitty".into(),
            tracks: vec!["old.mp3".into()],
            companion_available: false,
            sync: None,
        };
        browser.playlists.push((
            PathBuf::from(r"\\?\UNC\HomeNas\Shared\media\music\ampdj\playlists\kitty.json"),
            old.clone(),
        ));
        browser.playlist = Some(0);
        let mut fresh = old;
        fresh.tracks = vec!["new.mp3".into()];
        browser.refresh_sync_saved(
            crate::playlist_sync::SavedView {
                settings: None,
                normal: vec![(
                    PathBuf::from(r"\\HOMENAS\Shared\media\music\ampdj\playlists\kitty.json"),
                    fresh,
                )],
            },
            &mut amp_core::show::Settings::default(),
            &mut crate::show_editor::Editor::default(),
        );
        assert_eq!(
            browser.playlists.len(),
            1,
            "one saved playlist must produce one card across scan/sync path spellings"
        );
        assert_eq!(
            browser.playlists[0].1.tracks,
            vec![PathBuf::from("new.mp3")]
        );
        assert_eq!(browser.playlist, Some(0));
    }

    #[test]
    fn rejected_browser_smart_source_keeps_the_active_choice() {
        let mut player = Player {
            library: Some(Library {
                tracks: Vec::new(),
                tree: Folder {
                    name: "music".into(),
                    folders: Vec::new(),
                    tracks: Vec::new(),
                },
            }),
            ..Default::default()
        };
        let current = player.run.settings.playlists[0].clone();
        player.run.choice = current.id.clone();
        player.run.playlist = Some(current.id.clone());
        player.run.profile = Some(current.clone());
        player.run.auto = true;
        let mut rejected = current.clone();
        rejected.id = "empty-source".into();
        rejected.name = "Empty source".into();
        player.dj_browser.smart = rejected.id.clone();
        player.run.settings.playlists.push(rejected);

        player.use_browser_smart_source();

        assert!(
            player.status.contains("no matching songs"),
            "{}",
            player.status
        );
        assert_eq!(player.run.choice, current.id);
        assert_eq!(player.run.playlist.as_deref(), Some(current.id.as_str()));
        assert_eq!(player.run.profile.as_ref().unwrap().id, current.id);
        assert!(player.run.auto);
        assert!(player.audio.is_none());
    }

    #[test]
    fn browser_smart_source_reports_matches_without_starting_manual_decks() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("song.mp3"), b"fixture").unwrap();
        let mut player = Player {
            root: root.path().into(),
            library: Some(amp_core::scan(root.path()).unwrap()),
            ..Default::default()
        };
        let mut profile = player.run.settings.playlists[0].clone();
        profile.id = "edm".into();
        profile.name = "EDM".into();
        player.run.settings.playlists = vec![profile];
        player.dj_browser.smart = "edm".into();
        player.run.choice = "previous-source".into();
        let previous_pair = player.rack.live;

        player.use_browser_smart_source();

        assert_eq!(player.run.choice, "edm");
        assert_eq!(player.run.playlist.as_deref(), Some("edm"));
        assert_eq!(player.run.profile.as_ref().unwrap().name, "EDM");
        assert!(!player.run.auto);
        assert!(player.audio.is_none());
        assert_eq!(player.rack.live, previous_pair);
        assert_eq!(
            player.status,
            "EDM selected for Auto Mix (1 matching track). Turn Auto Mix ON to load and play its songs."
        );
    }

    #[test]
    fn smart_membership_reuses_matches_and_invalidates_rules_and_analysis() {
        let mut profile = amp_core::show::Settings::default().playlists.remove(0);
        profile.genres = vec!["Rock".into()];
        let mut library = std::sync::Arc::new(Library {
            tracks: (0..14000)
                .map(|index| {
                    let mut preparation = amp_core::Preparation::default();
                    preparation.extensions.insert(
                        "genre".into(),
                        serde_json::json!(if index % 2 == 0 { "Rock" } else { "R&B" }),
                    );
                    amp_core::Track {
                        path: format!("songs/{index}.mp3").into(),
                        title: format!("Track {index}"),
                        preparation,
                    }
                })
                .collect(),
            tree: Folder {
                name: "Music".into(),
                folders: vec![],
                tracks: vec![],
            },
        });
        fn wait(
            cache: &mut Membership,
            p: &amp_core::show::SmartPlaylist,
            l: &std::sync::Arc<Library>,
            g: u64,
        ) -> Vec<usize> {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                if let Some(indices) = cache.indices(p, l, g) {
                    return indices;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "membership worker timed out"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let mut cache = Membership::default();
        assert!(cache.indices(&profile, &library, 1).is_none());
        let matched = wait(&mut cache, &profile, &library, 1);
        assert_eq!(matched.len(), 7000);
        assert!(matched.iter().all(|i| i % 2 == 0));
        assert!(cache.job.is_none());
        assert_eq!(cache.indices(&profile, &library, 1), Some(matched));
        assert!(cache.job.is_none(), "redraw must reuse matching results");
        profile.genres = vec!["R&B".into()];
        assert!(
            cache.indices(&profile, &library, 1).is_none(),
            "do not show previous rules' rows"
        );
        assert!(
            wait(&mut cache, &profile, &library, 1)
                .iter()
                .all(|i| i % 2 == 1)
        );
        std::sync::Arc::make_mut(&mut library).tracks[0]
            .preparation
            .extensions
            .insert("genre".into(), serde_json::json!("R&B"));
        assert!(cache.indices(&profile, &library, 2).is_none());
        assert_eq!(wait(&mut cache, &profile, &library, 2).len(), 7001);
    }

    #[test]
    fn saved_names_update_without_changing_frozen_rules_and_handoff_reveals_new_ids() {
        let library = Library {
            tracks: vec![],
            tree: Folder {
                name: "Fixture".into(),
                folders: vec![],
                tracks: vec![],
            },
        };
        let mut saved = amp_core::show::Settings::default();
        let mut browser = Browser::default();
        browser.capture(Path::new("fixture"), &library, &saved, &[]);
        let frozen = browser.settings_snapshot.as_ref().unwrap().playlists[0].clone();
        saved.playlists[0].name = "Renamed saved playlist".into();
        saved.playlists[0].target_energy = Some(9.);
        assert_eq!(
            smart_playlist_name(&frozen, &saved),
            "Renamed saved playlist"
        );
        assert_eq!(
            browser.settings_snapshot.as_ref().unwrap().playlists[0].target_energy,
            frozen.target_energy
        );
        let mut new = frozen.clone();
        new.id = "brand-new-saved-id".into();
        new.name = "New playlist".into();
        saved.playlists.push(new.clone());
        browser.select_saved_smart(&new.id, Path::new("fixture"), &library, &saved, &[]);
        assert_eq!(browser.selected_smart(), Some(new.id.as_str()));
        assert!(
            browser
                .settings_snapshot
                .as_ref()
                .unwrap()
                .playlists
                .iter()
                .any(|p| p.id == new.id)
        );
        saved.playlists.retain(|p| p.id != frozen.id);
        assert_eq!(smart_playlist_name(&frozen, &saved), frozen.name);
    }

    #[test]
    fn displayed_snapshot_stays_fixed_until_explicit_refresh_and_keeps_paths() {
        let mut library = Library {
            tracks: vec![amp_core::Track {
                path: "a.mp3".into(),
                title: "Original".into(),
                preparation: Default::default(),
            }],
            tree: Folder {
                name: "Music".into(),
                folders: vec![],
                tracks: vec![0],
            },
        };
        let mut settings = amp_core::show::Settings::default();
        let mut second = library.tracks[0].clone();
        second.path = "b.mp3".into();
        second.title = "Second".into();
        library.tracks.push(second);
        let mut browser = Browser::default();
        browser.capture(Path::new("music"), &library, &settings, &[0]);
        assert_eq!(
            browser
                .search_cache
                .filter(vec![0, 1], "original", browser.snapshot.as_ref().unwrap()),
            vec![0]
        );
        let generation = browser.refresh_generation;
        let profile = settings.playlists[0].clone();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if browser
                .membership
                .indices(&profile, browser.snapshot.as_ref().unwrap(), generation)
                .is_some()
            {
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        library.tracks[0].title = "Changed by analysis".into();
        settings.playlists[0].name = "Changed rules".into();
        library.tracks.reverse();
        assert_eq!(
            browser.snapshot.as_ref().unwrap().tracks[0].title,
            "Original"
        );
        assert_ne!(
            browser.settings_snapshot.as_ref().unwrap().playlists[0].name,
            settings.playlists[0].name
        );
        assert_eq!(
            browser
                .search_cache
                .filter(vec![0, 1], "original", browser.snapshot.as_ref().unwrap()),
            vec![0],
            "Search must remain stable until explicit refresh"
        );
        for _ in 0..5 {
            assert!(
                browser
                    .membership
                    .indices(&profile, browser.snapshot.as_ref().unwrap(), generation)
                    .is_some()
            );
            assert!(browser.membership.job.is_none());
        }
        browser.capture(Path::new("music"), &library, &settings, &[]);
        assert!(
            browser
                .search_cache
                .filter(vec![0, 1], "original", browser.snapshot.as_ref().unwrap())
                .is_empty()
        );
        assert_eq!(
            browser
                .search_cache
                .filter(vec![0, 1], "analysis", browser.snapshot.as_ref().unwrap()),
            vec![1]
        );
        assert_eq!(browser.path_index.get(Path::new("a.mp3")), Some(&1));
        assert_eq!(browser.refresh_generation, generation + 1);
        assert_eq!(
            browser.snapshot.as_ref().unwrap().tracks[1].title,
            "Changed by analysis"
        );
        assert_eq!(
            browser.snapshot.as_ref().unwrap().tracks[1].path,
            PathBuf::from("a.mp3")
        );
        assert!(browser.queue_snapshot.is_empty());
    }
    #[test]
    fn saved_playlist_keeps_order_and_duplicates_without_changing_library() {
        let library = Library {
            tracks: vec![
                amp_core::Track {
                    path: "a.mp3".into(),
                    title: "A".into(),
                    preparation: Default::default(),
                },
                amp_core::Track {
                    path: "b.mp3".into(),
                    title: "B".into(),
                    preparation: Default::default(),
                },
            ],
            tree: Folder {
                name: "Music".into(),
                folders: vec![],
                tracks: vec![0, 1],
            },
        };
        let playlist = Playlist {
            song_references: Vec::new(),
            companion_available: false,
            sync: None,
            version: 1,
            name: "Show".into(),
            tracks: vec!["b.mp3".into(), "a.mp3".into(), "b.mp3".into()],
        };
        assert_eq!(
            playlist_indices(&track_positions(&library), &playlist),
            vec![1, 0, 1]
        );
        assert_eq!(library.tracks[0].title, "A");
    }
}

impl Player {
    /// Explicit Player queue operations never pass through the DJ request queue.
    fn queue_player_source(&mut self, indices: Vec<usize>, replace: bool) -> Result<(), String> {
        if indices.is_empty() {
            return Err("No matching songs in this source; your queue is unchanged".into());
        }
        let library = self
            .library
            .as_ref()
            .ok_or("Connect your music library first")?;
        if indices.iter().any(|i| *i >= library.tracks.len()) {
            return Err("Library changed; refresh this source before queueing".into());
        }
        let count = indices.len();
        if replace {
            self.queue = indices;
        } else {
            self.queue.extend(indices);
        }
        self.queue_selected = None;
        self.player_sequence.smart = None;
        self.player_sequence.explicit_regular = true;
        self.status = format!("Added {count} songs to Player queue; current playback unchanged");
        Ok(())
    }
    pub(super) fn player_library_ui(&mut self, ui: &mut egui::Ui) {
        let height = ui.available_height().max(160.);
        let mut refresh = false;
        let mut add = Vec::new();
        let mut replace = false;
        let mut play = false;
        let mut play_one = None;
        let mut smart = None;
        let Some(library) = &self.library else {
            ui.label("Connect your music library in Library first.");
            return;
        };
        let browser = &mut self.workspace.player_browser;
        if browser.snapshot.is_none()
            || browser.snapshot_root != self.root
            || browser
                .snapshot
                .as_ref()
                .is_some_and(|l| l.tracks.len() != library.tracks.len())
        {
            browser.capture(&self.root, library, &self.run.settings, &self.queue);
        }
        let library = browser.snapshot.clone().unwrap();
        skin::panel(ui, false, |ui| {
            ui.set_width(ui.available_width() - 16.);
            ui.set_min_height(height - 24.);
            ui.horizontal(|ui| {
                ui.heading("Library");
                refresh = ui.button("Refresh").clicked();
            });
            ui.horizontal_wrapped(|ui| {
                for (source, label) in [
                    (Source::Folders, "Folders"),
                    (Source::Playlists, "Playlists"),
                    (Source::Smart, "Smart Playlists"),
                ] {
                    if ui
                        .selectable_value(&mut browser.source, source, label)
                        .clicked()
                    {
                        browser.selected_path = None;
                    }
                }
            });
            ui.add(
                egui::TextEdit::singleline(&mut browser.search)
                    .hint_text("Filter title, artist, album or genre")
                    .desired_width(ui.available_width()),
            );
            let list_height = (height - 150.).max(90.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(160., list_height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(160.);
                        egui::ScrollArea::vertical()
                            .id_salt("player-sources")
                            .max_height(list_height)
                            .show(ui, |ui| match browser.source {
                                Source::Folders => {
                                    if ui
                                        .selectable_label(
                                            browser.folder.as_os_str().is_empty(),
                                            "All music",
                                        )
                                        .clicked()
                                    {
                                        browser.folder.clear();
                                    }
                                    Self::folder_tree(
                                        ui,
                                        &library.tree,
                                        Path::new(""),
                                        &mut browser.folder,
                                    );
                                }
                                Source::Playlists => {
                                    if self.dj_browser.playlists.is_empty() {
                                        ui.weak("No saved playlists yet.");
                                    }
                                    for (i, (_, playlist)) in
                                        self.dj_browser.playlists.iter().enumerate()
                                    {
                                        ui.selectable_value(
                                            &mut browser.playlist,
                                            Some(i),
                                            &playlist.name,
                                        );
                                    }
                                }
                                Source::Smart => {
                                    for profile in &self.run.settings.playlists {
                                        ui.selectable_value(
                                            &mut browser.smart,
                                            profile.id.clone(),
                                            smart_playlist_name(profile, &self.run.settings),
                                        );
                                    }
                                }
                            });
                    },
                );
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    let mut pending = false;
                    let indices = match browser.source {
                        Source::Folders => library
                            .tracks
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| t.path.starts_with(&browser.folder))
                            .map(|(i, _)| i)
                            .collect(),
                        Source::Playlists => browser
                            .playlist
                            .and_then(|i| self.dj_browser.playlists.get(i))
                            .map(|(_, p)| playlist_indices(&browser.path_index, p))
                            .unwrap_or_default(),
                        Source::Smart => {
                            smart = self
                                .run
                                .settings
                                .playlists
                                .iter()
                                .find(|p| p.id == browser.smart)
                                .cloned();
                            smart
                                .as_ref()
                                .and_then(|p| {
                                    browser.membership.indices(
                                        p,
                                        &library,
                                        browser.refresh_generation,
                                    )
                                })
                                .unwrap_or_else(|| {
                                    pending = smart.is_some();
                                    Vec::new()
                                })
                        }
                    };
                    let indices = browser.search_cache.filter(
                        indices,
                        &browser.search.to_lowercase(),
                        &library,
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} songs", indices.len()));
                        if ui
                            .add_enabled(!indices.is_empty(), egui::Button::new("Queue Source"))
                            .on_hover_text(
                                "Append all matching songs without interrupting playback",
                            )
                            .clicked()
                        {
                            add = indices.clone();
                        }
                        if ui
                            .add_enabled(!indices.is_empty(), egui::Button::new("Play Source"))
                            .clicked()
                        {
                            add = indices.clone();
                            replace = true;
                            play = true;
                        }
                    });
                    if pending {
                        ui.spinner();
                        ui.label("Matching saved Smart Playlist rules…");
                        ui.ctx().request_repaint_after(Duration::from_millis(30));
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("player-source-tracks")
                        .max_height((list_height - 45.).max(60.))
                        .show_rows(ui, 30., indices.len(), |ui, range| {
                            for row in range {
                                let index = indices[row];
                                let track = &library.tracks[index];
                                ui.horizontal(|ui| {
                                    if ui.small_button("+").on_hover_text("Add to Queue").clicked()
                                    {
                                        add = vec![index];
                                    }
                                    let response = ui.add_sized(
                                        [ui.available_width(), 28.],
                                        egui::Button::new(&track.title).truncate().selected(
                                            browser.selected_path.as_ref() == Some(&track.path),
                                        ),
                                    );
                                    if response.clicked() {
                                        browser.selected_path = Some(track.path.clone());
                                    }
                                    if response.double_clicked() {
                                        play_one = Some(index);
                                    }
                                    response.context_menu(|ui| {
                                        if ui.button("Genius / lyrics…").clicked() {
                                            self.genius.open_for(&track.path);
                                            ui.close();
                                        }
                                        if ui.button("Play").clicked() {
                                            play_one = Some(index);
                                            ui.close();
                                        }
                                        if ui.button("Add to Queue").clicked() {
                                            add = vec![index];
                                            ui.close();
                                        }
                                    });
                                });
                            }
                        });
                    if !pending && indices.is_empty() {
                        ui.weak("Choose a source, or clear the search to find music.");
                    }
                });
            });
        });
        if refresh && let Some(library) = &self.library {
            self.workspace.player_browser.capture(
                &self.root,
                library,
                &self.run.settings,
                &self.queue,
            );
        }
        if !self.workspace.player_browser.search.trim().is_empty() {
            smart = None;
        }
        if add.is_empty() && play_one.is_none() {
            return;
        }
        // A scan can replace or reorder the active index while this browser is open.
        let current = self
            .library
            .as_ref()
            .map(track_positions)
            .unwrap_or_default();
        if !add.is_empty() {
            let resolved: Option<Vec<usize>> = add
                .iter()
                .map(|i| {
                    library
                        .tracks
                        .get(*i)
                        .and_then(|track| current.get(&track.path).copied())
                })
                .collect();
            let Some(add) = resolved else {
                self.status = "Library changed; click Refresh before queueing this source".into();
                return;
            };
            if let Err(error) = self.queue_player_source(add, replace) {
                self.status = error;
            } else if play {
                let index = self.queue.remove(0);
                self.play(0, index);
                self.player_sequence.smart = smart;
                self.player_sequence.recent.clear();
                self.player_sequence.failed.clear();
                if let Some(track) = self.loaded_track(0) {
                    self.player_sequence
                        .recent
                        .push(amp_core::show::song_id(track));
                }
                self.auto = true;
            }
        }
        if let Some(index) = play_one
            .and_then(|i| library.tracks.get(i))
            .and_then(|track| current.get(&track.path).copied())
        {
            self.play(0, index);
        }
    }
}

#[cfg(test)]
mod player_queue_tests {
    use super::*;
    fn player() -> Player {
        let mut library = Library {
            tracks: Vec::new(),
            tree: Folder {
                name: "Music".into(),
                folders: Vec::new(),
                tracks: Vec::new(),
            },
        };
        for name in ["one", "two", "three"] {
            library.tracks.push(amp_core::Track {
                path: format!("{name}.mp3").into(),
                title: name.into(),
                preparation: Default::default(),
            });
        }
        Player {
            library: Some(library),
            queue: vec![2],
            loaded: [Some(1), None, None, None, None, None],
            ..Default::default()
        }
    }
    #[test]
    fn append_and_replace_queue_preserve_playback_and_source_order() {
        let mut p = player();
        let owner = p.playback_owner;
        p.queue_player_source(vec![0, 1], false).unwrap();
        assert_eq!(p.queue, vec![2, 0, 1]);
        p.queue_player_source(vec![1, 0], true).unwrap();
        assert_eq!(p.queue, vec![1, 0]);
        assert_eq!(p.loaded[0], Some(1));
        assert_eq!(p.playback_owner, owner);
        assert!(p.audio.is_none());
    }
    #[test]
    fn empty_or_stale_source_never_clears_existing_queue() {
        let mut p = player();
        assert!(p.queue_player_source(Vec::new(), true).is_err());
        assert_eq!(p.queue, vec![2]);
        assert!(p.queue_player_source(vec![0, 99], true).is_err());
        assert_eq!(p.queue, vec![2]);
    }
}

#[cfg(test)]
mod identity_inventory_tests {
    use super::*;
    #[test]
    fn rollback_inventory_removes_later_playlists_and_stale_selection() {
        let playlist = |name: &str| {
            serde_json::from_value::<Playlist>(
                serde_json::json!({"version":1,"name":name,"tracks":[]}),
            )
            .unwrap()
        };
        let mut browser = Browser {
            playlists: vec![
                (PathBuf::from("before.json"), playlist("Before")),
                (PathBuf::from("later.json"), playlist("Later")),
            ],
            playlist: Some(1),
            ..Default::default()
        };
        browser.replace_library_playlists(vec![(PathBuf::from("before.json"), playlist("Before"))]);
        assert_eq!(browser.playlists.len(), 1);
        assert_eq!(browser.playlists[0].1.name, "Before");
        assert_eq!(browser.playlist, None);
    }
}
