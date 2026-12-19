mod catalog;
// Built-in components and explicitly installed third-party modules.
use crate::skin::{self, GOLD, Module};
use eframe::egui::{self, RichText};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

struct Entry {
    id: &'static str,
    name: &'static str,
    kind: amp_plugin::Kind,
    summary: &'static str,
    features: &'static [&'static str],
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum UpdateOwner {
    Core,
    Analysis,
    Podcasts,
}
fn update_owner(i: usize) -> UpdateOwner {
    match ENTRIES[i].id {
        "analysis" => UpdateOwner::Analysis,
        "podcasts" => UpdateOwner::Podcasts,
        _ => UpdateOwner::Core,
    }
}
const ENTRIES: &[Entry] = &[
    Entry {
        id: "player",
        name: "AMP VERSE",
        kind: amp_plugin::Kind::Included,
        summary: "Compact base player and module launcher.",
        features: &[
            "Local playback and network library access",
            "Top-bar module dropdown",
            "Independent Library and DJ windows",
        ],
    },
    Entry {
        id: "library",
        name: "AMP Library",
        kind: amp_plugin::Kind::Included,
        summary: "Music folders, preparation data and playlists.",
        features: &[
            "Folder tree and file search",
            "Prepared cue IN/OUT and BPM metadata",
            "Save/load playlists; add and remove queued tracks",
        ],
    },
    Entry {
        id: "dj",
        name: "AMP DJ",
        kind: amp_plugin::Kind::Included,
        summary: "Six quick tracks, two control decks, manual mixing and Auto DJ.",
        features: &[
            "Two independent local playback decks",
            "Prepared cue IN/OUT",
            "Prepared Auto DJ and automatic crossfade",
            "Hot cues and sound-effect sampler",
        ],
    },
    Entry {
        id: "cast",
        name: "AMP Cast",
        kind: amp_plugin::Kind::Companion,
        summary: "Native Cast dashboard and independent headless server.",
        features: &[
            "Native dashboard: connect, queue, listeners, start/stop",
            "One MP3 encoder shared by listeners",
            "Runs independently from the base player",
            "Server requires separate startup and FFmpeg",
        ],
    },
    Entry {
        id: "lab",
        name: "AMP Lab",
        kind: amp_plugin::Kind::Included,
        summary: "Waveform editing, samples and multitrack mix arrangements.",
        features: &[
            "Waveform trim handles, fades, gain and normalization",
            "Original/processed preview and selection MP3 export",
            "Cue-aligned arrangement with combined or individual export",
            "Per-clip stems, three-band EQ, sweep filter and fades",
        ],
    },
    Entry {
        id: "analysis",
        name: "AMP Genius",
        kind: amp_plugin::Kind::Optional,
        summary: "Genius: BPM, key, energy, waveform and cue analysis. On the server it also labels and files imported songs.",
        features: &[
            "Separate executable; absent from base playback",
            "Shared-library leases and protected manual metadata",
            "Runs only when analysis is requested",
            "Requires FFmpeg; install a build matching your OS",
        ],
    },
    Entry {
        id: "stems",
        name: "AMP Stem Separator",
        kind: amp_plugin::Kind::Optional,
        summary: "Separate active DJ tracks in memory, without saved stem audio.",
        features: &[
            "Local native separation; music is never uploaded",
            "Per-deck levels, mute and solo on a shared playback clock",
            "Hardware-based live stem limits with bounded RAM and cancellation",
            "Original audio and saved cues remain unchanged",
        ],
    },
    Entry {
        id: "podcasts",
        name: "AMP Podcasts",
        kind: amp_plugin::Kind::Optional,
        summary: "Discover, browse, follow and download public podcasts.",
        features: &[
            "Listen before subscribing through AMP Player",
            "Persistent subscriptions, progress and offline episodes",
            "Uninstall keeps your podcast data",
        ],
    },
];

