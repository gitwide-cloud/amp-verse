#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use amp_core::{Folder, Library, Playlist};
use eframe::egui::{self, RichText};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};
mod addon_root;
mod addons;
mod app_update;
mod audio_output;
mod cast;
mod cast_events;
mod catalog_export;
mod control;
mod controllers;
mod crossfade_settings;
mod deck_advisory;
mod deck_rack;
mod dj_browser;
#[path = "mixer.rs"]
mod dj_engine;
mod dj_mixer;
mod dj_settings;
mod dlna;
mod docking;
mod dragdrop;
mod engine;
mod engine_download;
mod genre_picker;
mod google_cast;
mod grid_editor;
mod hot_cues;
mod icons;
mod identity_trial;
mod key_lock;
mod lab;
mod lab_audio;
mod lab_editor;
mod library_cache;
mod library_organizer;
mod library_search;
mod live_mix;
mod manual_load;
mod manual_mix_info;
mod mashup;
mod media_lookup;
mod mix_schedule;
mod mode_reload;
mod onnx_stem_stream;
mod onnx_stem_worker;
mod output_admission;
mod playlist_stem_prep;
mod plugin_import;
mod prepared_stem_cache;
mod prepared_stem_playback;
mod receiver_process;
mod startup_index;
mod station_receiver;
mod stem_capability;
mod third_party;
use dj_engine as mixer;
#[path = "performance.rs"]
mod dj_logic;
mod genius;
mod mini_player;
mod module_runtime;
mod monitor;
mod music_scenes;
mod organized_library;
mod song_lookup;
mod song_lookup_ui;
use dj_logic as performance;
pub mod library_assets;
mod library_cache_admission;
mod library_commit_publisher;
mod library_events;
mod library_remote;
mod library_remote_player;
mod loudness_settings;
mod playback_owner;
mod player_sequence;
mod playlist_sync;
mod playlist_sync_secret;
mod podcast_cache;
mod podcast_plugin;
mod podcasts;
mod preparation_speed;
mod preparer;
mod quick_settings;
mod receiver_settings;
mod remote_access;
mod remote_catalog;
mod remote_devices;
mod remote_subscription;
mod resources;
mod sample_editor;
mod sample_library;
mod sampler;
mod saved_servers;
mod scrolling_text;
mod seasonal_lookup;
mod section_controls;
mod session;
mod show_editor;
mod side_deck;
mod skin;
mod smart_actions;
mod smart_filter_ui;
mod smart_preview;
#[cfg(test)]
mod station_download;
mod structure_analysis;
mod transcription;
mod ui_capture_fixture;
use dj_engine::stems;
mod theme;
mod track_columns;
mod track_sort;
mod transition_controls;
mod transition_reports;
mod transition_styles;
#[allow(dead_code)] // Shared implementation also used by the standalone installer binary.
mod update_package;
mod v1_profile;
mod waveform;
mod window_layout;
mod workspace;
use skin::{CYAN, GOLD, ORANGE};

fn player_on_top_path() -> Option<PathBuf> {
    theme::settings_path().map(|path| path.with_file_name("player-on-top.txt"))
}
fn load_player_on_top() -> bool {
    player_on_top_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .is_some_and(|value| value.trim() == "true")
}
fn save_player_on_top(enabled: bool) -> std::io::Result<()> {
    use std::io::Write;
    let path =
        player_on_top_path().ok_or_else(|| std::io::Error::other("Settings folder unavailable"))?;
    let directory = path
        .parent()
        .ok_or_else(|| std::io::Error::other("Settings folder unavailable"))?;
    std::fs::create_dir_all(directory)?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    file.write_all(if enabled { b"true" } else { b"false" })?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn library_preference() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".config")
        })
        .join("amp-verse/music-root.txt")
}
fn app_icon() -> std::sync::Arc<egui::IconData> {
    static ICON: std::sync::OnceLock<std::sync::Arc<egui::IconData>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        std::sync::Arc::new(
            eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/amp-verse-icon.png"))
                .expect("Bundled AMP Verse icon must be valid PNG"),
        )
    })
    .clone()
}

fn capture(ctx: &egui::Context, path: PathBuf) {
    use eframe::icon_data::IconDataExt;
    let context = ctx.clone();
    ctx.request_screenshot(move |image| {
        let icon = egui::IconData {
            width: image.size[0] as u32,
            height: image.size[1] as u32,
            rgba: image.pixels.iter().flat_map(|c| c.to_array()).collect(),
        };
        if let Ok(bytes) = icon.to_png_bytes() {
            let _ = std::fs::write(path, bytes);
        }
        context.send_viewport_cmd(egui::ViewportCommand::Close);
    });
}

