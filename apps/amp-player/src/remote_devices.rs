//! Explicit outbound Remote: metadata and basic commands, never local audio or Library edits.
use eframe::egui;
use serde_json::{Value, json};
use std::{
    io::Read,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
struct Host {
    name: String,
    base: String,
    identity: String,
    server: bool,
    password_required: bool,
}
#[derive(Clone)]
struct Connected {
    host: Host,
    password: String,
    session: String,
}
enum Work {
    Discover,
    Connect(Host, String),
    Command(Connected, Value),
    Open(Host),
}
enum Reply {
    Hosts(Vec<Host>),
    Connected(Connected, Vec<Value>),
    State(Value),
    Acknowledged,
    Open(String),
}
struct Event {
    generation: u64,
    result: Result<Reply, String>,
}
#[derive(Default)]
pub struct Lease {
    owned: bool,
    attempted: bool,
    disabled: bool,
}
#[derive(Debug, PartialEq)]
pub enum LeaseAction {
    None,
    Start,
    Stop,
}
impl Lease {
    pub fn update(&mut self, on_air: bool, occupied: bool) -> LeaseAction {
        if !on_air {
            self.attempted = false;
            if self.owned {
                self.owned = false;
                return LeaseAction::Stop;
            }
            return LeaseAction::None;
        }
        if !self.disabled && !self.owned && !self.attempted && !occupied {
            self.owned = true;
            self.attempted = true;
            LeaseAction::Start
        } else {
            LeaseAction::None
        }
    }
    pub fn allowed(&self) -> bool {
        !self.disabled
    }
    pub fn allow(&mut self, enabled: bool) -> LeaseAction {
        self.disabled = !enabled;
        if enabled {
            self.attempted = false;
        }
        if !enabled && self.owned {
            self.owned = false;
            LeaseAction::Stop
        } else {
            LeaseAction::None
        }
    }
    pub fn manual_start(&mut self) {
        self.owned = false;
        self.attempted = true;
        self.disabled = false;
    }
    pub fn manual_stop(&mut self) {
        self.owned = false;
        self.attempted = true;
        self.disabled = true;
    }
}
pub struct Dashboard {
    hosts: Vec<Host>,
    restore_pending: bool,
    auto_reconnect: bool,
    network_version: u64,
    address: String,
    password: String,
    selected: Option<Connected>,
    state: Value,
    playlists: Vec<Value>,
    status: String,
    busy: bool,
    generation: u64,
    revision: Arc<AtomicU64>,
    subscription: Option<crate::remote_subscription::Subscription>,
    events: Option<mpsc::Sender<Event>>,
    tx: Option<mpsc::SyncSender<(u64, Work, egui::Context)>>,
    rx: Option<mpsc::Receiver<Event>>,
}
impl Default for Dashboard {
    fn default() -> Self {
        Self {
            hosts: saved_hosts().unwrap_or_default(),
            restore_pending: true,
            auto_reconnect: true,
            network_version: 0,
            address: String::new(),
            password: String::new(),
            selected: None,
            state: Value::Null,
            playlists: vec![],
            status: "Choose a device to control. Browsing keeps all audio playing.".into(),
            busy: false,
            generation: 0,
            revision: Arc::new(AtomicU64::new(0)),
            subscription: None,
            events: None,
            tx: None,
            rx: None,
        }
    }
}
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(4)))
        .max_redirects(0)
        .proxy(None)
        .build()
        .into()
}
fn origin(value: &str) -> Result<String, String> {
    let value = value.trim();
    let supplied = if value.contains("://") {
        value.to_owned()
    } else {
        format!("http://{value}")
    };
    let parsed = url::Url::parse(&supplied)
        .map_err(|_| "Enter a device origin, such as http://192.168.1.20:8790")?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !matches!(parsed.path(), "" | "/")
    {
        return Err(
            "Use only the device origin; credentials and control paths are not URLs.".into(),
        );
    }
    Ok(parsed.origin().ascii_serialization())
}
fn get(base: &str, path: &str, password: &str, session: &str) -> Result<Value, String> {
    let agent = agent();
    let mut request = agent
        .get(format!("{base}{path}"))
        .header("x-amp-password", password);
    if !session.is_empty() {
        request = request.header("x-amp-session", session);
    }
    if path.starts_with("/api/v1/") {
        for (name, value) in crate::device_pairing::control_headers("GET", path, session, &[]) {
            request = request.header(name, value);
        }
    }
    let mut response = request.call().map_err(|e| {
        format!("Device request failed: {e}. Check its local Remote password and connection.")
    })?;
    let mut bytes = vec![];
    response
        .body_mut()
        .as_reader()
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Device response could not be read")?;
    if bytes.len() > 1024 * 1024 {
        return Err("Device metadata response is too large".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "Device returned invalid metadata".into())
}
fn control_info(info: &Value, expected: &str) -> Result<String, String> {
    let session = info["session"].as_str().unwrap_or_default();
    if info["protocol"] != 1
        || info["service"] != "amp-control"
        || session.is_empty()
        || session.len() > 256
        || (!expected.is_empty() && info["source_id"].as_str() != Some(expected))
    {
        return Err(
            "Device identity changed or Remote protocol is unavailable. Discover again.".into(),
        );
    }
    Ok(session.into())
}
fn lists(client: &Connected) -> Result<Vec<Value>, String> {
    let reply = get(
        &client.host.base,
        "/api/v1/playlists",
        &client.password,
        &client.session,
    )?;
    if reply["session"] != client.session {
        return Err("Playlist owner changed. Connect again.".into());
    }
    Ok(reply["playlists"]
        .as_array()
        .map(|a| a.iter().take(256).cloned().collect())
        .unwrap_or_default())
}
fn label(value: &str, fallback: &str) -> String {
    let clean = value
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect::<String>();
    if clean.trim().is_empty() || clean.contains("://") || clean.parse::<std::net::IpAddr>().is_ok()
    {
        fallback.into()
    } else {
        clean
    }
}
fn control_reply(bytes: &[u8], peer: SocketAddr) -> Option<Host> {
    if !matches!(peer.ip(),std::net::IpAddr::V4(ip) if ip.is_private()||ip.is_loopback()||ip.is_link_local())
    {
        return None;
    }
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let port = u16::try_from(value["port"].as_u64()?).ok()?;
    let identity = value["source_id"].as_str()?;
    if value["protocol"] != 1
        || value["service"] != "amp-control"
        || port == 0
        || identity.is_empty()
        || identity.len() > 256
    {
        return None;
    }
    Some(Host {
        name: label(
            value["name"].as_str().unwrap_or_default(),
            "AMP Verse device",
        ),
        base: format!("http://{}", SocketAddr::new(peer.ip(), port)),
        identity: identity.into(),
        server: false,
        password_required: value["password_required"].as_bool().unwrap_or(false),
    })
}
fn discover() -> Result<Vec<Host>, String> {
    let mut hosts = vec![];
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
    socket.set_broadcast(true).map_err(|e| e.to_string())?;
    socket
        .set_read_timeout(Some(Duration::from_millis(150)))
        .map_err(|e| e.to_string())?;
    let until = Instant::now() + Duration::from_secs(3);
    let mut next = Instant::now();
    let mut bytes = [0; 2048];
    while Instant::now() < until {
        if Instant::now() >= next {
            for target in [Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST] {
                let _ = socket.send_to(b"AMPVERSE_CONTROL_DISCOVER_V1", (target, 18790));
            }
            next = Instant::now() + Duration::from_secs(1);
        }
        if let Ok((len, peer)) = socket.recv_from(&mut bytes)
            && let Some(host) = control_reply(&bytes[..len], peer)
            && hosts.len() < 16
            && !hosts.iter().any(|h: &Host| h.identity == host.identity)
        {
            hosts.push(host);
        }
    }
    for found in
        amp_core::discovery::discover().map_err(|e| format!("Cast discovery failed: {e}"))?
    {
        if hosts.len() >= 32 {
            break;
        }
        hosts.push(Host {
            name: label(&found.info.host_label, &found.info.name),
            base: format!("http://{}", found.address),
            identity: found.info.server_id.clone(),
            server: true,
            password_required: false,
        });
    }
    Ok(hosts)
}
pub(super) fn identity_paths() -> Result<Vec<(String, String, String)>, String> {
    Ok(discover()?
        .into_iter()
        .map(|host| {
            (
                host.identity,
                host.base,
                if host.server {
                    "library".into()
                } else {
                    "control".into()
                },
            )
        })
        .collect())
}
fn saved_hosts() -> Result<Vec<Host>, String> {
    Ok(crate::saved_servers::all()?
        .into_iter()
        .map(|server| Host {
            name: server.label().into(),
            base: server.base,
            identity: server.id,
            server: server.kind == "library",
            password_required: server.password_required,
        })
        .collect())
}
fn execute(work: Work) -> Result<Reply, String> {
    match work {
        Work::Discover => {
            let found = discover()?;
            for host in &found {
                let record = if host.server {
                    let status = get(&host.base, "/api/status", "", "")?;
                    let record = crate::saved_servers::library(&host.base, &status)?;
                    if record.id != host.identity {
                        return Err("Discovered server identity changed".into());
                    }
                    record
                } else {
                    crate::saved_servers::control(
                        &host.base,
                        &get(&host.base, "/api/v1/identity", "", "")?,
                        &host.identity,
                    )?
                };
                crate::saved_servers::remember(record)?;
            }
            Ok(Reply::Hosts(saved_hosts()?))
        }
        Work::Connect(mut host, password) => {
            let public = get(&host.base, "/api/v1/identity", "", "")?;
            let record = crate::saved_servers::control(&host.base, &public, &host.identity)?;
            host.identity = record.id.clone();
            host.name = record.label().into();
            host.password_required = record.password_required;
            crate::saved_servers::remember(record.clone())?;
            let password = if password.is_empty() && record.password_required {
                crate::playlist_sync_secret::server_password(&record.id)?
                    .ok_or("Enter this saved player's control password in Connection settings")?
            } else {
                password
            };
            let info = get(&host.base, "/api/v1/info", &password, "")?;
            let session = control_info(&info, &host.identity)?;
            if !crate::remote_subscription::supported(&info) {
                return Err("Unsupported source: change-driven event subscription is required. Update the source.".into());
            }
            let client = Connected {
                host,
                password,
                session,
            };
            crate::saved_servers::select(
                amp_core::server_registry::Role::Remote,
                &client.host.identity,
            )?;
            let playlists = lists(&client)?;
            crate::playlist_sync_secret::remember_server(&client.host.identity, &client.password)?;
            Ok(Reply::Connected(client, playlists))
        }
        Work::Command(client, mut command) => {
            let id = amp_core::coordination::token();
            command["id"] = json!(&id);
            let body =
                serde_json::to_vec(&command).map_err(|_| "Could not read the Remote action")?;
            let mut request = agent()
                .post(format!("{}/api/v1/command", client.host.base))
                .header("x-amp-password", &client.password)
                .header("x-amp-session", &client.session)
                .header("content-type", "application/json");
            for (name, value) in crate::device_pairing::control_headers(
                "POST",
                "/api/v1/command",
                &client.session,
                &body,
            ) {
                request = request.header(name, value);
            }
            let mut response = request
                .send(body.as_slice())
                .map_err(|e| format!("Source control failed: {e}"))?;
            let reply: Value = response
                .body_mut()
                .read_json()
                .map_err(|_| "Invalid source acknowledgement")?;
            if reply["id"] != id {
                return Err("Source acknowledgement identity changed".into());
            }
            if reply["ok"] != true {
                return Err(reply["error"]
                    .as_str()
                    .unwrap_or("Source rejected this action")
                    .into());
            }
            Ok(Reply::Acknowledged)
        }
        Work::Open(host) => {
            let status = get(&host.base, "/api/status", "", "")?;
            if status["server_id"].as_str() != Some(host.identity.as_str()) {
                return Err("Server identity changed. Discover again before opening it.".into());
            }
            if status["server_role"] != "library_server"
                || status["capabilities"]["full_web_ui"] != 1
                || status["capabilities"]["status_events"] != 1
            {
                return Err(
                    "Unsupported server: change-driven web interface required. Update this source."
                        .into(),
                );
            }
            crate::saved_servers::remember(crate::saved_servers::library(&host.base, &status)?)?;
            crate::saved_servers::select(amp_core::server_registry::Role::Remote, &host.identity)?;
            let path = "/";
            Ok(Reply::Open(format!("{}{path}", host.base)))
        }
    }
}
impl Dashboard {
    fn start(&mut self, work: Work, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        if self.tx.is_none() {
            let (tx, commands) = mpsc::sync_channel::<(u64, Work, egui::Context)>(1);
            let (events, rx) = mpsc::channel();
            self.events = Some(events.clone());
            let revision = self.revision.clone();
            std::thread::spawn(move || {
                while let Ok((generation, work, ctx)) = commands.recv() {
                    if revision.load(Ordering::Acquire) != generation {
                        continue;
                    }
                    let _ = events.send(Event {
                        generation,
                        result: execute(work),
                    });
                    ctx.request_repaint();
                }
            });
            self.tx = Some(tx);
            self.rx = Some(rx);
        }
        self.busy = true;
        if self
            .tx
            .as_ref()
            .unwrap()
            .try_send((self.generation, work, ctx.clone()))
            .is_err()
        {
            self.busy = false;
            self.status =
                "Remote is busy or unavailable. Wait for the current request, then retry.".into();
        }
    }
    fn disconnect(&mut self) {
        self.subscription = None;
        self.generation += 1;
        self.revision.store(self.generation, Ordering::Release);
        self.selected = None;
        self.state = Value::Null;
        self.playlists.clear();
        self.password.clear();
        self.busy = false;
        self.status = "Disconnected. Source playback continues independently.".into();
    }
    pub fn deactivate(&mut self) {
        self.restore_pending = true;
        self.auto_reconnect = true;
        if self.selected.is_some()
            || self.subscription.is_some()
            || self.busy
            || !self.password.is_empty()
        {
            self.disconnect();
        }
    }
    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Some(event) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            if event.generation != self.generation {
                continue;
            }
            if !matches!(&event.result, Ok(Reply::State(_))) {
                self.busy = false;
            }
            match event.result {
                Ok(Reply::Hosts(hosts)) => {
                    self.hosts = hosts;
                    self.status = if self.hosts.is_empty() {
                        "No nearby devices found. A confirmed live source exposes Remote unless locally disabled.".into()
                    } else {
                        "Choose a source device or open a server’s full web interface.".into()
                    };
                }
                Ok(Reply::Connected(client, playlists)) => {
                    self.state = Value::Null;
                    self.playlists = playlists;
                    self.status = format!("Subscribing to {}…", client.host.name);
                    let events = self.events.as_ref().unwrap().clone();
                    let generation = self.generation;
                    let revision = self.revision.clone();
                    let context = ctx.clone();
                    let subscribed = crate::remote_subscription::Subscription::start(
                        &client.host.base,
                        &client.password,
                        &client.session,
                        move |result| {
                            if revision.load(Ordering::Acquire) == generation {
                                let _ = events.send(Event {
                                    generation,
                                    result: result.map(Reply::State),
                                });
                                context.request_repaint();
                            }
                        },
                    );
                    match subscribed {
                        Ok(subscription) => {
                            self.selected = Some(client);
                            self.subscription = Some(subscription);
                        }
                        Err(error) => {
                            self.disconnect();
                            self.status = error;
                        }
                    }
                }
                Ok(Reply::State(state)) => {
                    self.state = state;
                    if let Some(client) = &self.selected {
                        self.status = format!("Controlling {} · source events", client.host.name);
                    }
                }
                Ok(Reply::Acknowledged) => {
                    self.status = "Source action accepted. Audio destinations are unchanged.".into()
                }
                Ok(Reply::Open(url)) => {
                    ctx.open_url(egui::OpenUrl::new_tab(url));
                    self.status = "Opened the verified server interface. Playback was kept.".into();
                }
                Err(error) => {
                    if let Some(client) = &self.selected
                        && let Err(status_error) =
                            crate::saved_servers::offline(&client.host.identity)
                    {
                        self.status = status_error;
                    }
                    self.disconnect();
                    self.status = if error.starts_with("Unsupported") {
                        error
                    } else {
                        format!("Disconnected · {error}")
                    };
                }
            }
        }
    }
    fn command(&mut self, command: Value, ctx: &egui::Context) {
        if let Some(client) = self.selected.clone() {
            self.start(Work::Command(client, command), ctx);
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.drain_events(ui.ctx());
        let network = crate::saved_servers::network_version();
        if self.network_version != network {
            self.network_version = network;
            if self.auto_reconnect {
                self.disconnect();
                self.restore_pending = true;
            }
        }
        if self.restore_pending && self.auto_reconnect {
            self.restore_pending = false;
            match crate::saved_servers::selected(amp_core::server_registry::Role::Remote) {
                Ok(Some(server)) if server.kind == "control" => self.start(
                    Work::Connect(
                        Host {
                            name: server.label().into(),
                            base: server.base,
                            identity: server.id,
                            server: false,
                            password_required: server.password_required,
                        },
                        String::new(),
                    ),
                    ui.ctx(),
                ),
                Ok(Some(_)) => {
                    self.status =
                        "Your saved server is listed below. Choose Control or Open server.".into()
                }
                Ok(None) => {}
                Err(error) => self.status = error,
            }
        }
        ui.heading("Remote source controls");
        ui.weak("Control another device’s live Player/DJ source. Audio and Library editing stay on that device.");
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.busy, egui::Button::new("Discover devices"))
                .clicked()
            {
                self.start(Work::Discover, ui.ctx());
            }
            if ui.button("Disconnect").clicked() {
                self.auto_reconnect = false;
                self.disconnect();
            }
        });
        ui.label(&self.status);
        ui.horizontal(|ui| {
            ui.label("Optional source password");
            ui.add(egui::TextEdit::singleline(&mut self.password).password(true));
        });
        if let Ok(hosts) = saved_hosts() {
            self.hosts = hosts;
        }
        for host in self.hosts.clone() {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&host.name);
                    if let Ok(records) = crate::saved_servers::all()
                        && let Some(record) =
                            records.iter().find(|record| record.id == host.identity)
                    {
                        ui.weak(if record.online { "Online" } else { "Offline" });
                        if let Err(error) = crate::saved_servers::manage(ui, record) {
                            self.status = error;
                        }
                    }
                    ui.weak(if host.server {
                        "Server web interface"
                    } else if host.password_required {
                        "Source controls · password required"
                    } else {
                        "Source controls · direct LAN"
                    });
                    if ui
                        .add_enabled(
                            !self.busy,
                            egui::Button::new(if host.server {
                                "Open server"
                            } else {
                                "Control source"
                            }),
                        )
                        .clicked()
                    {
                        self.auto_reconnect = true;
                        let password = if self.address == host.base {
                            self.password.clone()
                        } else {
                            String::new()
                        };
                        if self.address != host.base {
                            self.password.clear();
                        }
                        self.address = host.base.clone();
                        self.disconnect();
                        self.status = format!("Verifying {}…", host.name);
                        self.start(
                            if host.server {
                                Work::Open(host.clone())
                            } else {
                                Work::Connect(host.clone(), password)
                            },
                            ui.ctx(),
                        );
                    }
                });
            });
        }
        egui::CollapsingHeader::new("Connect by address").show(ui, |ui| {
            ui.text_edit_singleline(&mut self.address);
            if ui
                .add_enabled(!self.busy, egui::Button::new("Connect source"))
                .clicked()
            {
                match origin(&self.address) {
                    Ok(base) => {
                        self.auto_reconnect = true;
                        let password = self.password.clone();
                        self.disconnect();
                        self.status = "Verifying selected device…".into();
                        self.start(
                            Work::Connect(
                                Host {
                                    name: "Selected device".into(),
                                    base,
                                    identity: String::new(),
                                    server: false,
                                    password_required: false,
                                },
                                password,
                            ),
                            ui.ctx(),
                        );
                    }
                    Err(error) => self.status = error,
                }
            }
        });
        if self.selected.is_some() && !self.state.is_null() {
            let amp = &self.state["amp"];
            ui.separator();
            ui.strong(format!(
                "Controlling {}",
                self.selected.as_ref().unwrap().host.name
            ));
            ui.strong(amp["current_song"].as_str().unwrap_or("No song selected"));
            ui.label(format!(
                "{} · Playlist: {} · Volume {}%",
                amp["playback_state"].as_str().unwrap_or("Unavailable"),
                amp["playlist"].as_str().unwrap_or("None"),
                (amp["master_level"].as_f64().unwrap_or(0.) * 100.).round()
            ));
            let mut automatic = amp["auto_dj_enabled"].as_bool().unwrap_or(false);
            ui.add_enabled_ui(!self.busy,|ui|{ui.horizontal_wrapped(|ui|{for(text,action)in[("Play","play"),("Pause","pause"),("Next","player_next")]{if ui.button(text).clicked(){self.command(if action=="player_next"{json!({"action":action})}else{json!({"action":action,"deck":"auto"})},ui.ctx());}}if ui.button("Mix now").clicked(){self.command(json!({"action":"mix_next","immediate":true}),ui.ctx());}
if ui.button("Volume −").clicked(){self.command(json!({"action":"adjust_volume","delta":-0.05}),ui.ctx());}
if ui.button("Volume +").clicked(){self.command(json!({"action":"adjust_volume","delta":0.05}),ui.ctx());}});if ui.checkbox(&mut automatic,"Auto Mix").changed(){self.command(json!({"action":"auto_dj","enabled":automatic}),ui.ctx());}egui::ComboBox::from_id_salt("remote-playlist-selection").selected_text("Change playlist…").show_ui(ui,|ui|{for list in self.playlists.clone(){let id=list["id"].as_str().unwrap_or_default();if !id.is_empty()&&ui.button(list["name"].as_str().unwrap_or("Playlist")).clicked(){self.command(if id.starts_with("regular_")||list["kind"]=="regular"{json!({"action":"load_playlist","playlist":id})}else{json!({"action":"load_smart_playlist","playlist":id,"execution":"load_only"})},ui.ctx());ui.close();}}});});
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn origins_reject_credentials_and_untrusted_control_paths() {
        assert_eq!(
            origin("192.168.1.20:8790").unwrap(),
            "http://192.168.1.20:8790"
        );
        for value in [
            "http://user:secret@host:8790",
            "http://host:8790/api/v1/command",
            "http://host:8790/?password=x",
            "javascript:alert(1)",
        ] {
            assert!(origin(value).is_err());
        }
    }
    #[test]
    fn discovered_control_origin_is_derived_from_reply_peer() {
        let value = json!({"protocol":1,"service":"amp-control","session":"phone-session","source_id":"phone-id","port":8790,"name":"Phone","url":"http://evil.example"});
        let host = control_reply(
            &serde_json::to_vec(&value).unwrap(),
            "192.168.1.30:18790".parse().unwrap(),
        )
        .unwrap();
        assert_eq!(host.base, "http://192.168.1.30:8790");
        assert!(
            control_reply(
                &serde_json::to_vec(&value).unwrap(),
                "8.8.8.8:18790".parse().unwrap()
            )
            .is_none()
        );
    }
    #[test]
    fn reopening_remote_restores_the_saved_connection_without_discovery() {
        let mut dashboard = Dashboard {
            restore_pending: false,
            auto_reconnect: false,
            ..Default::default()
        };
        dashboard.deactivate();
        assert!(dashboard.restore_pending);
        assert!(dashboard.auto_reconnect);
        assert!(dashboard.tx.is_none());
        assert!(dashboard.selected.is_none());
    }
    #[test]
    fn advertised_identity_must_match_http_info_before_commands() {
        let restarted = json!({"protocol":1,"service":"amp-control","source_id":"stable-player","session":"new-session"});
        assert_eq!(
            control_info(&restarted, "stable-player").unwrap(),
            "new-session"
        );
        let value = json!({"protocol":1,"service":"amp-control","session":"replacement","source_id":"replacement"});
        assert!(control_info(&value, "original").is_err());
        assert_eq!(control_info(&value, "replacement").unwrap(), "replacement");
    }
}