pub struct Manager {
    updater: crate::app_update::Updater,
    pub plugins: crate::third_party::Manager,
    pub selected: usize,
    download: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    podcast_download: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    search: String,
    filter: catalog::Filter,
    local: Vec<catalog::Local>,
    local_dirty: bool,
    #[cfg(test)]
    refreshes: usize,
    podcast: Result<Option<crate::podcast_plugin::Package>, String>,
    podcast_enabled: bool,
    engine_path: Option<PathBuf>,
    engine_managed: bool,
    catalog: Option<catalog::Catalog>,
    catalog_job: Option<std::sync::mpsc::Receiver<Result<catalog::Catalog, String>>>,
    catalog_status: String,
    seen: std::collections::BTreeSet<String>,
    initialized: bool,
    detail_tab: usize,
    expanded: Option<usize>,
    confirm_update: Option<usize>,
    pending_updates: std::collections::BTreeSet<usize>,
    failed_updates: std::collections::BTreeMap<usize, String>,
    allow_failed_core: bool,
    executable: Option<PathBuf>,
    install_info: Vec<(Option<PathBuf>, Option<std::time::SystemTime>)>,
    lab: Option<PathBuf>,
    status: String,
    icon: Option<egui::TextureHandle>,
}
impl Default for Manager {
    fn default() -> Self {
        Self {
            updater: Default::default(),
            plugins: Default::default(),
            selected: 5,
            download: None,
            search: String::new(),
            podcast_download: None,
            filter: catalog::Filter::All,
            local: vec![Default::default(); ENTRIES.len()],
            local_dirty: true,
            #[cfg(test)]
            refreshes: 0,
            podcast: Ok(None),
            podcast_enabled: false,
            engine_path: None,
            engine_managed: false,
            catalog: None,
            catalog_job: None,
            catalog_status: "Not checked".into(),
            seen: Default::default(),
            initialized: false,
            detail_tab: 0,
            expanded: None,
            confirm_update: None,
            pending_updates: Default::default(),
            failed_updates: Default::default(),
            allow_failed_core: false,
            executable: std::env::current_exe().ok(),
            install_info: vec![(None, None); ENTRIES.len()],
            lab: std::env::var_os("AMP_LAB_EXE")
                .map(PathBuf::from)
                .filter(|p| p.is_file()),
            status: "Choose an add-on to view its details and actions.".into(),
            icon: None,
        }
    }
}
impl Manager {
    fn poll_optional_updates(&mut self) {
        if let Some(rx) = &self.podcast_download {
            match rx.try_recv() {
                Ok(result) => {
                    if let Err(error) = &result {
                        self.failed_updates.insert(7, error.clone());
                    } else {
                        self.failed_updates.remove(&7);
                    }
                    self.status = result.map_or_else(
                        |e| e,
                        |_| "AMP Podcasts installed; user data preserved.".into(),
                    );
                    self.podcast_download = None;
                    self.local_dirty = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.status = "Podcast installation interrupted".into();
                    self.failed_updates.insert(7, self.status.clone());
                    self.podcast_download = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(receiver) = &self.download {
            match receiver.try_recv() {
                Ok(result) => {
                    if let Err(error) = &result {
                        self.failed_updates.insert(5, error.clone());
                    } else {
                        self.failed_updates.remove(&5);
                    }
                    self.status = match result {
                        Ok(()) => {
                            "Analysis add-on downloaded and installed. Ready to analyze.".into()
                        }
                        Err(e) => format!("Download failed: {e}"),
                    };
                    self.download = None;
                    self.local_dirty = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.status = "Download stopped unexpectedly. Please retry.".into();
                    self.failed_updates.insert(5, self.status.clone());
                    self.download = None;
                    self.local_dirty = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    }
    pub fn poll_updates(&mut self, ctx: &egui::Context) {
        self.plugins.poll_updates(ctx);
        self.poll_optional_updates();
        for i in std::mem::take(&mut self.pending_updates) {
            match i {
                5 if self.download.is_none() => {
                    self.failed_updates.remove(&5);
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.download = Some(rx);
                    self.status = "Downloading and verifying Genius…".into();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::engine_download::download());
                        ctx.request_repaint();
                    });
                }
                7 if self.podcast_download.is_none() => {
                    self.failed_updates.remove(&7);
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.podcast_download = Some(rx);
                    self.status = "Downloading and verifying AMP Podcasts…".into();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::podcast_plugin::download());
                        ctx.request_repaint();
                    });
                }
                0 => {
                    self.pending_updates.insert(0);
                }
                _ => (),
            }
        }
        // The app update restarts this process. Optional installs must finish first.
        if self.pending_updates.contains(&0) && self.core_update_ready() {
            self.pending_updates.remove(&0);
            self.updater.start();
        }
        self.updater.poll(ctx);
    }
    fn core_update_ready(&self) -> bool {
        self.download.is_none()
            && self.podcast_download.is_none()
            && !self.plugins.updates_working()
            && (!self.plugins.updates_attention() || self.allow_failed_core)
            && (self.failed_updates.is_empty() || self.allow_failed_core)
    }
    fn queue_update(&mut self, i: usize, ctx: &egui::Context) {
        if i < ENTRIES.len() {
            let owner = update_owner(i);
            if owner != UpdateOwner::Core && self.updater.running() {
                self.status =
                    "AMP Verse is updating; finish that update before changing another add-on."
                        .into();
                return;
            }
            if owner != UpdateOwner::Core {
                self.allow_failed_core = false;
            }
            self.pending_updates.insert(match owner {
                UpdateOwner::Core => 0,
                UpdateOwner::Analysis => 5,
                UpdateOwner::Podcasts => 7,
            });
            ctx.request_repaint();
        }
    }
    fn toggle_details(&mut self, i: usize) {
        self.selected = i;
        self.detail_tab = 0;
        self.expanded = if self.expanded == Some(i) {
            None
        } else {
            Some(i)
        };
    }
    pub(crate) fn settings_summary(&self) -> String {
        if self.catalog.is_none() {
            return "Updates not checked — open Add-ons & updates to check".into();
        }
        let updates = (0..self.local.len()).filter(|&i| self.is_update(i)).count();
        let available = (0..self.local.len()).filter(|&i| self.is_new(i)).count();
        format!("{updates} add-on updates available · {available} new add-ons")
    }
    fn refresh(&mut self) {
        #[cfg(test)]
        {
            self.refreshes += 1;
        }
        let snapshot = catalog::inventory();
        self.local = snapshot.local;
        self.podcast = snapshot.podcast;
        self.podcast_enabled = snapshot.podcast_enabled;
        self.engine_path = crate::engine::path();
        self.install_info = (0..ENTRIES.len())
            .map(|i| {
                let path = match i {
                    3 => self.executable.as_ref().and_then(|p| p.parent()).map(|p| {
                        p.join(if cfg!(windows) {
                            "amp-cast.exe"
                        } else {
                            "amp-cast"
                        })
                    }),
                    5 => self.engine_path.clone(),
                    7 => crate::addon_root::winner("amp-podcasts.ampplugin"),
                    6 => None,
                    _ => self.executable.clone(),
                };
                let modified = path
                    .as_ref()
                    .and_then(|p| p.metadata().ok())
                    .and_then(|m| m.modified().ok());
                (path, modified)
            })
            .collect();
        self.engine_managed = self.engine_path.is_some()
            && crate::addon_root::winner(crate::engine_download::engine_name()).as_ref()
                == self.engine_path.as_ref();
        self.local_dirty = false;
    }
    fn launch_lab(&mut self) {
        let Some(path) = &self.lab else { return };
        let mut command = Command::new(path);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        self.status=match command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            Ok(_)=>"Opened the external editor. Open your audio file in that app; file handoff is not implemented yet.".into(),
            Err(e)=>format!("Could not open editor: {e}"),
        };
    }
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<Module> {
        if let Some(id) = ui
            .ctx()
            .data_mut(|d| d.remove_temp::<String>(egui::Id::unique("open-third-party-module")))
        {
            self.plugins.open(&id);
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(!self.plugins.active(), "Add-ons & Updates")
                .clicked()
            {
                self.plugins.close();
            }
        });
        if self.plugins.active() {
            self.plugins.show(ui);
            return None;
        }
        if !self.initialized {
            self.initialized = true;
            self.refresh();
            self.seen = catalog::seen();
            self.check_catalog(ui.ctx());
        }
        if let Some(rx) = &self.catalog_job {
            match rx.try_recv() {
                Ok(Ok(c)) => {
                    self.catalog = Some(c);
                    self.catalog_job = None;
                    self.catalog_status = "Checked published releases".into();
                    self.local_dirty = true;
                }
                Ok(Err(e)) => {
                    self.catalog_job = None;
                    self.catalog_status = format!("Check failed · {e}");
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.catalog_job = None;
                    self.catalog_status = "Check interrupted · Retry".into();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.local_dirty {
            self.refresh();
        }

        if self.local_dirty {
            self.refresh();
        }
        if self.icon.is_none() {
            let icon = crate::app_icon();
            self.icon = Some(ui.ctx().load_texture(
                "addon-brand",
                egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                ),
                egui::TextureOptions::LINEAR,
            ));
        }
        let mut action = None;
        let counts = self.counts();
        if counts[2] > 1
            && ui
                .add_enabled(!self.updater.running(), egui::Button::new("Update all"))
                .clicked()
        {
            self.allow_failed_core = false;
            self.plugins.queue_all_updates(ui.ctx());
            for i in 0..ENTRIES.len() {
                if self.is_update(i) {
                    self.queue_update(i, ui.ctx());
                }
            }
        }
        if self.pending_updates.contains(&0)
            && (!self.failed_updates.is_empty() || self.plugins.updates_attention())
            && self.download.is_none()
            && self.podcast_download.is_none()
        {
            ui.label("Some add-ons failed. Retry them below, or keep their installed versions and update AMP Verse only.");
            if ui.button("Update AMP Verse only").clicked() {
                self.allow_failed_core = true;
                ui.ctx().request_repaint();
            }
        }
        skin::panel(ui, false, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(46., 46.), egui::Sense::hover());
                crate::icons::draw(ui, rect, crate::icons::Icon::Puzzle, skin::accent(ui));
                ui.vertical(|ui| {
                    ui.heading("Add-ons Manager");
                    ui.label("Extend AMP Verse with optional modules, tools, and services.");
                });
                for (i, label) in ["Installed", "Updates", "New", "Available"]
                    .iter()
                    .enumerate()
                {
                    egui::Frame::group(ui.style())
                        .inner_margin(10.)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{}  {}",
                                    label,
                                    if i == 1 && self.catalog.is_none() {
                                        "—".into()
                                    } else {
                                        counts[[1, 2, 3, 5][i]].to_string()
                                    }
                                ))
                                .strong()
                                .color(status_color(i, ui)),
                            );
                        });
                }
            });
        });
        ui.add_space(10.);
        let wide = ui.available_width() >= 1100.;
        let height = (ui.available_height() - 85.).max(260.);
        if wide {
            let width = ui.available_width();
            ui.horizontal_top(|ui| {
                skin::panel(ui, false, |ui| {
                    ui.set_width(170.);
                    ui.set_min_height(height);
                    self.sidebar(ui, &counts);
                });
                // Both panels add 8px padding and a 1px border on each side.
                let list_width = (width - 170. - 36. - ui.spacing().item_spacing.x).max(340.);
                skin::panel(ui, false, |ui| {
                    ui.set_width(list_width);
                    ui.set_min_height(height);
                    self.list(ui, height - 25., &mut action);
                });
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                for f in catalog::Filter::ALL {
                    ui.selectable_value(&mut self.filter, f, f.label());
                }
                if ui
                    .add_enabled(
                        self.catalog_job.is_none(),
                        egui::Button::new("Check for updates"),
                    )
                    .clicked()
                {
                    self.check_catalog(ui.ctx());
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("addons-compact")
                .show(ui, |ui| {
                    skin::panel(ui, false, |ui| {
                        ui.set_width(ui.available_width() - 16.);
                        self.list(ui, ui.available_height().max(260.), &mut action);
                    });
                });
        }
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("AMP VERSE  {}", env!("CARGO_PKG_VERSION")))
                    .strong()
                    .color(skin::signal(ui)),
            );
            ui.separator();
            ui.label(format!(
                "Installed: {}   |   Updates: {}   |   New: {}   |   Available: {}",
                counts[1],
                if self.catalog.is_some() {
                    counts[2].to_string()
                } else {
                    "Not checked".into()
                },
                counts[3],
                counts[5]
            ));
            ui.separator();
            ui.weak(&self.catalog_status);
        });
        if !self.status.is_empty() {
            ui.label(RichText::new(&self.status).color(skin::accent(ui)));
        }
        self.update_confirmation(ui.ctx());
        action
    }
    fn update_confirmation(&mut self, ctx: &egui::Context) {
        let Some(i) = self.confirm_update else { return };
        let release = self.release(i).cloned();
        let mut open = true;
        let mut install = false;
        let mut cancel = false;
        egui::Window::new(format!("Update {}", ENTRIES[i].name))
            .id(egui::Id::unique("addon-update-confirmation"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                if let Some(release) = &release {
                    ui.label(format!(
                        "{} → {}",
                        self.local[i]
                            .version
                            .as_deref()
                            .unwrap_or("Unknown version"),
                        release.version
                    ));
                    ui.label(
                        release
                            .size
                            .map(|n| format!("Download: {:.1} MB", n as f64 / 1048576.))
                            .unwrap_or_else(|| {
                                "Download size will be verified before installation.".into()
                            }),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(
                            (ui.available_height().min(ui.clip_rect().height()) - 72.).max(48.),
                        )
                        .show(ui, |ui| {
                            ui.label(&release.notes);
                        });
                    ui.hyperlink_to("Full release notes", &release.url);
                    ui.horizontal(|ui| {
                        let now = ui.button("Update now");
                        #[cfg(test)]
                        ctx.data_mut(|d| {
                            d.insert_temp(egui::Id::unique("addon-update-now-test"), now.rect)
                        });
                        install = now.clicked();
                        cancel = ui.button("Cancel").clicked();
                    });
                } else {
                    ui.label("Release details are unavailable. Check for updates again.");
                    cancel = ui.button("Close").clicked();
                }
            });
        if install {
            self.queue_update(i, ctx);
        }
        if install || cancel || !open {
            self.confirm_update = None;
        }
    }
    fn check_catalog(&mut self, ctx: &egui::Context) {
        if self.catalog_job.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.catalog_job = Some(rx);
        self.catalog_status = "Checking published releases…".into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(catalog::fetch());
            ctx.request_repaint();
        });
    }
    fn release(&self, i: usize) -> Option<&catalog::Release> {
        self.catalog.as_ref().and_then(|c| c.releases[i].as_ref())
    }
    fn is_update(&self, i: usize) -> bool {
        catalog::update(&self.local[i], self.release(i))
    }
    fn is_new(&self, i: usize) -> bool {
        !self.local[i].installed && !self.seen.contains(ENTRIES[i].id)
    }
    fn counts(&self) -> [usize; 6] {
        let mut result = self.plugins.counts();
        for (i, l) in self.local.iter().enumerate() {
            for (n, f) in catalog::Filter::ALL.iter().enumerate() {
                if f.matches(ENTRIES[i].kind, l, self.is_update(i), self.is_new(i)) {
                    result[n] += 1;
                }
            }
        }
        result
    }
    fn sidebar(&mut self, ui: &mut egui::Ui, counts: &[usize; 6]) {
        skin::label(ui, "ADD-ONS");
        ui.separator();
        for (i, f) in catalog::Filter::ALL.iter().enumerate() {
            if ui
                .add_sized(
                    [ui.available_width(), 42.],
                    egui::Button::new(format!(
                        "{}  ({})",
                        f.label(),
                        if *f == catalog::Filter::Updates && self.catalog.is_none() {
                            "—".into()
                        } else {
                            counts[i].to_string()
                        }
                    ))
                    .selected(self.filter == *f),
                )
                .clicked()
            {
                self.filter = *f;
            }
        }
        ui.add_space(15.);
        ui.separator();
        ui.strong("Sources");
        ui.hyperlink_to(
            "GitHub Releases",
            "https://github.com/gitwide-cloud/amp-verse/releases",
        );
        ui.weak("Only existing AMP Verse add-ons are listed.");
        ui.add_space(18.);
        if ui
            .add_enabled(
                self.catalog_job.is_none(),
                egui::Button::new(if self.catalog_job.is_some() {
                    "Checking…"
                } else {
                    "Check for updates"
                }),
            )
            .clicked()
        {
            self.check_catalog(ui.ctx());
        }
        ui.add_space(12.);
        egui::CollapsingHeader::new("Desktop app update").show(ui, |ui| {
            if ui.button("Queue desktop update").clicked() {
                self.queue_update(0, ui.ctx());
            }
            self.updater.show_status(ui);
        });
    }
    fn list(&mut self, ui: &mut egui::Ui, height: f32, action: &mut Option<Module>) {
        ui.heading("ADD-ONS");
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Search add-ons…")
                .desired_width(ui.available_width()),
        );
        ui.add_space(8.);
        let search = self.search.to_lowercase();
        let mut visible = 0;
        egui::ScrollArea::vertical()
            .id_salt("addon-list")
            .max_height((height - 65.).max(120.))
            .show(ui, |ui| {
                visible += ui
                    .add_enabled_ui(!self.updater.running(), |ui| {
                        self.plugins.install_ui(ui, self.filter.label(), &search)
                    })
                    .inner;
                for (i, entry) in ENTRIES.iter().enumerate() {
                    if !self.filter.matches(
                        ENTRIES[i].kind,
                        &self.local[i],
                        self.is_update(i),
                        self.is_new(i),
                    ) || !format!("{} {}", entry.name, entry.summary)
                        .to_lowercase()
                        .contains(&search)
                    {
                        continue;
                    }
                    visible += 1;
                    let selected = self.selected == i;
                    let color = skin::accent(ui);
                    let frame = egui::Frame::new()
                        .fill(if selected {
                            color.gamma_multiply(0.13)
                        } else {
                            ui.visuals().faint_bg_color
                        })
                        .stroke(egui::Stroke::new(
                            if selected { 2. } else { 1. },
                            if selected {
                                color
                            } else {
                                ui.visuals().widgets.noninteractive.bg_stroke.color
                            },
                        ))
                        .corner_radius(9.)
                        .inner_margin(10.);
                    let mut badge_clicked = false;
                    // The background is registered before child controls, so a
                    // badge click cannot be swallowed by the enclosing card.
                    let row = ui.scope_builder(
                        egui::UiBuilder::new()
                            .id_salt(("addon-row", i))
                            .sense(egui::Sense::click()),
                        |ui| {
                            frame.show(ui, |ui| {
                                ui.set_width(ui.available_width() - 20.);
                                ui.horizontal(|ui| {
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(40., 48.),
                                        egui::Sense::hover(),
                                    );
                                    crate::icons::draw(ui, rect, entry_icon(i), color);
                                    let text_width = (ui.available_width() - 112.).max(100.);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(text_width, 54.),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_max_width(text_width);
                                            ui.spacing_mut().item_spacing.y = 2.;
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(entry.name).strong().size(17.),
                                                )
                                                .truncate()
                                                .selectable(false),
                                            );
                                            ui.add(
                                                egui::Label::new(entry.summary)
                                                    .truncate()
                                                    .selectable(false),
                                            )
                                            .on_hover_text(entry.summary);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(
                                                        self.local[i]
                                                            .version
                                                            .as_deref()
                                                            .map(|v| {
                                                                format!("v{v} · {:?}", entry.kind)
                                                            })
                                                            .unwrap_or_else(|| {
                                                                if self.local[i].installed {
                                                                    "Version not recorded".into()
                                                                } else {
                                                                    format!("{:?}", entry.kind)
                                                                }
                                                            }),
                                                    )
                                                    .size(12.),
                                                )
                                                .truncate()
                                                .selectable(false),
                                            );
                                        },
                                    );
                                    ui.vertical(|ui| {
                                        badge_clicked = self.badges(ui, i);
                                    });
                                });
                            });
                        },
                    );
                    let response = row.response;
                    #[cfg(test)]
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::unique(("addon-card-test", i)), response.rect)
                    });
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), entry.name)
                    });
                    if response.clicked() && !badge_clicked {
                        if self.is_update(i) {
                            self.queue_update(i, ui.ctx());
                        } else {
                            self.toggle_details(i);
                        }
                    }
                    if update_owner(i) == UpdateOwner::Core && !self.updater.status().is_empty() {
                        if self.updater.running() {
                            ui.spinner();
                        }
                        self.updater.show_status(ui);
                    } else if (i == 5 && self.download.is_some())
                        || (i == 7 && self.podcast_download.is_some())
                    {
                        ui.spinner();
                        ui.label("Downloading and verifying…");
                    }
                    if self.expanded == Some(i) {
                        self.selected = i;
                        skin::panel(ui, false, |ui| self.details(ui, action));
                    }
                    if let Some(error) = self.failed_updates.get(&i).cloned() {
                        ui.colored_label(
                            egui::Color32::RED,
                            format!("Update failed: {error}. Existing installation kept."),
                        );
                        if ui.button("Retry update").clicked() {
                            self.queue_update(i, ui.ctx());
                        }
                    }
                    if response.hovered() {
                        ui.painter().rect_stroke(
                            response.rect,
                            9.,
                            egui::Stroke::new(1.5, color),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.add_space(7.);
                }
                if visible == 0 {
                    ui.label("No matching add-ons.");
                    ui.weak("Try another filter or search.");
                }
            });
    }
    fn badges(&mut self, ui: &mut egui::Ui, i: usize) -> bool {
        let mut handled = false;
        ui.horizontal_wrapped(|ui| {
            let color = if self.local[i].installed {
                status_color(0, ui)
            } else {
                status_color(1, ui)
            };
            let installed_button = ui.add(
                egui::Button::new(
                    RichText::new(if self.local[i].installed {
                        "✓ Installed"
                    } else {
                        "+ Available"
                    })
                    .color(color),
                )
                .fill(color.gamma_multiply(0.14)),
            );
            #[cfg(test)]
            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique(("addon-installed-test", i)),
                    installed_button.rect,
                )
            });
            if installed_button.clicked() {
                handled = true;
                self.toggle_details(i);
            }
            if self.is_update(i) {
                let update_button = ui.add(egui::Button::new(
                    RichText::new("↑ Update").color(status_color(1, ui)),
                ));
                #[cfg(test)]
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        egui::Id::unique(("addon-update-test", i)),
                        update_button.rect,
                    )
                });
                if update_button.clicked() {
                    handled = true;
                    self.confirm_update = Some(i);
                }
            }
            if self.is_new(i) {
                badge(ui, "New", status_color(2, ui));
            }
        });
        handled
    }
    fn details(&mut self, ui: &mut egui::Ui, action: &mut Option<Module>) {
        let entry = &ENTRIES[self.selected];
        ui.horizontal_wrapped(|ui| {
            if self.selected == 5 {
                if let Some(icon) = &self.icon {
                    ui.image((icon.id(), egui::vec2(54., 54.)));
                }
            } else {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(48., 48.), egui::Sense::hover());
                crate::icons::draw(ui, rect, entry_icon(self.selected), skin::accent(ui));
            }
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(entry.name)
                        .strong()
                        .size(24.)
                        .color(skin::accent(ui)),
                );
                self.badges(ui, self.selected);
                crate::menu_sheet::button(
                    ui,
                    egui::Id::unique("addon-more-menu"),
                    "More for this add-on",
                    30.,
                );
            });
        });
        ui.label(format!("{:?}", entry.kind));
        ui.add_space(8.);
        ui.label(entry.summary);
        ui.label("Publisher: AMP Verse contributors");
        ui.weak("Included and native add-ons use AMP Verse's operating-system access; they do not have a separate permission sandbox.");
        if let Some(path) = &self.install_info[self.selected].0 {
            ui.label(format!("Installed at: {}", path.display()));
        } else {
            ui.weak("Install location: not recorded; check this module's setup.");
        }
        let updated = self.install_info[self.selected]
            .1
            .and_then(|t| t.elapsed().ok())
            .map(|age| match age.as_secs() / 86400 {
                0 => "Today".into(),
                1 => "1 day ago".into(),
                n => format!("{n} days ago"),
            })
            .unwrap_or_else(|| "Not recorded".into());
        ui.label(format!("File last updated: {updated}"));
        let more_id = egui::Id::unique("addon-more-menu");
        let mut more = crate::menu_sheet::More::new(ui.ctx(), more_id);
        if more.item(crate::menu_sheet::Item::new("Check for updates")) {
            self.check_catalog(ui.ctx());
        }
        ui.add_space(10.);
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Overview", "Details", "Change log"].iter().enumerate() {
                ui.selectable_value(&mut self.detail_tab, i, *label);
            }
        });
        ui.separator();
        match self.detail_tab {
            0 => {
                for feature in entry.features {
                    ui.label(format!("- {feature}"));
                }
            }
            1 => {
                ui.label(format!(
                    "Installed: {}",
                    if self.local[self.selected].installed {
                        "Yes"
                    } else {
                        "No"
                    }
                ));
                ui.label(format!(
                    "Installed version: {}",
                    self.local[self.selected]
                        .version
                        .as_deref()
                        .unwrap_or("Not recorded")
                ));
                ui.label(format!(
                    "Published compatible version: {}",
                    self.release(self.selected)
                        .map(|r| r.version.as_str())
                        .unwrap_or("Not established")
                ));
                ui.weak("Included modules update with the desktop app. Presence is separate from whether a module is running.");
            }
            _ => {
                if let Some(r) = self.release(self.selected) {
                    ui.label(&r.notes);
                    ui.hyperlink_to("View release on GitHub", &r.url);
                } else {
                    ui.weak("No compatible release notes loaded for this add-on.");
                    ui.hyperlink_to(
                        "GitHub Releases",
                        "https://github.com/gitwide-cloud/amp-verse/releases",
                    );
                }
            }
        }
        ui.add_space(12.);
        if more.item(
            crate::menu_sheet::Item::new("Mark as seen")
                .enabled(self.is_new(self.selected), "Already seen"),
        ) {
            self.seen.insert(entry.id.into());
            catalog::save_seen(&self.seen);
        }
        if self.is_update(self.selected) {
            ui.label(
                RichText::new("Update available")
                    .strong()
                    .color(status_color(1, ui)),
            );
            if update_owner(self.selected) == UpdateOwner::Core
                && ui.button("Queue update").clicked()
            {
                self.queue_update(self.selected, ui.ctx());
            }
        } else if self.local[self.selected].installed {
            ui.weak(if self.local[self.selected].version.is_none() {
                "Installed · update comparison unavailable (version not recorded)"
            } else if self.catalog_job.is_some() {
                "Installed · checking for updates…"
            } else if self.catalog.is_none() {
                "Installed · updates not checked"
            } else if self.release(self.selected).is_none() {
                "Installed · no compatible published update found"
            } else {
                "Installed · no newer compatible release found"
            });
        }
        ui.separator();
        match self.selected {
            0..=2 => {
                ui.label(
                    RichText::new(format!(
                        "Included in this build / {}",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .color(skin::signal(ui)),
                );
                if skin::button(ui, "OPEN", GOLD).clicked() {
                    *action = Some(match self.selected {
                        0 => Module::Verse,
                        1 => Module::Library,
                        _ => Module::Dj,
                    });
                }
            }
            3 => {
                let companion = self.local[3].installed;
                ui.label(if companion {
                    "Companion executable present beside AMP Verse"
                } else {
                    "Companion executable not found beside AMP Verse"
                });
                if skin::button(ui, "OPEN NATIVE CAST", GOLD).clicked() {
                    *action = Some(Module::Cast);
                }
                ui.hyperlink_to("Open browser listener", "http://127.0.0.1:8787");
                ui.hyperlink_to(
                    "Download AMP Verse builds",
                    "https://github.com/gitwide-cloud/amp-verse/actions",
                );
                ui.weak("Start the server before connecting to it.");
            }
            4 => {
                if skin::button(ui, "OPEN AMP LAB", GOLD).clicked() {
                    *action = Some(Module::LabSetup);
                }
                ui.weak(
                    "Integrated waveform editor included. External editor connection is optional.",
                );
                ui.hyperlink_to(
                    "Download MP3 Lab releases",
                    "https://github.com/gitwide-cloud/mp3-lab/releases",
                );
                if more.item(crate::menu_sheet::Item::new("Connect an installed editor…").divider())
                    && let Some(path) = rfd::FileDialog::new().pick_file()
                {
                    self.lab = Some(path);
                    self.status =
                        "Editor selected for this session. Click Open editor to launch it.".into();
                }
                if let Some(path) = &self.lab {
                    ui.add(egui::Label::new(path.display().to_string()).truncate());
                }
                if more.item(
                    crate::menu_sheet::Item::new("Open the connected editor").enabled(
                        self.lab.as_ref().is_some_and(|p| p.is_file()),
                        "Connect an editor first",
                    ),
                ) {
                    self.launch_lab();
                }
                ui.weak("The connected executable stays separate. Use AMP_LAB_EXE to configure it at startup; picker connections last for this session.");
            }
            7 => {
                match &self.podcast {
                    Ok(Some(p)) => {
                        ui.label(format!("AMP Podcasts installed · v{}", p.version));
                    }
                    Ok(None) => {
                        ui.label("Not installed");
                    }
                    Err(e) => {
                        ui.colored_label(status_color(1, ui), e);
                    }
                }
                let mut enabled = self.podcast_enabled;
                if ui
                    .add_enabled(
                        self.local[7].installed,
                        egui::Checkbox::new(&mut enabled, "Enable AMP Podcasts"),
                    )
                    .changed()
                {
                    self.local_dirty = true;
                    self.status = crate::podcast_plugin::set_enabled(enabled)
                        .err()
                        .unwrap_or_default();
                }
                if ui
                    .add_enabled(
                        self.podcast_download.is_none(),
                        egui::Button::new("Install / Check for updates from GitHub"),
                    )
                    .clicked()
                {
                    self.queue_update(7, ui.ctx());
                }
                if more.item(
                    crate::menu_sheet::Item::new("Install a downloaded podcast package…").divider(),
                ) && let Some(path) = rfd::FileDialog::new()
                    .add_filter("AMP Podcasts", &["ampplugin"])
                    .pick_file()
                {
                    self.local_dirty = true;
                    self.status = crate::addon_root::bounded_read(&path, 65536)
                        .and_then(|b| crate::podcast_plugin::install(&b))
                        .map_or_else(|e| e, |_| "AMP Podcasts installed".into());
                }
                if ui
                    .add_enabled(self.podcast_enabled, egui::Button::new("Open AMP Podcasts"))
                    .clicked()
                {
                    *action = Some(Module::Podcasts);
                }
                if more.item(
                    crate::menu_sheet::Item::new("Uninstall")
                        .hint("Keeps all podcast data")
                        .danger(),
                ) {
                    self.local_dirty = true;
                    self.status = crate::podcast_plugin::uninstall().map_or_else(
                        |e| e,
                        |_| "Uninstalled; subscriptions and downloads retained".into(),
                    );
                }
                ui.hyperlink_to(
                    "GitHub releases",
                    "https://github.com/gitwide-cloud/amp-verse/releases",
                );
            }
            6 => {
                ui.label(if self.local[6].installed {
                    "Live stem engine installed"
                } else {
                    "Live stem engine not installed"
                });
                if skin::button(ui, "OPEN AMP DJ", GOLD).clicked() {
                    *action = Some(Module::Dj);
                }
                ui.weak("Open Stems in DJ or use the Lab stem controls. Moving a stem knob starts separation; zero returns to original audio and stops separation. No separate stem audio is saved.");
                ui.hyperlink_to(
                    "Live stem setup guide",
                    "https://github.com/gitwide-cloud/amp-verse/blob/main/docs/LIVE-STEMS.md",
                );
            }
            _ => {
                let installed = self.engine_path.clone();
                ui.label(if installed.is_some() {
                    "Analysis add-on installed"
                } else {
                    "Analysis add-on not installed"
                });
                if ui
                    .add_enabled(
                        self.download.is_none(),
                        egui::Button::new(if self.download.is_some() {
                            "Downloading..."
                        } else {
                            "Download & install Genius"
                        }),
                    )
                    .clicked()
                {
                    self.queue_update(5, ui.ctx());
                }
                ui.hyperlink_to(
                    "Open releases in browser",
                    "https://github.com/gitwide-cloud/amp-verse/releases",
                );
                if more.item(
                    crate::menu_sheet::Item::new("Install a downloaded Genius package…").divider(),
                ) && let Some(source) = rfd::FileDialog::new().pick_file()
                {
                    self.status = crate::engine_download::install_local(&source)
                        .map_or_else(|e| e, |_| "Analysis add-on installed".into());
                    self.local_dirty = true;
                }
                if let Some(path) = installed {
                    ui.add(egui::Label::new(path.display().to_string()).truncate());
                    let local = self.engine_managed;
                    if more.item(
                        crate::menu_sheet::Item::new("Remove the analysis add-on")
                            .danger()
                            .enabled(local, "Installed outside AMP Verse"),
                    ) {
                        self.status = crate::addon_root::roots()
                            .remove(crate::engine_download::engine_name())
                            .map_or_else(|e| e, |_| "Analysis add-on removed".into());
                        self.local_dirty = true;
                    }
                }
                ui.weak("Downloads start only when requested. SHA-256 is checked before installation. Analysis starts separately.");
            }
        }
        more.finish(
            ui.ctx(),
            &crate::menu_sheet::Header {
                title: entry.name.into(),
                subtitle: "Add-on options".into(),
                swatch: GOLD,
            },
        );
    }
}
fn entry_icon(i: usize) -> crate::icons::Icon {
    use crate::icons::Icon;
    match i {
        0 => Icon::Play,
        1 => Icon::Folder,
        2 => Icon::Headphones,
        3 => Icon::Cast,
        4 => Icon::Flask,
        5 => Icon::Analyze,
        6 => Icon::Layers,
        _ => Icon::Microphone,
    }
}
fn status_color(i: usize, ui: &egui::Ui) -> egui::Color32 {
    match i {
        0 => skin::signal(ui),
        1 => skin::accent(ui),
        2 => egui::Color32::from_rgb(70, 175, 255),
        _ => ui.visuals().text_color(),
    }
}
fn badge(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.14))
        .stroke(egui::Stroke::new(1., color))
        .corner_radius(6.)
        .inner_margin(egui::Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(12., 14.), egui::Sense::hover());
                let p = ui.painter();
                let stroke = egui::Stroke::new(2., color);
                match text {
                    "Installed" => {
                        p.line_segment(
                            [
                                r.left_center(),
                                egui::pos2(r.center().x - 1., r.bottom() - 2.),
                            ],
                            stroke,
                        );
                        p.line_segment(
                            [
                                egui::pos2(r.center().x - 1., r.bottom() - 2.),
                                r.right_top() + egui::vec2(0., 2.),
                            ],
                            stroke,
                        );
                    }
                    "Update" => {
                        p.line_segment([r.center_bottom(), r.center_top()], stroke);
                        p.line_segment([r.left_center(), r.center_top()], stroke);
                        p.line_segment([r.right_center(), r.center_top()], stroke);
                    }
                    "New" => {
                        p.circle_filled(r.center(), 4., color);
                    }
                    _ => {
                        p.line_segment([r.left_center(), r.right_center()], stroke);
                        p.line_segment([r.center_top(), r.center_bottom()], stroke);
                    }
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(text.trim_start_matches("+ "))
                            .color(color)
                            .strong(),
                    )
                    .selectable(false),
                );
            });
        });
}