struct Player {
    output_admission: std::sync::Arc<output_admission::Gate>,
    workspace: workspace::Workspace,
    mini: mini_player::State,
    playback_owner: playback_owner::Owner,
    player_sequence: player_sequence::Sequence,
    rack: deck_rack::Rack,
    recovery: session::Recovery,
    root: PathBuf,
    library: Option<Library>,
    library_generation: u64,
    source_roots: Vec<amp_core::music_sources::Source>,
    organizer: library_organizer::Organizer,
    identity_trial: identity_trial::Panel,
    outputs: module_runtime::Module<audio_output::Panel>,
    lookup: module_runtime::Module<media_lookup::Lookup>,
    seasonal_lookup: module_runtime::Module<seasonal_lookup::Lookup>,
    catalog_export: module_runtime::Module<catalog_export::Panel>,
    podcasts: module_runtime::Module<podcasts::Podcasts>,
    transcription: module_runtime::Module<transcription::Panel>,
    auto_dj_controls: bool,
    scan: Option<mpsc::Receiver<Result<library_cache::Snapshot, String>>>,
    last_scan: std::time::Instant,
    analyze_after_scan: bool,
    analysis_scan: Option<mpsc::Receiver<Result<Library, String>>>,
    selected: Option<usize>,
    folder: PathBuf,
    search: String,
    library_builder: organized_library::LibraryBuilder,
    genius: genius::Panel,
    audio: Option<mixer::Engine>,
    sampler: sampler::Sampler,
    sample_library: sample_library::Browser,
    live_mix: Option<live_mix::Broadcast>,
    right_sampler: sampler::Sampler,
    right_sample_audio: Option<mixer::Engine>,
    sides: [side_deck::SideDeck; 2],
    pending_load: [Option<(PathBuf, Option<f64>)>; 6],
    loaded_origin: [Option<PathBuf>; 6],
    dj_browser: dj_browser::Browser,
    dj_tab: usize,
    dj_library_hidden: bool,
    dj_cues: [bool; 6],
    player_mode: u8,
    player_on_top: bool,
    run: performance::Run,
    reports: transition_reports::Reports,
    show_editor: show_editor::Editor,
    playlist_sync: playlist_sync::Client,
    server_library: library_remote::Remote,
    library_commit_publisher: library_commit_publisher::Publisher,
    server_library_window: bool,
    remote_loads: [Option<library_remote_player::RemoteLoad>; 6],
    remote_intent: [u64; 6],
    remote_dj_load: Option<library_remote_player::RemoteDjLoad>,
    smart_preview: smart_preview::Preview,
    control: Option<control::Control>,
    control_attempted: bool,
    control_start: Option<mpsc::Receiver<remote_catalog::Startup>>,
    control_restart: Option<std::time::Instant>,
    control_status: String,
    control_bind: String,
    control_password: String,
    catalog_updated: std::time::Instant,
    remote_catalog: remote_catalog::Cache,
    remote_devices: remote_devices::Dashboard,
    cast_remote: bool,
    remote_lease: remote_devices::Lease,
    last_master: u8,
    waveforms: [waveform::Lane; 6],
    wave_span: f64,
    pitch: [f32; 6],
    channel_gain: [f32; 6],
    fader: f32,
    fade_seconds: f32,
    jog_resume: [Option<(bool, egui::ViewportId)>; 6],
    jog_angle: [f32; 6],
    jog_target: [f64; 6],
    jog_auto: [bool; 6],
    mixer_panel: dj_mixer::Panel,
    controllers: module_runtime::Module<controllers::Panel>,
    stem_panel: stems::Panel,
    eq_open: bool,
    fx_open: bool,
    eq: [[f32; 3]; 6],
    filter: [f32; 6],
    loaded: [Option<usize>; 6],
    loaded_snapshot: [Option<amp_core::Track>; 6],
    playing: [bool; 6],
    volume: u8,
    new_playlist_name: Option<String>,
    playlist_snapshot: Option<(PathBuf, Playlist)>,
    playlist_preview: organized_library::PlaylistPreview,
    queue: Vec<usize>,
    queue_selected: Option<usize>,
    auto: bool,
    shuffle: bool,
    repeat_one: bool,
    library_open: bool,
    library_page: usize,
    playback_history: Vec<(usize, String)>,
    layout: window_layout::Layout,
    preview_wave: waveform::Lane,
    dj_open: bool,
    lab_open: bool,
    lab: module_runtime::Module<lab::Arrangement>,
    preparer: preparer::Preparer,
    addons_open: bool,
    cast_open: bool,
    cast: module_runtime::Module<cast::Dashboard>,
    addons: addons::Manager,
    status: String,
    screenshot_frames: u32,
    dock_frames: u32,
    screenshot_view: String,
}
impl Default for Player {
    fn default() -> Self {
        let root = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .or_else(startup_index::main_root)
            .or_else(|| {
                std::fs::read_to_string(library_preference())
                    .ok()
                    .map(|s| PathBuf::from(s.trim()))
            })
            .unwrap_or_default();
        let source_roots = startup_index::sources(&root);
        Self {
            output_admission: Default::default(),
            workspace: Default::default(),
            mini: Default::default(),
            playback_owner: Default::default(),
            player_sequence: Default::default(),
            rack: Default::default(),
            recovery: Default::default(),
            root,
            library: None,
            library_generation: 0,
            source_roots,
            organizer: Default::default(),
            identity_trial: Default::default(),
            outputs: Default::default(),
            lookup: Default::default(),
            seasonal_lookup: Default::default(),
            catalog_export: Default::default(),
            podcasts: Default::default(),
            transcription: Default::default(),
            auto_dj_controls: false,
            scan: None,
            last_scan: std::time::Instant::now(),
            analyze_after_scan: false,
            analysis_scan: None,
            selected: None,
            folder: PathBuf::new(),
            search: String::new(),
            library_builder: Default::default(),
            genius: Default::default(),
            audio: None,
            sampler: Default::default(),
            sample_library: Default::default(),
            live_mix: None,
            right_sampler: sampler::Sampler::separate_bank("sampler-right.json"),
            right_sample_audio: None,
            sides: [side_deck::SideDeck::new(0), side_deck::SideDeck::new(1)],
            pending_load: Default::default(),
            loaded_origin: Default::default(),
            dj_browser: Default::default(),
            dj_tab: 0,
            dj_library_hidden: false,
            dj_cues: [false; 6],
            player_mode: 0,
            player_on_top: load_player_on_top(),
            run: Default::default(),
            reports: Default::default(),
            show_editor: Default::default(),
            playlist_sync: Default::default(),
            server_library: Default::default(),
            library_commit_publisher: Default::default(),
            server_library_window: false,
            remote_loads: Default::default(),
            remote_intent: [0; 6],
            remote_dj_load: None,
            smart_preview: Default::default(),
            control: None,
            control_attempted: false,
            control_start: None,
            control_restart: None,
            control_status: "Show control starting…".into(),
            control_bind: std::env::var("AMP_CONTROL_BIND")
                .unwrap_or_else(|_| "0.0.0.0:8790".into()),
            control_password: std::env::var("AMP_CONTROL_PASSWORD").unwrap_or_default(),
            catalog_updated: std::time::Instant::now() - std::time::Duration::from_secs(3),
            remote_catalog: Default::default(),
            remote_devices: Default::default(),
            cast_remote: false,
            remote_lease: Default::default(),
            last_master: 75,
            waveforms: Default::default(),
            wave_span: 16.,
            pitch: [0.; 6],
            channel_gain: [1.; 6],
            fader: 0.,
            fade_seconds: crossfade_settings::load(),
            jog_resume: [None; 6],
            jog_angle: [0.; 6],
            jog_target: [0.; 6],
            jog_auto: [false; 6],
            mixer_panel: Default::default(),
            controllers: Default::default(),
            stem_panel: Default::default(),
            eq_open: false,
            fx_open: false,
            eq: [[0.; 3]; 6],
            filter: [22000.; 6],
            loaded: [None; 6],
            loaded_snapshot: Default::default(),
            playing: [false; 6],
            volume: 75,
            new_playlist_name: None,
            playlist_snapshot: None,
            playlist_preview: Default::default(),
            queue: vec![],
            queue_selected: None,
            auto: false,
            shuffle: false,
            repeat_one: false,
            layout: if std::env::var_os("AMP_DOCK_SMOKE").is_some() {
                window_layout::Layout { parent: [None; 6] }
            } else {
                Default::default()
            },
            preview_wave: Default::default(),
            library_page: 0,
            playback_history: Vec::new(),
            library_open: std::env::var_os("AMP_SCREENSHOT_VIEW").is_none()
                || std::env::var_os("AMP_DOCK_SMOKE").is_some()
                || std::env::var("AMP_SCREENSHOT_VIEW").is_ok_and(|s| s == "combined"),
            dj_open: false,
            lab_open: false,
            lab: Default::default(),
            preparer: preparer::Preparer::default(),
            addons_open: false,
            cast_open: false,
            cast: Default::default(),
            addons: addons::Manager::default(),
            status: "Choose your music folder in Library".into(),
            screenshot_frames: 0,
            dock_frames: 0,
            screenshot_view: std::env::var("AMP_SCREENSHOT_VIEW").unwrap_or_default(),
        }
    }
}
fn player_window_size(current: Option<egui::Vec2>, expanded: bool) -> egui::Vec2 {
    let current = current.unwrap_or(egui::vec2(1100., 170.));
    if expanded {
        if current.y >= 300. {
            current.max(egui::vec2(400., 300.))
        } else {
            egui::vec2(current.x.max(400.), 900.)
        }
    } else {
        egui::vec2(current.x.max(400.), 170.)
    }
}
impl Player {
    fn header(&mut self, ui: &mut egui::Ui, title: &str, purple: bool) {
        if self.workspace.rendering {
            return;
        }
        let plugin_entries = self.addons.plugins.entries();
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("third-party-module-entries"),
                plugin_entries,
            )
        });
        let action = skin::heading(ui, title, purple);
        self.activate(ui, action);
        self.remote_access_window(ui.ctx());
        self.quick_settings_window(ui.ctx());
        if ui
            .ctx()
            .data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("quick-cast-click")))
            .unwrap_or(false)
        {
            self.follow_live_broadcast_owner();
            let player_only = self.current_cast_player_only();
            self.cast.request_live(player_only);
            let _ = self.cast.google.remote(google_cast::Operation::Discover);
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::unique("quick-cast-open"), true));
            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique("quick-cast-pane"),
                    if self.current_cast_player_only() {
                        0usize
                    } else {
                        2usize
                    },
                )
            });
        }
    }
    fn activate(&mut self, ui: &mut egui::Ui, module: Option<skin::Module>) {
        if module.is_some() && !matches!(&module, Some(skin::Module::Addons)) {
            self.addons.plugins.hide();
        }
        if matches!(module, Some(skin::Module::Podcasts)) {
            self.workspace.enabled = true;
            self.workspace.pane = 6;
            return;
        }
        if matches!(module, Some(skin::Module::Workspace)) {
            self.workspace.enabled = true;
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(760., 540.)));
            self.player_mode = 0;
            return;
        }
        if self.workspace.enabled {
            if let Some(module) = module {
                self.workspace.pane = match module {
                    skin::Module::Verse => 0,
                    skin::Module::Library => 1,
                    skin::Module::Dj => 2,
                    skin::Module::LabSetup => 3,
                    skin::Module::Cast => 4,
                    skin::Module::Addons => 5,
                    skin::Module::Workspace => 1,
                    skin::Module::Podcasts => 6,
                };
                self.lab_open = self.workspace.pane == 3;
            }
            return;
        }
        let pane = match &module {
            Some(skin::Module::Library) => Some(1),
            Some(skin::Module::Dj) => Some(2),
            Some(skin::Module::LabSetup) => Some(3),
            Some(skin::Module::Cast) => Some(4),
            Some(skin::Module::Addons) => Some(5),
            _ => None,
        };
        if pane.is_some() && self.player_mode != 0 {
            self.set_player_mode(ui.ctx(), 0);
        }
        if let Some(pane) = pane {
            let mut host = pane;
            let mut hidden = false;
            while let Some(parent) = self.layout.parent[host] {
                host = parent;
                hidden |= !self.open_panes()[host];
            }
            if hidden {
                self.layout.parent[pane] = Some(0);
                self.resize_player(ui.ctx(), true);
            } else if host == 0 {
                self.resize_player(ui.ctx(), true);
            }
        }
        match module {
            Some(skin::Module::Verse) => ui
                .ctx()
                .send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus),
            Some(skin::Module::Library) => {
                self.library_open = true;
                if self.layout.parent[1] == Some(0) {
                    self.resize_player(ui.ctx(), true);
                } else {
                    ui.ctx().send_viewport_cmd_to(
                        egui::ViewportId::from_hash_of("amp-library"),
                        egui::ViewportCommand::Focus,
                    );
                }
            }
            Some(skin::Module::Dj) => {
                self.dj_open = true;
                ui.ctx().send_viewport_cmd_to(
                    egui::ViewportId::from_hash_of("amp-dj"),
                    egui::ViewportCommand::Focus,
                );
            }
            Some(skin::Module::Cast) => {
                self.cast_open = true;
                ui.ctx().send_viewport_cmd_to(
                    egui::ViewportId::from_hash_of("amp-cast"),
                    egui::ViewportCommand::Focus,
                );
            }
            Some(skin::Module::Addons) => {
                self.addons_open = true;
                ui.ctx().send_viewport_cmd_to(
                    egui::ViewportId::from_hash_of("amp-addons"),
                    egui::ViewportCommand::Focus,
                );
            }
            Some(skin::Module::LabSetup) => {
                self.lab_open = true;
            }
            Some(skin::Module::Workspace) | Some(skin::Module::Podcasts) | None => (),
        }
        if pane.is_some() && self.player_mode != 0 {
            self.set_player_mode(ui.ctx(), 0);
        }
        if let Some(pane) = pane {
            let mut host = pane;
            while let Some(parent) = self.layout.parent[host] {
                host = parent;
            }
            ui.ctx()
                .send_viewport_cmd_to(window_layout::viewport(host), egui::ViewportCommand::Focus);
        }
    }
    fn scan(&mut self) {
        if self.scan.is_some() {
            return;
        }
        if self.library.is_none()
            && let Some(snapshot) = library_cache::load(&self.root)
        {
            self.accept_scan(snapshot);
            self.status = "Saved library ready; checking for new tracks in background…".into();
        } else {
            self.status = if self.library.is_some() {
                "Library ready; checking for new tracks in background…"
            } else {
                "Scanning music folders…"
            }
            .into();
        }
        let root = self.root.clone();
        let (tx, rx) = mpsc::channel();
        self.scan = Some(rx);
        self.last_scan = std::time::Instant::now();
        std::thread::spawn(move || {
            let result = library_cache::scan(&root);
            if let Ok(snapshot) = &result {
                let _ = library_cache::save(&root, snapshot);
            }
            let _ = tx.send(result);
        });
    }
    fn request_library_analysis(&mut self) {
        if self.root.as_os_str().is_empty() {
            self.preparer.status =
                "Add a music folder using Add music folder above, then analyze it.".into();
            return;
        }
        if crate::engine::path().is_none() {
            self.preparer.status = "Install the optional analysis engine in Plugin Manager, then retry. No library scan was started.".into();
            self.addons.selected = 5;
            self.addons_open = true;
            return;
        }
        if self.analyze_after_scan {
            return;
        }
        // Start is explicit even on a first scan with no cached library yet.
        self.preparer.queue_enabled = true;
        if let Some(library) = &self.library {
            self.preparer
                .resume_cached(self.root.clone(), &library.tracks);
        }
        self.analyze_after_scan = true;
        let root = self.root.clone();
        let (tx, rx) = mpsc::channel();
        self.analysis_scan = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(amp_core::scan_job_inputs(&root).map_err(|e| e.to_string()));
        });
        self.preparer.status =
            "Queue running; checking folders for new songs in the background…".into();
    }
    fn poll_analysis_scan(&mut self) {
        if !self.preparer.accepts_discovery() {
            return;
        }
        let result = self
            .analysis_scan
            .as_ref()
            .and_then(|rx| match rx.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Music source scan interrupted".into()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            });
        if let Some(result) = result {
            self.analysis_scan = None;
            self.analyze_after_scan = false;
            match result {
                Ok(mut library) => {
                    self.last_scan = std::time::Instant::now();
                    if let Some(current) = &self.library {
                        let known: std::collections::HashMap<_, _> = current
                            .tracks
                            .iter()
                            .map(|track| (&track.path, track))
                            .collect();
                        for track in &mut library.tracks {
                            if let Some(old) = known.get(&track.path) {
                                let source_stat = track
                                    .preparation
                                    .extensions
                                    .get("scan_source_stat")
                                    .cloned();
                                let detected = track
                                    .preparation
                                    .extensions
                                    .get("media_kind_detected")
                                    .cloned();
                                track.preparation = old.preparation.clone();
                                if let Some(source_stat) = source_stat {
                                    track
                                        .preparation
                                        .extensions
                                        .insert("scan_source_stat".into(), source_stat);
                                }
                                if !track.preparation.extensions.contains_key("media_kind")
                                    && let Some(detected) = detected
                                {
                                    track
                                        .preparation
                                        .extensions
                                        .insert("media_kind_detected".into(), detected);
                                }
                                track.title = old.title.clone();
                            }
                        }
                    }
                    self.preparer.batch_ref(self.root.clone(), &library.tracks);
                    for track in &mut library.tracks {
                        track.preparation.extensions.remove("scan_source_stat");
                    }
                    if self.preparer.queue_enabled {
                        self.lookup.start_with_analysis(&self.root, &library);
                    }
                    self.accept_library_scan(library);
                }
                Err(error) => {
                    self.preparer.status = format!(
                        "Could not refresh music sources: {error}. Analysis was not started; retry when the folders are available."
                    )
                }
            }
        }
    }
    fn accept_scan(&mut self, snapshot: library_cache::Snapshot) {
        self.identity_trial.library_changed();
        if let Err(error) = startup_index::remember(
            &self.root,
            (!snapshot.sources.is_empty()).then_some(snapshot.sources.as_slice()),
        ) {
            self.status =
                format!("Library loaded, but its startup index could not be saved: {error}");
        }
        self.source_roots = snapshot.sources;
        self.accept_library_scan(snapshot.library);
        if let Some(settings) = snapshot.settings
            && library_cache::accept_settings(&self.run.settings, &settings)
        {
            self.run.settings = settings;
        }
        for (path, playlist) in snapshot.playlists {
            self.dj_browser.upsert_playlist(path, playlist);
        }
    }
    fn accept_library_scan(&mut self, mut lib: Library) {
        // Runtime-only remote entries never enter the persisted local scan snapshot.
        if let Some(current) = &self.library {
            for track in &current.tracks {
                if self.server_library.owns(&track.path)
                    && !lib.tracks.iter().any(|found| found.path == track.path)
                {
                    lib.tracks.push(track.clone());
                }
            }
        }
        if let Some(current) = &self.library {
            let known: std::collections::HashMap<_, _> = current
                .tracks
                .iter()
                .map(|track| (&track.path, track))
                .collect();
            for track in &mut lib.tracks {
                if let Some(old) = known.get(&track.path)
                    && library_cache::keep_current_preparation(&old.preparation, &track.preparation)
                {
                    track.preparation = old.preparation.clone();
                    track.title = old.title.clone();
                }
            }
        }
        self.library_generation = self.library_generation.wrapping_add(1);
        let lookup: std::collections::HashMap<_, _> = lib
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.path.clone(), i))
            .collect();
        let remap = |index: usize| {
            self.library
                .as_ref()
                .and_then(|old| old.tracks.get(index))
                .and_then(|t| lookup.get(&t.path))
                .copied()
        };
        let loaded = self.loaded.map(|i| i.and_then(remap));
        let selected = self.selected.and_then(remap);
        let queue = self.queue.iter().filter_map(|&i| remap(i)).collect();
        let queue_selected = self
            .queue_selected
            .filter(|&row| row < self.queue.len())
            .and_then(|row| {
                remap(self.queue[row]).map(|_| {
                    self.queue[..row]
                        .iter()
                        .filter(|&&i| remap(i).is_some())
                        .count()
                })
            });
        let preloaded = self
            .run
            .preloaded
            .and_then(|(d, i)| remap(i).map(|i| (d, i)));
        self.loaded = loaded;
        self.selected = selected;
        self.queue = queue;
        self.queue_selected = queue_selected;
        self.run.preloaded = preloaded;
        self.run.future_candidates = self
            .run
            .future_candidates
            .iter()
            .filter_map(|&index| remap(index))
            .collect();
        if self
            .run
            .pending
            .is_some_and(|(d, _)| self.loaded[d].is_none())
        {
            self.run.pending = None;
            self.run.pending_at = None;
        }
        self.status = format!(
            "{} tracks / library refreshed; playback retained",
            lib.tracks.len()
        );
        self.library = Some(lib);
    }
    fn auxiliary_playing(&self) -> bool {
        self.sides.iter().any(side_deck::SideDeck::playing)
            || self.right_sample_audio.as_ref().is_some_and(|audio| {
                audio
                    .controls
                    .sample_playing
                    .iter()
                    .any(|voice| voice.load(std::sync::atomic::Ordering::Relaxed))
            })
    }
    fn library_preview_blocked(&self) -> bool {
        self.run.auto
            || self.auxiliary_playing()
            || self.audio.as_ref().is_some_and(|audio| {
                (0..6).any(|deck| audio.playing(deck))
                    || audio
                        .controls
                        .sample_playing
                        .iter()
                        .any(|p| p.load(std::sync::atomic::Ordering::Relaxed))
            })
    }
    fn poll(&mut self) {
        self.preparer.guard_preview(
            !self.library_open || self.smart_preview.active() || self.library_preview_blocked(),
        );
        if let Some(sample) = self.lab.get_mut().and_then(lab::Arrangement::take_sample) {
            let result = self.ensure_audio();
            if let Err(error) = result {
                self.status = error;
            }
            if sample.right {
                if let Err(error) = self.ensure_right_samples() {
                    self.status = error;
                }
                self.right_sampler.import_clip(sample);
            } else {
                self.sampler.import_clip(sample);
            }
        }

        if !self.root.as_os_str().is_empty()
            && self.scan.is_none()
            && self.last_scan.elapsed() >= Duration::from_secs(120)
            && (self.preparer.queue_enabled
                || if self.workspace.enabled {
                    self.workspace.pane == 1
                } else {
                    self.library_open
                })
        {
            if self.preparer.queue_enabled {
                if self.analysis_scan.is_none() {
                    self.request_library_analysis();
                    self.last_scan = std::time::Instant::now();
                }
            } else {
                self.scan();
            }
        }
        if self.smart_preview.active()
            && (self.auxiliary_playing()
                || self.run.auto
                || self.audio.as_ref().is_some_and(|audio| {
                    audio.playing(0)
                        || audio.playing(1)
                        || audio
                            .controls
                            .sample_playing
                            .iter()
                            .any(|voice| voice.load(std::sync::atomic::Ordering::Relaxed))
                }))
        {
            self.smart_preview.stop();
        }
        self.smart_preview.poll();
        for side in &mut self.sides {
            side.poll(self.volume as f32 / 100.);
        }
        if let Some(audio) = &mut self.right_sample_audio {
            audio.set_master(self.volume as f32 / 100.);
            self.right_sampler.poll(audio);
        }
        if let Some(engine) = &mut self.audio {
            self.sampler.poll(engine);
        }
        let analysis_progress = self.preparer.progress();
        self.preparer.poll(&self.root, self.library.as_mut());
        if let Some(transcription) = self.transcription.get_mut() {
            transcription.poll();
        }
        if self.preparer.progress() != analysis_progress {
            self.library_generation = self.library_generation.wrapping_add(1);
        }
        self.poll_analysis_scan();
        if let Some(rx) = &self.scan {
            match rx.try_recv() {
                Ok(result) => {
                    match result {
                        Ok(lib) => {
                            self.accept_scan(lib);
                            self.catalog_updated =
                                std::time::Instant::now() - std::time::Duration::from_secs(3);

                            if let Some(path) = std::env::var_os("AMP_SAMPLER_SMOKE") {
                                self.volume = 0;
                                if self.ensure_audio().is_ok() {
                                    self.sampler.started = true;
                                    self.sampler.request_load(0, PathBuf::from(path));
                                }
                            }

                            if std::env::var_os("AMP_WAVEFORM_SMOKE").is_some() {
                                self.selected = Some(0);
                                self.volume = 0;
                                for d in 0..if self.rack.six { 6 } else { 2 } {
                                    self.load_deck(
                                        d,
                                        d % self
                                            .library
                                            .as_ref()
                                            .map_or(1, |l| l.tracks.len().max(1)),
                                        false,
                                    );
                                }
                            }

                            if self.screenshot_view == "preparation"
                                && let Some(t) =
                                    self.library.as_ref().and_then(|l| l.tracks.first())
                            {
                                self.preparer.edit(&self.root, t);
                            }
                        }
                        Err(e) => {
                            self.status = e;
                        }
                    }
                    self.scan = None;
                    self.last_scan = std::time::Instant::now();
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.scan = None;
                    self.last_scan = std::time::Instant::now();
                    self.status = "Background scan interrupted; saved library retained".into();
                }
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        if let Some(audio) = &self.audio {
            self.playing = std::array::from_fn(|d| audio.playing(d));
            self.fader = audio.fader();
            if self.volume != self.last_master {
                audio.set_master(self.volume as f32 / 100.);
            } else {
                self.volume = (audio.master_level() * 100.).round().clamp(0., 100.) as u8;
            }
            self.last_master = self.volume;
            self.channel_gain = std::array::from_fn(|d| audio.channel_level(d));
            if let Some(error) = audio.take_error() {
                self.run.cancel_automation();
                self.status = error;
            }
        } else {
            self.playing = [false; 6];
        }
        let decode_errors = self
            .audio
            .as_ref()
            .map(|audio| audio.take_decode_errors())
            .unwrap_or_default();
        for (deck, error) in decode_errors {
            if deck == 0 && self.podcasts.is_active() {
                self.status = format!("Podcast playback: {error}");
                self.podcasts.report(self.status.clone());
            } else {
                self.recover_failed_song(deck, &error);
            }
        }
        if let Some(audio) = &self.audio {
            for (deck, message) in audio.take_stem_warnings() {
                self.status = format!("{}: {message}", crate::deck_rack::NAMES[deck]);
            }
        }
        self.player_sequence_tick();
        if self.playback_owner == playback_owner::Owner::Player
            && self.auto
            && self.remote_loads[0].is_none()
            && (self.loaded[0].is_none()
                || self.player_sequence.advance
                || self.audio.as_ref().is_some_and(|a| {
                    a.controls.finished[0].load(std::sync::atomic::Ordering::Relaxed)
                }))
        {
            self.next();
        }
    }
    fn ensure_audio(&mut self) -> Result<(), String> {
        self.output_admission.local_allowed()?;
        if self.podcasts.get().is_some_and(|p| p.cache.purging()) {
            return Err("Podcast cleanup is finishing; try playback again in a moment.".into());
        }
        if self.audio.is_none() {
            let audio = mixer::Engine::with_output(self.outputs.selected.as_deref())?;
            audio.set_master(self.volume as f32 / 100.);
            for d in 0..6 {
                audio.set_gain(d, self.channel_gain[d]);
                audio.set_rate(d, 1. + self.pitch[d] / 100.);
                for (band, value) in self.eq[d].iter().copied().enumerate() {
                    audio.set_eq(d, band, value);
                }
                audio.set_filter(d, self.filter[d]);
            }
            self.mixer_panel.apply(&audio);
            self.audio = Some(audio);
        }
        Ok(())
    }
    fn load_deck(&mut self, deck: usize, index: usize, play: bool) {
        self.load_deck_owned(deck, index, play, playback_owner::Owner::Dj);
    }
    fn load_deck_owned(
        &mut self,
        deck: usize,
        index: usize,
        play: bool,
        owner: playback_owner::Owner,
    ) {
        if deck >= 6 {
            self.status = "Choose a valid deck".into();
            return;
        }
        self.note_remote_intent(deck);
        if self.defer_remote_load(deck, index, play, owner) {
            return;
        }
        let admission = match self.admit_remote_track(index, deck) {
            Ok(value) => value,
            Err(error) => {
                if !self.defer_remote_load(deck, index, play, owner) {
                    self.status = error;
                }
                return;
            }
        };
        let playback_root = self.root_for_track(index);
        if let Some(_track) = self
            .library
            .as_ref()
            .and_then(|l| l.tracks.get(index))
            .cloned()
        {
            let track = match self.fresh_track(index) {
                Ok(track) => track,
                Err(e) => {
                    self.status = e;
                    return;
                }
            };
            // Keep analysis/hot-cue guidance in the snapshot; normalize only the playback copy.
            let mut runtime = track.clone();
            manual_load::full_track(&mut runtime.preparation);
            let result = self.ensure_audio().and_then(|_| {
                let audio = self.audio.as_mut().unwrap();
                if owner == playback_owner::Owner::Player {
                    audio.load_original(deck, &playback_root, &runtime, play)
                } else if self.run.auto || self.auto {
                    audio.load_automix(deck, &playback_root, &runtime, play)
                } else {
                    audio.load(deck, &playback_root, &runtime, play)
                }
            });
            let result = result.and_then(|_| self.commit_remote_track(deck, admission));
            if result.is_ok() {
                self.loaded_origin[deck] = Some(playback_root.clone());
            }
            match result {
                Ok(()) => {
                    if play {
                        self.claim_playback(owner, deck, false);
                    }
                    self.run.regular_deck_replaced(deck);
                    self.cancel_deck_automation(deck);
                    if deck == 0 && !play {
                        self.auto = false;
                    }
                    if owner == playback_owner::Owner::Player {
                        self.pitch[deck] = 0.;
                        if let Some(audio) = &self.audio {
                            let _ = audio.sync(deck, false);
                            audio.set_rate(deck, 1.);
                        }
                    }
                    if let Some(rate) = track
                        .preparation
                        .extensions
                        .get("playback_rate")
                        .and_then(|v| v.as_f64())
                    {
                        self.pitch[deck] = ((rate as f32 - 1.) * 100.).clamp(-16., 16.);
                        if let Some(a) = &self.audio {
                            a.set_rate(deck, 1. + self.pitch[deck] / 100.);
                        }
                    }
                    if !play && self.pair().contains(&deck) {
                        self.run.preloaded = Some((deck, index));
                    }
                    if play {
                        self.playback_history.push((deck, track.title.clone()));
                        if self.playback_history.len() > 1000 {
                            self.playback_history.remove(0);
                        }
                    }
                    self.loaded_snapshot[deck] = Some(track.clone());
                    self.loaded_origin[deck] = Some(playback_root.clone());
                    self.loaded[deck] = Some(index);
                    self.playing[deck] = play;
                    if play && owner == playback_owner::Owner::Player {
                        self.player_song_started();
                    }
                    self.status = format!("Deck {} / {}", deck + 1, track.title);
                }
                Err(e) => self.status = e,
            }
        }
    }
    fn play(&mut self, deck: usize, index: usize) {
        self.flush_podcast_progress();
        self.podcasts.leave_playback();
        self.load_deck_owned(deck, index, true, playback_owner::Owner::Player);
    }
    fn play_cue(&mut self, deck: usize, index: usize, seconds: f64) {
        if deck >= 6 || !seconds.is_finite() || seconds < 0. {
            self.status = "Choose a valid cue and deck".into();
            return;
        }
        self.note_remote_intent(deck);
        self.remote_loads[deck] = None;
        match self.remote_asset_ready(index) {
            Ok(true) => {}
            Ok(false) => {
                self.status = library_remote::BUFFERING.into();
                return;
            }
            Err(error) => {
                self.status = error;
                return;
            }
        }
        let admission = match self.admit_remote_track(index, deck) {
            Ok(value) => value,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        let playback_root = self.root_for_track(index);
        if let Some(_track) = self
            .library
            .as_ref()
            .and_then(|l| l.tracks.get(index))
            .cloned()
        {
            let track = match self.fresh_track(index) {
                Ok(track) => track,
                Err(e) => {
                    self.status = e;
                    return;
                }
            };
            let mut runtime = track.clone();
            if let Err(error) = manual_load::seek(&mut runtime.preparation, seconds) {
                self.status = error;
                return;
            }
            let result = self.ensure_audio().and_then(|_| {
                self.audio
                    .as_mut()
                    .unwrap()
                    .load_original(deck, &playback_root, &runtime, true)
            });
            let result = result.and_then(|_| self.commit_remote_track(deck, admission));
            match result {
                Ok(()) => {
                    self.cancel_deck_automation(deck);
                    self.loaded_snapshot[deck] = Some(track.clone());
                    self.loaded_origin[deck] = Some(playback_root.clone());
                    self.loaded[deck] = Some(index);
                    self.status = format!("Deck {} cue {:.2}s", deck + 1, seconds);
                    self.claim_playback(playback_owner::Owner::Player, deck, false);
                }
                Err(e) => self.status = e,
            }
        }
    }
    fn cancel_deck_automation(&mut self, deck: usize) {
        self.note_remote_intent(deck);
        if deck < 6 {
            self.remote_loads[deck] = None;
        }
        self.remote_dj_load = None;
        if self.pair().contains(&deck) {
            self.run.cancel_automation();
        }
    }
    fn stop(&mut self, deck: usize) {
        self.cancel_deck_automation(deck);
        if let Some(audio) = &mut self.audio {
            audio.stop(deck);
        }
        self.playing[deck] = false;
        if deck == 0 {
            self.auto = false;
        }
        self.status = format!("Deck {} stopped", deck + 1);
    }
    /// Explicit unload: stop this voice and forget its track, not the library file.
    fn clear_deck(&mut self, deck: usize) {
        if deck >= 6 {
            return;
        }
        self.run.regular_deck_replaced(deck);
        self.cancel_deck_automation(deck);
        if self.pair().contains(&deck) {
            self.auto = false;
        }
        if let Some(audio) = &mut self.audio {
            audio.stop(deck);
        }
        self.loaded[deck] = None;
        self.loaded_snapshot[deck] = None;
        self.loaded_origin[deck] = None;
        self.pending_load[deck] = None;
        self.playing[deck] = false;
        self.jog_resume[deck] = None;
        self.jog_auto[deck] = false;
        self.jog_target[deck] = 0.;
        self.jog_angle[deck] = 0.;
        self.waveforms[deck] = Default::default();
        self.status = format!("{} cleared", deck_rack::NAMES[deck]);
    }
    fn toggle_deck(&mut self, deck: usize) {
        self.toggle_owned_deck(playback_owner::Owner::Dj, deck);
    }
    fn sync_deck(&mut self, deck: usize) {
        if let Some(a) = &self.audio {
            let enabled = !a.controls.synced[deck].load(std::sync::atomic::Ordering::Relaxed);
            self.status = match a.sync(deck, enabled) {
                Ok(()) => if enabled {
                    "Master clock sync enabled; optional Key Lock is under Advanced"
                } else {
                    "Deck sync disabled"
                }
                .into(),
                Err(e) => e,
            };
        }
    }
    fn auto_crossfade(&mut self) {
        if self.run.profile.is_some() || self.run.has_regular_playlist() {
            if let Err(error) = self.execute_control(control::Action::MixNext { immediate: true }) {
                self.status = error;
            }
            return;
        }
        if self.audio.as_ref().is_some_and(|a| a.fading()) {
            self.run.cancel_automation();
        }
        self.auto = false;
        if let Some(audio) = &self.audio {
            let cancel = audio.fading();
            match audio.crossfade(self.fade_seconds) {
                Ok(()) => {
                    self.status = if cancel {
                        "Auto crossfade canceled"
                    } else {
                        "Auto crossfade: incoming deck starts when buffered"
                    }
                    .into()
                }
                Err(e) => self.status = e,
            }
        } else {
            self.status = "Load both decks and start one before Auto Crossfade.".into();
        }
    }
    fn next(&mut self) {
        if self.podcasts.next_episode() {
            return;
        }
        self.player_sequence.advance = false;
        if self.repeat_one
            && let Some(i) = self.loaded[0]
        {
            self.play(0, i);
            return;
        }
        if self.player_sequence.smart.is_some() {
            if let Some(index) = self.next_player_smart() {
                if let Some(at) = self.queue.iter().position(|candidate| *candidate == index) {
                    self.queue.remove(at);
                }
                self.play(0, index);
                if self.loaded[0] != Some(index) {
                    if let Some(track) = self.library.as_ref().and_then(|l| l.tracks.get(index)) {
                        self.player_sequence
                            .failed
                            .push(amp_core::show::song_id(track));
                    }
                    self.player_sequence.advance = true;
                }
            } else {
                self.auto = false;
                self.status = "No more matching Smart Playlist songs".into();
            }
            return;
        }
        if !self.queue.is_empty() {
            let at = if self.shuffle {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .subsec_nanos() as usize
                    % self.queue.len()
            } else {
                0
            };
            let index = self.queue.remove(at);
            self.queue_selected = None;
            self.play(0, index);
        } else {
            self.auto = false;
            self.status = "Playlist finished".into();
        }
    }
    fn fresh_track(&self, index: usize) -> Result<amp_core::Track, String> {
        let mut track = self
            .library
            .as_ref()
            .and_then(|l| l.tracks.get(index))
            .cloned()
            .ok_or("Song unavailable")?;
        if self.server_library.owns(&track.path) {
            let prepared = self
                .server_library
                .prepared(&track.path)
                .ok_or(library_remote::BUFFERING)?;
            let mut track = prepared.track;
            track.preparation = amp_core::preparation::load(&prepared.root.join(&track.path))?;
            return Ok(track);
        }
        let audio = amp_core::resolve(&self.root, &track.path).map_err(|e| e.to_string())?;
        track.preparation = amp_core::preparation::load(&audio)?;
        if let Some(title) = track
            .preparation
            .extensions
            .get("title")
            .and_then(|v| v.as_str())
        {
            track.title = title.into();
        }
        Ok(track)
    }
    fn loaded_track(&self, deck: usize) -> Option<&amp_core::Track> {
        self.loaded_snapshot[deck]
            .as_ref()
            .or_else(|| self.loaded[deck].and_then(|i| self.library.as_ref()?.tracks.get(i)))
    }
    fn title(&self, deck: usize) -> &str {
        self.loaded_track(deck)
            .map(|t| t.title.as_str())
            .unwrap_or("NO TRACK LOADED")
    }
    fn choose_folder(&mut self) {
        if let Some(root) = rfd::FileDialog::new().pick_folder() {
            self.connect_music_root(root);
        }
    }
    fn connect_music_root(&mut self, root: PathBuf) {
        if !root.is_dir() {
            self.status = "That music folder is unavailable. Existing library and playback were kept. Choose a connected folder.".into();
            return;
        }
        self.remote_loads = Default::default();
        self.remote_dj_load = None;
        self.checkpoint(true);
        let recover = self.recovery.enabled();
        if let Some(audio) = &mut self.audio {
            for deck in 0..6 {
                audio.stop(deck);
            }
            audio.discard_library_stem_modes();
        }
        self.auto = false;
        self.loaded = [None; 6];
        self.loaded_snapshot = Default::default();
        self.player_sequence = Default::default();
        self.waveforms = Default::default();
        self.preview_wave = Default::default();
        self.run.cancel_automation();
        self.playing = [false; 6];
        self.selected = None;
        self.queue.clear();
        self.queue_selected = None;
        self.library = None;
        self.library_generation = self.library_generation.wrapping_add(1);
        self.source_roots.clear();
        self.show_editor.open = false;
        self.scan = None; // Discard any previous root's in-flight result.
        self.analyze_after_scan = false;
        self.analysis_scan = None;
        self.root = root;
        if recover {
            self.recovery = session::Recovery::open(&self.root);
        }
        let pref = library_preference();
        if let Some(parent) = pref.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(pref, self.root.to_string_lossy().as_bytes());
        if let Err(error) = startup_index::remember(&self.root, None) {
            self.status =
                format!("Music folder selected, but its startup index could not be saved: {error}");
        }
        self.scan();
    }
    fn create_named_playlist(&mut self, name: &str) -> Result<(), String> {
        if self.root.as_os_str().is_empty() {
            return Err("Add a music folder first, then create a playlist.".into());
        }
        if name.trim().is_empty() {
            return Err("Enter a playlist name".into());
        }
        let directory = self.root.join("ampdj/playlists");
        std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        self.create_playlist_at(
            directory.join(format!("playlist-{}.json", amp_core::coordination::token())),
            name,
        )
    }
    fn create_playlist_at(&mut self, path: PathBuf, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter a playlist name".into());
        }
        if path.exists() || amp_core::catalog_db::read(&path)?.is_some() {
            return Err("A playlist already exists there. Choose a different filename.".into());
        }
        let tracks: Option<Vec<_>> = self
            .queue
            .iter()
            .map(|index| {
                self.library
                    .as_ref()?
                    .tracks
                    .get(*index)
                    .map(|t| t.path.clone())
            })
            .collect();
        let tracks = tracks
            .ok_or("Some queued songs are not indexed. Refresh the library before saving.")?;
        let list = Playlist {
            song_references: Vec::new(),
            companion_available: false,
            sync: None,
            version: 1,
            name: name.into(),
            tracks,
        };
        list.save_in_library(&path, &self.root)
            .map_err(|error| error.to_string())?;
        self.playlist_sync.saved_locally();
        let saved = Playlist::load(&path, &self.root).map_err(|error| error.to_string())?;
        self.queue_selected = None;
        self.playlist_snapshot = Some((path.clone(), saved.clone()));
        self.dj_browser.upsert_playlist(path, saved);
        self.new_playlist_name = None;
        self.status = format!(
            "Playlist created with {} songs. Add songs from Library, then Save.",
            self.queue.len()
        );
        Ok(())
    }
    fn save_playlist(&mut self) {
        if self.queue_has_remote_assets() {
            self.status="Download this server playlist in Library before saving a local copy; temporary playback files are not local library sources.".into();
            return;
        }
        let path = self
            .playlist_snapshot
            .as_ref()
            .map(|(path, _)| path.clone())
            .or_else(|| {
                rfd::FileDialog::new()
                    .add_filter("AMP playlist", &["json"])
                    .set_file_name("Playlist.json")
                    .save_file()
            });
        let Some(path) = path else {
            return;
        };
        let tracks: Option<Vec<_>> = self
            .queue
            .iter()
            .map(|&index| {
                self.library
                    .as_ref()?
                    .tracks
                    .get(index)
                    .map(|track| track.path.clone())
            })
            .collect();
        let Some(tracks) = tracks else {
            self.status = "Wait for the library scan before saving these songs".into();
            return;
        };
        let list = Playlist {
            song_references: Vec::new(),
            companion_available: self
                .playlist_snapshot
                .as_ref()
                .is_some_and(|(_, p)| p.companion_available),
            sync: self
                .playlist_snapshot
                .as_ref()
                .filter(|(p, _)| p == &path)
                .and_then(|(_, list)| list.sync.clone()),
            version: 1,
            name: self
                .playlist_snapshot
                .as_ref()
                .filter(|(p, _)| p == &path)
                .map(|(_, list)| list.name.clone())
                .unwrap_or_else(|| {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }),
            tracks,
        };
        match list
            .save_in_library(&path, &self.root)
            .and_then(|()| Playlist::load(&path, &self.root))
        {
            Ok(saved) => {
                self.playlist_snapshot = Some((path.clone(), saved.clone()));
                self.dj_browser.upsert_playlist(path, saved);
                self.playlist_sync.saved_locally();
                self.status = "Playlist saved".into();
            }
            Err(error) => self.status = error.to_string(),
        }
    }
    fn load_playlist(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("AMP playlist", &["json"])
            .pick_file()
        {
            match Playlist::load(&path, &self.root) {
                Ok(list) => {
                    if let Some(lib) = &self.library {
                        let indices: Option<Vec<_>> = list
                            .tracks
                            .iter()
                            .map(|p| lib.tracks.iter().position(|t| &t.path == p))
                            .collect();
                        if let Some(indices) = indices {
                            self.queue = indices;
                            self.run.load_regular_playlist(list.name.clone());
                            self.player_sequence.smart = None;
                            self.player_sequence.explicit_regular = true;
                            self.queue_selected = None;
                            self.status = "Playlist loaded".into();
                            self.playlist_snapshot = Some((path.clone(), list.clone()));
                        } else {
                            self.status = "Rescan: playlist includes an unindexed track".into();
                        }
                    }
                }
                Err(e) => self.status = e.to_string(),
            }
        }
    }
    fn folder_tree(ui: &mut egui::Ui, folder: &Folder, path: &Path, selected: &mut PathBuf) {
        if !folder.has_tracks() {
            return;
        }
        let mut label = egui::text::LayoutJob::simple_singleline(
            amp_core::music_sources::display_name(&folder.name).to_owned(),
            egui::TextStyle::Body.resolve(ui.style()),
            skin::accent(ui),
        );
        label.wrap.max_width = (ui.available_width() - 38.).max(12.);
        label.wrap.max_rows = 1;
        label.wrap.break_anywhere = true;
        let label = ui.fonts_mut(|fonts| fonts.layout_job(label));
        let response = egui::CollapsingHeader::new(label)
            .id_salt(path)
            .default_open(path.as_os_str().is_empty())
            .show(ui, |ui| {
                for child in &folder.folders {
                    Self::folder_tree(ui, child, &path.join(&child.name), selected);
                }
                if folder.folders.is_empty() {
                    ui.weak(format!("{} audio files", folder.tracks.len()));
                }
            });
        response.header_response.clone().on_hover_text(&folder.name);
        if response.header_response.clicked() {
            *selected = path.to_path_buf();
        }
    }
    fn open_panes(&self) -> [bool; 6] {
        [
            true,
            self.library_open,
            self.dj_open,
            self.lab_open,
            self.cast_open,
            self.addons_open,
        ]
    }
    fn pane_ui(&mut self, ui: &mut egui::Ui, pane: usize) {
        match pane {
            0 => self.player_ui(ui),
            1 => self.library_ui(ui),
            2 => {
                self.dj_ui(ui);
                self.dj_settings_window(ui.ctx());
                self.reports.window(ui.ctx());
            }
            3 => {
                let action = self.lab.show(ui, &self.root, self.library.as_ref());
                self.activate(ui, action);
            }
            4 => self.cast_ui(ui),
            6 => self.podcasts.show(ui),
            _ => self.addons_ui(ui),
        }
        let id = egui::Id::unique("quick-cast-open");
        let mut open = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        if open
            && !self.workspace.enabled
            && ui
                .ctx()
                .data(|d| d.get_temp::<usize>(egui::Id::unique("quick-cast-pane")))
                == Some(pane)
        {
            egui::Window::new("Cast current audio")
                .id(egui::Id::unique("quick-cast-window"))
                .open(&mut open)
                .default_width(480.)
                .resizable(true)
                .vscroll(true)
                .show(ui.ctx(), |ui| self.cast.quick_cast(ui));
            ui.ctx().data_mut(|d| d.insert_temp(id, open));
        }
    }
    fn group_ui(&mut self, ui: &mut egui::Ui, host: usize) {
        if host == 0 && self.player_mode != 0 {
            self.small_player_ui(ui);
            window_layout::resize_edges(ui);
            return;
        }
        if self.layout.parent[host].is_none() {
            ui.painter().rect_filled(
                ui.max_rect(),
                0.,
                theme::current(ui.ctx()).palette().background,
            );
            // Fit the entire magnetic group, including its title bars, in this viewport.
            // A fixed scene transform also maps pointer input to the scaled controls.
            let open = self.open_panes();
            let panes: Vec<_> = (0..6)
                .filter(|&p| {
                    if p != host && !open[p] {
                        return false;
                    }
                    let mut at = Some(p);
                    while let Some(parent) = at {
                        if parent == host {
                            return true;
                        }
                        at = self.layout.parent[parent];
                    }
                    false
                })
                .collect();
            let wave_height = ui
                .ctx()
                .data_mut(|d| d.get_persisted::<f32>(egui::Id::unique("dj-wave-height")))
                .unwrap_or(72.)
                .clamp(
                    56.,
                    (ui.available_height().min(ui.clip_rect().height()) / 3.).max(56.),
                );
            let preferred = |p| {
                if p == 0 {
                    135.
                } else if p == 2 {
                    (if self.rack.six { 700. } else { 850. }) + (wave_height - 72.).max(0.) * 2.
                } else {
                    680.
                }
            };
            let minimum_height: f32 = panes.iter().map(|&p| preferred(p) + 8.).sum();
            let available = ui.available_size().max(egui::vec2(1., 1.));
            let minimum_width = if panes.contains(&2) { 980. } else { 900. };
            let scale = (available.x / minimum_width)
                .min(available.y / minimum_height)
                .min(1.);
            let logical = available / scale;
            for &pane in &panes {
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        egui::Id::unique(("pane-fit-height", pane)),
                        (preferred(pane) + 8.) * logical.y / minimum_height - 8.,
                    )
                });
            }
            window_layout::fitted_content(ui, "magnetic-group", logical, scale, |ui| {
                self.group_contents(ui, host)
            });
            window_layout::resize_edges(ui);
        } else {
            self.group_contents(ui, host);
        }
    }
    fn group_contents(&mut self, ui: &mut egui::Ui, host: usize) {
        let ctx = ui.ctx().clone();
        let children: Vec<_> = (1..6)
            .filter(|&p| self.open_panes()[p] && self.layout.parent[p] == Some(host))
            .collect();
        let target = self.layout.target(&ctx, host, self.open_panes());
        let embedded = self.layout.parent[host].is_some();
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("pane-magnet"),
                skin::Magnet {
                    enabled: embedded || target.is_some(),
                    attached: embedded,
                    clicked: false,
                },
            )
        });
        window_layout::set_embedded(&ctx, embedded);
        ui.push_id(("pane", host), |ui| {
            let height = ctx
                .data(|d| d.get_temp::<f32>(egui::Id::unique(("pane-fit-height", host))))
                .unwrap_or(600.);
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    // Bound each pane before rendering: an outer scroll area otherwise gives
                    // Library infinite remaining height and pushes attached children away.
                    ui.set_max_height(height);
                    if host == 2 {
                        egui::ScrollArea::vertical()
                            .id_salt("dj-pane-overflow")
                            .max_height(height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_max_height(height);
                                self.pane_ui(ui, host);
                            });
                    } else {
                        self.pane_ui(ui, host);
                    }
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::unique(("pane-bounds", host)), ui.min_rect());
                        d.insert_temp(egui::Id::unique(("pane-layer", host)), ui.layer_id())
                    });
                },
            );
        });
        let clicked = ctx.data(|d| {
            d.get_temp::<skin::Magnet>(egui::Id::unique("pane-magnet"))
                .is_some_and(|m| m.clicked)
        });
        if clicked && host == 0 {
            if let Some(target) = target {
                self.layout.join(target, 0);
                self.resize_player(&ctx, true);
            }
        } else if clicked {
            if embedded {
                self.layout.parent[host] = None;
                if !self.layout.parent.contains(&Some(0)) {
                    self.resize_player(&ctx, false);
                }
            } else if let Some(target) = target {
                self.layout.join(host, target);
            }
        }
        window_layout::set_embedded(&ctx, false);
        for child in children {
            self.group_ui(ui, child);
        }
    }
    fn player_ui(&mut self, ui: &mut egui::Ui) {
        if self.workspace.rendering {
            let short = ui.available_height() < 600.;
            self.workspace_player_transport(ui);
            ui.add_space(if short { 0. } else { 8. });
            skin::panel(ui, false, |ui| {
                ui.set_min_width(ui.available_width());
                self.player_toolbar(ui);
            });
            return;
        }
        skin::panel(ui, true, |ui| {
            self.header(ui, "AMP VERSE", true);
            ui.horizontal_wrapped(|ui| {
                for (caption, action) in [
                    ("|<", 0),
                    (
                        if self.playback_owner == playback_owner::Owner::Player && self.playing[0] {
                            "PAUSE"
                        } else {
                            "PLAY"
                        },
                        1,
                    ),
                    ("STOP", 2),
                    (">|", 3),
                ] {
                    let icon = match action {
                        0 => icons::Icon::Previous,
                        1 if self.playback_owner == playback_owner::Owner::Player
                            && self.playing[0] =>
                        {
                            icons::Icon::Pause
                        }
                        1 => icons::Icon::Play,
                        2 => icons::Icon::Stop,
                        _ => icons::Icon::Next,
                    };
                    if icons::button(ui, icon, "", action == 1, egui::vec2(58., 48.))
                        .on_hover_text(caption)
                        .clicked()
                    {
                        match action {
                            0 => {
                                if let Some(i) = self.loaded[0] {
                                    self.play(0, i.saturating_sub(1));
                                }
                            }
                            1 => {
                                if self.podcasts.is_active() {
                                    self.toggle_player();
                                } else if let Some(i) =
                                    self.selected.filter(|i| Some(*i) != self.loaded[0])
                                {
                                    self.play(0, i);
                                } else {
                                    self.toggle_player();
                                }
                            }
                            2 => self.stop_player(),
                            _ => self.next(),
                        }
                    }
                }
                if self.workspace.rendering {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(62., 62.), egui::Sense::hover());
                    organized_library::artwork(
                        ui,
                        rect,
                        self.loaded_origin[0].as_deref().unwrap_or(&self.root),
                        self.loaded_track(0),
                        self.title(0),
                    );
                }
                skin::display(ui, |ui| {
                    let position = self.audio.as_ref().map_or(0., |a| a.source_position(0));
                    let duration = self.loaded_track(0).and_then(|t| {
                        t.preparation
                            .analysis
                            .as_ref()
                            .map(|a| a.duration)
                            .or_else(|| {
                                t.preparation
                                    .extensions
                                    .get("duration_seconds")
                                    .and_then(|v| v.as_f64())
                                    .filter(|d| *d > 0.)
                            })
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{:02}:{:02} / {}",
                                position as u64 / 60,
                                position as u64 % 60,
                                duration
                                    .map(|d| format!("{:02}:{:02}", d as u64 / 60, d as u64 % 60))
                                    .unwrap_or_else(|| "--:--".into())
                            ))
                            .monospace()
                            .size(23.)
                            .color(skin::accent(ui)),
                        );
                        ui.vertical(|ui| {
                            ui.set_max_width(235.);
                            crate::scrolling_text::show(
                                ui,
                                "player-title",
                                self.title(0),
                                ui.available_width(),
                                egui::FontId::proportional(16.),
                                ui.visuals().text_color(),
                            );
                            ui.weak(
                                self.loaded_track(0)
                                    .map(|t| {
                                        format!(
                                            "{} · {} BPM · {}",
                                            t.path
                                                .extension()
                                                .unwrap_or_default()
                                                .to_string_lossy()
                                                .to_uppercase(),
                                            t.preparation
                                                .bpm
                                                .map(|b| format!("{b:.1}"))
                                                .unwrap_or_else(|| "--".into()),
                                            t.preparation.harmonic_key.as_deref().unwrap_or("--")
                                        )
                                    })
                                    .unwrap_or_else(|| "Local / network library".into()),
                            );
                        });
                    });
                });
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(105., 42.), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2., egui::Color32::BLACK);
                if let Some(audio) = &self.audio {
                    for i in 0..48 {
                        let value = f32::from_bits(
                            audio.controls.scope[0][i * 2]
                                .load(std::sync::atomic::Ordering::Relaxed),
                        )
                        .clamp(0., 1.);
                        let x = rect.left() + i as f32 * rect.width() / 48.;
                        ui.painter().line_segment(
                            [
                                egui::pos2(x, rect.bottom() - 3.),
                                egui::pos2(x, rect.bottom() - 3. - value * 36.),
                            ],
                            egui::Stroke::new(1.5, GOLD),
                        );
                    }
                }
                response.on_hover_text("Live measured output amplitude history");
                ui.add(egui::Slider::new(&mut self.volume, 0..=100).text("Vol"));
                if ui.available_width() >= 90. {
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 48.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            ui.spacing_mut().interact_size.y = 14.;
                            ui.spacing_mut().slider_width = (ui.available_width() - 38.).max(45.);
                            for (band, label) in ["Low", "Mid", "High"].iter().enumerate() {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut self.eq[0][band], -12. ..=12.)
                                            .text(*label)
                                            .show_value(false),
                                    )
                                    .on_hover_text("Player EQ · -12 to +12 dB")
                                    .changed()
                                    && let Some(audio) = &self.audio
                                {
                                    audio.set_eq(0, band, self.eq[0][band]);
                                }
                            }
                        },
                    );
                }
            });
            self.player_toolbar(ui);
        });
    }
    fn player_toolbar(&mut self, ui: &mut egui::Ui) {
        let workspace = self.workspace.rendering;
        let controls = |ui: &mut egui::Ui| {
            self.player_view_menu(ui);
            if ui
                .button(
                    if if workspace {
                        self.workspace.player_library_open
                    } else {
                        self.library_open && self.layout.parent[1] == Some(0)
                    } {
                        "Collapse Library"
                    } else {
                        "Expand Library"
                    },
                )
                .clicked()
            {
                if workspace {
                    self.workspace.player_library_open = !self.workspace.player_library_open;
                } else if self.library_open && self.layout.parent[1] == Some(0) {
                    self.library_open = false;
                    self.resize_player(ui.ctx(), false);
                } else {
                    self.library_open = true;
                    self.layout.parent[1] = Some(0);
                    self.resize_player(ui.ctx(), true);
                }
            }
            ui.checkbox(&mut self.auto, "Play queue");
            ui.toggle_value(&mut self.shuffle, "Shuffle");
            ui.toggle_value(&mut self.repeat_one, "Repeat one");
            if ui
                .button("EQ")
                .on_hover_text("Open expanded EQ in Library")
                .clicked()
            {
                self.library_page = 7;
                if self.workspace.enabled {
                    self.workspace.pane = 1;
                }
                self.library_open = true;
                self.layout.parent[1] = Some(0);
                self.resize_player(ui.ctx(), true);
            }

            if workspace {
                ui.add(egui::Label::new(RichText::new(&self.status).weak()).truncate());
            } else {
                ui.weak(&self.status);
            }
        };
        if workspace && ui.available_width() < 650. {
            ui.horizontal_wrapped(controls);
        } else {
            ui.horizontal(controls);
        }
    }
    fn workspace_player_transport(&mut self, ui: &mut egui::Ui) {
        skin::panel(ui, true, |ui| {
            ui.set_min_width(ui.available_width());
            let wide = ui.available_width() >= 1050.;
            let short = ui.available_height() < 600.;
            let row_height = if wide { 72. } else { 62. };
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), row_height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_height(row_height);
                    self.workspace_player_buttons(ui);
                    let art_size = if wide { 72. } else { 62. };
                    let (rect, _) = ui
                        .allocate_exact_size(egui::vec2(art_size, art_size), egui::Sense::hover());
                    organized_library::artwork(
                        ui,
                        rect,
                        self.loaded_origin[0].as_deref().unwrap_or(&self.root),
                        self.loaded_track(0),
                        self.title(0),
                    );
                    let fixed = if wide {
                        140. + 180. + 180. + ui.spacing().item_spacing.x * 5. + 2.
                    } else {
                        0.
                    };
                    let width = (ui.available_width() - fixed).max(120.);
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, art_size),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_min_width(width);
                            ui.set_max_width(width);
                            if short {
                                ui.spacing_mut().item_spacing.y = 2.;
                            }
                            self.workspace_player_track_display(ui);
                        },
                    );
                    if wide {
                        self.workspace_player_scope(ui, 140.);
                        self.workspace_player_volume(ui);
                        self.workspace_player_eq(ui);
                    }
                },
            );
            if !wide {
                if !short {
                    ui.add_space(8.);
                }
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 60.),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_height(60.);
                        let scope_width =
                            (ui.available_width() - 360. - ui.spacing().item_spacing.x * 4. - 2.)
                                .max(90.);
                        self.workspace_player_scope(ui, scope_width);
                        self.workspace_player_volume(ui);
                        self.workspace_player_eq(ui);
                    },
                );
            }
        });
    }
    fn workspace_player_buttons(&mut self, ui: &mut egui::Ui) {
        for action in 0..4 {
            let playing = self.playback_owner == playback_owner::Owner::Player && self.playing[0];
            let (icon, label) = match action {
                0 => (icons::Icon::Previous, "Previous"),
                1 if playing => (icons::Icon::Pause, "Pause"),
                1 => (icons::Icon::Play, "Play"),
                2 => (icons::Icon::Stop, "Stop"),
                _ => (icons::Icon::Next, "Next"),
            };
            if icons::button(ui, icon, "", action == 1, egui::vec2(58., 48.))
                .on_hover_text(label)
                .clicked()
            {
                match action {
                    0 => {
                        if let Some(index) = self.loaded[0] {
                            self.play(0, index.saturating_sub(1));
                        }
                    }
                    1 => {
                        if self.podcasts.is_active() {
                            self.toggle_player();
                        } else if self.loaded[0].is_none() && !self.queue.is_empty() {
                            let index = self.queue.remove(0);
                            self.play(0, index);
                        } else if self.loaded[0].is_none()
                            && let Some(index) = self.selected
                        {
                            self.play(0, index);
                        } else {
                            self.toggle_player();
                        }
                    }
                    2 => self.stop_player(),
                    _ => self.next(),
                }
            }
        }
    }
    fn workspace_player_track_display(&mut self, ui: &mut egui::Ui) {
        let position = self
            .audio
            .as_ref()
            .map_or(0., |audio| audio.source_position(0));
        let duration = self.loaded_track(0).and_then(|track| {
            track
                .preparation
                .analysis
                .as_ref()
                .map(|analysis| analysis.duration)
                .or_else(|| {
                    track
                        .preparation
                        .extensions
                        .get("duration_seconds")
                        .and_then(|value| value.as_f64())
                        .filter(|duration| *duration > 0.)
                })
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{:02}:{:02} / {}",
                    position as u64 / 60,
                    position as u64 % 60,
                    duration
                        .map(|duration| format!(
                            "{:02}:{:02}",
                            duration as u64 / 60,
                            duration as u64 % 60
                        ))
                        .unwrap_or_else(|| "--:--".into())
                ))
                .monospace()
                .size(23.)
                .color(skin::accent(ui)),
            );
            if ui
                .add_enabled(
                    self.loaded_track(0).is_some(),
                    egui::Button::new("Genius / lyrics"),
                )
                .clicked()
                && let Some(path) = self.loaded_track(0).map(|t| t.path.clone())
            {
                self.genius.open_for(&path);
            }
        });
        crate::scrolling_text::show(
            ui,
            "player-title",
            self.title(0),
            ui.available_width(),
            egui::FontId::proportional(16.),
            ui.visuals().text_color(),
        );
        let metadata = self
            .loaded_track(0)
            .map(|track| {
                format!(
                    "{} · {} BPM · {}",
                    track
                        .path
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_uppercase(),
                    track
                        .preparation
                        .bpm
                        .map(|bpm| format!("{bpm:.1}"))
                        .unwrap_or_else(|| "--".into()),
                    track.preparation.harmonic_key.as_deref().unwrap_or("--")
                )
            })
            .unwrap_or_else(|| "Local / network library".into());
        ui.add(egui::Label::new(RichText::new(metadata).weak()).truncate());
    }
    fn workspace_player_scope(&self, ui: &mut egui::Ui, width: f32) {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 48.), egui::Sense::hover());
        ui.painter().rect_filled(rect, 2., egui::Color32::BLACK);
        if let Some(audio) = &self.audio {
            for index in 0..48 {
                let value = f32::from_bits(
                    audio.controls.scope[0][index * 2].load(std::sync::atomic::Ordering::Relaxed),
                )
                .clamp(0., 1.);
                let x = rect.left() + index as f32 * rect.width() / 48.;
                ui.painter().line_segment(
                    [
                        egui::pos2(x, rect.bottom() - 3.),
                        egui::pos2(x, rect.bottom() - 3. - value * 42.),
                    ],
                    egui::Stroke::new(1.5, GOLD),
                );
            }
        }
        response.on_hover_text("Live measured output amplitude history");
    }
    fn workspace_player_volume(&mut self, ui: &mut egui::Ui) {
        ui.allocate_ui_with_layout(
            egui::vec2(180., 54.),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                ui.set_min_width(180.);
                ui.spacing_mut().slider_width = 100.;
                ui.add(egui::Slider::new(&mut self.volume, 0..=100).text("Vol"));
            },
        );
    }
    fn workspace_player_eq(&mut self, ui: &mut egui::Ui) {
        ui.allocate_ui_with_layout(
            egui::vec2(180., 54.),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_width(180.);
                ui.spacing_mut().item_spacing.y = 0.;
                ui.spacing_mut().interact_size.y = 18.;
                ui.spacing_mut().slider_width = 115.;
                for (band, label) in ["Low", "Mid", "High"].iter().enumerate() {
                    if ui
                        .add(
                            egui::Slider::new(&mut self.eq[0][band], -12. ..=12.)
                                .text(*label)
                                .show_value(false),
                        )
                        .on_hover_text("Player EQ · -12 to +12 dB")
                        .changed()
                        && let Some(audio) = &self.audio
                    {
                        audio.set_eq(0, band, self.eq[0][band]);
                    }
                }
            },
        );
    }
    fn set_player_mode(&mut self, ctx: &egui::Context, mode: u8) {
        if mode != 0 {
            self.workspace.enabled = false;
        }
        self.player_mode = mode;
        if mode == 0 {
            ctx.send_viewport_cmd_to(
                egui::ViewportId::ROOT,
                egui::ViewportCommand::WindowLevel(if self.player_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                }),
            );
            self.resize_player(ctx, self.library_open && self.layout.parent[1] == Some(0));
        } else {
            let size = if mode == 1 {
                egui::vec2(520., 210.)
            } else {
                egui::vec2(620., 100.)
            };
            ctx.send_viewport_cmd_to(
                egui::ViewportId::ROOT,
                egui::ViewportCommand::MinInnerSize(size * 0.7),
            );
            ctx.send_viewport_cmd_to(
                egui::ViewportId::ROOT,
                egui::ViewportCommand::InnerSize(size),
            );
            ctx.send_viewport_cmd_to(
                egui::ViewportId::ROOT,
                egui::ViewportCommand::WindowLevel(if self.player_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                }),
            );
        }
    }
    fn player_view_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Player view", |ui| {
            let height = (ui.ctx().viewport_rect().height() - 65.).max(55.);
            egui::ScrollArea::vertical()
                .id_salt("player-view-menu-scroll")
                .max_height(height)
                .show(ui, |ui| {
                    for (mode, name) in [
                        (0, "Full player"),
                        (1, "Compact player"),
                        (2, "Taskbar mini player"),
                    ] {
                        if ui
                            .selectable_label(self.player_mode == mode, name)
                            .clicked()
                        {
                            self.set_player_mode(ui.ctx(), mode);
                            ui.close();
                        }
                    }
                    if ui
                        .checkbox(&mut self.player_on_top, "Always on top")
                        .changed()
                    {
                        if let Err(error) = save_player_on_top(self.player_on_top) {
                            self.status = format!("Always on top changed; could not save: {error}");
                        }
                        ui.ctx().send_viewport_cmd_to(
                            egui::ViewportId::ROOT,
                            egui::ViewportCommand::WindowLevel(if self.player_on_top {
                                egui::WindowLevel::AlwaysOnTop
                            } else {
                                egui::WindowLevel::Normal
                            }),
                        );
                    }
                    self.player_fade_controls(ui);
                });
        });
    }
    fn small_player_ui(&mut self, ui: &mut egui::Ui) {
        let mini = self.player_mode == 2;
        let design = if mini {
            egui::vec2(620., 100.)
        } else {
            egui::vec2(520., 210.)
        };
        let scale = (ui.available_width() / design.x)
            .min(ui.available_height() / design.y)
            .max(0.01);
        window_layout::fitted_content(ui, "small-player", design, scale, |ui| {
            skin::panel(ui, false, |ui| {
                ui.set_min_size(design - egui::vec2(20., 20.));
                ui.horizontal(|ui| {
                    let title = ui.add(
                        egui::Label::new(RichText::new("AMP VERSE").strong())
                            .sense(egui::Sense::click_and_drag()),
                    );
                    if title.drag_started() {
                        ui.ctx().send_viewport_cmd_to(
                            egui::ViewportId::ROOT,
                            egui::ViewportCommand::StartDrag,
                        );
                    }
                    self.player_view_menu(ui);
                    if ui
                        .button("Full")
                        .on_hover_text("Restore full player and attached panels")
                        .clicked()
                    {
                        self.set_player_mode(ui.ctx(), 0);
                    }
                    if ui
                        .button("_")
                        .on_hover_text("Minimize to taskbar")
                        .clicked()
                    {
                        ui.ctx().send_viewport_cmd_to(
                            egui::ViewportId::ROOT,
                            egui::ViewportCommand::Minimized(true),
                        );
                    }
                });
                if !mini {
                    ui.allocate_ui(egui::vec2(480., 30.), |ui| {
                        crate::scrolling_text::show(
                            ui,
                            "player-window-title",
                            self.title(0),
                            480.,
                            egui::FontId::proportional(16.),
                            skin::signal(ui),
                        );
                    });
                    let position = self.audio.as_ref().map_or(0., |a| a.source_position(0));
                    ui.label(format!(
                        "{:02}:{:02}",
                        position as u64 / 60,
                        position as u64 % 60
                    ));
                }
                ui.horizontal(|ui| {
                    for (label, action) in [
                        ("|<", 0),
                        (
                            if self.playback_owner == playback_owner::Owner::Player
                                && self.playing[0]
                            {
                                "Pause"
                            } else {
                                "Play"
                            },
                            1,
                        ),
                        ("Stop", 2),
                        (">|", 3),
                    ] {
                        if ui.add_sized([46., 30.], egui::Button::new(label)).clicked() {
                            match action {
                                0 => {
                                    if let Some(i) = self.loaded[0] {
                                        self.play(0, i.saturating_sub(1));
                                    }
                                }
                                1 => {
                                    if self.loaded[0].is_none() {
                                        if let Some(i) =
                                            self.selected.or_else(|| self.queue.first().copied())
                                        {
                                            self.play(0, i);
                                        }
                                    } else {
                                        self.toggle_player();
                                    }
                                }
                                2 => self.stop_player(),
                                _ => self.next(),
                            }
                        }
                    }
                    if mini {
                        ui.allocate_ui(egui::vec2(170., 28.), |ui| {
                            crate::scrolling_text::show(
                                ui,
                                "mini-player-title",
                                self.title(0),
                                170.,
                                egui::FontId::proportional(14.),
                                ui.visuals().text_color(),
                            );
                        });
                    }
                    ui.spacing_mut().slider_width = 90.;
                    ui.add(egui::Slider::new(&mut self.volume, 0..=100).show_value(false))
                        .on_hover_text("Master volume");
                });
                if !mini {
                    ui.horizontal(|ui| {
                        ui.toggle_value(&mut self.shuffle, "Shuffle");
                        ui.toggle_value(&mut self.repeat_one, "Repeat one");
                        if ui.button("EQ").clicked() {
                            self.eq_open = true;
                        }
                    });
                }
            });
        });
    }
    fn resize_player(&self, ctx: &egui::Context, expanded: bool) {
        if self.workspace.enabled {
            return;
        }
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::MinInnerSize(if expanded {
                egui::vec2(400., 300.)
            } else {
                egui::vec2(400., 150.)
            }),
        );
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::InnerSize(player_window_size(
                ctx.input(|i| i.viewport().inner_rect.map(|r| r.size())),
                expanded,
            )),
        );
    }
    fn expand_smart_list(&mut self) {
        self.find_suggestions(self.queue.clone(), true);
    }
    fn curate_playlist(&mut self) {
        if self.queue.len() > 1000 {
            self.status = "Smart Lists support up to 1,000 songs at a time".into();
            return;
        }
        if let Some(lib) = &self.library {
            let songs: Vec<_> = self
                .queue
                .iter()
                .map(|&i| &lib.tracks[i].preparation)
                .collect();
            let unknown = songs
                .iter()
                .filter(|p| {
                    p.bpm.is_none()
                        || p.harmonic_key.is_none()
                        || amp_core::smart::energy(p).is_none()
                })
                .count();
            let order = amp_core::smart::order(&songs);
            self.queue = order.iter().map(|&i| self.queue[i]).collect();
            self.queue_selected = None;
            self.status = format!(
                "Smart List ordered {} songs · first song anchors energy · {unknown} missing BPM/key/energy; review before mixing",
                self.queue.len()
            );
        }
    }
    fn source_event_snapshot(&self) -> serde_json::Value {
        let mut state = self.control_snapshot();
        state["source_intents"] = serde_json::json!({"ui":self.remote_intent,"engine":std::array::from_fn::<_,6,_>(|deck|self.audio.as_ref().map_or(0,|audio|audio.intent_generation(deck)))});
        state
    }
    fn start_control(&mut self, ctx: &egui::Context) {
        if self.control.take().is_some() {
            self.control_restart = Some(std::time::Instant::now() + Duration::from_millis(200));
            self.control_status = "Restarting show control; audio continues".into();
            return;
        }
        if self.control_start.is_some() {
            return;
        }
        self.control_restart = None;
        let input = remote_catalog::Input {
            library: self.library.clone(),
            settings: self.run.settings.clone(),
            playlists: self.dj_browser.playlists.clone(),
        };
        let key = self.control_catalog_key();
        let address = self.control_bind.clone();
        let password = (!self.control_password.is_empty()).then(|| self.control_password.clone());
        let (tx, rx) = mpsc::channel();
        self.control_start = Some(rx);
        self.control_status = "Preparing Remote / Web UI library... Playback continues.".into();
        let context = ctx.clone();
        std::thread::spawn(move || {
            let value =
                remote_catalog::build(input.library.as_ref(), &input.settings, &input.playlists);
            let _ = tx.send(remote_catalog::Startup {
                key,
                value,
                address,
                password,
            });
            context.request_repaint();
        });
    }
    fn poll_control_start(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.control_start else {
            return;
        };
        let startup = match rx.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.control_start = None;
                self.control_status =
                    "Remote library preparation stopped. Try Start remote service again.".into();
                return;
            }
        };
        self.control_start = None;
        match control::Control::start(ctx, &startup.address, startup.password) {
            Ok(c) => {
                c.catalog(startup.value);
                self.remote_catalog = Default::default();
                self.remote_catalog.ready(startup.key);
                self.control_status = format!("Companion HTTP / WebSocket - {}", c.address);
                self.catalog_updated = std::time::Instant::now() - Duration::from_secs(3);
                c.publish(self.source_event_snapshot());
                self.control = Some(c);
            }
            Err(error) => self.control_status = format!("Remote unavailable: {error}"),
        }
    }
    fn poll_control(&mut self) {
        let mut commands = Vec::new();
        if let Some(c) = &self.control {
            for _ in 0..8 {
                match c.commands.try_recv() {
                    Ok(command) => commands.push(command),
                    Err(_) => break,
                }
            }
        }
        for command in commands {
            let result = if std::time::Instant::now() > command.deadline {
                Err("Command expired before execution".into())
            } else {
                self.execute_control(command.request.command)
            };
            let reply = control::Reply {
                id: command.request.id,
                ok: result.is_ok(),
                status: if result.is_ok() {
                    "accepted"
                } else {
                    "rejected"
                }
                .into(),
                error: result.err(),
            };
            let _ = command.reply.send(reply);
        }
    }
    fn edit_smart_in_library(&mut self, ui: &mut egui::Ui, id: &str) {
        match amp_core::show::Settings::load(&self.root) {
            Ok(settings) if settings.playlists.iter().any(|p| p.id == id) => {
                self.show_editor.open_playlist(id, &self.root, &settings);
                self.activate(ui, Some(skin::Module::Library));
            }
            Ok(_) => {
                self.status =
                    "That Smart Playlist no longer exists. Reload saved rules in Library.".into()
            }
            Err(error) => self.status = format!("Could not open Smart Playlist: {error}"),
        }
    }
    fn loaded_auto_playlist_info(&self) -> Option<(&str, &str)> {
        if let Some(profile) = &self.run.profile {
            Some((
                "Smart",
                dj_browser::smart_playlist_name(profile, &self.run.settings),
            ))
        } else if self.run.has_regular_playlist() {
            self.run.playlist.as_deref().map(|name| ("Regular", name))
        } else {
            None
        }
    }
    fn performance_controls(&mut self, ui: &mut egui::Ui) {
        let loaded = self.loaded_auto_playlist_info().is_some();
        let mut enabled = self.run.auto;
        let old = enabled;
        skin::switch(ui, &mut enabled, "Auto Mix");
        if enabled != old {
            self.run.failure = None;
            let result = if enabled && !loaded {
                Err("Load a playlist for Auto Mix from the DJ Library first.".into())
            } else {
                self.execute_control(control::Action::AutoDj { enabled })
            };
            if let Err(error) = result {
                self.status = error.clone();
                self.run.failure = Some(error);
            }
            self.auto_dj_controls = self.run.auto;
        }
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique("auto-dj-menu-visible"), loaded);
        });
        if let Some((kind, name)) = self.loaded_auto_playlist_info() {
            ui.separator();
            ui.label("Playlist");
            ui.weak("|");
            ui.label(kind);
            ui.weak("|");
            let width = (ui.available_width() - 340.).clamp(80., 360.);
            ui.scope(|ui| {
                ui.set_max_width(width);
                ui.add(egui::Label::new(egui::RichText::new(name).strong()).truncate())
            })
            .inner
            .on_hover_text(name);
        }
        ui.separator();
        let settings = icons::button(
            ui,
            icons::Icon::Settings,
            "DJ Settings",
            false,
            egui::vec2(158., 36.),
        );
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique("dj-status-settings-button"), settings.rect);
        });
        if settings.clicked() {
            self.open_dj_settings(ui.ctx());
        }
        self.reports.button(ui);
    }
    fn performance_mix_options(&mut self, ui: &mut egui::Ui) {
        ui.weak("Auto Mix ON uses the engine. OFF leaves the decks under manual control.");
        let mut style = self.run.style;
        ui.horizontal_wrapped(|ui| {
            for value in [
                amp_core::show::Style::Hype,
                amp_core::show::Style::Steady,
                amp_core::show::Style::Chill,
            ] {
                ui.selectable_value(&mut style, value, format!("{value:?}"));
            }
        });
        ui.weak("Hype favours more active mixes; Steady keeps energy similar; Chill favours calmer choices.");
        if style != self.run.style
            && let Err(error) = self.execute_control(control::Action::SetStyle { style })
        {
            self.status = error;
        }
    }
    fn sampler_ui(&mut self, ui: &mut egui::Ui) {
        if !self.sampler.started {
            self.sampler.started = true;
            if self.sampler.has_saved() {
                match self.ensure_audio() {
                    Ok(()) => self.sampler.restore(),
                    Err(e) => self.sampler.status = e,
                }
            }
        }
        let actions = self.sampler.show(ui, self.audio.as_ref());
        for action in actions {
            if let sampler::Action::Browse(pad) = action {
                self.sample_library.open = true;
                self.sample_library.side = 0;
                self.sample_library.pad = pad;
                continue;
            }
            if let Err(e) = self.ensure_audio() {
                self.sampler.status = e;
                continue;
            }
            let triggered = matches!(&action, sampler::Action::Trigger(_));
            let engine = self.audio.as_mut().unwrap();
            let result = match action {
                sampler::Action::Browse(_) => Ok(()),
                sampler::Action::Load(pad) => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter(
                            "Sound effects",
                            &["wav", "mp3", "flac", "ogg", "opus", "m4a", "aac"],
                        )
                        .pick_file()
                    {
                        self.sampler.request_load(pad, path);
                    }
                    Ok(())
                }
                sampler::Action::Trigger(pad) => self.sampler.trigger(engine, pad),
                sampler::Action::Stop(pad) => engine.sample_stop(Some(pad)),
                sampler::Action::Clear(pad) => self.sampler.clear(pad, engine),
                sampler::Action::StopAll => engine.sample_stop(None),
            };
            if let Err(e) = result {
                self.sampler.status = e;
            } else if triggered {
                self.claim_playback(playback_owner::Owner::Dj, usize::MAX, false);
            }
        }
    }
    fn dj_ui(&mut self, ui: &mut egui::Ui) {
        self.release_jog_wheels(ui.ctx());
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|input| input.focused) {
            for event in ui.input(|input| input.events.clone()) {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                    && !modifiers.ctrl
                    && !modifiers.alt
                    && !modifiers.command
                    && let Some(pad) = sampler::shortcut(key)
                {
                    self.side_sample_action(
                        usize::from(modifiers.shift),
                        sampler::Action::Trigger(pad),
                    );
                }
            }
        }
        self.deck_workspace_ui(ui);
    }
    fn add_dropped_to_queue(&mut self, path: PathBuf) {
        let result = (|| -> Result<usize, String> {
            let absolute = path.canonicalize().map_err(|error| error.to_string())?;
            let base = self
                .root
                .canonicalize()
                .map_err(|error| error.to_string())?;
            let relative = absolute
                .strip_prefix(base)
                .map_err(|_| "Add this folder to the indexed Library before queueing its songs")?;
            self.library
                .as_ref()
                .and_then(|library| {
                    library
                        .tracks
                        .iter()
                        .position(|track| track.path == relative)
                })
                .ok_or("Rescan Library to index this song before queueing it".into())
        })();
        match result {
            Ok(index) => {
                if self.run.auto {
                    let eligible = self
                        .run
                        .profile
                        .as_ref()
                        .zip(self.library.as_ref())
                        .is_some_and(|(profile, library)| {
                            amp_core::show::eligible(profile, &library.tracks[index])
                        });
                    if !eligible {
                        self.status =
                            "That song is outside the active Auto Mix rules; it was not queued"
                                .into();
                        return;
                    }
                    self.run.future_candidates.push_back(index);
                }
                self.queue.push(index);
                self.status = "Song added to the queue; playback unchanged".into();
            }
            Err(error) => self.status = error,
        }
    }
    fn cue_command(&mut self, side: usize, operation: side_deck::Operation) -> Result<(), String> {
        if side > 1 {
            return Err("Cue side must be 0 (left) or 1 (right)".into());
        }
        match operation {
            side_deck::Operation::Load { song } => {
                let index = self.find_song(&song)?;
                let track = self
                    .library
                    .as_ref()
                    .and_then(|library| library.tracks.get(index))
                    .ok_or("Track unavailable")?;
                self.sides[side]
                    .load(amp_core::music_sources::audio_path(&self.root, &track.path))?;
            }
            side_deck::Operation::Play => {
                self.sides[side].play()?;
                self.claim_playback(playback_owner::Owner::Dj, usize::MAX, false);
            }
            side_deck::Operation::Pause => self.sides[side].pause(),
            side_deck::Operation::Stop => self.sides[side].stop(),
            side_deck::Operation::Seek { seconds } => self.sides[side].seek(seconds)?,
            side_deck::Operation::Volume { value } => self.sides[side].gain(value)?,
            side_deck::Operation::HotCue { number } => {
                let cue = self.sides[side]
                    .track
                    .as_ref()
                    .and_then(|track| {
                        u16::try_from(number)
                            .ok()
                            .and_then(|number| hot_cues::slot(&track.preparation, number))
                    })
                    .filter(|_| number > 0)
                    .ok_or("Cue number not found")?
                    .seconds;
                self.sides[side].seek(cue)?;
            }
            side_deck::Operation::Send { deck } => {
                let target = self.requested_deck(deck, true);
                let path = self.sides[side]
                    .config
                    .path
                    .clone()
                    .ok_or("Load a cue track first")?;
                self.safe_load_path(target, path, Some(self.sides[side].position()))?;
            }
        }
        Ok(())
    }
    fn safe_load_path(
        &mut self,
        deck: usize,
        path: PathBuf,
        cue: Option<f64>,
    ) -> Result<(), String> {
        self.safe_load_path_mode(deck, path, cue, false)
    }
    fn safe_load_original_path(
        &mut self,
        deck: usize,
        path: PathBuf,
        cue: Option<f64>,
    ) -> Result<(), String> {
        self.safe_load_path_mode(deck, path, cue, true)
    }
    fn safe_load_path_mode(
        &mut self,
        deck: usize,
        path: PathBuf,
        cue: Option<f64>,
        original: bool,
    ) -> Result<(), String> {
        let result = self.try_safe_load_path(deck, path, cue, original);
        if result.is_err()
            && let Some(audio) = &self.audio
        {
            audio.restore_stem_mode_request(deck);
        }
        result
    }
    fn try_safe_load_path(
        &mut self,
        deck: usize,
        path: PathBuf,
        cue: Option<f64>,
        original: bool,
    ) -> Result<(), String> {
        if deck >= deck_rack::NAMES.len() {
            return Err("Choose a deck from A1–A3 or B1–B3".into());
        }
        if self.audio.as_ref().is_some_and(|audio| {
            audio.playing(deck) || (self.pair().contains(&deck) && audio.fading())
        }) || (self.run.auto
            && self
                .run
                .preloaded
                .is_some_and(|(reserved, _)| reserved == deck))
        {
            self.pending_load[deck] = Some((path, cue));
            if let Some(audio) = &self.audio {
                audio.restore_stem_mode_request(deck);
            }
            self.status = format!(
                "Deck {} replacement staged. Stop it, then Apply staged track.",
                deck_rack::NAMES[deck]
            );
            return Ok(());
        }
        let path = path.canonicalize().map_err(|error| error.to_string())?;
        let root = path
            .parent()
            .ok_or("Audio file folder missing")?
            .to_path_buf();
        let mut preparation = amp_core::preparation::load(&path)?;
        let saved_preparation = preparation.clone();
        manual_load::full_track(&mut preparation);
        if let Some(cue) = cue {
            manual_load::seek(&mut preparation, cue)?;
        }
        let track = amp_core::Track {
            path: path.file_name().ok_or("Audio filename missing")?.into(),
            title: preparation
                .extensions
                .get("title")
                .and_then(|value| value.as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }),
            preparation,
        };
        self.ensure_audio()?;
        let audio = self.audio.as_mut().unwrap();
        if original {
            audio.load_original(deck, &root, &track, false)?;
        } else {
            audio.load(deck, &root, &track, false)?;
        }
        self.cancel_deck_automation(deck);
        if deck == 0 {
            self.auto = false;
        }
        let file_key = playlist_sync::root_key(&path);
        self.loaded[deck] = self.library.as_ref().and_then(|library| {
            library.tracks.iter().position(|track| {
                playlist_sync::root_key(&amp_core::music_sources::audio_path(
                    &self.root,
                    &track.path,
                )) == file_key
            })
        });
        let mut snapshot = track;
        snapshot.preparation = saved_preparation;
        self.loaded_snapshot[deck] = Some(snapshot);
        self.loaded_origin[deck] = Some(root);
        self.pending_load[deck] = None;
        self.status = format!(
            "Deck {} prepared; playback unchanged",
            deck_rack::NAMES[deck]
        );
        Ok(())
    }
    /// Change only the loaded deck's audio representation, retaining its executed timeline.
    fn reload_deck_audio_mode(&mut self, deck: usize) -> Result<(), String> {
        let result = self.try_reload_deck_audio_mode(deck);
        if result.is_err()
            && let Some(audio) = &self.audio
        {
            audio.restore_stem_mode_request(deck);
        }
        result
    }
    fn try_reload_deck_audio_mode(&mut self, deck: usize) -> Result<(), String> {
        if deck >= deck_rack::NAMES.len() {
            return Err("Choose a deck from A1–A3 or B1–B3".into());
        }
        let mut track = self
            .loaded_track(deck)
            .cloned()
            .ok_or("Load a local song first")?;
        let root = self.loaded_origin[deck]
            .clone()
            .unwrap_or_else(|| self.root.clone());
        let paired = self.pair().contains(&deck);
        let audio = self.audio.as_mut().ok_or("Start the audio engine first")?;
        if self.run.auto || audio.playing(deck) || (paired && audio.fading()) {
            return Err(
                "Turn AutoMix off and pause this deck before changing its audio mode.".into(),
            );
        }
        if !audio.loaded(deck) || !audio.load_current(deck) {
            return Err("Wait for this deck's current song to finish loading.".into());
        }
        let position = audio.source_position(deck);
        let origin = position - audio.position(deck);
        let (start, end) = mode_reload::range(
            position,
            origin,
            audio.controls.duration_frames[deck].load(std::sync::atomic::Ordering::Relaxed),
            audio.sample_rate,
        )?;
        track.preparation.cue_in = start;
        track.preparation.cue_out = Some(end);
        // No manual-load crop policy, queue mutation, song replacement or other-deck action.
        audio.load(deck, &root, &track, false)?;
        self.status = format!(
            "Deck {} audio mode reloaded at its paused position",
            deck_rack::NAMES[deck]
        );
        Ok(())
    }
    fn recue_deck(&mut self, deck: usize) {
        if let Some(mut track) = self.loaded_track(deck).cloned()
            && let Some(audio) = &mut self.audio
        {
            manual_load::full_track(&mut track.preparation);
            let root = self.loaded_origin[deck].as_deref().unwrap_or(&self.root);
            match audio.load(deck, root, &track, false) {
                Err(error) => self.status = error,
                Ok(()) => {
                    self.cancel_deck_automation(deck);
                    if deck == 0 {
                        self.auto = false;
                    }
                }
            }
        }
    }
    fn side_panel(&mut self, ui: &mut egui::Ui, side: usize, width: f32, height: f32, below: bool) {
        let accent = if side == 0 { ORANGE } else { CYAN };
        let panel = ui.push_id(("side-tools", side), |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(width, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    skin::panel(ui, false, |ui| {
                        ui.set_width((width - 16.).max(14.));
                        ui.set_min_height((height - 16.).max(50.));
                        self.sides[side].header(ui, accent);
                        if self.sides[side].config.collapsed {
                            ui.add(
                                egui::Label::new(if self.sides[side].config.cue {
                                    "C"
                                } else {
                                    "S"
                                })
                                .truncate(),
                            );
                            return;
                        }
                        egui::ScrollArea::vertical()
                            .id_salt("side-controls")
                            .max_height((height - 80.).max(150.))
                            .show(ui, |ui| {
                                if self.sides[side].config.cue {
                                    if let Some((path, cue, deck)) =
                                        self.sides[side].show_cue(ui, accent)
                                        && let Err(error) =
                                            self.safe_load_path(deck, path, Some(cue))
                                    {
                                        self.status = error;
                                    }
                                    if self.sides[side].playing() {
                                        self.claim_playback(
                                            playback_owner::Owner::Dj,
                                            usize::MAX,
                                            false,
                                        );
                                    }
                                } else {
                                    if side == 0 {
                                        if !self.sampler.started {
                                            self.sampler.started = true;
                                            if self.sampler.has_saved()
                                                && self.ensure_audio().is_ok()
                                            {
                                                self.sampler.restore();
                                            }
                                        }
                                        let actions = self.sampler.compact(
                                            ui,
                                            self.audio.as_ref(),
                                            accent,
                                            if below { 9 } else { 3 },
                                        );
                                        if (!actions.is_empty() || self.sampler.needs_audio())
                                            && let Err(error) = self.ensure_audio()
                                        {
                                            self.sampler.status = error;
                                            return;
                                        }
                                        for action in actions {
                                            self.side_sample_action(0, action);
                                        }
                                    } else {
                                        if !self.right_sampler.started {
                                            self.right_sampler.started = true;
                                            if self.right_sampler.has_saved()
                                                && self.ensure_right_samples().is_ok()
                                            {
                                                self.right_sampler.restore();
                                            }
                                        }
                                        let actions = self.right_sampler.compact(
                                            ui,
                                            self.right_sample_audio.as_ref(),
                                            accent,
                                            if below { 9 } else { 3 },
                                        );
                                        if (!actions.is_empty() || self.right_sampler.needs_audio())
                                            && let Err(error) = self.ensure_right_samples()
                                        {
                                            self.right_sampler.status = error;
                                            return;
                                        }
                                        for action in actions {
                                            self.side_sample_action(1, action);
                                        }
                                    }
                                }
                            });
                    });
                },
            );
        });
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(("dj-cue-pads", side)).with("screen"),
                (panel.response.rect, ui.layer_id()),
            )
        });
    }
    fn ensure_right_samples(&mut self) -> Result<(), String> {
        if self.right_sample_audio.is_none() {
            let audio = mixer::Engine::with_output(self.outputs.selected.as_deref())?;
            audio.set_master(self.volume as f32 / 100.);
            self.right_sample_audio = Some(audio);
        }
        Ok(())
    }
    fn side_sample_action(&mut self, side: usize, action: sampler::Action) {
        if let sampler::Action::Browse(pad) = action {
            self.sample_library.open = true;
            self.sample_library.side = side;
            self.sample_library.pad = pad;
            return;
        }
        if matches!(
            &action,
            sampler::Action::Load(_) | sampler::Action::Trigger(_) | sampler::Action::Clear(_)
        ) {
            let result = if side == 0 {
                self.ensure_audio()
            } else {
                self.ensure_right_samples()
            };
            if let Err(error) = result {
                self.status = error;
                return;
            }
        }
        let triggered = matches!(&action, sampler::Action::Trigger(_));
        let (sampler, audio) = if side == 0 {
            (&mut self.sampler, self.audio.as_mut())
        } else {
            (&mut self.right_sampler, self.right_sample_audio.as_mut())
        };
        let Some(audio) = audio else {
            return;
        };
        let result = match action {
            sampler::Action::Browse(_) => Ok(()),
            sampler::Action::Load(pad) => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        "Audio",
                        &["wav", "mp3", "flac", "ogg", "m4a", "opus", "aac"],
                    )
                    .pick_file()
                {
                    sampler.request_load(pad, path);
                }
                Ok(())
            }
            sampler::Action::Trigger(pad) => sampler.trigger(audio, pad),
            sampler::Action::Stop(pad) => audio.sample_stop(Some(pad)),
            sampler::Action::Clear(pad) => sampler.clear(pad, audio),
            sampler::Action::StopAll => audio.sample_stop(None),
        };
        if let Err(error) = result {
            sampler.status = error;
        } else if triggered {
            self.claim_playback(playback_owner::Owner::Dj, usize::MAX, false);
        }
    }
    fn main_hot_cues_count(
        &mut self,
        ui: &mut egui::Ui,
        deck: usize,
        accent: egui::Color32,
        count: usize,
    ) {
        self.main_hot_cues_count_heading(ui, deck, accent, count, !self.rack.six);
    }
    fn main_hot_cues_count_heading(
        &mut self,
        ui: &mut egui::Ui,
        deck: usize,
        accent: egui::Color32,
        count: usize,
        heading: bool,
    ) {
        self.main_hot_cues_styled(ui, deck, accent, count, heading, None);
    }
    /// `style`: optional (pad height, mirrored) for the large deck-card pads.
    fn main_hot_cues_styled(
        &mut self,
        ui: &mut egui::Ui,
        deck: usize,
        accent: egui::Color32,
        count: usize,
        heading: bool,
        style: Option<(f32, bool)>,
    ) {
        let prep = self.loaded_track(deck).map(|t| t.preparation.clone());
        let action = match style {
            Some((height, mirror)) => {
                hot_cues::pads_styled(ui, prep.as_ref(), accent, count, heading, height, mirror)
            }
            None => hot_cues::pads_count_named(ui, prep.as_ref(), accent, count, heading),
        };
        if let Some(action) = action {
            let position = self.audio.as_ref().map_or(0., |a| a.source_position(deck));
            match action {
                hot_cues::Action::Jump(seconds) => {
                    self.seek_deck_relative(deck, seconds - position)
                }
                _ => {
                    if let Some(track) = self.loaded_track(deck).cloned() {
                        let path = self.loaded_origin[deck]
                            .as_deref()
                            .unwrap_or(&self.root)
                            .join(&track.path);
                        match hot_cues::edit(
                            self.loaded_origin[deck].as_deref().unwrap_or(&self.root),
                            &path,
                            &track.preparation,
                            action,
                            position,
                        ) {
                            Ok(saved) => {
                                let mut snapshot = track;
                                hot_cues::update_snapshot(&mut snapshot.preparation, saved);
                                self.loaded_snapshot[deck] = Some(snapshot);
                            }
                            Err(error) => self.status = error,
                        }
                    }
                }
            }
        }
    }
    fn seek_deck_relative(&mut self, deck: usize, delta: f64) {
        self.note_remote_intent(deck);
        if deck >= 6 || !delta.is_finite() {
            self.status = "Choose a valid seek and deck".into();
            return;
        }
        let Some(mut track) = self.loaded_track(deck).cloned() else {
            self.status = "Load a track before seeking".into();
            return;
        };
        let Some(audio) = &self.audio else {
            return;
        };
        let was_playing = audio.playing(deck);
        manual_load::full_track(&mut track.preparation);
        let end = track.preparation.cue_out.or(track
            .preparation
            .analysis
            .as_ref()
            .map(|a| a.duration));
        let position = (audio.source_position(deck) + delta).max(0.);
        track.preparation.cue_in = end.map_or(position, |end| position.min((end - 0.02).max(0.)));
        if let Some(audio) = &mut self.audio {
            let result = audio.load(
                deck,
                self.loaded_origin[deck].as_deref().unwrap_or(&self.root),
                &track,
                was_playing,
            );
            match result {
                Err(error) => self.status = error,
                Ok(()) => {
                    self.cancel_deck_automation(deck);
                    if deck == 0 {
                        self.auto = false;
                    }
                }
            }
        }
    }
    fn jog_wheel(&mut self, ui: &mut egui::Ui, deck: usize, wheel: &egui::Response) {
        let Some(position) = wheel.interact_pointer_pos() else {
            if wheel.hovered() {
                let scroll: f32 = ui.input(|i| {
                    i.raw
                        .events
                        .iter()
                        .filter_map(|event| {
                            if let egui::Event::MouseWheel { delta, .. } = event {
                                Some(delta.y)
                            } else {
                                None
                            }
                        })
                        .sum()
                });
                if scroll != 0. {
                    self.seek_deck_relative(
                        deck,
                        scroll.signum() as f64
                            * if ui.input(|i| i.modifiers.shift) {
                                5.
                            } else {
                                1.
                            },
                    );
                }
            }
            return;
        };
        let relative = position - wheel.rect.center();
        let angle = relative.y.atan2(relative.x);
        if wheel.is_pointer_button_down_on()
            && ui.input(|i| i.pointer.primary_down())
            && self.jog_resume[deck].is_none()
            && self.audio.is_some()
        {
            self.begin_jog(deck, angle, ui.ctx().viewport_id());
            ui.ctx().request_repaint_after(Duration::from_millis(8));
            return;
        }
        if wheel.is_pointer_button_down_on() && self.jog_resume[deck].is_some() {
            let delta = (angle - self.jog_angle[deck] + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            self.jog_angle[deck] = angle;
            let seconds = if relative.length() < wheel.rect.width() * 0.2 {
                let motion = ui.input(|i| i.pointer.delta());
                (motion.x - motion.y) / wheel.rect.width().max(1.) * 1.8
            } else {
                delta / std::f32::consts::TAU * 1.8
            };
            self.jog_target[deck] = (self.jog_target[deck] + seconds as f64).max(0.);
            if let Some(audio) = &self.audio {
                audio.vinyl_target(deck, self.jog_target[deck]);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(8));
        }
    }
    fn seek_waveform(&mut self, ctx: &egui::Context, deck: usize, at: f64) {
        if ctx.input(|i| i.modifiers.alt) {
            self.mix_to_waveform_section(ctx, deck, at);
        } else if let Some(audio) = &self.audio {
            self.seek_deck_relative(deck, at - audio.source_position(deck));
        }
    }
    fn scrub_waveform(&mut self, ctx: &egui::Context, deck: usize, delta: f64, player: bool) {
        if deck >= 6 || !delta.is_finite() {
            return;
        }
        if self.jog_resume[deck].is_none() {
            self.begin_jog_as(
                deck,
                0.,
                ctx.viewport_id(),
                if player {
                    playback_owner::Owner::Player
                } else {
                    playback_owner::Owner::Dj
                },
            );
        }
        if self.jog_resume[deck].is_some() {
            self.jog_target[deck] = (self.jog_target[deck] + delta).max(0.);
            if let Some(audio) = &self.audio {
                audio.vinyl_target(deck, self.jog_target[deck]);
            }
            ctx.request_repaint_after(Duration::from_millis(8));
        }
    }
    fn begin_jog(&mut self, deck: usize, angle: f32, viewport: egui::ViewportId) {
        self.begin_jog_as(deck, angle, viewport, playback_owner::Owner::Dj);
    }
    fn begin_jog_as(
        &mut self,
        deck: usize,
        angle: f32,
        viewport: egui::ViewportId,
        owner: playback_owner::Owner,
    ) {
        if deck < 6
            && self.audio.as_ref().is_some_and(|a| a.loaded(deck))
            && (owner == playback_owner::Owner::Dj || self.playback_owner != owner)
        {
            self.claim_playback(owner, deck, false);
        }
        let Some(audio) = &self.audio else {
            return;
        };
        if deck >= 6 || !audio.loaded(deck) {
            return;
        }
        let paired =
            owner == playback_owner::Owner::Dj && audio.controls.pair_indices().contains(&deck);
        self.jog_auto[deck] = paired && self.run.auto;
        self.jog_resume[deck] = Some((audio.playing(deck), viewport));
        self.jog_angle[deck] = angle;
        self.jog_target[deck] = audio.position(deck);
        if paired {
            self.run.cancel_effects(audio);
            self.run.cancel_automation();
            audio.set_fader(audio.fader());
        }
        if deck == 0 && owner == playback_owner::Owner::Dj {
            self.auto = false;
        }
        if audio.controls.looping[deck].load(std::sync::atomic::Ordering::Relaxed) {
            let _ = audio.loop_toggle(deck, 2.);
        }
        audio.vinyl_target(deck, self.jog_target[deck]);
        if let Err(error) = audio.play(deck) {
            self.status = error;
        }
    }
    fn release_jog_wheels(&mut self, ctx: &egui::Context) {
        self.release_held_loops(ctx);
        if ctx.input(|i| i.pointer.primary_down() && i.viewport().focused.unwrap_or(true)) {
            return;
        }
        for deck in 0..6 {
            if self.jog_resume[deck].is_some_and(|(_, viewport)| {
                let owner_open =
                    if viewport == egui::ViewportId::from_hash_of("amp-minimized-controls") {
                        self.mini.minimized && !self.mini.dismissed
                    } else {
                        self.dj_open
                    };
                viewport != ctx.viewport_id() && owner_open
            }) {
                continue;
            }
            if let Some((resume, _)) = self.jog_resume[deck].take()
                && let Some(audio) = &self.audio
            {
                audio.scratch(deck, false, 0.);
                audio.controls.play[deck].store(resume, std::sync::atomic::Ordering::Relaxed);
                if self.jog_auto[deck]
                    && resume
                    && (self.run.profile.is_some() || self.run.has_regular_playlist())
                {
                    self.run.auto = true;
                }
                self.jog_auto[deck] = false;
            }
        }
    }
    fn library_equalizer(&mut self, ui: &mut egui::Ui) {
        ui.heading("Equalizer");
        ui.weak("Player / Deck A and DJ Deck B · live three-band EQ");
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("library-eq")
            .show(ui, |ui| {
                ui.columns(2, |columns| {
                    for (deck, column) in columns.iter_mut().enumerate() {
                        skin::panel(column, false, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.strong(if deck == 0 {
                                "Player / Deck A"
                            } else {
                                "Deck B"
                            });
                            ui.add_space(12.);
                            ui.horizontal(|ui| {
                                for (band, label) in ["Low", "Mid", "High"].iter().enumerate() {
                                    ui.push_id((deck, band), |ui| {
                                        ui.vertical(|ui| {
                                            ui.label(*label);
                                            ui.spacing_mut().slider_width = 150.;
                                            if ui
                                                .add(
                                                    egui::Slider::new(
                                                        &mut self.eq[deck][band],
                                                        -12. ..=12.,
                                                    )
                                                    .vertical()
                                                    .suffix(" dB"),
                                                )
                                                .changed()
                                                && let Some(audio) = &self.audio
                                            {
                                                audio.set_eq(deck, band, self.eq[deck][band]);
                                            }
                                        });
                                    });
                                }
                            });
                            ui.add_space(12.);
                            if ui.button("Reset to flat").clicked() {
                                self.eq[deck] = [0.; 3];
                                if let Some(audio) = &self.audio {
                                    for band in 0..3 {
                                        audio.set_eq(deck, band, 0.);
                                    }
                                }
                            }
                        });
                    }
                });
            });
    }
    fn dj_effects(&mut self, ctx: &egui::Context) {
        if self.eq_open {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("amp-equalizer"),
                egui::ViewportBuilder::default()
                    .with_title("AMP Verse · Equalizer")
                    .with_icon(app_icon())
                    .with_inner_size([420., 410.])
                    .with_min_inner_size([300., 240.])
                    .with_resizable(true)
                    .with_clamp_size_to_monitor_size(true)
                    .with_window_level(if self.player_on_top {
                        egui::WindowLevel::AlwaysOnTop
                    } else {
                        egui::WindowLevel::Normal
                    }),
                |ui, _| {
                    if ui.input(|i| i.viewport().close_requested()) {
                        self.eq_open = false;
                    }
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.heading("Equalizer");
                        ui.weak("Deck A is used for player playback.");
                        ui.spacing_mut().slider_width =
                            (ui.available_width() - 130.).clamp(80., 240.);
                        for d in 0..2 {
                            ui.separator();
                            ui.strong(if d == 0 { "Player / Deck A" } else { "Deck B" });
                            for (b, name) in ["Low", "Mid", "High"].iter().enumerate() {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut self.eq[d][b], -12. ..=12.)
                                            .text(*name)
                                            .suffix(" dB"),
                                    )
                                    .changed()
                                    && let Some(a) = &self.audio
                                {
                                    a.set_eq(d, b, self.eq[d][b]);
                                }
                            }
                            if ui.button("Reset to flat").clicked() {
                                self.eq[d] = [0.; 3];
                                if let Some(a) = &self.audio {
                                    for b in 0..3 {
                                        a.set_eq(d, b, 0.);
                                    }
                                }
                            }
                        }
                    });
                },
            );
        }
        if self.fx_open {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("amp-filter-effects"),
                egui::ViewportBuilder::default()
                    .with_title("AMP Verse · Filter FX")
                    .with_icon(app_icon())
                    .with_inner_size([420., 250.])
                    .with_min_inner_size([300., 180.])
                    .with_resizable(true)
                    .with_clamp_size_to_monitor_size(true)
                    .with_window_level(if self.player_on_top {
                        egui::WindowLevel::AlwaysOnTop
                    } else {
                        egui::WindowLevel::Normal
                    }),
                |ui, _| {
                    if ui.input(|i| i.viewport().close_requested()) {
                        self.fx_open = false;
                    }
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.heading("Filter FX");
                        ui.spacing_mut().slider_width =
                            (ui.available_width() - 155.).clamp(80., 220.);
                        for d in 0..2 {
                            if ui
                                .add(
                                    egui::Slider::new(&mut self.filter[d], 200. ..=22000.)
                                        .logarithmic(true)
                                        .text(if d == 0 { "A low-pass" } else { "B low-pass" })
                                        .suffix(" Hz"),
                                )
                                .changed()
                                && let Some(a) = &self.audio
                            {
                                a.set_filter(d, self.filter[d]);
                            }
                            if ui.button(format!("Bypass {}", d + 1)).clicked() {
                                self.filter[d] = 22000.;
                                if let Some(a) = &self.audio {
                                    a.set_filter(d, 22000.);
                                }
                            }
                        }
                        ui.weak("Channel low-pass filter.");
                    });
                },
            );
        }
    }
    fn current_cast_player_only(&self) -> bool {
        self.playback_owner == playback_owner::Owner::Player
    }
    fn follow_live_broadcast_owner(&mut self) {
        let player_only = self.current_cast_player_only();
        if let (Some(broadcast), Some(audio)) = (&mut self.live_mix, &self.audio) {
            broadcast.follow_source(audio, player_only);
        }
        self.cast.live_player_only = player_only;
    }
    fn cast_ui(&mut self, ui: &mut egui::Ui) {
        let local_active = self.library_preview_blocked() || self.smart_preview.active();
        self.cast.local_playback_active = local_active;
        self.cast.output_gate = self.output_admission.clone();
        self.follow_live_broadcast_owner();
        self.cast.live_active = self.live_mix.as_ref().is_some_and(|b| b.running());
        if let Some(broadcast) = &self.live_mix {
            self.cast.live_status = broadcast.status.lock().unwrap().clone();
            self.cast.live_player_only = broadcast.player_only;
        }
        skin::panel(ui, true, |ui| {
            ui.set_min_size(ui.available_size());
            self.header(
                ui,
                if self.cast_remote {
                    "AMP Remote"
                } else {
                    "AMP Cast"
                },
                true,
            );
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.cast_remote, false, "Cast");
                ui.selectable_value(&mut self.cast_remote, true, "Remote");
            });
            egui::ScrollArea::vertical()
                .id_salt("cast-content")
                .max_height(ui.available_height())
                .show(ui, |ui| {
                    if self.cast_remote {
                        self.remote_devices.show(ui);
                    } else {
                        self.cast.show(ui, &self.root, self.library.is_some());
                        if std::mem::take(&mut self.cast.open_library) {
                            self.activate(ui, Some(skin::Module::Library));
                        }
                        egui::CollapsingHeader::new("Allow Remote control of this Player / DJ")
                            .show(ui, |ui| self.remote_access_controls(ui));
                    }
                });
        });
    }
    fn clear_live_broadcast(&mut self) {
        self.live_mix = None;
        self.cast.live_ended();
        if let Some(audio) = &self.audio {
            audio.stop_broadcast_tap();
        }
        if let Some(audio) = &self.right_sample_audio {
            audio.stop_broadcast_tap();
        }
    }
    fn update_live_broadcast(&mut self) {
        if self.cast.get().is_none() {
            return;
        }
        if let Some(broadcast) = &self.live_mix {
            let running = broadcast.running();
            let final_status = broadcast.status.lock().unwrap().clone();
            if self.cast.finish_live_if_stopped(running, final_status) {
                self.clear_live_broadcast();
            }
        }
        self.follow_live_broadcast_owner();
        self.cast.live_active = self.live_mix.as_ref().is_some_and(|b| b.running());
        if let Some(broadcast) = &self.live_mix {
            self.cast.live_status = broadcast.status.lock().unwrap().clone();
        }
        self.cast.prepare_live(&self.root);
        if let Some(start) = self.cast.live_action.take() {
            if start {
                self.cast.live_player_only = self.current_cast_player_only();
                let result = (|| {
                    self.ensure_audio()?;
                    self.ensure_right_samples()?;
                    let (address, password) = self.cast.endpoint();
                    live_mix::Broadcast::start_source_normalized(
                        self.audio.as_ref().unwrap(),
                        self.right_sample_audio.as_ref().unwrap(),
                        address,
                        password,
                        self.cast.live_player_only,
                        self.cast.normalize,
                    )
                })();
                match result {
                    Ok(broadcast) => {
                        self.cast.live_started();
                        self.live_mix = Some(broadcast);
                    }
                    Err(error) => {
                        self.cast.live_ended();
                        self.cast.live_status = error;
                    }
                }
            } else {
                self.clear_live_broadcast();
                self.cast.live_status = "Live DJ broadcast stopped".into();
            }
        }
    }
    fn add_download_references(&mut self, ui: &mut egui::Ui, paths: &[String]) {
        self.addons.plugins.status = match self.addons.plugins.imports.start(
            self.root.clone(),
            paths.iter().map(PathBuf::from).collect(),
            ui.ctx().clone(),
        ) {
            Ok(()) => "Adding original-file references to Library…".into(),
            Err(error) => error,
        };
    }
    fn complete_download_import(&mut self, ui: &mut egui::Ui) {
        if let Some(message) = self.addons.plugins.imports.show_playlist_chooser(ui.ctx()) {
            self.addons.plugins.status = message;
        }
        let Some(result) = self.addons.plugins.imports.take() else {
            return;
        };
        let prepared = match result {
            Ok(prepared) => prepared,
            Err(error) => {
                self.addons.plugins.status = error;
                ui.ctx().request_repaint();
                return;
            }
        };
        if prepared.root != self.root {
            self.addons.plugins.status="Source references were added to the Library selected when you clicked Library. Current Library was kept.".into();
            return;
        }
        self.source_roots = prepared.sources;
        self.scan = None;
        self.scan();
        if !prepared.tracks.is_empty() {
            let sample = amp_core::Library {
                tree: amp_core::Folder {
                    name: "Downloaded audio".into(),
                    tracks: (0..prepared.tracks.len()).collect(),
                    folders: vec![],
                },
                tracks: prepared.tracks.clone(),
            };
            self.lookup.start_batch(&self.root, &sample);
            if crate::engine::path().is_some() {
                self.preparer
                    .resume_cached(self.root.clone(), &prepared.tracks);
            }
        }
        self.addons.plugins.status = format!(
            "Added {} source references; metadata suggestions requested. {}{}",
            prepared.count,
            if crate::engine::path().is_some() {
                "Analysis queued."
            } else {
                "Install the analysis engine to prepare these songs."
            },
            if prepared.unreadable > 0 {
                format!(
                    " {} files need preparation/path review.",
                    prepared.unreadable
                )
            } else {
                String::new()
            }
        );
        if let Some(saved) = &prepared.playlist {
            self.addons.plugins.status = format!(
                "Playlist ‘{}’: {} songs added · {} total. Files kept in place.",
                saved.name, saved.added, saved.total
            );
            self.dj_browser
                .playlists
                .retain(|(path, _)| path != &saved.path);
            if let Some(list) = &prepared.playlist_record {
                self.dj_browser
                    .playlists
                    .push((saved.path.clone(), list.clone()));
            }
        }
        self.status = self.addons.plugins.status.clone();
        self.library_page = if prepared.playlist.is_some() { 2 } else { 0 };
        if self.addons.plugins.active() {
            self.activate(ui, Some(skin::Module::Library));
        }
    }
    fn addons_ui(&mut self, ui: &mut egui::Ui) {
        skin::panel(ui, false, |ui| {
            ui.set_min_size(ui.available_size());
            self.header(ui, "Plugin Manager", false);
            if self.addons.plugins.needs_context(self.library_generation) {
                let context = serde_json::json!({"schema":1,"revision":format!("{}:{}",self.root.display(),self.library_generation),"available":self.library.is_some(),"tracks":self.library.as_ref().map(|l|l.tracks.iter().map(|t|serde_json::json!({"title":t.preparation.extensions.get("title").and_then(|v|v.as_str()).unwrap_or(&t.title),"artist":t.preparation.extensions.get("artist").and_then(|v|v.as_str()).unwrap_or(""),"version":t.preparation.extensions.get("version").and_then(|v|v.as_str()).unwrap_or(""),"filename":t.path.file_name().map(|s|s.to_string_lossy().into_owned()).unwrap_or_default()})).collect::<Vec<_>>()).unwrap_or_default()});
                self.addons
                    .plugins
                    .set_context(self.library_generation, context, ui.ctx());
            }
            let action = self.addons.show(ui);
            for call in std::mem::take(&mut self.addons.plugins.calls) {
                match &call {
                    amp_plugin::Call::LabOpen { path } => {
                        if self.lab.open_download(path.into()) {
                            self.activate(ui, Some(skin::Module::LabSetup));
                        }
                        continue;
                    }
                    amp_plugin::Call::LibraryAddReference { path } => {
                        self.add_download_references(ui, std::slice::from_ref(path));
                        continue;
                    }
                    amp_plugin::Call::LibraryPlaylistImport { paths, name } => {
                        self.addons.plugins.status =
                            match self.addons.plugins.imports.offer_playlist(
                                self.root.clone(),
                                paths.iter().map(PathBuf::from).collect(),
                                name.clone(),
                                ui.ctx().clone(),
                            ) {
                                Ok(()) => "Choose a new or existing playlist.".into(),
                                Err(error) => error,
                            };
                        continue;
                    }
                    amp_plugin::Call::LibraryAddReferences { paths } => {
                        self.add_download_references(ui, paths);
                        continue;
                    }
                    _ => {}
                }
                if self.playback_owner != playback_owner::Owner::Player {
                    self.addons.plugins.status =
                        "Switch to Player before using this plug-in's Player controls.".into();
                    continue;
                }
                match call {
                    amp_plugin::Call::PlayerPlay => {
                        if !self.playing[0] {
                            self.toggle_player();
                        }
                    }
                    amp_plugin::Call::PlayerPause => {
                        if self.playing[0] && self.playback_owner == playback_owner::Owner::Player {
                            self.toggle_player();
                        }
                    }
                    amp_plugin::Call::PlayerStop => self.stop_player(),
                    amp_plugin::Call::PlayerNext => self.next(),
                    amp_plugin::Call::LabOpen { .. }
                    | amp_plugin::Call::LibraryAddReference { .. }
                    | amp_plugin::Call::LibraryAddReferences { .. }
                    | amp_plugin::Call::LibraryPlaylistImport { .. } => {}
                }
            }
            self.activate(ui, action);
        });
    }
}
impl Player {
    fn identity_change_blocked(&self) -> bool {
        self.library_preview_blocked()
            || self.smart_preview.active()
            || self.preparer.busy()
            || self.scan.is_some()
            || self.analysis_scan.is_some()
            || self.auto
            || self.run.auto
            || self.live_mix.as_ref().is_some_and(|live| live.running())
            || self.stem_panel.busy()
            || self.lab_open
    }
}
impl eframe::App for Player {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        // Direct views and uncovered window areas share the active theme backing.
        visuals.panel_fill.to_normalized_gamma_f32()
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.stem_panel.shutdown_playlist_preparation();
        if let Some(lab) = self.lab.get_mut() {
            lab.shutdown();
        }
        let path = self.loaded_track(0).and_then(|t| {
            self.loaded_origin[0]
                .as_ref()
                .map(|root| root.join(&t.path))
        });
        self.podcasts.flush_progress(
            path.as_deref(),
            self.audio.as_ref().map_or(0., |a| a.source_position(0)),
        );
        self.checkpoint(true);
        self.audio.take();
        let _ = onnx_stem_worker::shutdown();
    }
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.addons.poll_updates(ctx);
        self.genius_ui(ctx);
        self.reports.attach(ctx);
        self.apply_advisory_review(ctx);
        if !cfg!(test) {
            static NETWORK_STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
            NETWORK_STARTED.get_or_init(|| {
                if let Err(error) = saved_servers::start(ctx) {
                    self.status = error;
                }
            });
        }

        if mini_player::root_minimized(ctx) {
            ctx.send_viewport_cmd_to(
                egui::ViewportId::ROOT,
                egui::ViewportCommand::RequestPaintWhileHidden,
            );
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let identity_blocked = self.identity_change_blocked();
        if let Some(mut snapshot) = self
            .identity_trial
            .tick(ui.ctx(), &self.root, identity_blocked)
        {
            // This explicit authority change owns the refresh; preserve the queue
            // mapping, but do not retain newer in-memory data over a rollback.
            if let Some(library) = &mut self.library {
                for track in &mut library.tracks {
                    if !self.server_library.owns(&track.path) {
                        track.preparation.extensions.remove("_amp_sync");
                    }
                }
            }
            self.run.settings.sync = None;
            self.dj_browser
                .replace_library_playlists(std::mem::take(&mut snapshot.playlists));
            self.accept_scan(snapshot);
        }
        if self.identity_trial.busy() {
            self.identity_trial.show(ui, true);
            return;
        }
        self.complete_download_import(ui);
        let _output_scope = output_admission::scope(self.output_admission.clone());
        self.minimized_controls(ui.ctx());
        if self.output_admission.leased() {
            self.run.auto = false;
        }
        let local_active = self.library_preview_blocked() || self.smart_preview.active();
        if let Some(cast) = self.cast.get_mut() {
            cast.local_playback_active = local_active;
            cast.output_gate = self.output_admission.clone();
        }
        if self.organizer.moving() {
            if let Some(destination) = self.organizer.show(ui, &self.root, false, || {}) {
                self.connect_music_root(destination);
            }
            return;
        }

        self.library_commit_publisher.roots(
            std::iter::once(self.root.clone())
                .chain(self.source_roots.iter().map(|source| source.root.clone())),
        );
        self.library_commit_publisher
            .target(self.server_library.online_authority());
        self.poll_server_library();
        match self.playlist_sync.library_authority(&self.root) {
            Ok(Some(authority)) => self.server_library.resume_binding(authority),
            Err(error) => self.playlist_sync.status = error,
            _ => {}
        }
        self.playlist_sync
            .connection(self.server_library.online_authority().as_ref());
        if let Some(authority) = self.server_library.take_definition_change() {
            self.playlist_sync.changed(&authority);
        }
        if let Some(saved) = self.playlist_sync.poll(&self.root) {
            self.dj_browser.refresh_sync_saved(
                saved,
                &mut self.run.settings,
                &mut self.show_editor,
            );
        }

        if !self.control_attempted && self.screenshot_view.is_empty() {
            self.control_attempted = true;
            if std::env::var_os("AMP_CONTROL_DISABLE").is_none() && remote_access::autostart() {
                self.start_control(ui.ctx());
            }
        }
        if self
            .control_restart
            .is_some_and(|at| std::time::Instant::now() >= at)
        {
            self.start_control(ui.ctx());
        }
        self.poll();
        self.try_automatic_recovery(ui.ctx());
        self.release_jog_wheels(ui.ctx());
        self.poll_control_start(ui.ctx());
        self.poll_control();
        self.poll_controllers();
        self.performance_tick();
        preparation_speed::set_playing(
            self.library_preview_blocked() || self.live_mix.as_ref().is_some_and(|b| b.running()),
        );
        if let Some(c) = &self.control {
            c.publish(self.source_event_snapshot());
            self.remote_catalog.poll();
            if self.catalog_updated.elapsed() > Duration::from_secs(2) {
                let key = self.control_catalog_key();
                if self.remote_catalog.needs_update(&key) {
                    let input = remote_catalog::Input {
                        library: self.library.clone(),
                        settings: self.run.settings.clone(),
                        playlists: self.dj_browser.playlists.clone(),
                    };
                    self.remote_catalog
                        .start(key, input, c.catalog_sink(), ui.ctx().clone());
                }
                self.catalog_updated = std::time::Instant::now();
            }
        }
        let grid_revision = self.preparer.grid.revision;
        let grid_blocked =
            !self.library_open || self.library_preview_blocked() || self.smart_preview.active();
        self.preparer
            .grid
            .show(ui.ctx(), &self.root, self.library.as_mut(), grid_blocked);
        if self.preparer.grid.revision != grid_revision {
            self.library_generation = self.library_generation.wrapping_add(1);
        }
        if let Some((path, seconds)) = self.preparer.preview.take() {
            if self.library_preview_blocked() {
                self.status =
                    "Stop deck playback before auditioning a Library recommendation".into();
            } else if let Some(i) = self
                .library
                .as_ref()
                .and_then(|l| l.tracks.iter().position(|t| t.path == path))
            {
                self.auto = false;
                self.run.cancel_automation();
                self.play_cue(0, i, seconds);
            }
        }
        if !self.lab_open
            && let Some(lab) = self.lab.get_mut()
        {
            lab.stop_preview();
        }
        if let Some(lookup) = self.lookup.get_mut()
            && lookup.poll(ui.ctx(), &self.root, self.library.as_mut())
        {
            self.library_generation = self.library_generation.wrapping_add(1);
        }
        if let Some(lookup) = self.seasonal_lookup.get_mut() {
            if lookup.poll(ui.ctx(), &self.root, self.library.as_mut()) {
                self.library_generation = self.library_generation.wrapping_add(1);
            }
            self.show_editor.seasonal_status = lookup.status.clone();
        }
        if self.podcasts.get().is_some() || (self.workspace.enabled && self.workspace.pane == 6) {
            self.podcasts
                .poll(ui.ctx(), self.workspace.enabled && self.workspace.pane == 6);
            if self.podcasts.open_player {
                self.podcasts.open_player = false;
                self.workspace.enabled = true;
                self.workspace.pane = 0;
            }

            let mut protected: Vec<_> = self
                .loaded_snapshot
                .iter()
                .zip(&self.loaded_origin)
                .filter_map(|(track, root)| {
                    Some(amp_core::music_sources::audio_path(
                        root.as_ref()?,
                        &track.as_ref()?.path,
                    ))
                })
                .collect();
            protected.extend(self.sides.iter().filter_map(|s| s.config.path.clone()));
            protected.extend(self.sampler.protected_paths());
            protected.extend(self.right_sampler.protected_paths());
            let idle = self.scan.is_none()
                && self.recovery.pending.is_none()
                && !self.lab_open
                && !self.preparer.busy()
                && !self.stem_panel.busy()
                && !self.run.auto
                && !self.auxiliary_playing()
                && !self
                    .audio
                    .as_ref()
                    .is_some_and(|a| (0..6).any(|d| a.playing(d)));
            self.podcasts.cache.tick(ui.ctx(), protected, idle);
            if self.podcasts.cache.changed {
                self.podcasts.cache.changed = false;
                self.scan();
            }
            let podcast_path = self.loaded_track(0).and_then(|t| {
                self.loaded_origin[0]
                    .as_ref()
                    .map(|root| root.join(&t.path))
            });
            let podcast_position = self.audio.as_ref().map_or(0., |a| a.source_position(0));
            let podcast_finished = self.podcasts.is_active()
                && self.audio.as_ref().is_some_and(|a| {
                    a.controls.finished[0].load(std::sync::atomic::Ordering::Relaxed)
                });
            self.podcasts.record_progress(
                podcast_path.as_deref(),
                podcast_position,
                podcast_finished,
            );
            if podcast_finished {
                self.podcasts.finished();
            }
            if let Some((path, id)) = self.podcasts.delete_request.take() {
                let loaded = (0..6).any(|d| {
                    self.loaded_track(d).is_some_and(|t| {
                        self.loaded_origin[d]
                            .as_ref()
                            .is_some_and(|root| root.join(&t.path) == path)
                    })
                });
                let result = if loaded {
                    Err("Unload this episode from Player / DJ before deleting its download.".into())
                } else {
                    self.podcasts.cache.delete(&path, &id)
                };
                self.podcasts.report(result.map_or_else(
                    |e| e,
                    |_| "Downloaded audio removed; subscription kept.".into(),
                ));
            }
            if let Some(episode) = self.podcasts.stream_request.take() {
                let mut preparation = amp_core::Preparation {
                    cue_in: self.podcasts.resume_position(),
                    ..Default::default()
                };
                preparation
                    .extensions
                    .insert("podcast_stream_url".into(), serde_json::json!(episode.url));
                preparation
                    .extensions
                    .insert("media_kind".into(), serde_json::json!("podcast"));
                preparation.extensions.insert(
                    "duration_seconds".into(),
                    serde_json::json!(podcasts::duration_seconds(&episode.duration)),
                );
                let track = amp_core::Track {
                    path: PathBuf::from(format!("{}.mp3", episode.id)),
                    title: episode.title,
                    preparation,
                };
                self.claim_playback(playback_owner::Owner::Player, 0, false);
                self.auto = false;
                self.player_sequence.resume_auto = false;
                let root = podcasts::downloads().unwrap_or_default();
                let result = self.ensure_audio().and_then(|()| {
                    self.audio
                        .as_mut()
                        .unwrap()
                        .load_original(0, &root, &track, true)
                });
                match result {
                    Ok(()) => {
                        self.loaded[0] = None;
                        self.loaded_snapshot[0] = Some(track);
                        self.loaded_origin[0] = Some(root);
                        self.podcasts.report(
                            "Episode ready in AMP Player. Use Player to pause or seek.".into(),
                        );
                    }
                    Err(error) => {
                        self.status = error;
                        self.podcasts.report(self.status.clone());
                    }
                }
            }
            if let Some((path, play)) = self.podcasts.downloaded.take()
                && play
            {
                self.claim_playback(playback_owner::Owner::Player, 0, false);
                if let Some(audio) = &mut self.audio {
                    audio.stop(0);
                }
                let position = self.podcasts.resume_position();
                match self.safe_load_original_path(0, path, Some(position)) {
                    Ok(()) => {
                        if let Some(audio) = &self.audio
                            && let Err(error) = audio.play(0)
                        {
                            self.status = error;
                        }
                    }
                    Err(error) => self.status = error,
                }
            }
            if self.podcasts.resume_music {
                self.podcasts.resume_music = false;
                if let Some(index) = self.queue.first().copied() {
                    self.play(0, index);
                }
            }
        }
        let receiver_enabled = ui.ctx().data_mut(|d| {
            *d.get_temp_mut_or_insert_with(egui::Id::unique("receiver-autostart"), || {
                crate::receiver_settings::load().is_ok_and(|p| p.enabled)
            })
        });
        if receiver_enabled || self.cast.get().is_some() {
            self.cast.receiver_tick(&self.root, ui.ctx());
        }
        if let Some(cast) = self.cast.get_mut() {
            cast.poll();
        }
        self.update_live_broadcast();
        if !self.cast_open || !self.cast_remote {
            self.remote_devices.deactivate();
        }
        let on_air = std::env::var_os("AMP_CONTROL_DISABLE").is_none()
            && self.live_mix.as_ref().is_some_and(|b| b.confirmed_on_air());
        let occupied = self.control.is_some()
            || self.control_start.is_some()
            || self.control_restart.is_some();
        match self.remote_lease.update(on_air, occupied) {
            remote_devices::LeaseAction::Start => self.start_control(ui.ctx()),
            remote_devices::LeaseAction::Stop => {
                self.control = None;
                self.control_start = None;
                self.control_restart = None;
                self.control_status =
                    "Broadcast Remote lease ended; playback and manually enabled Remote were kept."
                        .into();
            }
            remote_devices::LeaseAction::None => (),
        }
        self.dj_effects(ui.ctx());
        let ctx = ui.ctx().clone();
        let mut active = vec![egui::ViewportId::ROOT];
        for pane in 1..6 {
            if self.open_panes()[pane] && self.layout.parent[pane].is_none() {
                active.push(window_layout::viewport(pane));
            }
        }
        docking::retain(&ctx, &active);
        if self.workspace.enabled {
            self.workspace_ui(ui);
        } else {
            match self.screenshot_view.as_str() {
                "library" | "preparation" => self.library_ui(ui),
                "playlists" => {
                    self.library_page = 2;
                    self.library_ui(ui);
                }
                "organizer" => {
                    self.library_page = 8;
                    self.library_ui(ui);
                }
                "sources" => {
                    self.library_page = 5;
                    self.library_ui(ui);
                }
                "tags-artwork" => {
                    self.library_page = 9;
                    self.library_ui(ui);
                }
                "podcasts" => {
                    self.library_page = 10;
                    self.library_ui(ui);
                }
                "analysis" => {
                    self.library_page = 6;
                    self.library_ui(ui);
                }
                "devices" => {
                    self.library_page = 3;
                    self.library_ui(ui);
                }
                "rules" => {
                    self.show_editor.open = true;
                    self.library_page = 1;
                    self.library_ui(ui);
                }
                "dj" => self.dj_ui(ui),
                "dj-window" => self.group_ui(ui, 2),
                "dj-settings" => {
                    self.auto_dj_controls = true;
                    self.open_dj_settings(ui.ctx());
                    self.group_ui(ui, 2);
                }
                "dj-transitions" => {
                    self.auto_dj_controls = true;
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::unique("transitions-window-open"), true);
                    });
                    self.group_ui(ui, 2);
                }
                "dj-auto-setup" => {
                    self.auto_dj_controls = true;
                    self.group_ui(ui, 2);
                }
                "compact" => {
                    self.player_mode = 1;
                    self.group_ui(ui, 0);
                }
                "mini" => {
                    self.player_mode = 2;
                    self.group_ui(ui, 0);
                }
                "dj-library" => self.dj_library_ui(ui),
                "sampler" => self.sampler_ui(ui),
                "addons" => self.addons_ui(ui),
                "cast" => self.cast_ui(ui),
                "lab" => {
                    let action = self.lab.show(ui, &self.root, self.library.as_ref());
                    self.activate(ui, action);
                }
                _ => self.group_ui(ui, 0),
            }
        }
        let open = self.open_panes();
        for (pane, is_open) in open.iter().enumerate().skip(1) {
            if self.workspace.enabled || !is_open || self.layout.parent[pane].is_some() {
                continue;
            }
            let size = self.recovered_window_size(pane, ctx.input(|i| i.viewport().monitor_size));
            ctx.show_viewport_immediate(
                window_layout::viewport(pane),
                egui::ViewportBuilder::default()
                    .with_title("AMP Verse")
                    .with_decorations(false)
                    .with_icon(app_icon())
                    .with_inner_size(size)
                    .with_min_inner_size([size[0].min(740.), size[1].min(480.)])
                    .with_resizable(true)
                    .with_clamp_size_to_monitor_size(true),
                |ui, _| {
                    if ui.ctx().input(|i| i.viewport().close_requested()) {
                        match pane {
                            1 => self.library_open = false,
                            2 => self.dj_open = false,
                            3 => self.lab_open = false,
                            4 => self.cast_open = false,
                            _ => {
                                self.addons_open = false;
                                self.addons.plugins.hide();
                            }
                        }
                    }
                    self.group_ui(ui, pane);
                },
            );
        }
        if let Some(path) = std::env::var_os("AMP_DOCK_SMOKE") {
            self.dock_frames += 1;
            docking::smoke(&ctx, self.dock_frames, &PathBuf::from(path));
        }
        if let Some(directory) = std::env::var_os("AMP_UI_CAPTURE_DIR")
            && ui.input(|i| i.key_pressed(egui::Key::F12))
        {
            let directory = PathBuf::from(directory);
            let _ = std::fs::create_dir_all(&directory);
            let path = directory.join(format!(
                "podcasts-{}-{}.png",
                self.podcasts.page_name(),
                theme::current(&ctx).id()
            ));
            ctx.request_screenshot(move |image| {
                use eframe::icon_data::IconDataExt;
                let icon = egui::IconData {
                    width: image.size[0] as u32,
                    height: image.size[1] as u32,
                    rgba: image.pixels.iter().flat_map(|c| c.to_array()).collect(),
                };
                if let Ok(data) = icon.to_png_bytes() {
                    let _ = std::fs::write(path, data);
                }
            });
        }
        if let Some(path) = std::env::var_os("AMP_SCREENSHOT")
            && self.scan.is_none()
        {
            self.capture_test_frame(&ctx, path.into());
        }
        if self.recovery.needs_attention() {
            egui::Window::new("Session recovery")
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_TOP, [0., 48.])
                .show(&ctx, |ui| self.recovery_ui(ui));
        }
        let chosen = self.sample_library.show(
            &ctx,
            self.library.as_ref().map_or(&[], |l| l.tracks.as_slice()),
        );
        if let Some(index) = chosen {
            let path = amp_core::music_sources::audio_path(
                &self.root,
                &self.library.as_ref().unwrap().tracks[index].path,
            );
            let result = if self.sample_library.side == 0 {
                self.ensure_audio()
            } else {
                self.ensure_right_samples()
            };
            match result {
                Ok(()) => {
                    let sampler = if self.sample_library.side == 0 {
                        &mut self.sampler
                    } else {
                        &mut self.right_sampler
                    };
                    sampler.request_load(self.sample_library.pad, path);
                    self.sample_library.open = false;
                }
                Err(error) => self.status = error,
            }
        }
        self.capture_session_layout(&ctx);
        self.checkpoint(false);
        ctx.request_repaint_after(Duration::from_millis(
            if self.playing.iter().any(|p| *p)
                || self.auxiliary_playing()
                || self.smart_preview.active()
            {
                33
            } else {
                1000
            },
        ));
    }
}
fn main() -> eframe::Result {
    if let Err(error) = v1_profile::initialize() {
        eprintln!("Could not initialize isolated V1 preview profile: {error}");
        return Ok(());
    }
    let mut player = Player::default();
    if player.screenshot_view == "two-deck" {
        player.rack.six = false;
        player.workspace.enabled = true;
        player.workspace.pane = 2;
    }
    if player.screenshot_view == "v1-analysis" {
        player.library_page = 6;
    }
    if player.screenshot_view == "v1-playlists" {
        player.library_page = 2;
    }
    if player.screenshot_view == "v1-server-playlists" {
        player.library_page = 12;
    }
    if player.screenshot_view.is_empty() {
        player.recovery = session::Recovery::open(&player.root);
    }
    if !player.root.as_os_str().is_empty() {
        if let Err(error) = startup_index::remember(&player.root, None) {
            player.status = format!("Could not save library startup index: {error}");
        }
        player.scan();
    }
    if std::env::var_os("AMP_SCREENSHOT_EXPANDED").is_some() {
        player.rack.expanded = true;
    }
    let mut size = match player.screenshot_view.as_str() {
        "combined" => [1100., 900.],
        "library" | "playlists" | "analysis" | "devices" => [1280., 860.],
        "preparation" | "rules" => [1200., 830.],
        "dj" => [1000., 1100.],
        "dj-window" => [1440., 1100.],
        "compact" => [520., 210.],
        "mini" => [620., 100.],
        "dj-library" => [1100., 430.],
        "sampler" => [800., 850.],
        "lab" => [1100., 760.],
        "addons" => [1120., 760.],
        "cast" => [1120., 800.],
        "player" => [1100., 170.],
        _ => [1280., 1100.],
    };
    if let Ok(value) = std::env::var("AMP_SCREENSHOT_SIZE")
        && let Some((w, h)) = value.split_once('x')
        && let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>())
        && (300. ..=3840.).contains(&w)
        && (160. ..=2160.).contains(&h)
    {
        size = [w, h];
    }
    eframe::run_native(
        "AMP Verse",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_decorations(false)
                .with_window_level(if player.player_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                })
                .with_icon(app_icon())
                .with_inner_size(size)
                .with_min_inner_size(if player.workspace.enabled {
                    [760., 540.]
                } else {
                    [size[0].min(400.), size[1].min(150.)]
                })
                .with_resizable(true)
                .with_clamp_size_to_monitor_size(true),
            ..Default::default()
        },
        Box::new(|cc| {
            skin::configure(&cc.egui_ctx);
            if player.screenshot_view == "v1-settings" {
                player.open_quick_settings(&cc.egui_ctx, "Casting & receiver");
            }
            if let Ok(scale) = std::env::var("AMP_SCREENSHOT_SCALE")
                && let Ok(scale) = scale.parse::<f32>()
                && (1. ..=2.).contains(&scale)
            {
                cc.egui_ctx.set_zoom_factor(scale);
            }
            Ok(Box::new(player))
        }),
    )
}

