//! Library-only server browser and asynchronous working window for the local audio engine.
use crate::library_assets::{
    Admission, Authority, Cache, Candidate, Http, Item, Prepared, Residency, Source,
};
use eframe::egui;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
pub const BUFFERING: &str = "Library song is buffering; existing playback is kept";
#[derive(Clone)]
struct Host {
    authority: Authority,
    name: String,
    password_required: bool,
}
struct ReadyAsset {
    prepared: Prepared,
    candidate: Option<Candidate>,
}
enum Event {
    Offline(Result<PathBuf, String>),
    Hosts(Result<Vec<Host>, String>),
    Connected(
        u64,
        Result<(Authority, crate::library_events::PlaylistView), String>,
    ),
    Sharing(u64, Result<Sharing, String>),
    Invalidated(u64),
    Preview(u64, String, String, Result<Vec<Item>, String>),
    Ready(
        PathBuf,
        Box<Result<(Prepared, Candidate, Authority), String>>,
    ),
}
enum Sharing {
    Status(&'static str),
    Link(String),
    Requests(Vec<Value>),
}
#[derive(Clone, Copy)]
pub enum Destination {
    Player,
    Dj,
}
pub struct Preview {
    pub name: String,
    pub paths: Vec<PathBuf>,
}
pub struct Remote {
    address: String,
    password: String,
    hosts: Vec<Host>,
    authority: Option<Authority>,
    lists: Vec<Value>,
    paired_devices: Vec<Value>,
    sharing_available: bool,
    sharing_requests: Option<Vec<Value>>,
    sharing_device: Option<String>,
    link_input: String,
    link_to_copy: Option<String>,
    query: String,
    preview: Option<Preview>,
    preview_playlist: Option<String>,
    offline_request: Option<String>,
    offline_skipped: BTreeSet<String>,
    pub status: String,
    busy: bool,
    epoch: u64,
    connection_epoch: u64,
    stream_cancel: crate::library_events::Cancellation,
    online: Arc<AtomicBool>,
    entries: BTreeMap<PathBuf, (Authority, Item)>,
    ready: BTreeMap<PathBuf, ReadyAsset>,
    residency: Residency,
    refresh_needed: BTreeSet<PathBuf>,
    pending: BTreeSet<PathBuf>,
    pins: Arc<Mutex<Vec<PathBuf>>>,
    failures: BTreeMap<PathBuf, String>,
    password_for: Option<(String, String)>,
    settings_open: bool,
    sought: bool,
    network_version: u64,
    definitions_changed: bool,
    prefetch_preview: bool,
    cache_directory: Option<PathBuf>,
    cache: Arc<Mutex<Option<Cache>>>,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    updates: Vec<(PathBuf, amp_core::Track)>,
    new_preview: bool,
}
impl Default for Remote {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            address: String::new(),
            password: String::new(),
            hosts: saved_hosts().unwrap_or_default(),
            authority: None,
            lists: Vec::new(),
            paired_devices: Vec::new(),
            sharing_available: false,
            sharing_requests: None,
            sharing_device: None,
            link_input: String::new(),
            link_to_copy: None,
            query: String::new(),
            preview: None,
            preview_playlist: None,
            offline_request: None,
            offline_skipped: BTreeSet::new(),
            status: String::new(),
            busy: false,
            epoch: 0,
            connection_epoch: 0,
            stream_cancel: Default::default(),
            online: Arc::new(AtomicBool::new(false)),
            entries: BTreeMap::new(),
            ready: BTreeMap::new(),
            residency: Residency::default(),
            refresh_needed: BTreeSet::new(),
            pending: BTreeSet::new(),
            pins: Arc::new(Mutex::new(Vec::new())),
            failures: BTreeMap::new(),
            password_for: None,
            settings_open: false,
            sought: false,
            network_version: 0,
            definitions_changed: false,
            prefetch_preview: false,
            cache_directory: None,
            cache: Arc::new(Mutex::new(None)),
            tx,
            rx,
            updates: Vec::new(),
            new_preview: false,
        }
    }
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn playlist_title(playlist: &Value) -> &str {
    let name = if playlist["locked"] == true {
        &playlist["name"]
    } else {
        &playlist["document"]["name"]
    };
    name.as_str().unwrap_or("Saved playlist")
}