#[cfg(test)]
mod manager_tests {
    #[test]
    fn core_restart_waits_for_optional_install_and_failure_review() {
        let mut manager = Manager::default();
        let (tx, rx) = std::sync::mpsc::channel();
        manager.download = Some(rx);
        manager.pending_updates.insert(0);
        assert!(!manager.core_update_ready());
        tx.send(Err(
            "Checksum mismatch; the installed Genius was kept".into()
        ))
        .unwrap();
        manager.poll_optional_updates();
        assert!(manager.failed_updates.contains_key(&5));
        assert!(!manager.core_update_ready());
        assert!(!manager.updater.running());
        manager.allow_failed_core = true;
        assert!(manager.core_update_ready());
    }
    use super::*;
    fn card_frame(ctx: &egui::Context, manager: &mut Manager, events: Vec<egui::Event>) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000., 900.),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                manager.list(ui, 800., &mut None);
                manager.update_confirmation(ui.ctx());
            },
        );
        output.textures_delta.clear();
    }
    fn click_card(ctx: &egui::Context, manager: &mut Manager, point: egui::Pos2) {
        for pressed in [true, false] {
            card_frame(
                ctx,
                manager,
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::default(),
                    },
                ],
            );
        }
    }
    #[test]
    fn update_badge_opens_confirmation_while_card_starts_and_installed_expands() {
        let ctx = egui::Context::default();
        let mut manager = Manager {
            initialized: true,
            local_dirty: false,
            ..Default::default()
        };
        manager.local[0] = catalog::Local {
            installed: true,
            version: Some("1.0.0".into()),
        };
        let mut catalog = catalog::Catalog::default();
        catalog.releases[0] = Some(catalog::Release {
            version: "2.0.0".into(),
            notes: "Fixture changes".into(),
            url: "https://github.com/gitwide-cloud/amp-verse/releases/tag/v2.0.0".into(),
            size: Some(1024),
        });
        manager.catalog = Some(catalog);
        for _ in 0..2 {
            card_frame(&ctx, &mut manager, vec![]);
        }
        let update = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("addon-update-test", 0usize))))
            .unwrap();
        click_card(&ctx, &mut manager, update.center());
        assert_eq!(manager.confirm_update, Some(0));
        assert!(
            manager.pending_updates.is_empty(),
            "Update badge must not also trigger the parent card"
        );
        for _ in 0..2 {
            card_frame(&ctx, &mut manager, vec![]);
        }
        let now = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("addon-update-now-test")))
            .unwrap();
        click_card(&ctx, &mut manager, now.center());
        assert_eq!(
            manager.pending_updates,
            std::collections::BTreeSet::from([0])
        );
        assert_eq!(manager.confirm_update, None);
        manager.pending_updates.clear();
        for _ in 0..2 {
            card_frame(&ctx, &mut manager, vec![]);
        }
        let installed = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("addon-installed-test", 0usize))))
            .unwrap();
        click_card(&ctx, &mut manager, installed.center());
        assert_eq!(manager.expanded, Some(0));
        assert!(manager.pending_updates.is_empty());
        manager.expanded = None;
        for _ in 0..2 {
            card_frame(&ctx, &mut manager, vec![]);
        }
        let card = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("addon-card-test", 0usize))))
            .unwrap();
        click_card(&ctx, &mut manager, card.left_center() + egui::vec2(4., 0.));
        assert_eq!(
            manager.pending_updates,
            std::collections::BTreeSet::from([0])
        );
    }
    #[test]
    fn shared_core_updates_are_queued_once() {
        let mut manager = Manager::default();
        let ctx = egui::Context::default();
        for i in [0, 1, 2, 3, 4, 6, 5, 7] {
            manager.queue_update(i, &ctx);
        }
        assert_eq!(
            manager.pending_updates,
            std::collections::BTreeSet::from([0, 5, 7])
        );
    }
    #[test]
    fn unchanged_redraws_reuse_inventory_until_an_explicit_change() {
        let ctx = egui::Context::default();
        let mut manager = Manager {
            initialized: true,
            ..Default::default()
        };
        for _ in 0..12 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                manager.show(ui);
            });
            output.textures_delta.clear();
        }
        assert_eq!(manager.refreshes, 1);
        manager.local_dirty = true;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            manager.show(ui);
        });
        output.textures_delta.clear();
        assert_eq!(manager.refreshes, 2);
    }
    #[test]
    fn existing_catalog_renders_status_and_actions_without_horizontal_overflow() {
        for width in [900., 1280., 1600.] {
            let ctx = egui::Context::default();
            let mut manager = Manager {
                initialized: true,
                expanded: Some(5),
                ..Default::default()
            };
            let mut right = 0.;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 1100.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    manager.show(ui);
                    right = ui.min_rect().right();
                },
            );
            output.textures_delta.clear();
            assert!(
                right <= width + 1.,
                "horizontal overflow {right} at {width}"
            );
            let counts = manager.counts();
            assert_eq!(counts[1] + counts[5], ENTRIES.len());
            assert_eq!(counts[2], 0);
            assert_eq!(counts[3], counts[5]);
            fn collect(s: &egui::Shape, t: &mut Vec<String>) {
                match s {
                    egui::Shape::Text(x) => t.push(x.galley.text().into()),
                    egui::Shape::Vec(v) => {
                        for s in v {
                            collect(s, t)
                        }
                    }
                    _ => {}
                }
            }
            let mut text = Vec::new();
            for s in output.shapes {
                collect(&s.shape, &mut text);
            }
            for label in [
                "Add-ons Manager",
                "ADD-ONS",
                "AMP Genius",
                "Overview",
                "Change log",
            ] {
                assert!(
                    text.iter().any(|s| s == label),
                    "missing {label} at {width}: {text:?}"
                );
            }
            assert!(!text.iter().any(|s| s.contains("Available components")));
        }
    }
}
