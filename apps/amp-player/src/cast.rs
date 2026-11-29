//! Native Cast dashboard. The independent server owns broadcasting, not this viewport.
use eframe::egui;
use serde::Deserialize;
#[path = "cast_identity.rs"]
mod identity;
use std::{sync::mpsc, time::Duration};

#[derive(Default, Deserialize)]
struct Status {
    #[serde(default)]
    server_id: String,
    #[serde(default)]
    library_id: Option<String>,
    #[serde(default)]
    station_id: String,
    running: bool,
    now_playing: Option<String>,
    error: Option<String>,
    tracks: usize,
    listeners: usize,
    password_required: bool,
    #[serde(default)]
    capabilities: serde_json::Value,
    #[serde(default)]
    casting: Option<identity::Casting>,
}
#[derive(Deserialize)]
struct Track {
    title: String,
}
#[derive(Default, Deserialize)]
struct Queue {
    tracks: Vec<Track>,
}
struct Snapshot {
    status: Status,
    queue: Queue,
    manifest: Option<serde_json::Value>,
}
struct Client {
    agent: ureq::Agent,
    base: String,
    password: String,
    identity: std::sync::Mutex<Option<(String, String)>>,
}
impl Client {
    fn new(address: &str, password: String) -> Result<Self, String> {
        let address = address.trim();
        // Only an authority is accepted: no URL paths, credentials or query parameters.
        if address.is_empty()
            || address
                .chars()
                .any(|c| c.is_whitespace() || "/\\@?#".contains(c))
            || !address.contains(':')
        {
            return Err("Enter a server host and port, for example 127.0.0.1:8787".into());
        }
        Ok(Self {
            agent: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(3)))
                .max_redirects(0)
                .proxy(None)
                .build()
                .into(),
            base: format!("http://{address}"),
            password,
            identity: std::sync::Mutex::new(None),
        })
    }
    fn read(&self) -> Result<Snapshot, String> {
        let status = self
            .agent
            .get(format!("{}/api/status", self.base))
            .call()
            .map_err(failure)?
            .body_mut()
            .read_json::<Status>()
            .map_err(failure)?;
        {
            let mut identity = self
                .identity
                .lock()
                .map_err(|_| "Station identity lock failed")?;
            if let Some((server, station)) = identity.as_ref() {
                if *server != status.server_id || *station != status.station_id {
                    return Err("Station changed. Reconnect before controlling it.".into());
                }
            } else {
                *identity = Some((status.server_id.clone(), status.station_id.clone()));
            }
        }
        let queue = self
            .agent
            .get(format!("{}/api/playlist", self.base))
            .call()
            .map_err(failure)?
            .body_mut()
            .read_json::<Queue>()
            .map_err(failure)?;
        let manifest = if status.capabilities["smart_sharing"].as_bool() == Some(true) {
            Some(
                self.agent
                    .get(format!("{}/api/smart/manifest", self.base))
                    .header("x-amp-password", &self.password)
                    .call()
                    .map_err(failure)?
                    .body_mut()
                    .read_json()
                    .map_err(failure)?,
            )
        } else {
            None
        };
        Ok(Snapshot {
            status,
            queue,
            manifest,
        })
    }
    fn control(&self, action: &str) -> Result<(), String> {
        let mut request = self
            .agent
            .post(format!("{}/api/{action}", self.base))
            .header("x-amp-password", &self.password);
        if let Some((server, station)) = self
            .identity
            .lock()
            .map_err(|_| "Station identity lock failed")?
            .as_ref()
        {
            request = request
                .header("x-amp-server", server)
                .header("x-amp-station", station);
        }
        request.send_empty().map_err(|error| match error {
            ureq::Error::StatusCode(401) => {
                "Access denied. Enter the server's admin password and reconnect.".into()
            }
            ureq::Error::StatusCode(409) => "The server music folder is empty.".into(),
            other => failure(other),
        })?;
        Ok(())
    }
}
fn failure(error: impl std::fmt::Display) -> String {
    format!("Cast request failed: {error}")
}
#[derive(Deserialize)]
struct Radio {
    name: String,
    country: String,
    url_resolved: String,
}
fn search_radio(query: &str) -> Result<Vec<Radio>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .build()
        .into();
    let mut last = String::new();
    for server in ["de1.api.radio-browser.info", "nl1.api.radio-browser.info"] {
        match agent
            .get(format!("https://{server}/json/stations/search"))
            .query("name", query)
            .query("limit", "40")
            .query("hidebroken", "true")
            .header("User-Agent", "AMPVerse/0.1")
            .call()
        {
            Ok(mut response) => {
                let mut stations: Vec<Radio> = response.body_mut().read_json().map_err(failure)?;
                stations.retain(|r| {
                    r.url_resolved.starts_with("https://") || r.url_resolved.starts_with("http://")
                });
                return Ok(stations);
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("Radio search unavailable: {last}"))
}
enum Command {
    Connect(String, String, u64),
    Start,
    Stop,
    Refresh,
    Play(String),
    Share,
    ReceiverState(ReceiverReport),
}
struct Update {
    generation: u64,
    snapshot: Result<Snapshot, String>,
    control_error: Option<String>,
}
pub struct Dashboard {
    dlna: crate::dlna::Output,
    pub normalize: bool,
    pending_live: Option<std::time::Instant>,
    live_binding: Option<(String, String)>,
    pending_binding: Option<(String, String)>,
    connection_generation: u64,
    connected_password: String,
    attempted_host: bool,
    pub(super) google: crate::google_cast::Output,
    listen_after_play: bool,
    pub live_action: Option<bool>,
    pub live_active: bool,
    pub live_player_only: bool,
    pub live_status: String,
    address: String,
    password: String,
    connected_address: String,
    tx: Option<mpsc::Sender<Command>>,
    rx: Option<mpsc::Receiver<Update>>,
    snapshot: Option<Snapshot>,
    last_snapshot_at: Option<std::time::Instant>,
    station_routes: Vec<RouteProbe>,
    station_routes_rx: Option<mpsc::Receiver<RouteProbe>>,
    last_route_poll: Option<std::time::Instant>,
    receiver_sender_id: String,
    last_receiver_report: Option<std::time::Instant>,
    reported_receiver: Option<String>,
    busy: bool,
    message: String,
    last_poll_error: Option<String>,
    section: usize,
    search: String,
    discovery: Option<mpsc::Receiver<Result<Vec<amp_core::discovery::Found>, String>>>,
    servers: Vec<amp_core::discovery::Found>,
    host: Option<std::process::Child>,
    host_broadcast: bool,
    hosting: String,
    download: Option<mpsc::Receiver<Result<std::path::PathBuf, String>>>,
    radio_job: Option<mpsc::Receiver<Result<Vec<Radio>, String>>>,
    radio_results: Vec<Radio>,
    radio: Option<crate::station_receiver::Receiver>,
    pub local_playback_active: bool,
    pub output_gate: std::sync::Arc<crate::output_admission::Gate>,
}
impl Default for Dashboard {
    fn default() -> Self {
        let mut dashboard = Self {
            dlna: Default::default(),
            normalize: !cfg!(test)
                && crate::theme::settings_path()
                    .and_then(|p| {
                        amp_core::catalog_db::local_record(
                            &p.with_file_name("media.ampdb"),
                            "normalize-cast",
                        )
                        .ok()
                        .flatten()
                    })
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            pending_live: None,
            live_binding: None,
            pending_binding: None,
            connection_generation: 0,
            connected_password: String::new(),
            attempted_host: false,
            google: Default::default(),
            listen_after_play: false,
            live_action: None,
            live_active: false,
            live_player_only: false,
            live_status: String::new(),
            address: std::env::var("AMP_CAST_ADDRESS").unwrap_or_else(|_| "127.0.0.1:8787".into()),
            password: String::new(),
            connected_address: String::new(),
            tx: None,
            rx: None,
            snapshot: None,
            last_snapshot_at: None,
            station_routes: Vec::new(),
            station_routes_rx: None,
            last_route_poll: None,
            receiver_sender_id: format!(
                "desktop-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            ),
            last_receiver_report: None,
            reported_receiver: None,
            busy: false,
            last_poll_error: None,
            message:
                "Search LAN or broadcast stations, or host a Smart Station to share your playlists."
                    .into(),
            section: 0,
            search: String::new(),
            discovery: None,
            servers: Vec::new(),
            host: None,
            host_broadcast: false,
            hosting: String::new(),
            download: None,
            radio_job: None,
            radio_results: Vec::new(),
            radio: None,
            local_playback_active: false,
            output_gate: crate::output_admission::current(),
        };
        if std::env::var("AMP_CAST_AUTOCONNECT").as_deref() == Ok("1") {
            dashboard.connected_address = dashboard.address.trim().into();
            dashboard.send(Command::Connect(
                dashboard.address.clone(),
                String::new(),
                0,
            ));
        }
        dashboard
    }
}
impl Dashboard {
    fn normalize_control(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.add_enabled_ui(!self.live_active, |ui| {
            changed = ui
                .checkbox(
                    &mut self.normalize,
                    "Normalize broadcast volume (adds buffering)",
                )
                .changed();
        });
        if changed
            && let Some(path) = crate::theme::settings_path()
            && let Err(e) = amp_core::catalog_db::save_local_record(
                &path.with_file_name("media.ampdb"),
                "normalize-cast",
                &serde_json::json!(self.normalize),
            )
        {
            self.live_status = format!("Could not remember volume setting: {e}");
        }
    }
    pub fn request_live(&mut self, player_only: bool) {
        if self.radio.is_some() {
            self.live_status = "Stop receiving the station before sending live audio.".into();
            return;
        }
        if self.live_active || self.sending() {
            return;
        }
        self.live_player_only = player_only;
        self.pending_live = Some(std::time::Instant::now());
        self.pending_binding = Some(("127.0.0.1:8787".into(), self.password.clone()));
        self.attempted_host = false;
        self.live_status = "Connecting to local broadcast service…".into();
        self.address = "127.0.0.1:8787".into();
        self.connected_address = self.address.clone();
        self.snapshot = None;
        self.send(Command::Connect(
            self.address.clone(),
            self.password.clone(),
            0,
        ));
    }
    pub fn prepare_live(&mut self, root: &std::path::Path) {
        let Some(started) = self.pending_live else {
            return;
        };
        if started.elapsed() > Duration::from_secs(30) {
            self.pending_live = None;
            self.pending_binding = None;
            self.live_status = format!(
                "Could not start local broadcast: {}. Check the Cast server and retry.",
                self.message
            );
        } else if self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.status.capabilities["live_dj"] == true)
        {
            self.pending_live = None;
            self.live_action = Some(true);
        } else if !self.busy && !self.attempted_host && self.snapshot.is_none() {
            self.attempted_host = true;
            self.host(root, false);
            self.live_status = self.message.clone();
        } else if !self.busy && self.snapshot.is_some() {
            self.pending_live = None;
            self.pending_binding = None;
            self.live_status =
                "This Cast server does not support live audio. Update AMP Cast and retry.".into();
        }
    }
    pub fn quick_cast(&mut self, ui: &mut egui::Ui) {
        ui.label("Cast current audio. Headphone cue stays private.");
        self.normalize_control(ui);
        ui.label(&self.live_status);
        if self.pending_live.is_some() && ui.button("Cancel connection").clicked() {
            self.pending_live = None;
            self.pending_binding = None;
            self.live_status = "Broadcast connection cancelled".into();
        }
        if !self.live_active
            && self.pending_live.is_none()
            && ui.button("Retry broadcast connection").clicked()
        {
            self.request_live(self.live_player_only);
        }
        let cast_address = self.endpoint().0;
        self.google.show(
            ui,
            &cast_address,
            self.live_active && self.snapshot.as_ref().is_some_and(|s| s.status.running),
        );
        self.dlna.show(
            ui,
            &cast_address,
            self.live_active && self.snapshot.as_ref().is_some_and(|s| s.status.running),
        );
        if self.live_active && ui.button("Stop sending live audio").clicked() {
            self.live_action = Some(false);
            let _ = self.google.remote(crate::google_cast::Operation::Stop);
        }
    }
    pub fn sync_candidate(&self) -> Option<crate::playlist_sync::Candidate> {
        let status = &self.snapshot.as_ref()?.status;
        if self.connected_address.is_empty() || status.server_id.is_empty() {
            return None;
        }
        Some(crate::playlist_sync::Candidate {
            address: self.connected_address.clone(),
            password: self.password.clone(),
            server_id: status.server_id.clone(),
            library_id: status.library_id.clone()?,
            password_required: status.password_required,
        })
    }
    pub fn endpoint(&self) -> (String, String) {
        self.live_binding
            .as_ref()
            .or(self.pending_binding.as_ref())
            .cloned()
            .unwrap_or_else(|| {
                (
                    if self.connected_address.is_empty() {
                        self.address.clone()
                    } else {
                        self.connected_address.clone()
                    },
                    self.connected_password.clone(),
                )
            })
    }
    fn sending(&self) -> bool {
        self.live_binding.is_some() || self.pending_binding.is_some()
    }
    fn arm_live_start(&mut self) {
        if self.radio.is_some() {
            self.live_status = "Stop receiving the station before sending live audio.".into();
            return;
        }
        if !self.sending() {
            self.pending_binding = Some(self.endpoint());
        }
        self.live_action = Some(true);
    }
    pub fn live_started(&mut self) {
        if let Some(binding) = self.pending_binding.take() {
            self.live_binding = Some(binding);
        }
    }
    pub fn live_ended(&mut self) {
        self.live_binding = None;
        self.pending_binding = None;
        self.pending_live = None;
        self.live_active = false;
    }
    pub fn finish_live_if_stopped(&mut self, running: bool, final_status: String) -> bool {
        if running {
            return false;
        }
        self.live_ended();
        self.live_action = None;
        self.live_status = final_status;
        true
    }
    fn ensure_worker(&mut self) {
        if self.tx.is_some() {
            return;
        }
        let (tx, commands) = mpsc::channel();
        let (updates, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut client: Option<Client> = None;
            let mut generation = 0;
            loop {
                let command = match commands.recv_timeout(Duration::from_secs(2)) {
                    Ok(command) => command,
                    Err(mpsc::RecvTimeoutError::Timeout) if client.is_some() => Command::Refresh,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                };
                let mut control_error = None;
                if let Command::Connect(address, password, next_generation) = command {
                    generation = next_generation;
                    match Client::new(&address, password) {
                        Ok(value) => client = Some(value),
                        Err(error) => {
                            client = None;
                            if updates
                                .send(Update {
                                    generation,
                                    snapshot: Err(error),
                                    control_error: None,
                                })
                                .is_err()
                            {
                                break;
                            }
                            continue;
                        }
                    }
                } else if let Some(client) = &client {
                    let outcome = match command {
                        Command::Start => client.control("start"),
                        Command::Stop => client.control("stop"),
                        Command::Play(ref id) => {
                            let id = id
                                .bytes()
                                .map(|b| {
                                    if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                                        (b as char).to_string()
                                    } else {
                                        format!("%{b:02X}")
                                    }
                                })
                                .collect::<String>();
                            client.control(&format!("smart/playlists/{id}/play"))
                        }
                        Command::ReceiverState(ref report) => {
                            // Optional status publication never changes station playback,
                            // never shares credentials with another discovered endpoint,
                            // and does not make a receiver monitor error a player error.
                            let _ = client.report_receiver(report);
                            continue;
                        }
                        Command::Share => client.control("smart/enable"),
                        _ => Ok(()),
                    };
                    control_error = outcome.err();
                }
                if let Some(client) = &client
                    && updates
                        .send(Update {
                            generation,
                            snapshot: client.read(),
                            control_error,
                        })
                        .is_err()
                {
                    break;
                }
            }
        });
        self.tx = Some(tx);
        self.rx = Some(rx);
    }
    fn send(&mut self, mut command: Command) {
        if let Command::Connect(address, password, generation) = &mut command {
            if self.live_binding.is_some()
                || (self.pending_binding.is_some()
                    && self.endpoint() != (address.trim().into(), password.clone()))
            {
                let (bound_address, _) = self.endpoint();
                self.connected_address = bound_address;
                self.message = "Stop sending live audio before changing stations.".into();
                return;
            }
            self.connection_generation = self.connection_generation.wrapping_add(1);
            *generation = self.connection_generation;
            self.connected_address = address.trim().into();
            self.connected_password = password.clone();
            self.snapshot = None;
        } else if self.sending() && !matches!(command, Command::Refresh) {
            self.message = "Stop sending live audio before controlling another source.".into();
            return;
        }
        self.ensure_worker();
        match self.tx.as_ref().unwrap().send(command) {
            Ok(()) => {
                self.busy = true;
                self.message.clear();
            }
            Err(_) => {
                self.busy = false;
                self.message = "Cast connection worker stopped. Restart AMP Verse.".into();
            }
        }
    }
    pub fn poll(&mut self) {
        self.report_verified_receiver();
        self.google.poll();
        if let Some(receiver) = &mut self.radio {
            let status = receiver.status();
            if status.finished {
                self.message = status.message;
                self.radio = None;
            }
        }
        if let Some(rx) = &self.discovery
            && let Ok(result) = rx.try_recv()
        {
            match result {
                Ok(servers) => {
                    self.message = if servers.is_empty() {
                        "No servers found. Check the same Wi-Fi/LAN or enter an address.".into()
                    } else {
                        format!("Found {} servers. Choose one to connect.", servers.len())
                    };
                    self.servers = servers;
                    self.station_routes.clear();
                    self.last_route_poll = None;
                }
                Err(e) => self.message = e,
            }
            self.discovery = None;
        }

        while let Some(update) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            if update.generation != self.connection_generation {
                continue;
            }
            self.busy = false;
            match update.snapshot {
                Ok(snapshot) => {
                    if let Some(previous) = self.last_poll_error.take()
                        && self.message == previous
                    {
                        self.message.clear();
                    }
                    if let Some(error) = update
                        .control_error
                        .or_else(|| snapshot.status.error.clone())
                    {
                        self.listen_after_play = false;
                        self.message = error;
                    }
                    self.last_snapshot_at = Some(std::time::Instant::now());
                    self.snapshot = Some(snapshot);
                }
                Err(error) => {
                    self.listen_after_play = false;
                    self.snapshot = None;
                    if let Some(control_error) = update.control_error {
                        self.last_poll_error = None;
                        self.message = control_error;
                    } else {
                        self.last_poll_error = Some(error.clone());
                        self.message = error;
                    }
                }
            }
        }
    }
    fn host_password(&self) -> String {
        self.pending_binding
            .as_ref()
            .map_or_else(|| self.password.clone(), |(_, password)| password.clone())
    }
    fn host(&mut self, root: &std::path::Path, smart: bool) {
        if self.live_binding.is_some()
            || (self.pending_binding.is_some() && (smart || self.endpoint().0 != "127.0.0.1:8787"))
        {
            self.message = "Stop sending live audio before hosting another station.".into();
            return;
        }
        let host_password = self.host_password();
        let result = (|| -> Result<std::process::Child, String> {
            let binary = std::env::current_exe()
                .map_err(failure)?
                .parent()
                .unwrap()
                .join(if cfg!(windows) {
                    "amp-cast.exe"
                } else {
                    "amp-cast"
                });
            if !binary.is_file() {
                return Err(
                    "AMP Cast server is missing. Install the desktop server component.".into(),
                );
            }
            let config = crate::theme::settings_path()
                .ok_or("Settings folder unavailable")?
                .with_file_name("cast-host");
            std::fs::create_dir_all(&config).map_err(failure)?;
            let port = std::net::TcpListener::bind("0.0.0.0:8787").map_err(
                |_| "A station is already using port 8787. Find and connect to it instead.",
            )?;
            drop(port);
            let log = std::fs::File::create(config.join("server.log")).map_err(failure)?;
            let mut command = std::process::Command::new(&binary);
            command
                .env(
                    "PATH",
                    std::env::join_paths(
                        std::iter::once(binary.parent().unwrap().to_path_buf()).chain(
                            std::env::var_os("PATH")
                                .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
                                .unwrap_or_default(),
                        ),
                    )
                    .map_err(failure)?,
                )
                .arg(root)
                .env("AMP_CAST_BIND", "0.0.0.0:8787")
                .env("AMP_CAST_SMART_SHARING", if smart { "1" } else { "0" })
                .env("AMP_CAST_PASSWORD", &host_password)
                .env("AMP_CAST_CONFIG_DIR", &config)
                .env("AMP_ANALYSIS_ENABLED", "0")
                .stdout(log.try_clone().map_err(failure)?)
                .stderr(log);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x08000000);
            }
            command.spawn().map_err(failure)
        })();
        match result {
            Ok(child) => {
                self.host = Some(child);
                self.host_broadcast = !smart;
                self.hosting = if smart {
                    "Smart Station · playlists and offline downloads"
                } else {
                    "Live broadcast"
                }
                .into();
                self.address = "127.0.0.1:8787".into();
                self.connected_address = self.address.clone();
                self.send(Command::Connect(self.address.clone(), host_password, 0));
                self.message = "Starting your station. Reading the library…".into();
            }
            Err(e) => self.message = e,
        }
    }
    fn listen(&mut self, url: &str) {
        if self.sending() {
            self.message = "Stop sending live audio before receiving a station.".into();
            return;
        }
        if self.local_playback_active {
            self.message =
                "Pause local Player/DJ, previews and samples before listening to a station.".into();
            return;
        }
        if let Some(previous) = &self.radio {
            previous.stop();
            self.message =
                "Stopping the previous receiver. Choose Listen again when it finishes.".into();
            return;
        }
        match crate::station_receiver::Receiver::start(url, self.output_gate.clone()) {
            Ok(receiver) => self.radio = Some(receiver),
            Err(error) => self.message = error,
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, root: &std::path::Path, ready: bool) {
        let size = ui.available_size();
        ui.horizontal_top(|ui| {
            if size.x > 850. {
                crate::skin::panel(ui, false, |ui| {
                    ui.set_width(200.);
                    ui.set_min_height((size.y - 32.).max(180.));
                    ui.heading("AMP Cast");
                    ui.add_space(14.);
                    for (index, label, icon) in [
                        (0, "Find Stations", crate::icons::Icon::Search),
                        (1, "Broadcast", crate::icons::Icon::Cast),
                        (2, "Host Smart Station", crate::icons::Icon::Layers),
                    ] {
                        if crate::icons::button(
                            ui,
                            icon,
                            label,
                            self.section == index,
                            egui::vec2(ui.available_width(), 48.),
                        )
                        .clicked()
                        {
                            self.section = index;
                        }
                    }
                    ui.separator();
                    ui.weak("Speakers & TVs");
                    ui.label("Google Home / Chromecast");
                    ui.label("UPnP / DLNA");
                    ui.add_space(12.);
                    ui.weak("Choose a destination below. Browsing keeps your music playing.");
                });
            }
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.heading("AMP Cast");
                ui.weak("Broadcast your mix, listen to stations, and cast to speakers and TVs.");
                ui.add_space(12.);
                egui::ScrollArea::vertical()
                    .id_salt("cast-card-workspace")
                    .auto_shrink([false, false])
                    .max_height((size.y - 70.).max(120.))
                    .show(ui, |ui| self.show_content(ui, root, ready, size.x > 850.));
            });
        });
    }
    fn show_content(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        ready: bool,
        sidebar: bool,
    ) {
        self.poll();
        self.poll_station_routes();
        if self.listen_after_play
            && !self.busy
            && self.snapshot.as_ref().is_some_and(|s| s.status.running)
        {
            self.listen_after_play = false;
            self.listen(&format!("http://{}/listen.mp3", self.connected_address));
        }
        if let Some(child) = &mut self.host
            && let Ok(Some(code)) = child.try_wait()
        {
            self.host = None;
            self.hosting.clear();
            self.host_broadcast = false;
            self.message = format!(
                "Station could not stay running ({code}). Check cast-host/server.log or whether port 8787 is already in use."
            );
        }
        if self.host.is_some()
            && self.connected_address == "127.0.0.1:8787"
            && self.snapshot.is_some()
        {
            let expected = crate::theme::settings_path()
                .and_then(|p| std::fs::read(p.with_file_name("cast-host").join("server.json")).ok())
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                .and_then(|v| v["server_id"].as_str().map(str::to_owned));
            if expected.as_deref() != self.snapshot.as_ref().map(|s| s.status.server_id.as_str()) {
                self.snapshot = None;
                self.message = "Waiting for your selected station to start…".into();
            }
        }
        if self.host_broadcast
            && self.connected_address == "127.0.0.1:8787"
            && self.snapshot.is_some()
        {
            self.host_broadcast = false;
            self.send(Command::Start);
        }
        if let Some(rx) = &self.download
            && let Ok(result) = rx.try_recv()
        {
            self.message = result.map_or_else(
                |e| e,
                |p| format!("Saved offline with cues: {}", p.display()),
            );
            self.download = None;
        }
        if let Some(rx) = &self.radio_job
            && let Ok(result) = rx.try_recv()
        {
            match result {
                Ok(stations) => {
                    self.radio_results = stations;
                    self.message = format!("{} broadcast stations found", self.radio_results.len());
                }
                Err(e) => self.message = e,
            }
            self.radio_job = None;
        }
        if !sidebar {
            ui.horizontal_wrapped(|ui| {
                for (index, title) in ["Find Stations", "Broadcast", "Host Smart Station"]
                    .into_iter()
                    .enumerate()
                {
                    ui.selectable_value(&mut self.section, index, title);
                }
            });
        }
        ui.separator();
        crate::skin::panel(ui, false, |ui| {
            ui.set_min_width(ui.available_width());
            if self.section == 0 {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            self.discovery.is_none(),
                            egui::Button::new("Search LAN stations"),
                        )
                        .clicked()
                    {
                        let (tx, rx) = mpsc::channel();
                        self.discovery = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(amp_core::discovery::discover());
                        });
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Find a broadcast station by name")
                            .desired_width(280.),
                    );
                    if ui
                        .add_enabled(
                            self.radio_job.is_none() && !self.search.trim().is_empty(),
                            egui::Button::new("Search radio"),
                        )
                        .clicked()
                    {
                        let query = self.search.clone();
                        let (tx, rx) = mpsc::channel();
                        self.radio_job = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(search_radio(&query));
                        });
                    }
                });
                let mut chosen = None;
                for server in &self.servers {
                    crate::skin::panel(ui, false, |ui| {
                        if ui
                            .button(format!("{} · Connect", server.info.name))
                            .clicked()
                        {
                            chosen = Some(server.address.clone());
                        }
                        if let Some(route) = self.station_routes.iter().find(|route| {
                            route.address == server.address
                                && route.server_id == server.info.server_id
                                && route.station_id == server.info.station_id
                                && route.checked_at.elapsed() <= Duration::from_secs(12)
                        }) && let Some(casting) = &route.casting
                        {
                            render_cast_route(
                                ui,
                                casting,
                                &route.server_id,
                                &route.station_id,
                                route.running,
                                &route.address,
                                true,
                            );
                        }
                        if let Some((source, receiver)) = self.dlna.active_route()
                            && source == server.address
                        {
                            ui.colored_label(
                                egui::Color32::LIGHT_GREEN,
                                format!("● DLNA → {receiver}"),
                            );
                        }
                    });
                }
                if let Some(address) = chosen {
                    self.address = address;
                    self.connected_address = self.address.clone();
                    self.snapshot = None;
                    self.send(Command::Connect(
                        self.address.clone(),
                        self.password.clone(),
                        0,
                    ));
                }
                let mut play = None;
                for station in &self.radio_results {
                    ui.horizontal(|ui| {
                        ui.label(format!("{} · {}", station.name, station.country));
                        if ui.button("Listen").clicked() {
                            play = Some(station.url_resolved.clone());
                        }
                    });
                }
                if let Some(url) = play {
                    self.listen(&url);
                }
                egui::CollapsingHeader::new("Connect by address / access code").show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.text_edit_singleline(&mut self.address);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.password)
                                .password(true)
                                .hint_text("Access code, if needed"),
                        );
                        if ui.button("Connect").clicked() {
                            self.connected_address = self.address.clone();
                            self.snapshot = None;
                            self.send(Command::Connect(
                                self.address.clone(),
                                self.password.clone(),
                                0,
                            ));
                        }
                    });
                });
            } else if self.section == 1 {
                ui.heading("Broadcast live audio");
                self.normalize_control(ui);
                ui.label(if self.live_player_only {
                    "Current source: Music Player"
                } else {
                    "Current source: DJ master mix"
                });
                ui.weak("Follows whichever Player or DJ output is currently active.");
                ui.label(if self.live_player_only {
                "Send the current Music Player output. DJ decks and sampler stay private."
            } else {
                "Send the actual master mix: both decks, crossfader, EQ, stems and sampler. Headphone cue stays private."
            });
                let supported = self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.status.capabilities["live_dj"] == true);
                if ui
                    .add_enabled(
                        !self.live_active && self.pending_live.is_none(),
                        egui::Button::new("Start live broadcast"),
                    )
                    .clicked()
                {
                    if supported {
                        self.arm_live_start();
                    } else {
                        self.request_live(self.live_player_only);
                    }
                }
                if self.live_active && ui.button("Stop my live DJ broadcast").clicked() {
                    self.live_action = Some(false);
                }
                ui.label(&self.live_status);
                if !supported {
                    ui.weak("Connect to an updated AMP Cast server first, or start one below.");
                    if ui.button("Connect to Cast on this computer").clicked() {
                        self.connected_address = "127.0.0.1:8787".into();
                        self.address = self.connected_address.clone();
                        self.send(Command::Connect(
                            self.address.clone(),
                            self.password.clone(),
                            0,
                        ));
                    }
                    if self.host.is_none()
                        && ui
                            .add_enabled(
                                ready,
                                egui::Button::new("Start Cast server on this computer"),
                            )
                            .clicked()
                    {
                        self.host(root, true);
                    }
                }
            } else {
                ui.heading(if self.section == 1 {
                    "Broadcast live audio"
                } else {
                    "Share playlists from this computer"
                });
                ui.label(if self.section==1 {"Other devices listen to the same live stream."}else{"Share saved normal and Smart Playlists on your LAN. Listeners can save original songs with your cues for offline listening."});
                ui.label(format!("Music library: {}", root.display()));
                if self.snapshot.is_some() {
                    if ui.button("Share playlists on connected station").clicked() {
                        self.send(Command::Share);
                    }
                    ui.weak(
                        "Enables shared playlists and offline downloads on the selected server.",
                    );
                }
                if self.host.is_none() {
                    if ui
                        .add_enabled(
                            ready,
                            egui::Button::new(if self.section == 1 {
                                "Start broadcast"
                            } else {
                                "Host Smart Station"
                            }),
                        )
                        .clicked()
                    {
                        self.host(root, self.section == 2);
                    }
                    if !ready {
                        ui.weak("Add a music folder in Library first, then return here.");
                    }
                } else {
                    ui.label(&self.hosting);
                    if ui
                        .add_enabled(!self.sending(), egui::Button::new("Stop my station"))
                        .clicked()
                    {
                        if let Some(mut child) = self.host.take() {
                            let _ = child.kill();
                            let _ = child.wait();
                        }
                        self.hosting.clear();
                        self.host_broadcast = false;
                        self.snapshot = None;
                    }
                }
                egui::CollapsingHeader::new("Access code (optional)").show(ui, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.password).password(true));
                });
            }
        });
        ui.separator();
        let mut download = None;
        let mut listen_url = None;
        let mut stop_remote = false;
        let mut play_remote = None;
        crate::skin::panel(ui, false, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading("Station Status");
            if let Some(snapshot) = &self.snapshot {
                let fresh = self
                    .last_snapshot_at
                    .is_some_and(|seen| seen.elapsed() <= Duration::from_secs(12));
                if let Some(casting) = &snapshot.status.casting {
                    render_cast_route(
                        ui,
                        casting,
                        &snapshot.status.server_id,
                        &snapshot.status.station_id,
                        snapshot.status.running,
                        &self.connected_address,
                        fresh,
                    );
                }
                if let Some((source, receiver)) = self.dlna.active_route()
                    && source == self.connected_address
                {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(egui::Color32::LIGHT_GREEN, "● DLNA");
                        let host = snapshot
                            .status
                            .casting
                            .as_ref()
                            .map(|c| c.host_label.as_str())
                            .unwrap_or("Connected player");
                        ui.label(format!("{host} → {receiver}"));
                        if fresh
                            && ui.button("Control source").clicked()
                            && let Some(casting) = &snapshot.status.casting
                            && let Some(url) = casting.control_url(
                                &self.connected_address,
                                &snapshot.status.server_id,
                                &snapshot.status.station_id,
                            )
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        }
                    });
                }
                ui.label(format!(
                    "{} songs · {} listeners",
                    snapshot.status.tracks, snapshot.status.listeners
                ));
                if snapshot.status.password_required && self.password.is_empty() {
                    ui.weak("This station needs its access code.");
                }
                egui::CollapsingHeader::new("Songs in live station").show(ui, |ui| {
                    for track in &snapshot.queue.tracks {
                        ui.label(&track.title);
                    }
                });
                if self.section == 1
                    && snapshot.status.running
                    && self.host.is_none()
                    && ui.button("Stop broadcast").clicked()
                {
                    stop_remote = true;
                }
                ui.strong(
                    snapshot
                        .status
                        .now_playing
                        .as_deref()
                        .unwrap_or("Station connected"),
                );
                if snapshot.status.running && ui.button("Listen to live station").clicked() {
                    listen_url = Some(format!("http://{}/listen.mp3", self.connected_address));
                }
                if let Some(manifest) = &snapshot.manifest {
                    ui.label(
                        "Playlists · songs and full cue metadata are included in offline copies",
                    );
                    if let Some(lists) = manifest["playlists"].as_array() {
                        for playlist in lists {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!(
                                    "{} · {} songs",
                                    playlist["name"].as_str().unwrap_or("Playlist"),
                                    playlist["tracks"].as_array().map_or(0, Vec::len)
                                ));
                                if ui.button("Play here").clicked() {
                                    play_remote = playlist["id"].as_str().map(str::to_owned);
                                }
                                if ui
                                    .add_enabled(
                                        self.download.is_none(),
                                        egui::Button::new("Save offline…"),
                                    )
                                    .clicked()
                                {
                                    download = Some((manifest.clone(), playlist.clone()));
                                }
                            });
                        }
                    }
                } else if snapshot.status.capabilities["smart_sharing"].as_bool() != Some(true) {
                    ui.weak("Live station. Offline playlists are available from a Smart Station.");
                }
            } else if self.busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Connecting to station…");
                });
            } else {
                ui.strong("No station connected");
                ui.weak("Find a station on your LAN, or start a broadcast.");
            }
        });
        if stop_remote {
            self.send(Command::Stop);
        }
        if let Some(id) = play_remote {
            self.listen_after_play = true;
            self.send(Command::Play(id));
        }
        if let Some(url) = listen_url {
            self.listen(&url);
        }
        ui.separator();
        let cast_address = self.endpoint().0;
        let running = self.snapshot.as_ref().is_some_and(|s| s.status.running);
        if ui.available_width() > 900. {
            ui.columns(2, |columns| {
                crate::skin::panel(&mut columns[0], false, |ui| {
                    ui.set_min_height(170.);
                    ui.set_min_width(ui.available_width());
                    self.google.show(ui, &cast_address, running);
                });
                crate::skin::panel(&mut columns[1], false, |ui| {
                    ui.set_min_height(170.);
                    ui.set_min_width(ui.available_width());
                    self.dlna.show(ui, &cast_address, running);
                });
            });
        } else {
            crate::skin::panel(ui, false, |ui| {
                ui.set_min_width(ui.available_width());
                self.google.show(ui, &cast_address, running);
            });
            crate::skin::panel(ui, false, |ui| {
                ui.set_min_width(ui.available_width());
                self.dlna.show(ui, &cast_address, running);
            });
        }
        if let Some(receiver) = &mut self.radio {
            ui.label(receiver.status().message);
            if ui.button("Stop listening").clicked() {
                receiver.stop();
            }
        }
        if let Some((manifest, playlist)) = download
            && let Some(destination) = rfd::FileDialog::new()
                .set_title("Save offline playlist and cues")
                .pick_folder()
        {
            let (tx, rx) = mpsc::channel();
            self.download = Some(rx);
            let base = format!("http://{}", self.connected_address);
            let password = self.password.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::station_download::save(
                    &base,
                    &password,
                    &manifest,
                    &playlist,
                    &destination,
                ));
            });
        }
        if self.busy
            || self.discovery.is_some()
            || self.radio_job.is_some()
            || self.download.is_some()
        {
            ui.spinner();
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mock_dashboard() -> (Dashboard, mpsc::Receiver<Command>, mpsc::Sender<Update>) {
        let (tx, commands) = mpsc::channel();
        let (updates, rx) = mpsc::channel();
        let mut dashboard = Dashboard::default();
        dashboard.tx.replace(tx);
        dashboard.rx.replace(rx);
        (dashboard, commands, updates)
    }
    fn live_snapshot() -> Snapshot {
        Snapshot {
            status: Status {
                capabilities: serde_json::json!({"live_dj":true}),
                running: true,
                ..Default::default()
            },
            queue: Queue::default(),
            manifest: None,
        }
    }
    #[test]
    fn finished_source_releases_role_and_allows_new_endpoint_and_restart() {
        let (mut dashboard, commands, _) = mock_dashboard();
        dashboard.send(Command::Connect("server-a:8787".into(), "a".into(), 0));
        commands.recv().unwrap();
        dashboard.arm_live_start();
        dashboard.live_started();
        dashboard.live_active = true;
        assert!(!dashboard.finish_live_if_stopped(true, "Reconnecting…".into()));
        assert!(
            dashboard.sending(),
            "transient network recovery keeps its binding"
        );
        dashboard.live_started();
        assert_eq!(
            dashboard.endpoint(),
            ("server-a:8787".into(), "a".into()),
            "no pending binding must not erase a valid active binding"
        );
        assert!(
            dashboard
                .finish_live_if_stopped(false, "Live broadcast stopped: encoder failed".into())
        );
        assert!(!dashboard.sending());
        assert!(!dashboard.live_active);
        assert!(dashboard.live_status.contains("encoder failed"));
        dashboard.send(Command::Connect("server-b:8787".into(), "b".into(), 0));
        assert!(
            matches!(commands.recv().unwrap(), Command::Connect(address, password, _) if address == "server-b:8787" && password == "b")
        );
        dashboard.arm_live_start();
        assert_eq!(dashboard.live_action, Some(true));
        dashboard.live_started();
        assert_eq!(dashboard.endpoint(), ("server-b:8787".into(), "b".into()));
    }
    #[test]
    fn pending_local_host_uses_pinned_auth_while_manual_host_uses_edited_auth() {
        let (mut dashboard, commands, _) = mock_dashboard();
        dashboard.password = "original-secret".into();
        dashboard.request_live(false);
        assert!(
            matches!(commands.recv().unwrap(), Command::Connect(_, password, _) if password == "original-secret")
        );
        dashboard.password = "edited-secret".into();
        let child_secret = dashboard.host_password();
        assert_eq!(child_secret, "original-secret");
        // These are the same arguments host() uses for its child and reconnect.
        dashboard.send(Command::Connect("127.0.0.1:8787".into(), child_secret, 0));
        assert!(
            matches!(commands.recv().unwrap(), Command::Connect(_, password, _) if password == "original-secret")
        );
        assert_eq!(dashboard.endpoint().1, "original-secret");
        dashboard.live_ended();
        assert_eq!(
            dashboard.host_password(),
            "edited-secret",
            "manual Host keeps its explicitly edited access code"
        );
    }
    #[test]
    fn active_live_binding_keeps_quick_cast_on_original_endpoint_and_auth() {
        let (mut dashboard, commands, _) = mock_dashboard();
        dashboard.send(Command::Connect(
            "server-a:8787".into(),
            "secret-a".into(),
            0,
        ));
        assert!(matches!(
            commands.recv().unwrap(),
            Command::Connect(_, _, 1)
        ));
        dashboard.arm_live_start();
        dashboard.live_started();
        dashboard.live_active = true;
        // Reproduce address/access-code edits and a station selection from another pane.
        dashboard.address = "server-b:8787".into();
        dashboard.password = "secret-b".into();
        dashboard.connected_address = dashboard.address.clone();
        dashboard.send(Command::Connect(
            dashboard.address.clone(),
            dashboard.password.clone(),
            0,
        ));
        dashboard.request_live(true);
        assert_eq!(
            dashboard.endpoint(),
            ("server-a:8787".into(), "secret-a".into())
        );
        assert_eq!(dashboard.connected_address, "server-a:8787");
        assert!(
            commands.try_recv().is_err(),
            "no reconnect/restart may reach the sender or station"
        );
        dashboard.send(Command::Play("unrelated".into()));
        assert!(
            commands.try_recv().is_err(),
            "a sending app cannot switch into receiver control"
        );
    }
    #[test]
    fn pending_live_rejects_station_retarget_and_ignores_old_worker_snapshot() {
        let temp = tempfile::tempdir().unwrap();
        let (mut dashboard, commands, updates) = mock_dashboard();
        dashboard.send(Command::Connect("server-b:8787".into(), "b".into(), 0));
        commands.recv().unwrap();
        dashboard.request_live(false);
        assert!(
            matches!(commands.recv().unwrap(), Command::Connect(a, _, 2) if a == "127.0.0.1:8787")
        );
        dashboard.send(Command::Connect("server-b:8787".into(), "b".into(), 0));
        assert!(commands.try_recv().is_err());
        updates
            .send(Update {
                generation: 1,
                snapshot: Ok(live_snapshot()),
                control_error: None,
            })
            .unwrap();
        dashboard.poll();
        dashboard.prepare_live(temp.path());
        assert!(
            dashboard.live_action.is_none(),
            "old server live capability cannot activate pending source"
        );
        assert!(dashboard.snapshot.is_none());
        updates
            .send(Update {
                generation: 2,
                snapshot: Ok(live_snapshot()),
                control_error: None,
            })
            .unwrap();
        dashboard.poll();
        dashboard.prepare_live(temp.path());
        assert_eq!(dashboard.live_action, Some(true));
        assert_eq!(dashboard.endpoint().0, "127.0.0.1:8787");
        dashboard.live_started();
        assert_eq!(dashboard.endpoint().0, "127.0.0.1:8787");
    }
    #[test]
    fn live_start_waits_for_capability_and_times_out_readably() {
        let temp = tempfile::tempdir().unwrap();
        let mut dashboard = Dashboard::default();
        dashboard.request_live(true);
        assert!(dashboard.busy);
        assert!(dashboard.live_player_only);
        assert_eq!(dashboard.endpoint().0, "127.0.0.1:8787");
        dashboard.prepare_live(temp.path());
        assert!(dashboard.live_action.is_none());
        dashboard.snapshot = Some(Snapshot {
            status: Status {
                capabilities: serde_json::json!({"live_dj":true}),
                ..Default::default()
            },
            queue: Queue::default(),
            manifest: None,
        });
        dashboard.prepare_live(temp.path());
        assert_eq!(dashboard.live_action.take(), Some(true));
        assert!(dashboard.pending_live.is_none());
        dashboard.pending_live = Some(std::time::Instant::now() - Duration::from_secs(31));
        dashboard.prepare_live(temp.path());
        assert!(dashboard.pending_live.is_none());
        assert!(dashboard.live_status.contains("retry"));
    }
    #[test]
    #[ignore = "uses the public Radio Browser directory"]
    fn radio_directory_returns_listenable_results() {
        let results = search_radio("BBC").unwrap();
        assert!(!results.is_empty());
        assert!(results.iter().all(|r| !r.name.is_empty()
            && (r.url_resolved.starts_with("https://") || r.url_resolved.starts_with("http://"))));
    }
    #[test]
    fn native_client_controls_real_cast_and_reports_failures() {
        let temp = tempfile::tempdir().unwrap();
        let server = amp_cast::Cast::new(
            temp.path().into(),
            amp_core::scan(temp.path()).unwrap(),
            Some("test-password".into()),
        );
        let (tx, rx) = mpsc::channel();
        let (shutdown, stop) = tokio::sync::oneshot::channel();
        let thread = std::thread::spawn(move || {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                tx.send(listener.local_addr().unwrap()).unwrap();
                axum_serve(server, listener, stop).await;
            });
        });
        let address = rx.recv().unwrap().to_string();
        let mut dashboard = Dashboard::default();
        assert!(
            dashboard.tx.is_none(),
            "Opening Cast must not start a connection worker"
        );
        dashboard.poll();
        assert!(dashboard.tx.is_none(), "Passive polling must stay dormant");
        dashboard.send(Command::Connect(address.clone(), "test-password".into(), 0));
        assert!(dashboard.tx.is_some());
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while dashboard.snapshot.is_none() && std::time::Instant::now() < deadline {
            dashboard.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            dashboard.snapshot.is_some(),
            "The first on-demand connection must work"
        );
        drop(dashboard);
        let client = Client::new(&address, "wrong".into()).unwrap();
        let state = client.read().unwrap();
        assert!(!state.status.running);
        assert!(state.status.password_required);
        assert!(state.queue.tracks.is_empty());
        assert!(
            client
                .control("start")
                .unwrap_err()
                .contains("Access denied")
        );
        let client = Client::new(&address, "test-password".into()).unwrap();
        assert!(client.control("start").unwrap_err().contains("empty"));
        client.control("stop").unwrap();
        shutdown.send(()).unwrap();
        thread.join().unwrap();
        assert!(client.read().is_err());
        assert!(Client::new("localhost:8787/path", String::new()).is_err());
    }
    async fn axum_serve(
        server: std::sync::Arc<amp_cast::Cast>,
        listener: tokio::net::TcpListener,
        stop: tokio::sync::oneshot::Receiver<()>,
    ) {
        // Test through the actual TCP router, including HTTP framing and JSON schemas.
        axum::serve(listener, amp_cast::router(server))
            .with_graceful_shutdown(async {
                let _ = stop.await;
            })
            .await
            .unwrap();
    }
    #[test]
    fn matching_success_clears_only_its_previous_poll_failure() {
        let (mut dashboard, _, updates) = mock_dashboard();
        let generation = dashboard.connection_generation;
        updates
            .send(Update {
                generation,
                snapshot: Err("old socket 10054".into()),
                control_error: None,
            })
            .unwrap();
        dashboard.poll();
        assert_eq!(dashboard.message, "old socket 10054");
        updates
            .send(Update {
                generation: generation + 1,
                snapshot: Ok(live_snapshot()),
                control_error: None,
            })
            .unwrap();
        dashboard.poll();
        assert_eq!(
            dashboard.message, "old socket 10054",
            "Wrong-generation response must not clear anything"
        );
        updates
            .send(Update {
                generation,
                snapshot: Ok(live_snapshot()),
                control_error: None,
            })
            .unwrap();
        dashboard.poll();
        assert!(dashboard.message.is_empty());
        updates
            .send(Update {
                generation,
                snapshot: Err("old socket 10054".into()),
                control_error: None,
            })
            .unwrap();
        dashboard.poll();
        dashboard.message = "Explicit local action failed".into();
        updates
            .send(Update {
                generation,
                snapshot: Ok(live_snapshot()),
                control_error: None,
            })
            .unwrap();
        dashboard.poll();
        assert_eq!(dashboard.message, "Explicit local action failed");
        updates
            .send(Update {
                generation,
                snapshot: Ok(live_snapshot()),
                control_error: Some("Server rejected user command".into()),
            })
            .unwrap();
        dashboard.poll();
        updates
            .send(Update {
                generation,
                snapshot: Ok(live_snapshot()),
                control_error: None,
            })
            .unwrap();
        dashboard.poll();
        assert_eq!(dashboard.message, "Server rejected user command");
    }
}