#[cfg(test)]
mod window_tests {
    use super::*;
    #[test]
    #[ignore = "requires a real local audio output and ffmpeg; no stem model"]
    fn audio_mode_reload_preserves_paused_absolute_position_end_and_other_deck() {
        use std::sync::atomic::Ordering::Relaxed;
        use std::time::{Duration, Instant};
        fn wait(mut condition: impl FnMut() -> bool) {
            let deadline = Instant::now() + Duration::from_secs(8);
            while !condition() {
                assert!(Instant::now() < deadline, "audio callback did not settle");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mode-reload.wav");
        assert!(
            amp_core::command("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=220:duration=5"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let track = amp_core::Track {
            path: "mode-reload.wav".into(),
            title: "Mode reload fixture".into(),
            preparation: amp_core::Preparation {
                cue_in: 1.,
                cue_out: Some(4.),
                ..Default::default()
            },
        };
        let mut engine = mixer::Engine::new().unwrap();
        engine.set_master(0.);
        engine.load_original(0, dir.path(), &track, true).unwrap();
        engine.load_original(1, dir.path(), &track, true).unwrap();
        wait(|| engine.source_position(0) > 1.15);
        engine.pause(0);
        wait(|| !engine.playing(0));
        let before = engine.source_position(0);
        let other_generation = engine.controls.deck_generation[1].load(Relaxed);
        let mut player = Player::default();
        player.loaded_snapshot[0] = Some(track.clone());
        player.loaded_origin[0] = Some(dir.path().to_path_buf());
        player.audio = Some(engine);
        player.reload_deck_audio_mode(0).unwrap();
        wait(|| player.audio.as_ref().unwrap().load_current(0));
        let audio = player.audio.as_ref().unwrap();
        assert!((audio.source_position(0) - before).abs() < 0.025);
        assert!((audio.source_position(0) + audio.remaining(0).unwrap() as f64 - 4.).abs() < 0.025);
        assert!(!audio.playing(0));
        assert!(audio.playing(1));
        assert_eq!(
            audio.controls.deck_generation[1].load(Relaxed),
            other_generation
        );
        assert_eq!(
            player.loaded_snapshot[0].as_ref().unwrap().preparation,
            track.preparation
        );
        // A rejected mode request must restore intent without replacing either source.
        let generation = audio.controls.deck_generation[0].load(Relaxed);
        audio.controls.on_demand_stems[0].store(true, Relaxed);
        player.run.auto = true;
        assert!(player.reload_deck_audio_mode(0).is_err());
        let audio = player.audio.as_ref().unwrap();
        assert!(!audio.controls.on_demand_stems[0].load(Relaxed));
        assert_eq!(audio.controls.deck_generation[0].load(Relaxed), generation);
        assert_eq!(
            audio.controls.deck_generation[1].load(Relaxed),
            other_generation
        );
        player.run.auto = false;
        // A manual new-song load retains its independent full-track policy.
        player.safe_load_path(0, path, None).unwrap();
        wait(|| player.audio.as_ref().unwrap().load_current(0));
        assert!(player.audio.as_ref().unwrap().source_position(0) < 0.025);
    }

    #[test]
    fn remote_start_prepares_catalog_before_serving_and_can_be_cancelled() {
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let mut library = amp_core::scan(directory.path()).unwrap();
        library.tracks.push(amp_core::Track {
            path: "song.mp3".into(),
            title: "Fixture song".into(),
            preparation: Default::default(),
        });
        let mut player = Player {
            root: directory.path().into(),
            library: Some(library),
            control_bind: "127.0.0.1:0".into(),
            ..Default::default()
        };
        player.start_control(&ctx);
        assert!(
            player.control.is_none(),
            "Do not advertise an empty remote catalog during preparation"
        );
        assert!(player.control_start.is_some());
        player.volume = 42;
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while player.control.is_none() {
            player.poll_control_start(&ctx);
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        let address = &player.control.as_ref().unwrap().address;
        let value: serde_json::Value = ureq::get(format!("http://{address}/api/v1/catalog"))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(value["songs"][0]["title"], "Fixture song");
        assert_eq!(player.volume, 42);
        assert!(player.audio.is_none());
        let key = player.control_catalog_key();
        player.volume = 56;
        assert_eq!(
            key,
            player.control_catalog_key(),
            "Transport changes must not rebuild the catalog"
        );
        player.preparer.revision += 1;
        assert_ne!(
            key,
            player.control_catalog_key(),
            "Saved metadata must invalidate the catalog"
        );
        player.control = None;
        player.start_control(&ctx);
        player.control_start = None;
        player.poll_control_start(&ctx);
        assert!(
            player.control.is_none(),
            "Stopping pending setup must not start a server later"
        );
    }
    #[test]
    fn idle_player_and_remote_status_do_not_load_unused_modules() {
        let mut player = Player {
            root: PathBuf::new(),
            ..Default::default()
        };
        for _ in 0..3 {
            player.poll();
            player.update_live_broadcast();
            let snapshot = player.control_snapshot();
            assert_eq!(snapshot["google_cast"]["discovering"], false);
            assert!(!player.podcasts.is_active());
            assert!(!player.podcasts.next_episode());
        }
        assert!(
            player.cast.get().is_none(),
            "Status must not start Cast workers"
        );
        assert!(player.lab.get().is_none(), "Polling must not open Lab");
        assert!(
            player.podcasts.get().is_none(),
            "Music playback must not load Podcasts"
        );
        assert!(
            player.audio.is_none(),
            "Idle Player must not open an audio device"
        );
        assert!(player.right_sample_audio.is_none());
        assert!(player.control.is_none());
        assert!(player.lookup.get().is_none());
        assert!(player.transcription.get().is_none());
        assert!(player.controllers.get().is_none());
        assert!(player.outputs.get().is_none());
    }
    #[test]
    fn analysis_job_inputs_publish_added_subfolders_while_preserving_existing_metadata() {
        for requested in [true, false] {
            let main = tempfile::tempdir().unwrap();
            let extra = tempfile::tempdir().unwrap();
            std::fs::write(main.path().join("old.mp3"), b"fixture").unwrap();
            let mut old = amp_core::scan(main.path()).unwrap();
            old.tracks[0].preparation.bpm = Some(123.);
            old.tracks[0].preparation.manual_override = true;
            std::fs::create_dir_all(extra.path().join("Artist/Album")).unwrap();
            std::fs::write(extra.path().join("Artist/Album/new.mp3"), b"fixture").unwrap();
            amp_core::music_sources::add(main.path(), extra.path()).unwrap();
            let mut player = Player {
                root: main.path().into(),
                library: Some(old),
                analyze_after_scan: true,
                ..Default::default()
            };
            player.preparer.queue_enabled = requested;
            let (tx, rx) = mpsc::channel();
            player.analysis_scan = Some(rx);
            let jobs = amp_core::scan_job_inputs(main.path()).unwrap();
            assert_eq!(jobs.tracks.len(), 2);
            let new = jobs.tracks.iter().find(|t| t.title == "new").unwrap();
            let (owner, relative) = amp_core::music_sources::owner(main.path(), &new.path).unwrap();
            assert_eq!(owner, extra.path().canonicalize().unwrap());
            assert_eq!(relative, PathBuf::from("Artist/Album/new.mp3"));
            tx.send(Ok(jobs)).unwrap();
            player.poll_analysis_scan();
            assert!(!player.analyze_after_scan);
            assert_eq!(player.preparer.progress().1, if requested { 2 } else { 0 });
            assert_eq!(player.preparer.queue_enabled, requested);
            assert_eq!(player.library.as_ref().unwrap().tracks.len(), 2);
            let old = player
                .library
                .as_ref()
                .unwrap()
                .tracks
                .iter()
                .find(|t| t.path == Path::new("old.mp3"))
                .unwrap();
            assert_eq!(old.preparation.bpm, Some(123.));
            assert!(old.preparation.manual_override);
        }
    }
    #[test]
    fn complete_analysis_discovery_waits_for_the_saved_queue_to_open() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("old.mp3"), b"fixture").unwrap();
        let mut cached = amp_core::scan(root.path()).unwrap();
        cached.tracks[0].preparation.bpm = Some(123.);
        cached.tracks[0].preparation.manual_override = true;
        std::fs::create_dir_all(root.path().join("new")).unwrap();
        std::fs::write(root.path().join("new/song.mp3"), b"fixture").unwrap();
        let mut player = Player {
            root: root.path().into(),
            library: Some(cached),
            analyze_after_scan: true,
            ..Default::default()
        };
        player.preparer.resume_cached(
            player.root.clone(),
            &player.library.as_ref().unwrap().tracks,
        );
        let (tx, rx) = mpsc::channel();
        player.analysis_scan = Some(rx);
        tx.send(Ok(amp_core::scan_job_inputs(root.path()).unwrap()))
            .unwrap();
        player.poll_analysis_scan();
        assert!(
            player.analysis_scan.is_some(),
            "A complete scan must not be dropped while saved queue initialization is pending"
        );
        assert_eq!(player.library.as_ref().unwrap().tracks.len(), 1);
        // This exercises real queue storage and background threads alongside the full
        // workspace suite. The limit is a hang guard, not a five-second performance
        // requirement; slow shared Windows storage must not change the verdict.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::time::Instant::now() < deadline
            && (player.analysis_scan.is_some() || player.preparer.progress().1 != 2)
        {
            player.preparer.poll(&player.root, player.library.as_mut());
            player.poll_analysis_scan();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        player.preparer.stop_queue();
        assert!(
            player.analysis_scan.is_none(),
            "Complete discovery was not accepted: {} (progress {:?})",
            player.preparer.status,
            player.preparer.progress()
        );
        assert_eq!(player.preparer.progress().1, 2);
        let old = player
            .library
            .as_ref()
            .unwrap()
            .tracks
            .iter()
            .find(|t| t.path == Path::new("old.mp3"))
            .unwrap();
        assert_eq!(old.preparation.bpm, Some(123.));
        assert!(old.preparation.manual_override);
    }
    #[test]
    fn completed_discovery_retires_explicit_spoken_jobs_without_a_folder_hint() {
        let root = tempfile::tempdir().unwrap();
        let path = Path::new("lecture.mp3");
        std::fs::write(root.path().join(path), b"protected spoken fixture").unwrap();
        let mut spoken = amp_core::Preparation::default();
        spoken
            .extensions
            .insert("media_kind".into(), serde_json::json!("speech"));
        spoken
            .extensions
            .insert("keep".into(), serde_json::json!("speaker notes"));
        amp_core::preparation::save(root.path(), path, &spoken).unwrap();
        let legacy =
            amp_core::analysis_queue::Queue::for_library(root.path(), "speech-fixture").unwrap();
        legacy.enqueue([(path.into(), false)]).unwrap();
        assert_eq!(legacy.stats().unwrap().total, 1);
        drop(legacy);
        let mut player = Player {
            root: root.path().into(),
            library: Some(amp_core::scan(root.path()).unwrap()),
            analyze_after_scan: true,
            ..Default::default()
        };
        player.preparer.queue_enabled = true;
        let (tx, rx) = mpsc::channel();
        player.analysis_scan = Some(rx);
        tx.send(Ok(amp_core::scan_job_inputs(root.path()).unwrap()))
            .unwrap();
        player.poll_analysis_scan();
        player.preparer.stop_queue();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !player.preparer.accepts_discovery() && std::time::Instant::now() < deadline {
            player.preparer.poll(&player.root, player.library.as_mut());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(player.preparer.accepts_discovery());
        assert_eq!(player.preparer.progress().1, 0);
        let check =
            amp_core::analysis_queue::Queue::for_library(root.path(), "speech-check").unwrap();
        assert_eq!(check.stats().unwrap().total, 0);
        assert_eq!(
            std::fs::read(root.path().join(path)).unwrap(),
            b"protected spoken fixture"
        );
        assert_eq!(
            amp_core::preparation::load(&root.path().join(path))
                .unwrap()
                .extensions["keep"],
            "speaker notes"
        );
    }
    #[test]
    fn unavailable_root_does_not_clear_existing_library_or_live_session() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("song.mp3"), b"fixture").unwrap();
        let mut player = Player {
            root: root.path().into(),
            library: Some(amp_core::scan(root.path()).unwrap()),
            queue: vec![0],
            loaded: [Some(0), None, None, None, None, None],
            ..Default::default()
        };
        player.run.auto = true;
        player.connect_music_root(root.path().join("not-connected"));
        assert_eq!(player.root, root.path());
        assert_eq!(player.queue, vec![0]);
        assert_eq!(player.loaded[0], Some(0));
        assert!(player.run.auto);
        assert!(
            player
                .status
                .contains("Existing library and playback were kept")
        );
    }
    #[test]
    fn failed_refresh_does_not_analyze_an_outdated_song_list() {
        let root = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let mut player = Player {
            root: root.path().into(),
            analysis_scan: Some(rx),
            analyze_after_scan: true,
            ..Default::default()
        };
        tx.send(Err("Music folder unavailable".into())).unwrap();
        player.poll_analysis_scan();
        assert!(!player.analyze_after_scan);
        assert_eq!(player.preparer.progress(), (0, 0));
        assert!(player.preparer.status.contains("Analysis was not started"));
    }
    #[test]
    fn auto_mix_switch_never_claims_on_when_no_source_can_start() {
        let ctx = egui::Context::default();
        let mut player = Player::default();
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| player.performance_controls(ui),
            );
            output.textures_delta.clear();
            ctx.data(|data| {
                (
                    data.get_temp::<egui::Rect>(egui::Id::unique("auto-dj-switch"))
                        .unwrap(),
                    data.get_temp::<bool>(egui::Id::unique("auto-dj-menu-visible"))
                        .unwrap(),
                )
            })
        };
        let (rect, visible) = frame(vec![]);
        assert!(!visible);
        for expected in [false, false] {
            let pos = rect.center();
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ]);
            let (_, visible) = frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }]);
            assert_eq!(visible, expected);
        }
        assert!(!player.run.auto);
    }
    #[test]
    fn expanding_library_keeps_a_manually_resized_player() {
        for size in [
            egui::vec2(500., 350.),
            egui::vec2(1400., 950.),
            egui::vec2(2000., 1200.),
        ] {
            assert_eq!(player_window_size(Some(size), true), size);
        }
        assert_eq!(
            player_window_size(Some(egui::vec2(1250., 170.)), true),
            egui::vec2(1250., 900.)
        );
        assert_eq!(
            player_window_size(Some(egui::vec2(1250., 900.)), false),
            egui::vec2(1250., 170.)
        );
    }
    #[test]
    fn appearance_choices_are_visible_and_clickable_inside_module_menu() {
        for selected in theme::Theme::ALL {
            let ctx = egui::Context::default();
            let mut player = Player {
                rack: deck_rack::Rack {
                    six: false,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut draw = |position: egui::Pos2, pressed: Option<bool>| {
                let mut raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100., 900.),
                    )),
                    ..Default::default()
                };
                raw.events.push(egui::Event::PointerMoved(position));
                if let Some(pressed) = pressed {
                    raw.events.push(egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 0));
                output.textures_delta.clear();
            };
            for press in [None, Some(true), Some(false), None] {
                draw(egui::pos2(100., 25.), press);
            }
            let (rect, clip, layer) = ctx
                .data(|d| {
                    d.get_temp::<(egui::Rect, egui::Rect, egui::LayerId)>(egui::Id::unique((
                        "theme-choice",
                        selected.id(),
                    )))
                })
                .expect("Theme must be directly visible");
            let target =
                ctx.layer_transform_to_global(layer).unwrap_or_default() * rect.intersect(clip);
            assert!(target.height() > 10.);
            for press in [None, Some(true), Some(false), None] {
                draw(target.center(), press);
            }
            assert_eq!(theme::current(&ctx), selected);
        }
    }
    #[test]
    fn short_player_module_menu_is_visible_and_clickable() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            library_open: false,
            dj_open: false,
            ..Default::default()
        };
        let mut draw = |position: egui::Pos2, pressed: Option<bool>| {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100., 170.),
                )),
                ..Default::default()
            };
            raw.events.push(egui::Event::PointerMoved(position));
            if let Some(pressed) = pressed {
                raw.events.push(egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 0));
            output.textures_delta.clear();
        };
        for press in [None, Some(true), Some(false), None] {
            draw(egui::pos2(100., 25.), press);
        }
        let (rect, clip, layer) = ctx
            .data(|data| {
                data.get_temp::<(egui::Rect, egui::Rect, egui::LayerId)>(egui::Id::unique((
                    "module-menu-item",
                    "AMP DJ",
                )))
            })
            .expect("Module menu must open");
        let transform = ctx.layer_transform_to_global(layer).unwrap_or_default();
        let target = transform * rect.intersect(clip);
        assert!(
            target.height() > 5. && target.top() >= 0. && target.bottom() <= 170.,
            "Menu item must remain visible in the short player: {target:?}"
        );
        for press in [None, Some(true), Some(false)] {
            draw(target.center(), press);
        }
        assert!(
            player.dj_open,
            "Clicking the visible menu item must open DJ"
        );
    }

    fn frame(ctx: &egui::Context, player: &mut Player, pressed: Option<bool>) {
        frame_neighbor(ctx, player, pressed, 0);
    }
    fn frame_neighbor(
        ctx: &egui::Context,
        player: &mut Player,
        pressed: Option<bool>,
        neighbor: usize,
    ) {
        let mut raw = egui::RawInput::default();
        let info = raw.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        info.inner_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1100., 800.),
        ));
        info.outer_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1100., 170.),
        ));
        raw.viewports.insert(
            window_layout::viewport(1),
            egui::ViewportInfo {
                inner_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0., 170.),
                    egui::vec2(1100., 800.),
                )),
                outer_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0., 170.),
                    egui::vec2(1100., 800.),
                )),
                ..Default::default()
            },
        );
        if neighbor == 2 {
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .outer_rect = Some(egui::Rect::from_min_size(
                egui::pos2(5000., 0.),
                egui::vec2(1100., 170.),
            ));
            raw.viewports.insert(
                window_layout::viewport(2),
                egui::ViewportInfo {
                    outer_rect: Some(egui::Rect::from_min_size(
                        egui::pos2(0., 970.),
                        egui::vec2(1100., 800.),
                    )),
                    ..Default::default()
                },
            );
        }
        let pos = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("magnet-button-rect")))
            .map_or(egui::pos2(978., 29.), |r| r.center());
        raw.events.push(egui::Event::PointerMoved(pos));
        if let Some(pressed) = pressed {
            raw.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
        let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 1));
        output.textures_delta.clear();
    }
    #[test]
    fn library_refresh_remaps_indices_and_keeps_session_snapshots() {
        let track = |name: &str, bpm| amp_core::Track {
            path: name.into(),
            title: name.into(),
            preparation: amp_core::Preparation {
                bpm: Some(bpm),
                ..Default::default()
            },
        };
        let tree = || Folder {
            name: "Music".into(),
            folders: vec![],
            tracks: vec![],
        };
        let old = Library {
            tracks: vec![
                track("a.wav", 120.),
                track("b.wav", 120.),
                track("c.wav", 120.),
            ],
            tree: tree(),
        };
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            loaded: [Some(1), None, None, None, None, None],
            loaded_snapshot: [Some(old.tracks[1].clone()), None, None, None, None, None],
            selected: Some(0),
            queue: vec![2, 1, 1, 0],
            queue_selected: Some(2),
            playing: [true, false, false, false, false, false],
            auto: true,
            library: Some(old),
            ..Default::default()
        };
        player.run.auto = true;
        player.run.preloaded = Some((1, 2));
        player.accept_library_scan(Library {
            tracks: vec![
                track("c.wav", 120.),
                track("a.wav", 120.),
                track("b.wav", 126.),
                track("new.wav", 124.),
            ],
            tree: tree(),
        });
        assert_eq!(player.loaded, [Some(2), None, None, None, None, None]);
        assert_eq!(player.queue, vec![0, 2, 2, 1]);
        assert_eq!(player.queue_selected, Some(2));
        assert_eq!(player.selected, Some(1));
        assert_eq!(player.run.preloaded, Some((1, 0)));
        assert!(player.playing[0] && player.auto && player.run.auto);
        assert_eq!(player.loaded_track(0).unwrap().preparation.bpm, Some(120.));
        assert_eq!(
            player.library.as_ref().unwrap().tracks[2].preparation.bpm,
            Some(126.)
        );
    }
    #[test]
    fn small_player_modes_preserve_session_and_magnetic_layout() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            loaded: [Some(4), Some(6), None, None, None, None],
            playing: [true, false, false, false, false, false],
            queue: vec![4, 6],
            library_open: true,
            library_page: 0,
            playback_history: Vec::new(),
            ..Default::default()
        };
        let parent = player.layout.parent;
        for mode in [1, 2, 0] {
            player.set_player_mode(&ctx, mode);
            assert_eq!(player.loaded, [Some(4), Some(6), None, None, None, None]);
            assert_eq!(player.playing, [true, false, false, false, false, false]);
            assert_eq!(player.queue, vec![4, 6]);
            assert_eq!(player.layout.parent, parent);
            assert!(player.library_open);
        }
    }
    #[test]
    fn two_deck_cue_pads_stay_below_their_decks_during_resize() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            ..Default::default()
        };
        // Select the in-place Cue page before checking its real visible geometry.
        ctx.data_mut(|data| {
            for deck in 0usize..2 {
                data.insert_temp(egui::Id::unique(("card-inline-controls", deck)), 3u8);
            }
        });
        for (size, expanded, _below) in [
            (egui::vec2(1920., 1080.), true, true),
            (egui::vec2(1440., 900.), true, true),
            (egui::vec2(1000., 760.), false, false),
        ] {
            for _ in 0..2 {
                let mut raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                raw.viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .maximized = Some(expanded);
                let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 2));
                output.textures_delta.clear();
            }
            let bounds = |id: egui::Id| {
                let (rect, layer) = ctx
                    .data(|d| d.get_temp::<(egui::Rect, egui::LayerId)>(id.with("screen")))
                    .unwrap();
                ctx.layer_transform_to_global(layer).unwrap_or_default() * rect
            };
            for side in 0..2 {
                let bank = bounds(egui::Id::unique(("dj-cue-pads", side)));
                let transport = bounds(egui::Id::unique(("dj-transport", side)));
                assert!(
                    bank.right() <= size.x + 1. && bank.bottom() <= size.y + 1.,
                    "Bank escaped {size:?}: {bank:?}"
                );
                assert!(
                    bank.top() > transport.bottom(),
                    "Cue pads must stay beneath their deck"
                );
            }
            let browser = bounds(egui::Id::unique("dj-browser-screen"));
            assert!(
                browser.bottom() <= size.y + 1.,
                "Library escaped {size:?}: {browser:?}"
            );
            assert!(!player.run.auto);
        }
    }
    #[test]
    fn resized_mixer_controls_stay_inside_the_viewport() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let controls = [
            egui::Id::unique(("dj-transport", 0usize)),
            egui::Id::unique(("dj-transport", 1usize)),
            egui::Id::unique("dj-auto-fade-bounds"),
            egui::Id::unique(("rack-knobs", 0usize)),
            egui::Id::unique(("rack-knobs", 1usize)),
            egui::Id::unique("dj-browser-screen"),
        ];
        for size in [
            egui::vec2(2560., 1550.),
            egui::vec2(1200., 900.),
            egui::vec2(400., 300.),
            egui::vec2(540., 360.),
            egui::vec2(1000., 760.),
        ] {
            // Each viewport must publish fresh bounds. Retaining an earlier tall
            // layout's controls would incorrectly apply the new layer transform.
            ctx.data_mut(|data| {
                for id in controls {
                    data.remove::<(egui::Rect, egui::LayerId)>(id.with("screen"));
                }
            });
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 2));
            output.textures_delta.clear();
            for id in controls {
                let (rect, layer) = ctx
                    .data(|d| d.get_temp::<(egui::Rect, egui::LayerId)>(id.with("screen")))
                    .unwrap_or_else(|| {
                        panic!("{size:?}: control {id:?} did not publish fresh bounds")
                    });
                let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * rect;
                assert!(
                    screen.left() >= -1.
                        && screen.top() >= -1.
                        && screen.right() <= size.x + 1.
                        && screen.bottom() <= size.y + 1.,
                    "{size:?}: control {id:?} outside window {screen:?}"
                );
            }
        }
    }
    #[test]
    fn dj_long_titles_and_deep_folders_do_not_expand_outside_resized_window() {
        let ctx = egui::Context::default();
        let long = "Very long album artist folder and extended remix title ".repeat(12);
        let track = amp_core::Track {
            path: PathBuf::from("song.wav"),
            title: long.clone(),
            preparation: amp_core::Preparation {
                manual_cues: (1..=8)
                    .map(|number| amp_core::preparation::Cue {
                        id: format!("cue-{number}"),
                        label: long.clone(),
                        number: Some(number),
                        seconds: 12.,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
        };
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            library: Some(Library {
                tracks: vec![track.clone()],
                tree: Folder {
                    name: long.clone(),
                    folders: vec![Folder {
                        name: long,
                        folders: vec![],
                        tracks: vec![0],
                    }],
                    tracks: vec![],
                },
            }),
            loaded: [Some(0), Some(0), None, None, None, None],
            loaded_snapshot: [Some(track.clone()), Some(track), None, None, None, None],
            ..Default::default()
        };
        player.run.settings.playlists[0].name = "Long Smart Playlist name ".repeat(30);
        player.run.choice = player.run.settings.playlists[0].id.clone();
        for smart in [false, true] {
            player.dj_cues = [smart; 6];
            player.dj_browser = Default::default();
            if smart {
                player.dj_browser.select_smart(&player.run.choice);
            }
            for size in [
                egui::vec2(900., 600.),
                egui::vec2(1000., 760.),
                egui::vec2(400., 300.),
            ] {
                for _ in 0..2 {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            ..Default::default()
                        },
                        |ui| player.group_ui(ui, 2),
                    );
                    output.textures_delta.clear();
                    let rect = ctx
                        .data(|d| {
                            d.get_temp::<egui::Rect>(egui::Id::unique(("pane-bounds", 2usize)))
                        })
                        .unwrap();
                    let layer = ctx
                        .data(|d| {
                            d.get_temp::<egui::LayerId>(egui::Id::unique(("pane-layer", 2usize)))
                        })
                        .unwrap();
                    let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * rect;
                    assert!(
                        screen.right() <= size.x + 1. && screen.bottom() <= size.y + 1.,
                        "{size:?}: content escaped {screen:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn dj_library_drag_moves_boundary_and_fills_bottom_in_scaled_fullscreen() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let size = egui::vec2(1920., 1080.);
        let bounds = |id: &str| {
            let (rect, layer) = ctx
                .data(|d| {
                    d.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique(id).with("bounds"))
                })
                .unwrap();
            ctx.layer_transform_to_global(layer).unwrap_or_default() * rect
        };
        let mut point = egui::Pos2::ZERO;
        let mut initial = 0.;
        let mut final_top = 0.;
        for frame in 0..7 {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .maximized = Some(true);
            if frame >= 2 {
                raw.events.push(egui::Event::PointerMoved(point));
                if frame == 2 || frame == 4 {
                    raw.events.push(egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 2,
                        modifiers: Default::default(),
                    });
                }
            }
            let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 2));
            output.textures_delta.clear();
            let divider = bounds("dj-library-divider");
            if frame == 1 {
                point = divider.center();
                initial = divider.top();
            }
            if frame == 2 {
                point.y -= 170.;
            }
            if frame == 6 {
                final_top = divider.top();
                let (rect, layer) = ctx
                    .data(|d| {
                        d.get_temp::<(egui::Rect, egui::LayerId)>(
                            egui::Id::unique("dj-browser-screen").with("screen"),
                        )
                    })
                    .unwrap();
                let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * rect;
                assert!(
                    screen.bottom() > size.y - 35. && screen.bottom() <= size.y,
                    "Song list must fill bottom: {screen:?}"
                );
            }
        }
        assert!(
            final_top < initial - 50.,
            "Library divider did not move upward: {initial} -> {final_top}"
        );
    }
    #[test]
    fn enlarged_waveforms_and_library_remain_inside_the_window() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            ..Default::default()
        };
        ctx.data_mut(|d| {
            d.insert_persisted(egui::Id::unique("dj-wave-height"), 140_f32);
            d.insert_persisted(egui::Id::unique("dj-library-height"), 600_f32);
            d.insert_persisted(egui::Id::unique("dj-source-width"), 400_f32);
        });
        for size in [egui::vec2(400., 300.), egui::vec2(1920., 1080.)] {
            for _ in 0..2 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| player.group_ui(ui, 2),
                );
                output.textures_delta.clear();
                let rect = ctx
                    .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("pane-bounds", 2usize))))
                    .unwrap();
                let layer = ctx
                    .data(|d| d.get_temp::<egui::LayerId>(egui::Id::unique(("pane-layer", 2usize))))
                    .unwrap();
                let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * rect;
                assert!(
                    screen.right() <= size.x + 1. && screen.bottom() <= size.y + 1.,
                    "{size:?}: {screen:?}"
                );
            }
        }
    }
    #[test]
    fn dj_container_fits_a_short_viewport() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900., 600.),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 2));
        output.textures_delta.clear();
        let dj = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("pane-bounds", 2usize))))
            .unwrap();
        let layer = ctx
            .data(|d| d.get_temp::<egui::LayerId>(egui::Id::unique(("pane-layer", 2usize))))
            .unwrap();
        let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * dj;
        assert!(
            screen.bottom() <= 600. && screen.right() <= 900.,
            "DJ must fit viewport: {screen:?}"
        );
        let (browser, layer) = ctx
            .data(|d| {
                d.get_temp::<(egui::Rect, egui::LayerId)>(
                    egui::Id::unique("dj-browser-screen").with("screen"),
                )
            })
            .unwrap();
        let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * browser;
        assert!(
            screen.height() > 100. && screen.bottom() <= 600.,
            "Song browser must remain visible below decks: {screen:?}"
        );
    }
    #[test]
    fn dj_below_attached_library_has_finite_reachable_bounds() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            library_open: true,
            library_page: 0,
            playback_history: Vec::new(),
            dj_open: true,
            ..Default::default()
        };
        assert!(player.layout.join(2, 1));
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 900.),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 0));
        output.textures_delta.clear();
        let library = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("pane-bounds", 1usize))))
            .unwrap();
        let dj = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("pane-bounds", 2usize))))
            .unwrap();
        assert!(
            library.height() < 800.,
            "Library must not consume the scroll area's infinite height: {library:?}"
        );
        assert!(
            dj.top().is_finite() && dj.top() < 1200.,
            "DJ must follow Library within reachable scrolling distance: {dj:?}"
        );
        assert!(dj.top() >= library.bottom());
    }
    #[test]
    fn library_can_merge_into_dj_instead_of_player() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            library_open: true,
            library_page: 0,
            playback_history: Vec::new(),
            dj_open: true,
            ..Default::default()
        };
        player.layout.parent[1] = None;
        for press in [None, Some(true), Some(false)] {
            frame_neighbor(&ctx, &mut player, press, 2);
        }
        assert_eq!(player.layout.parent[1], Some(2));
        for press in [None, Some(true), Some(false)] {
            frame_neighbor(&ctx, &mut player, press, 2);
        }
        assert_eq!(player.layout.parent[1], None);
    }
    #[test]
    fn actual_magnet_and_detach_buttons_change_window_ownership() {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            library_open: true,
            library_page: 0,
            playback_history: Vec::new(),
            ..Default::default()
        };
        player.layout.parent[1] = None;
        for press in [None, Some(true), Some(false)] {
            frame(&ctx, &mut player, press);
        }
        assert_eq!(player.layout.parent[1], Some(0));
        for press in [None, Some(true), Some(false)] {
            frame(&ctx, &mut player, press);
        }
        assert_eq!(player.layout.parent[1], None);
    }
    #[test]
    fn local_ui_and_remote_engine_admission_reports_receiver_owner() {
        let mut player = Player::default();
        let _lease = player
            .output_admission
            .acquire(&std::sync::atomic::AtomicBool::new(false))
            .unwrap();
        assert!(
            player
                .ensure_audio()
                .unwrap_err()
                .contains("Stop listening")
        );
        assert!(
            player
                .execute_control(control::Action::Play {
                    deck: control::Deck::default()
                })
                .unwrap_err()
                .contains("Stop listening")
        );
        assert!(
            player.audio.is_none(),
            "Denied playback must not create another device engine"
        );
        assert!(
            player.queue.is_empty(),
            "Admission denial must not rewrite the queue"
        );
    }
}