fn playlist_groups(devices: &[Value], lists: &[Value], query: &str) -> Vec<(String, Vec<Value>)> {
    let mut groups = BTreeMap::new();
    for device in devices {
        if let Some(id) = device["id"].as_str().filter(|id| !id.is_empty()) {
            let name = device["name"].as_str().unwrap_or("Paired device");
            groups
                .entry(id)
                .or_insert_with(|| (name.to_owned(), Vec::new()));
        }
    }
    for playlist in lists {
        if !playlist_title(playlist).to_lowercase().contains(query) {
            continue;
        }
        let owner = playlist["owner_device"].as_str().unwrap_or_default();
        let name = if owner.is_empty() {
            "Server playlists"
        } else {
            playlist["owner_name"].as_str().unwrap_or("Paired device")
        };
        groups
            .entry(owner)
            .or_insert_with(|| (name.to_owned(), Vec::new()))
            .1
            .push(playlist.clone());
    }
    groups
        .into_values()
        .filter(|(_, rows)| query.is_empty() || !rows.is_empty())
        .collect()
}
fn host(base: String, status: Value) -> Result<Host, String> {
    let server = status["server_id"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or("Server identity unavailable")?
        .to_owned();
    let library = status["library_id"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or("Library identity unavailable")?
        .to_owned();
    if status["capabilities"]["playlist_snapshot"] != "library_path_v1" {
        return Err("This host does not offer Library playlists".into());
    }
    let name = status["casting"]["host_label"]
        .as_str()
        .filter(|v| !v.is_empty())
        .unwrap_or("Library server")
        .to_owned();
    Ok(Host {
        authority: Authority {
            base,
            server,
            library,
            password: String::new(),
        },
        name,
        password_required: status["password_required"] == true,
    })
}
fn saved_hosts() -> Result<Vec<Host>, String> {
    Ok(crate::saved_servers::all()?
        .into_iter()
        .filter(|server| server.kind == "library" && !server.library_id.is_empty())
        .map(|server| Host {
            name: server.label().into(),
            password_required: server.password_required,
            authority: Authority {
                base: server.base,
                server: server.id,
                library: server.library_id,
                password: String::new(),
            },
        })
        .collect())
}
fn probe_record(base: &str) -> Result<(Host, amp_core::server_registry::Server), String> {
    let mut url = url::Url::parse(if base.contains("://") {
        base
    } else {
        return probe_record(&format!("http://{base}"));
    })
    .map_err(err)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err("Enter a Library server address".into());
    }
    url.set_path("");
    let base = url.as_str().trim_end_matches('/').to_owned();
    let public = Authority {
        base: base.clone(),
        server: String::new(),
        library: String::new(),
        password: String::new(),
    };
    let status = Http::default().json(&public, "/api/status", false)?;
    let found = host(base.clone(), status.clone())?;
    crate::server_folder::learn(&found.authority.server, &found.authority.library, &status);
    Ok((found, crate::saved_servers::library(&base, &status)?))
}
fn probe(base: &str) -> Result<Host, String> {
    let (found, record) = probe_record(base)?;
    crate::saved_servers::remember(record)?;
    Ok(found)
}
fn reconnect(authority: &Authority) -> Result<Authority, String> {
    let selected = crate::saved_servers::all()?
        .into_iter()
        .find(|server| server.id == authority.server && server.library_id == authority.library)
        .ok_or("Saved server was removed; choose a Library server")?;
    let base = selected.base.clone();
    let (found, record) = probe_record(&base)?;
    if found.authority.server != authority.server || found.authority.library != authority.library {
        return Err("Library identity changed; password was not sent".into());
    }
    if !crate::saved_servers::remember_current(&selected, record)? {
        return Err("Saved server changed while reconnecting; your latest choice was kept".into());
    }
    let mut repaired = authority.clone();
    repaired.base = base;
    Ok(repaired)
}
impl Remote {
    fn discover(&mut self) {
        self.sought = true;
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = "Finding Library servers…".into();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = amp_core::discovery::discover().map(|found| {
                found
                    .into_iter()
                    .filter_map(|f| {
                        let h = probe(&format!("http://{}", f.address)).ok()?;
                        (h.authority.server == f.info.server_id).then_some(h)
                    })
                    .collect()
            });
            let _ = tx.send(Event::Hosts(result));
        });
    }
    fn connect(&mut self, mut selected: Host) {
        self.sought = true;
        if self.busy {
            return;
        }
        if self.password_for.as_ref()
            != Some(&(
                selected.authority.server.clone(),
                selected.authority.library.clone(),
            ))
        {
            self.password.clear();
            self.password_for = Some((
                selected.authority.server.clone(),
                selected.authority.library.clone(),
            ));
        }
        self.stream_cancel.cancel();
        self.stream_cancel = Default::default();
        self.online.store(false, Ordering::Release);
        self.online = Arc::new(AtomicBool::new(false));
        self.connection_epoch = self.connection_epoch.wrapping_add(1);
        self.epoch = self.epoch.wrapping_add(1);
        self.preview = None;
        self.preview_playlist = None;
        self.offline_request = None;
        self.offline_skipped.clear();
        self.sharing_requests = None;
        let epoch = self.connection_epoch;
        self.busy = true;
        selected.authority.password = if selected.password_required {
            self.password.clone()
        } else {
            String::new()
        };
        let tx = self.tx.clone();
        let cancel = self.stream_cancel.clone();
        let online = self.online.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let verified = reconnect(&selected.authority)?;
                crate::device_pairing::ensure(&cancel.agent(), &verified.base, &verified.server);
                let mut credential_saved = false;
                crate::library_events::subscribe(&verified, cancel.clone(), |update| {
                    if cancel.is_cancelled() {
                        return;
                    }
                    match update {
                        crate::library_events::Update::Documents(view) => {
                            if !credential_saved
                                && !verified.password.is_empty()
                                && let Err(error) = crate::playlist_sync_secret::remember_server(
                                    &verified.server,
                                    &verified.password,
                                )
                            {
                                let _ = tx.send(Event::Connected(epoch, Err(error)));
                                cancel.cancel();
                                return;
                            }
                            credential_saved = true;
                            online.store(true, Ordering::Release);
                            let _ = tx.send(Event::Connected(epoch, Ok((verified.clone(), view))));
                        }
                        crate::library_events::Update::Preparation => {
                            let _ = tx.send(Event::Invalidated(epoch));
                        }
                    }
                })
            })();
            // An old cancelled subscription cannot disconnect its replacement.
            if !cancel.is_cancelled() {
                online.store(false, Ordering::Release);
                let _ = crate::saved_servers::disconnected(
                    &selected.authority.base,
                    &selected.authority.server,
                );
                let message = result.err().unwrap_or_else(|| {
                    "Library live connection ended; reconnect explicitly".into()
                });
                let _ = tx.send(Event::Connected(epoch, Err(message)));
            }
        });
    }
    fn share(&mut self, path: &str, body: Value, result: fn(Value) -> Result<Sharing, String>) {
        let Some(authority) = self.authority.clone() else {
            return;
        };
        self.busy = true;
        let tx = self.tx.clone();
        let epoch = self.connection_epoch;
        let path = path.to_owned();
        std::thread::spawn(move || {
            let value = Http::default()
                .share(&authority, &path, &body)
                .and_then(result);
            let _ = tx.send(Event::Sharing(epoch, value));
        });
    }

    fn set_visibility(&mut self, playlist: &Value, visibility: &'static str) {
        let (Some(authority), Some(id), Some(revision)) = (
            self.authority.clone(),
            playlist["document_id"].as_str(),
            playlist.get("revision"),
        ) else {
            return;
        };
        let (id, revision) = (id.to_owned(), revision.clone());
        self.busy = true;
        let epoch = self.connection_epoch;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = Http::default()
                .set_playlist_visibility(&authority, &id, visibility, &revision)
                .map(|_| Sharing::Status("Playlist visibility saved"));
            let _ = tx.send(Event::Sharing(epoch, result));
        });
    }

    fn sharing_controls(&mut self, ui: &mut egui::Ui) {
        if self.sharing_device.is_none() {
            self.sharing_device = amp_core::coordination::device_id().ok();
        }
        if ui
            .add_enabled(!self.busy, egui::Button::new("Playlist requests"))
            .clicked()
            && let Some(authority) = self.authority.clone()
        {
            let tx = self.tx.clone();
            let epoch = self.connection_epoch;
            self.busy = true;
            std::thread::spawn(move || {
                let result = Http::default()
                    .sharing_requests(&authority)
                    .map(Sharing::Requests);
                let _ = tx.send(Event::Sharing(epoch, result));
            });
        }
        egui::CollapsingHeader::new("Open playlist link").show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.link_input).hint_text("Paste a playlist link"),
            );
            if ui
                .add_enabled(!self.busy, egui::Button::new("Open"))
                .clicked()
            {
                let code = self.link_input.trim().strip_prefix("ampverse://playlist/");
                if let Some(code) = code.filter(|code| {
                    code.len() == 36 && code.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit())
                }) {
                    self.share(
                        "/api/playlist-links/open",
                        serde_json::json!({"code":code}),
                        |_| Ok(Sharing::Status("Playlist shared with this computer")),
                    );
                } else {
                    self.status = "Paste an AMP Verse playlist link".into();
                }
            }
        });
        if let Some(requests) = self.sharing_requests.clone() {
            if requests.is_empty() {
                ui.weak("No playlist requests");
            }
            for request in requests {
                let incoming = request["to"].as_str() == self.sharing_device.as_deref();
                ui.horizontal_wrapped(|ui| {
                    ui.label(request["playlist_name"].as_str().unwrap_or("Playlist"));
                    ui.weak(request["other_name"].as_str().unwrap_or("Paired device"));
                    if incoming && request["accepted"].is_null() {
                        for (label, share) in [("Share", true), ("Decline", false)] {
                            if ui
                                .add_enabled(!self.busy, egui::Button::new(label))
                                .clicked()
                                && let Some(id) = request["id"].as_str()
                            {
                                let path = format!("/api/requests/{id}/answer");
                                self.share(&path, serde_json::json!({"share":share}), |_| {
                                    Ok(Sharing::Status("Playlist request answered"))
                                });
                                self.sharing_requests = None;
                            }
                        }
                    } else {
                        ui.weak(match request["accepted"].as_bool() {
                            Some(true) => "Shared",
                            Some(false) => "Declined",
                            None => "Waiting",
                        });
                    }
                });
            }
        }
    }
    fn request_preview(&mut self, id: String, name: String) {
        if !self.online.load(Ordering::Acquire) {
            self.status = "Library disconnected. Reconnect to browse online playlists.".into();
            return;
        }
        let Some(a) = self.authority.clone() else {
            return;
        };
        if self.busy {
            return;
        }
        self.busy = true;
        self.epoch += 1;
        let epoch = self.epoch;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = Cache::playlist(&Http::default(), &a, &id);
            let _ = tx.send(Event::Preview(epoch, id, name, result));
        });
    }
    fn choose_offline_songs(&mut self, id: &str, name: &str) {
        self.offline_request = Some(id.to_owned());
        self.offline_skipped.clear();
        self.prefetch_preview = false;
        if self.preview_playlist.as_deref() != Some(id) {
            self.request_preview(id.to_owned(), name.to_owned());
        }
    }
    fn show_offline_songs(&mut self, ui: &mut egui::Ui) {
        let (Some(id), Some(preview)) = (self.offline_request.clone(), self.preview.as_ref())
        else {
            return;
        };
        if self.preview_playlist.as_deref() != Some(id.as_str()) {
            return;
        }
        let name = preview.name.clone();
        let mut unique = BTreeSet::new();
        let songs = preview
            .paths
            .iter()
            .filter_map(|path| self.entries.get(path).map(|(_, item)| item))
            .filter(|item| unique.insert(item.path.as_str()))
            .collect::<Vec<_>>();
        let mut open = true;
        let mut download = false;
        egui::Window::new("Choose songs to download")
            .id(egui::Id::unique("server-library-offline-songs"))
            .open(&mut open)
            .default_width(440.)
            .show(ui.ctx(), |ui| {
                ui.heading(&name);
                if ui.button("Select all").clicked() {
                    self.offline_skipped.clear();
                }
                egui::ScrollArea::vertical()
                    .max_height(ui.ctx().content_rect().height() * 0.5)
                    .show_rows(
                        ui,
                        ui.spacing().interact_size.y,
                        songs.len(),
                        |ui, range| {
                            for item in &songs[range] {
                                let mut selected = !self.offline_skipped.contains(&item.path);
                                if ui.checkbox(&mut selected, &item.title).changed() {
                                    if selected {
                                        self.offline_skipped.remove(&item.path);
                                    } else {
                                        self.offline_skipped.insert(item.path.clone());
                                    }
                                }
                            }
                        },
                    );
                let count = songs
                    .iter()
                    .filter(|item| !self.offline_skipped.contains(&item.path))
                    .count();
                ui.label(format!("{count} of {} songs selected", songs.len()));
                download = ui
                    .add_enabled(
                        count > 0 && !self.busy && self.online.load(Ordering::Acquire),
                        egui::Button::new("Download…"),
                    )
                    .clicked();
            });
        if !open {
            self.offline_request = None;
        }
        if download
            && let Some(a) = self.online_authority()
            && let Some(destination) = rfd::FileDialog::new()
                .set_title("Choose where to save the offline playlist")
                .pick_folder()
        {
            self.offline_request = None;
            self.busy = true;
            let selected = songs
                .iter()
                .filter(|item| !self.offline_skipped.contains(&item.path))
                .map(|item| item.path.clone())
                .collect();
            self.offline_skipped.clear();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let result =
                    Cache::save_offline(&Http::default(), &a, &id, &name, &destination, &selected);
                let _ = tx.send(Event::Offline(result));
            });
        }
    }
    pub fn online_authority(&self) -> Option<Authority> {
        self.online
            .load(Ordering::Acquire)
            .then(|| self.authority.clone())
            .flatten()
    }
    fn connected_path(&self, path: &Path) -> bool {
        self.online.load(Ordering::Acquire)
            && self.entries.get(path).is_some_and(|(a, _)| {
                self.authority.as_ref().is_some_and(|current| {
                    a.server == current.server && a.library == current.library
                })
            })
    }
    pub fn cached_descriptor(&self, path: &Path) -> Option<Prepared> {
        self.ready.get(path).map(|asset| asset.prepared.clone())
    }
    pub fn take_definition_change(&mut self) -> Option<Authority> {
        if !std::mem::take(&mut self.definitions_changed) {
            return None;
        }
        self.authority.clone()
    }
    pub fn resume_binding(&mut self, a: Authority) {
        if self.sought || self.authority.is_some() || self.busy {
            return;
        }
        self.sought = true;
        self.password = a.password.clone();
        self.password_for = Some((a.server.clone(), a.library.clone()));
        self.connect(Host {
            password_required: !a.password.is_empty(),
            authority: a,
            name: String::new(),
        });
    }
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<Destination> {
        if let Some(link) = self.link_to_copy.take() {
            ui.ctx().copy_text(link);
        }
        ui.heading("Your servers");
        if self.authority.is_some()
            && !self.online.load(Ordering::Acquire)
            && !self.busy
            && ui.button("Reconnect Library").clicked()
        {
            let authority = self.authority.clone().unwrap();
            self.password = authority.password.clone();
            self.password_for = Some((authority.server.clone(), authority.library.clone()));
            self.connect(Host {
                password_required: !authority.password.is_empty(),
                authority,
                name: String::new(),
            });
        }
        ui.weak("Choose a server to browse its playlists. Playback happens on this computer.");
        if ui
            .add_enabled(!self.busy, egui::Button::new("Find servers"))
            .clicked()
        {
            self.discover();
        }
        if let Ok(hosts) = saved_hosts() {
            self.hosts = hosts;
        }
        for h in self.hosts.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.label(&h.name);
                if let Ok(records) = crate::saved_servers::all()
                    && let Some(record) = records
                        .iter()
                        .find(|record| record.id == h.authority.server)
                {
                    ui.weak(if record.online { "Online" } else { "Offline" });
                    if let Err(error) = crate::saved_servers::manage(ui, record) {
                        self.status = error;
                    }
                }
                ui.weak(if h.password_required {
                    "Management password set"
                } else {
                    "Open Library"
                });
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Browse playlists"))
                    .clicked()
                {
                    self.connect(h);
                }
            });
        }
        egui::CollapsingHeader::new("Connect by address")
            .open(self.settings_open.then_some(true))
            .show(ui, |ui| {
                ui.text_edit_singleline(&mut self.address);
                ui.add(
                    egui::TextEdit::singleline(&mut self.password)
                        .password(true)
                        .hint_text("Optional configured password"),
                );
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Check Library address"))
                    .clicked()
                {
                    let base = self.address.clone();
                    self.busy = true;
                    let tx = self.tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(Event::Hosts(probe(&base).map(|h| vec![h])));
                    });
                }
            });
        ui.add_space(12.);
        ui.separator();
        ui.heading("Server playlists");
        if self.sharing_available {
            self.sharing_controls(ui);
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Search server playlists…")
                .desired_width(ui.available_width().min(420.)),
        );
        let query = self.query.trim().to_lowercase();
        if self.lists.is_empty() && self.paired_devices.is_empty() {
            ui.weak(if self.busy {
                "Loading playlists…"
            } else if self.authority.is_none() {
                "Choose a server above to see its playlists."
            } else {
                "No shared playlists yet. Save a playlist on your server to see it here."
            });
        }
        let groups = playlist_groups(&self.paired_devices, &self.lists, &query);
        if groups.is_empty() && !self.lists.is_empty() {
            ui.weak("No playlists match your search.");
        }
        for (device, lists) in groups {
            crate::organized_library::cards::panel(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.strong(device);
                if lists.is_empty() {
                    ui.weak("No playlists to show");
                }
                for list in lists {
                    let locked = list["locked"] == true;
                    let name = playlist_title(&list);
                    let id = list["document_id"].as_str().unwrap_or("");
                    crate::organized_library::cards::panel(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(egui::RichText::new(name).size(19.).strong());
                        if locked {
                            ui.weak("Unlisted playlist");
                            if ui
                                .add_enabled(!self.busy, egui::Button::new("Request access"))
                                .clicked()
                            {
                                self.share(
                                    "/api/requests",
                                    serde_json::json!({"document_id":id}),
                                    |_| Ok(Sharing::Status("Playlist request sent")),
                                );
                            }
                            return;
                        }
                        ui.weak("SERVER · stream to Player or DJ, or keep an offline copy");
                        ui.horizontal_wrapped(|ui| {
                            let owns = self.sharing_available
                                && self.sharing_device.is_some()
                                && list["owner_device"].as_str() == self.sharing_device.as_deref();
                            if owns {
                                let current = list["visibility"].as_str().unwrap_or("public");
                                ui.add_enabled_ui(!self.busy, |ui| {
                                    ui.menu_button("Visibility…", |ui| {
                                        for (choice, label) in [
                                            ("private", "Private"),
                                            ("unlisted", "Unlisted"),
                                            ("public", "Public"),
                                        ] {
                                            if ui
                                                .selectable_label(current == choice, label)
                                                .clicked()
                                                && current != choice
                                            {
                                                self.set_visibility(&list, choice);
                                                ui.close();
                                            }
                                        }
                                    });
                                });
                            }
                            if owns
                                && list["visibility"] == "private"
                                && ui
                                    .add_enabled(!self.busy, egui::Button::new("Copy private link"))
                                    .clicked()
                            {
                                self.share(
                                    "/api/playlist-links",
                                    serde_json::json!({"document_id":id}),
                                    |reply| {
                                        let code = reply["code"]
                                            .as_str()
                                            .ok_or("The server did not return a playlist link")?;
                                        Ok(Sharing::Link(format!("ampverse://playlist/{code}")))
                                    },
                                );
                            }
                            if ui
                                .add_enabled(
                                    !self.busy,
                                    egui::Button::new("Open playlist")
                                        .min_size(egui::vec2(120., 36.)),
                                )
                                .clicked()
                            {
                                self.offline_request = None;
                                self.request_preview(id.into(), name.into());
                            }
                            if ui
                                .add_enabled(
                                    !self.busy,
                                    egui::Button::new("Download offline…")
                                        .min_size(egui::vec2(140., 36.)),
                                )
                                .clicked()
                            {
                                self.choose_offline_songs(id, name);
                            }
                        });
                    });
                }
            });
            ui.add_space(8.);
        }
        let mut action = None;
        if let Some(preview) = &self.preview {
            ui.separator();
            ui.strong(&preview.name);
            ui.label(format!(
                "{} songs · play on this computer",
                preview.paths.len()
            ));
            egui::ScrollArea::vertical()
                .id_salt("server-library-preview")
                .max_height(160.)
                .show(ui, |ui| {
                    for path in &preview.paths {
                        if let Some((_, item)) = self.entries.get(path) {
                            ui.label(&item.title);
                        }
                    }
                });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Send to Player").clicked() {
                    action = Some(Destination::Player);
                }
                if ui.button("Send to DJ").clicked() {
                    action = Some(Destination::Dj);
                }
            });
            ui.weak("Choose Player for normal listening or DJ for mixing. Press Play when you are ready.");
        }
        if !self.failures.is_empty() && ui.button("Retry unavailable Library songs").clicked() {
            self.failures.clear();
        }
        if self.busy || !self.pending.is_empty() {
            ui.spinner();
        }
        if !self.status.is_empty() {
            ui.weak(&self.status);
        }
        self.show_offline_songs(ui);
        action
    }
    pub fn poll(&mut self) -> Option<Preview> {
        if let Some(authority) = self.authority.as_ref()
            && crate::saved_servers::all()
                .is_ok_and(|servers| !servers.iter().any(|server| server.id == authority.server))
        {
            self.stream_cancel.cancel();
            self.online.store(false, Ordering::Release);
            self.connection_epoch = self.connection_epoch.wrapping_add(1);
            self.authority = None;
            self.lists.clear();
            self.busy = false;
            self.status =
                "Saved server removed. Playing music and offline copies were kept.".into();
        }
        let network = crate::saved_servers::network_version();
        if self.network_version != network && !self.busy {
            self.network_version = network;
            if let Some(authority) = self.authority.clone()
                && let Ok(records) = crate::saved_servers::all()
                && let Some(server) = records.into_iter().find(|server| {
                    server.id == authority.server
                        && server.library_id == authority.library
                        && server.online
                })
            {
                self.password = authority.password.clone();
                self.password_for = Some((authority.server.clone(), authority.library.clone()));
                self.connect(Host {
                    name: server.label().into(),
                    password_required: server.password_required,
                    authority: Authority {
                        base: server.base,
                        ..authority
                    },
                });
            }
        }

        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Offline(result) => {
                    self.busy = false;
                    self.status = match result {
                        Ok(path) => format!(
                            "Offline Library playlist saved to {}. Original files unchanged.",
                            path.display()
                        ),
                        Err(error) => error,
                    };
                }
                Event::Hosts(result) => {
                    self.busy = false;
                    match result {
                        Ok(hosts) => {
                            self.hosts = saved_hosts().unwrap_or_else(|error| {
                                self.status = error;
                                Vec::new()
                            });
                            for found in hosts {
                                if let Some(old) = self
                                    .hosts
                                    .iter_mut()
                                    .find(|old| old.authority.server == found.authority.server)
                                {
                                    *old = found
                                } else {
                                    self.hosts.push(found)
                                }
                            }
                            if self.authority.is_none() {
                                let libraries = self
                                    .hosts
                                    .iter()
                                    .map(|host| host.authority.library.clone())
                                    .collect::<BTreeSet<_>>();
                                if libraries.len() == 1
                                    && let Some(host) = self
                                        .hosts
                                        .iter()
                                        .find(|host| !host.password_required)
                                        .cloned()
                                {
                                    self.connect(host);
                                }
                            }
                            self.status = if self.busy {
                                "Connecting to Library…".into()
                            } else if self.hosts.is_empty() {
                                "No Library servers replied. Check network or address settings."
                                    .into()
                            } else {
                                "Choose a Library server.".into()
                            };
                        }
                        Err(e) => {
                            self.status = e;
                        }
                    }
                }
                Event::Invalidated(epoch) => {
                    if epoch == self.connection_epoch {
                        self.refresh_needed.extend(self.entries.keys().cloned());
                    }
                }
                Event::Connected(epoch, result) => {
                    if epoch != self.connection_epoch {
                        continue;
                    }
                    self.busy = false;
                    match result {
                        Ok((a, view)) => {
                            self.failures.clear();
                            self.definitions_changed = true;
                            if let Err(error) = crate::saved_servers::select(
                                amp_core::server_registry::Role::Library,
                                &a.server,
                            ) {
                                self.status = error;
                                continue;
                            }
                            self.authority = Some(a);
                            self.lists = view.documents;
                            if self.preview_playlist.as_deref().is_some_and(|id| {
                                !self
                                    .lists
                                    .iter()
                                    .any(|list| list["document_id"] == id && list["locked"] != true)
                            }) {
                                self.preview = None;
                                self.preview_playlist = None;
                                self.offline_request = None;
                                self.offline_skipped.clear();
                                self.epoch = self.epoch.wrapping_add(1);
                            }
                            self.paired_devices = view.paired_devices;
                            self.sharing_available = view.sharing;
                            self.settings_open = false;
                            self.status = "Library connected · saved playlists available".into();
                        }
                        Err(e) => {
                            self.status = e;
                        }
                    }
                }
                Event::Sharing(epoch, result) => {
                    if epoch != self.connection_epoch {
                        continue;
                    }
                    self.busy = false;
                    match result {
                        Ok(Sharing::Requests(requests)) => self.sharing_requests = Some(requests),
                        Ok(Sharing::Status(status)) => self.status = status.into(),
                        Ok(Sharing::Link(link)) => {
                            self.link_to_copy = Some(link);
                            self.status = "Playlist link copied".into();
                        }
                        Err(error) => self.status = error,
                    }
                }
                Event::Preview(epoch, id, name, result) => {
                    if epoch != self.epoch {
                        continue;
                    }
                    self.busy = false;
                    if !self
                        .lists
                        .iter()
                        .any(|list| list["document_id"] == id && list["locked"] != true)
                    {
                        self.status = "This playlist is no longer available".into();
                        continue;
                    }
                    match result {
                        Ok(items) => {
                            let Some(a) = self.authority.clone() else {
                                continue;
                            };
                            let items = items
                                .into_iter()
                                .map(|item| {
                                    let key = format!(
                                        "{:x}",
                                        Sha256::digest(
                                            serde_json::to_vec(&(
                                                &a.server, &a.library, &item.path
                                            ))
                                            .unwrap()
                                        )
                                    );
                                    (PathBuf::from("__amp_remote").join(key), item)
                                })
                                .collect::<Vec<_>>();
                            let added = items
                                .iter()
                                .map(|(path, _)| path)
                                .filter(|path| !self.entries.contains_key(*path))
                                .collect::<BTreeSet<_>>()
                                .len();
                            if self.entries.len() + added > 20000 {
                                self.status="Library working selection limit reached; existing playback kept".into();
                                continue;
                            }
                            let mut paths = Vec::new();
                            for (path, item) in items {
                                self.failures.remove(&path);
                                self.refresh_needed.insert(path.clone());
                                self.entries.insert(path.clone(), (a.clone(), item));
                                paths.push(path);
                            }
                            self.prefetch_preview =
                                self.offline_request.as_deref() != Some(id.as_str());
                            self.preview = Some(Preview { name, paths });
                            self.preview_playlist = Some(id);
                            self.new_preview = true;
                        }
                        Err(e) => {
                            self.status = e;
                        }
                    }
                }
                Event::Ready(path, result) => {
                    let result = *result;
                    self.pending.remove(&path);
                    match result {
                        Ok((prepared, candidate, restored)) => {
                            for (authority, _) in self.entries.values_mut() {
                                if authority.server == restored.server
                                    && authority.library == restored.library
                                {
                                    authority.base = restored.base.clone();
                                }
                            }
                            if let Some(authority) = &mut self.authority
                                && authority.server == restored.server
                                && authority.library == restored.library
                            {
                                authority.base = restored.base;
                            }
                            self.cache_directory = Some(prepared.root.clone());
                            self.updates.push((path.clone(), prepared.track.clone()));
                            self.ready.retain(|_, value| {
                                value
                                    .prepared
                                    .root
                                    .join(&value.prepared.track.path)
                                    .is_file()
                            });
                            let connected = self.connected_path(&path);
                            self.ready.insert(
                                path,
                                ReadyAsset {
                                    prepared,
                                    candidate: Some(candidate),
                                },
                            );
                            if connected {
                                self.status = "Library song ready for local playback".into();
                            }
                        }
                        Err(e) => {
                            self.failures.insert(path, e.clone());
                            self.status = e;
                        }
                    }
                }
            }
        }
        if self.new_preview {
            self.new_preview = false;
            return self.preview.as_ref().map(|p| Preview {
                name: p.name.clone(),
                paths: p.paths.clone(),
            });
        }
        None
    }
    /// What the server said about a previewed song.
    pub fn item(&self, path: &Path) -> Option<&Item> {
        self.entries.get(path).map(|(_, item)| item)
    }
    pub fn placeholder(&self, path: &Path) -> Option<amp_core::Track> {
        let (_, item) = self.entries.get(path)?;
        if let Some(prepared) = self.prepared(path) {
            let mut track = prepared.track;
            track.path = path.into();
            return Some(track);
        }
        let mut preparation = amp_core::Preparation::default();
        let (authority, _) = self.entries.get(path)?;
        preparation.extensions.insert("library_source".into(),serde_json::json!({"server_id":authority.server,"library_id":authority.library,"path":item.path,"ephemeral":true}));
        Some(amp_core::Track {
            path: path.into(),
            title: item.title.clone(),
            preparation,
        })
    }
    #[cfg(test)]
    pub(super) fn fixture_preview(&mut self, items: Vec<Item>) -> Preview {
        crate::saved_servers::remember(
            crate::saved_servers::library(
                "http://192.168.1.2:8787",
                &serde_json::json!({"server_id":"fixture-server","library_id":"fixture-library"}),
            )
            .unwrap(),
        )
        .unwrap();
        self.authority = Some(Authority {
            base: "http://192.168.1.2:8787".into(),
            server: "fixture-server".into(),
            library: "fixture-library".into(),
            password: String::new(),
        });
        self.lists = vec![serde_json::json!({
            "document_id": "normal_fixture",
            "document": {"name": "Fixture playlist"}
        })];
        self.tx
            .send(Event::Preview(
                self.epoch,
                "normal_fixture".into(),
                "Fixture playlist".into(),
                Ok(items),
            ))
            .unwrap();
        self.poll().unwrap()
    }
    #[cfg(test)]
    pub(super) fn fixture_disconnected(&mut self) {
        self.online.store(false, Ordering::Release);
    }
    #[cfg(test)]
    pub(super) fn fixture_prepared(&mut self, path: PathBuf, prepared: Prepared) {
        self.online.store(true, Ordering::Release);
        self.cache_directory = Some(prepared.root.clone());
        let candidate = self
            .residency
            .candidate(&prepared.root, &prepared.track.path)
            .unwrap();
        self.ready.insert(
            path,
            ReadyAsset {
                prepared,
                candidate: Some(candidate),
            },
        );
    }
    pub fn owns(&self, path: &Path) -> bool {
        self.entries.contains_key(path)
    }
    pub fn prepared(&self, path: &Path) -> Option<Prepared> {
        if !self.connected_path(path) || self.failures.contains_key(path) {
            return None;
        }
        let prepared = &self.ready.get(path)?.prepared;
        prepared
            .root
            .join(&prepared.track.path)
            .is_file()
            .then(|| prepared.clone())
    }
    pub fn admit(&self, path: &Path, deck: usize) -> Result<Admission, String> {
        let prepared = self.prepared(path).ok_or("Library asset needs buffering")?;
        self.residency
            .admit(&prepared.root, &prepared.track.path, deck)
    }
    pub fn local_replacement(&self, deck: usize) {
        self.residency.local_replacement(deck);
    }
    pub fn confirmed(&self, deck: usize) {
        self.residency.confirmed(deck);
    }
    pub fn cleared(&self, deck: usize) {
        self.residency.clear(deck);
    }
    pub fn retain_candidates(&mut self, desired: &BTreeSet<PathBuf>) {
        for (path, ready) in &mut self.ready {
            if !desired.contains(path) {
                ready.candidate = None;
            }
        }
    }
    pub fn updates(&mut self) -> Vec<(PathBuf, amp_core::Track)> {
        std::mem::take(&mut self.updates)
    }
    pub fn mark_loaded(&mut self) {
        self.prefetch_preview = false;
    }
    pub fn preview_prefetch(&self) -> Vec<PathBuf> {
        if self.prefetch_preview {
            self.preview
                .as_ref()
                .map(|preview| preview.paths.iter().take(2).cloned().collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        }
    }
    pub fn sync_candidate(&self) -> Option<crate::playlist_sync::Candidate> {
        if !self.online.load(Ordering::Acquire) {
            return None;
        }
        let authority = self.authority.as_ref()?;
        Some(crate::playlist_sync::Candidate {
            address: authority.base.clone(),
            password: authority.password.clone(),
            server_id: authority.server.clone(),
            library_id: authority.library.clone(),
            password_required: !authority.password.is_empty(),
        })
    }
    pub fn preview(&self) -> Option<&Preview> {
        self.preview.as_ref()
    }
    pub fn failure(&self, path: &Path) -> Option<&str> {
        self.failures.get(path).map(String::as_str)
    }
    pub fn pin(&mut self, paths: Vec<PathBuf>) {
        if let Ok(mut pins) = self.pins.lock() {
            *pins = paths;
        }
    }
    pub fn cache_root(&self) -> Option<&Path> {
        self.cache_directory.as_deref()
    }
    pub fn prepare(&mut self, path: &Path, pinned: Vec<PathBuf>) -> bool {
        if self.owns(path) && !self.connected_path(path) {
            self.failures.insert(
                path.to_owned(),
                "Library disconnected. Reconnect or choose an offline playlist.".into(),
            );
            return false;
        }
        let mut available = self.prepared(path).is_some();
        if available {
            if let Some(ready) = self.ready.get_mut(path)
                && ready.candidate.is_none()
            {
                ready.candidate = self
                    .residency
                    .candidate(&ready.prepared.root, &ready.prepared.track.path)
                    .ok();
                available = ready.candidate.is_some();
            }
            if available && !self.refresh_needed.contains(path) {
                return true;
            }
        }
        if self.failures.contains_key(path) {
            return false;
        }
        if let Ok(mut current) = self.pins.lock() {
            *current = pinned;
        }
        if self.pending.contains(path) || self.pending.len() >= 3 {
            return available;
        }
        self.refresh_needed.remove(path);
        let Some((a, item)) = self.entries.get(path).cloned() else {
            return true;
        };
        let path = path.to_owned();
        self.pending.insert(path.clone());
        let tx = self.tx.clone();
        let cache = Arc::clone(&self.cache);
        let current_pins = Arc::clone(&self.pins);
        let residency = self.residency.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let mut cache = cache.lock().map_err(err)?;
                if cache.is_none() {
                    *cache = Some(Cache::with_residency(1024 * 1024 * 1024, 8, residency)?);
                }
                let restored = reconnect(&a)?;
                let (prepared, candidate) = cache.as_mut().unwrap().prepare_reserved(
                    &Http::default(),
                    &restored,
                    &item,
                    || {
                        current_pins
                            .lock()
                            .map(|pins| pins.clone())
                            .unwrap_or_default()
                    },
                )?;
                Ok((prepared, candidate, restored))
            })();
            let _ = tx.send(Event::Ready(path, Box::new(result)));
        });
        available
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.stream_cancel.cancel();
        self.online.store(false, Ordering::Release);
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn paired_device_groups_include_empty_devices_and_distinct_owners_with_the_same_name() {
        let devices = vec![
            serde_json::json!({"id":"one","name":"Living room"}),
            serde_json::json!({"id":"two","name":"Living room"}),
            serde_json::json!({"id":"three","name":"Tablet"}),
        ];
        let playlists = vec![
            serde_json::json!({"locked":true,"name":"Shared mix","owner_device":"one","owner_name":"old name"}),
            serde_json::json!({"document":{"name":"Weekend"},"owner_device":"two"}),
        ];
        let groups = super::playlist_groups(&devices, &playlists, "");
        assert_eq!(groups.len(), 3);
        assert_eq!(
            groups
                .iter()
                .filter(|(name, rows)| name == "Living room" && rows.len() == 1)
                .count(),
            2
        );
        assert!(
            groups
                .iter()
                .any(|(name, rows)| name == "Tablet" && rows.is_empty())
        );
        assert_eq!(
            super::playlist_groups(&devices, &playlists, "shared"),
            vec![("Living room".into(), vec![playlists[0].clone()])]
        );
    }
    use super::*;
    #[test]
    fn server_cards_search_and_empty_states_fit_without_starting_playback() {
        fn collect(shape: &egui::Shape, text: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(s) => text.push(s.galley.text().into()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, text)),
                _ => {}
            }
        }
        for width in [380., 760., 1200.] {
            let ctx = egui::Context::default();
            let mut remote = Remote::default();
            remote.lists = vec![
                serde_json::json!({"document_id":"edm","document":{"name":"EDM evening mix"}}),
                serde_json::json!({"document_id":"chill","document":{"name":"Quiet Sunday"}}),
            ];
            for query in ["", "eDm", "not present"] {
                remote.query = query.into();
                let mut right = 0.;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 1500.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        assert!(remote.show(ui).is_none());
                        right = ui.min_rect().right();
                    },
                );
                output.textures_delta.clear();
                assert!(right <= width + 1., "overflow {right} at {width}");
                assert!(
                    !remote.busy,
                    "Rendering must not start downloads or connections"
                );
                assert!(remote.preview.is_none());
                let mut text = Vec::new();
                for shape in output.shapes {
                    collect(&shape.shape, &mut text);
                }
                let has = |label: &str| text.iter().any(|s| s == label);
                assert!(has("Server playlists"));
                assert_eq!(has("EDM evening mix"), query != "not present");
                assert_eq!(has("Quiet Sunday"), query.is_empty());
                assert_eq!(
                    has("No playlists match your search."),
                    query == "not present"
                );
            }
        }
    }
    #[test]
    fn removed_server_never_reconnects_using_the_old_screen_address() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let authority = Authority {
            base: format!("http://{}", listener.local_addr().unwrap()),
            server: "removed-library-regression".into(),
            library: "removed-collection".into(),
            password: "old-secret".into(),
        };
        let error = reconnect(&authority)
            .err()
            .expect("Removed server must not reconnect");
        assert!(error.contains("removed"));
        assert!(
            listener.accept().is_err(),
            "Do not probe an old per-screen address or send its password"
        );
    }

    #[test]
    fn a_playlist_locked_during_preview_does_not_admit_stale_tracks() {
        let mut remote = Remote::default();
        remote.lists.push(serde_json::json!({
            "document_id": "normal_fixture",
            "locked": true,
        }));
        remote.busy = true;
        remote
            .tx
            .send(Event::Preview(
                remote.epoch,
                "normal_fixture".into(),
                "Fixture playlist".into(),
                Ok(Vec::new()),
            ))
            .unwrap();
        assert!(remote.poll().is_none());
        assert!(!remote.busy);
        assert_eq!(remote.status, "This playlist is no longer available");
    }
}