struct RouteProbe {
    address: String,
    server_id: String,
    station_id: String,
    casting: Option<identity::Casting>,
    running: bool,
    checked_at: std::time::Instant,
}

fn station_route(server: &amp_core::discovery::Found) -> RouteProbe {
    use std::io::Read;
    let casting = (|| {
        let client = Client::new(&server.address, String::new()).ok()?;
        let mut response = client
            .agent
            .get(format!("{}/api/status", client.base))
            .call()
            .ok()?;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(65537)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > 65536 {
            return None;
        }
        let status: Status = serde_json::from_slice(&bytes).ok()?;
        if status.server_id != server.info.server_id || status.station_id != server.info.station_id
        {
            return None;
        }
        let casting = status.casting?;
        if !casting.bound_to(&status.server_id, &status.station_id) {
            return None;
        }
        Some((casting, status.running))
    })();
    let (casting, running) = casting.map_or((None, false), |(c, r)| (Some(c), r));
    RouteProbe {
        address: server.address.clone(),
        server_id: server.info.server_id.clone(),
        station_id: server.info.station_id.clone(),
        casting,
        running,
        checked_at: std::time::Instant::now(),
    }
}

impl Dashboard {
    fn poll_station_routes(&mut self) {
        let mut disconnected = false;
        if let Some(rx) = &self.station_routes_rx {
            loop {
                match rx.try_recv() {
                    Ok(route) => {
                        if self.servers.iter().any(|s| {
                            s.address == route.address
                                && s.info.server_id == route.server_id
                                && s.info.station_id == route.station_id
                        }) {
                            self.station_routes
                                .retain(|old| old.address != route.address);
                            self.station_routes.push(route);
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
        }
        if disconnected {
            self.station_routes_rx = None;
        }
        if self.servers.is_empty()
            || self.station_routes_rx.is_some()
            || self
                .last_route_poll
                .is_some_and(|time| time.elapsed() < Duration::from_secs(8))
        {
            return;
        }
        let servers: Vec<_> = self.servers.iter().take(16).cloned().collect();
        let (tx, rx) = mpsc::channel();
        self.station_routes_rx = Some(rx);
        self.last_route_poll = Some(std::time::Instant::now());
        std::thread::spawn(move || {
            std::thread::scope(|scope| {
                for lane in 0..4 {
                    let servers = &servers;
                    let tx = tx.clone();
                    scope.spawn(move || {
                        for server in servers.iter().skip(lane).step_by(4) {
                            if tx.send(station_route(server)).is_err() {
                                break;
                            }
                        }
                    });
                }
            });
        });
    }
}

fn render_cast_route(
    ui: &mut egui::Ui,
    casting: &identity::Casting,
    server: &str,
    station: &str,
    running: bool,
    address: &str,
    fresh: bool,
) {
    if !casting.bound_to(server, station) || casting.outputs.is_empty() {
        return;
    }
    for output in &casting.outputs {
        let Some(protocol) = output.label() else {
            continue;
        };
        ui.horizontal_wrapped(|ui| {
            if fresh && running && output.active() {
                ui.colored_label(egui::Color32::LIGHT_GREEN, format!("● {protocol}"));
            } else {
                ui.weak(format!(
                    "{protocol} · {}",
                    if fresh {
                        output.state.as_str()
                    } else {
                        "Status unavailable"
                    }
                ));
            }
            ui.label(format!("{} → {}", casting.host_label, output.receiver_name));
            if fresh
                && let Some(url) = casting.control_url(address, server, station)
                && ui.button("Control source").clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        });
    }
    ui.weak(format!("Playing from {}", casting.source_label));
}

struct ReceiverReport {
    address: String,
    server_id: String,
    station_id: String,
    sender_id: String,
    receiver_name: String,
    playing: bool,
}
impl Client {
    fn report_receiver(&self, report: &ReceiverReport) -> Result<(), String> {
        if self.base != format!("http://{}", report.address) {
            return Ok(());
        }
        let identity = self
            .identity
            .lock()
            .map_err(|_| "Station identity lock failed")?
            .clone();
        if identity.as_ref() != Some(&(report.server_id.clone(), report.station_id.clone())) {
            return Ok(());
        }
        self.agent.post(format!("{}/api/casting/receiver-state",self.base))
            .header("x-amp-password", &self.password)
            .header("x-amp-server", &report.server_id)
            .header("x-amp-station", &report.station_id)
            .send_json(serde_json::json!({"protocol":"dlna","sender_id":report.sender_id,
                "receiver_name":report.receiver_name,"state":if report.playing {"playing"} else {"unconfirmed"},
                "confirmed_active":report.playing}))
            .map_err(failure)?;
        Ok(())
    }
}
impl Dashboard {
    fn report_verified_receiver(&mut self) {
        if self
            .last_receiver_report
            .is_some_and(|at| at.elapsed() < Duration::from_secs(3))
        {
            return;
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        if !self
            .last_snapshot_at
            .is_some_and(|at| at.elapsed() <= Duration::from_secs(12))
        {
            return;
        }
        let Some(casting) = &snapshot.status.casting else {
            return;
        };
        if !casting.bound_to(&snapshot.status.server_id, &snapshot.status.station_id) {
            return;
        }
        let current = self
            .dlna
            .active_route()
            .filter(|(address, _)| *address == self.connected_address)
            .map(|(_, receiver)| receiver.to_owned());
        let Some(receiver_name) = current
            .as_ref()
            .or(self.reported_receiver.as_ref())
            .cloned()
        else {
            return;
        };
        let report = ReceiverReport {
            address: self.connected_address.clone(),
            server_id: snapshot.status.server_id.clone(),
            station_id: snapshot.status.station_id.clone(),
            sender_id: self.receiver_sender_id.clone(),
            receiver_name,
            playing: current.is_some(),
        };
        if let Some(tx) = &self.tx
            && tx.send(Command::ReceiverState(report)).is_ok()
        {
            self.last_receiver_report = Some(std::time::Instant::now());
            self.reported_receiver = current;
        }
    }
}