#[cfg(test)]
mod lease_tests {
    use super::*;
    #[test]
    fn broadcast_lease_starts_only_on_air_and_stops_its_own_listener() {
        let mut l = Lease::default();
        assert_eq!(l.update(false, false), LeaseAction::None);
        assert_eq!(l.update(true, false), LeaseAction::Start);
        assert_eq!(l.update(true, true), LeaseAction::None);
        assert_eq!(l.update(false, true), LeaseAction::Stop);
    }
    #[test]
    fn manually_started_remote_is_kept_after_broadcast_ends() {
        let mut l = Lease::default();
        assert_eq!(l.update(true, true), LeaseAction::None);
        assert_eq!(l.update(false, true), LeaseAction::None);
        assert_eq!(l.update(true, false), LeaseAction::Start);
        l.manual_start();
        assert_eq!(l.update(false, true), LeaseAction::None);
    }
    #[test]
    fn explicit_stop_is_respected_until_locally_allowed() {
        let mut l = Lease::default();
        l.manual_stop();
        assert_eq!(l.update(true, false), LeaseAction::None);
        l.update(false, false);
        assert_eq!(l.update(true, false), LeaseAction::None);
        l.allow(true);
        assert_eq!(l.update(true, false), LeaseAction::Start);
        assert_eq!(l.allow(false), LeaseAction::Stop);
    }
}
