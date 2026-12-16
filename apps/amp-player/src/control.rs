//! Local show-control gateway. The GUI owns performance; disconnecting never touches audio.
use axum::{
    Extension, Json, Router,
    extract::{Query, State, WebSocketUpgrade, ws::Message},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tokio::sync::{oneshot, watch};
const COMMAND_BYTES: usize = 16 * 1024;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Deck {
    #[default]
    Auto,
    A,
    B,
    A1,
    A2,
    A3,
    B1,
    B2,
    B3,
}
impl Deck {
    pub const PHYSICAL: [Self; 6] = [Self::A1, Self::B1, Self::A2, Self::B2, Self::A3, Self::B3];
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Execution {
    #[default]
    LoadOnly,
    PlayNow,
    AutoFade,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    FlagLastTransition {
        #[serde(default)]
        reason: Option<amp_core::transition_report::Reason>,
    },
    SaveMusicScene {
        name: String,
    },
    RecallMusicScene {
        scene: String,
        #[serde(default)]
        execution: Execution,
    },
    HotCue {
        deck: Deck,
        slot: u16,
    },
    DeckFilter {
        deck: Deck,
        value: f32,
    },
    StopSampler {
        side: usize,
        pad: usize,
    },
    GoogleCast {
        operation: crate::google_cast::Operation,
    },
    BroadcastLevel {
        level: f32,
        #[serde(default)]
        muted: bool,
    },
    DeckKeyLock {
        deck: Deck,
        enabled: bool,
    },
    SelectLive {
        deck: Deck,
    },
    AssignCrossfadePair {
        a: Deck,
        b: Deck,
    },
    MasterClock {
        bpm: f32,
        quantization: u32,
    },
    DeckSync {
        deck: Deck,
        enabled: bool,
    },
    DeckLoop {
        deck: Deck,
        enabled: bool,
        #[serde(default = "four_beats")]
        beats: u32,
    },
    DeckGain {
        deck: Deck,
        value: f32,
    },
    DeckStems {
        deck: Deck,
        levels: [f32; 3],
    },
    CrossfadeDuration {
        seconds: f32,
    },
    QuantizedLaunch {
        deck: Deck,
    },
    StopAllDecks,
    StopPlayer,
    EmergencyMute,
    StopSamplers {
        #[serde(default)]
        side: Option<usize>,
    },

    TransitionSettings {
        enabled: bool,
        techniques: [bool; 6],
        every: u32,
        #[serde(default)]
        loop_build: Option<bool>,
        #[serde(default)]
        stem_swap: Option<bool>,
    },
    RequestSong {
        song: String,
        within: u32,
    },
    CallSong {
        song: String,
        #[serde(default)]
        cue: Option<String>,
        #[serde(default)]
        deck: Deck,
        #[serde(default)]
        execution: Execution,
    },
    StartLiveBroadcast {
        #[serde(default)]
        player_only: bool,
        address: String,
        #[serde(default)]
        password: String,
    },
    StopLiveBroadcast,
    AdjustVolume {
        delta: f32,
    },
    SeekRelative {
        #[serde(default)]
        deck: Deck,
        seconds: f64,
    },
    Previous,
    PlayerNext,
    PlayerOptions {
        #[serde(default)]
        shuffle: Option<bool>,
        #[serde(default)]
        repeat: Option<bool>,
    },
    LoadPlaylist {
        playlist: String,
    },
    PreloadNext,
    NextSong {
        #[serde(default)]
        immediate: bool,
    },
    SmartShuffle,
    Play {
        #[serde(default)]
        deck: Deck,
    },
    Pause {
        #[serde(default)]
        deck: Deck,
    },
    Stop {
        #[serde(default)]
        deck: Deck,
    },
    RestartCue {
        #[serde(default)]
        deck: Deck,
        #[serde(default)]
        cue: Option<String>,
    },
    Fade {
        #[serde(default)]
        deck: Deck,
        #[serde(default)]
        master: bool,
        target: f32,
        seconds: f32,
        #[serde(default)]
        stop_after: bool,
    },
    MarkContent {
        deck: Deck,
        value: amp_core::content_advisory::Classification,
        expected: String,
    },
    AutoFade,
    AutoCrossfade {
        enabled: bool,
    },
    MixNext {
        #[serde(default)]
        immediate: bool,
    },
    Duck {
        #[serde(default = "duck_level")]
        level: f32,
        #[serde(default = "fade_seconds")]
        seconds: f32,
    },
    Restore {
        #[serde(default = "fade_seconds")]
        seconds: f32,
    },
    LoadSmartPlaylist {
        playlist: String,
        #[serde(default)]
        execution: Execution,
        #[serde(default)]
        style: Option<amp_core::show::Style>,
        #[serde(default)]
        energy: Option<f64>,
    },
    Recognition {
        #[serde(default)]
        playlist: Option<String>,
        #[serde(default)]
        recipient: Option<String>,
        #[serde(default)]
        team: Option<String>,
        #[serde(default)]
        milestone: Option<String>,
        #[serde(default)]
        song: Option<String>,
        #[serde(default)]
        cue: Option<String>,
        #[serde(default)]
        execution: Execution,
    },
    SetStyle {
        style: amp_core::show::Style,
    },
    SetEnergy {
        target: f64,
    },
    EnergyStep {
        delta: f64,
    },
    Progression {
        target: f64,
        transitions: u32,
        #[serde(default = "yes")]
        hold: bool,
    },
    CancelProgression,
    ReverseProgression,
    HoldEnergy,
    AutoDj {
        enabled: bool,
    },
    AutoDjPause {
        paused: bool,
    },
    ManualLock {
        enabled: bool,
    },
    SetCrossfader {
        value: f32,
    },
    Sampler {
        pad: usize,
    },
    CueDeck {
        side: usize,
        operation: crate::side_deck::Operation,
    },
    SideSampler {
        side: usize,
        pad: usize,
    },
}
fn four_beats() -> u32 {
    4
}
fn yes() -> bool {
    true
}
fn duck_level() -> f32 {
    0.2
}
fn fade_seconds() -> f32 {
    1.
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    pub id: String,
    #[serde(flatten)]
    pub command: Action,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reply {
    pub id: String,
    pub ok: bool,
    pub status: String,
    pub error: Option<String>,
}
pub struct Envelope {
    pub request: Request,
    pub reply: oneshot::Sender<Reply>,
    pub deadline: Instant,
}
struct Entry {
    body: String,
    result: watch::Receiver<Option<Reply>>,
}
struct Cache {
    entries: HashMap<String, Entry>,
    order: VecDeque<String>,
}
struct Shared {
    commands: mpsc::SyncSender<Envelope>,
    snapshot: watch::Sender<Value>,
    shutdown_events: watch::Sender<bool>,
    catalog: Mutex<Value>,
    cache: Mutex<Cache>,
    password: Option<String>,
    paired_lan: bool,
    ctx: eframe::egui::Context,
    shutdown: Arc<AtomicBool>,
    session: String,
    source_id: String,
    name: String,
    discovery_ready: AtomicBool,
}
pub struct Control {
    pub commands: mpsc::Receiver<Envelope>,
    shared: Arc<Shared>,
    shutdown: Arc<AtomicBool>,
    pub address: String,
}
impl Drop for Control {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        self.shared.shutdown_events.send_replace(true);
    }
}
impl Control {
    pub(super) fn context(&self) -> eframe::egui::Context {
        self.shared.ctx.clone()
    }
    pub(super) fn session(&self) -> &str {
        &self.shared.session
    }
    pub fn start(
        ctx: &eframe::egui::Context,
        address: &str,
        password: Option<String>,
    ) -> Result<Self, String> {
        let listener = std::net::TcpListener::bind(address).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let bound = listener.local_addr().map_err(|e| e.to_string())?;
        let address = bound.to_string();
        let paired_lan = password.is_none() && !bound.ip().is_loopback();
        let (tx, rx) = mpsc::sync_channel(32);
        let (snapshot, _) =
            watch::channel(json!({"amp":{"connected":true,"playback_state":"stopped"}}));
        let shutdown = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared {
            commands: tx,
            snapshot,
            shutdown_events: watch::channel(false).0,
            catalog: Mutex::new(json!({"songs":[],"playlists":[]})),
            cache: Mutex::new(Cache {
                entries: HashMap::new(),
                order: VecDeque::new(),
            }),
            password,
            paired_lan,
            ctx: ctx.clone(),
            shutdown: shutdown.clone(),
            session: amp_core::coordination::token(),
            source_id: amp_core::coordination::device_id()?,
            name: local_name(),
            discovery_ready: AtomicBool::new(false),
        });
        let discovery = shared.clone();
        let local = listener.local_addr().map_err(|e| e.to_string())?;
        if !local.ip().is_loopback() && local.is_ipv4() {
            std::thread::spawn(move || {
                let mut bound = None;
                for _ in 0..20 {
                    match std::net::UdpSocket::bind("0.0.0.0:18790") {
                        Ok(socket) => {
                            bound = Some(socket);
                            break;
                        }
                        Err(_) if !discovery.shutdown.load(Ordering::Relaxed) => {
                            std::thread::sleep(Duration::from_millis(50))
                        }
                        Err(_) => return,
                    }
                }
                let Some(socket) = bound else { return };
                discovery.discovery_ready.store(true, Ordering::Relaxed);
                let _ = socket.set_read_timeout(Some(Duration::from_millis(50)));
                let mut packet = [0u8; 128];
                let mut window = Instant::now();
                let mut replies = 0;
                while !discovery.shutdown.load(Ordering::Relaxed) {
                    if window.elapsed() > Duration::from_secs(1) {
                        window = Instant::now();
                        replies = 0;
                    }
                    if let Ok((n, peer)) = socket.recv_from(&mut packet) {
                        let local_peer = match peer.ip() {
                            std::net::IpAddr::V4(ip) => {
                                ip.is_private() || ip.is_loopback() || ip.is_link_local()
                            }
                            _ => false,
                        };
                        if local_peer
                            && &packet[..n] == b"AMPVERSE_CONTROL_DISCOVER_V1"
                            && replies < 20
                        {
                            let reply = json!({"protocol":1,"service":"amp-control","name":discovery.name,"port":local.port(),"session":discovery.session,"source_id":discovery.source_id,"password_required":discovery.password.is_some()});
                            let _ = socket.send_to(reply.to_string().as_bytes(), peer);
                            replies += 1;
                        }
                    }
                }
            });
        }
        let mut stopped = shared.shutdown_events.subscribe();
        let server = shared.clone();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("Show control runtime");
            runtime.block_on(async move {
                let router = Router::new()
                    .route("/", get(request_page))
                    .route("/remote", get(remote_page))
                    .route("/remote.js", get(remote_script))
                    .route(
                        "/dj-requests.js",
                        get(|| async {
                            (
                                [("content-type", "text/javascript; charset=utf-8")],
                                include_str!("../../../assets/web/dj-requests.js"),
                            )
                        }),
                    )
                    .route("/requests", get(request_page))
                    .route("/requests.js", get(request_script))
                    .route("/api/v1/request-songs", get(request_songs))
                    .route("/api/v1/info", get(info))
                    .route("/api/v1/identity", get(identity))
                    .route("/api/v1/state", get(state))
                    .route("/api/v1/catalog", get(catalog))
                    .route("/api/v1/playlists", get(playlists))
                    .route("/api/v1/resources", get(resources))
                    .route("/api/v1/resources/playlists", get(resource_playlists))
                    .route("/api/v1/resources/scenes", get(resource_scenes))
                    .route(
                        "/api/v1/command",
                        post(command).layer(axum::extract::DefaultBodyLimit::max(COMMAND_BYTES)),
                    )
                    .route("/api/v1/events", get(events))
                    .with_state(server.clone())
                    .layer(axum::middleware::from_fn_with_state(
                        server,
                        require_paired_lan,
                    ))
                    .layer(axum::middleware::from_fn(local_host_only));
                if let Ok(listener) = tokio::net::TcpListener::from_std(listener) {
                    let _ = axum::serve(listener, router)
                        .with_graceful_shutdown(async move {
                            let shutting_down = *stopped.borrow();
                            if !shutting_down {
                                let _ = stopped.changed().await;
                            }
                        })
                        .await;
                }
            });
        });
        Ok(Self {
            commands: rx,
            shared,
            shutdown,
            address,
        })
    }
    pub fn publish(&self, mut value: Value) -> bool {
        self.shared.snapshot.send_if_modified(|current| {
            if semantic_snapshot(current) == semantic_snapshot(&value) {
                return false;
            }
            value["clock"]["anchor_unix_ms"] = json!(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64
            );
            *current = value;
            true
        })
    }
    pub fn catalog_sink(&self) -> impl FnOnce(Value) + Send + 'static {
        let shared = self.shared.clone();
        move |value| {
            if !shared.shutdown.load(Ordering::Relaxed)
                && let Ok(mut catalog) = shared.catalog.lock()
            {
                *catalog = value;
            }
        }
    }
    pub fn catalog(&self, value: Value) {
        if let Ok(mut c) = self.shared.catalog.lock() {
            *c = value;
        }
    }
}
fn local_name() -> String {
    let host = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    let name = host
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect::<String>();
    if name.is_empty() || name.contains("://") {
        "AMP Verse computer".into()
    } else {
        name
    }
}
fn protocol(s: &Shared) -> Value {
    json!({"protocol":1,"service":"amp-control","name":s.name,"session":s.session,"source_id":s.source_id,"password_required":s.password.is_some(),"discovery_available":s.discovery_ready.load(Ordering::Relaxed),"capabilities":["player","dj","catalog","websocket","energy","progression","song_requests","samplers","six_decks","master_clock","scoped_resources","state_events_v1"]})
}
/// Natural elapsed clocks are local render anchors, not network source events.
fn semantic_snapshot(value: &Value) -> Value {
    fn clean(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                for key in [
                    "position",
                    "remaining",
                    "remaining_time",
                    "position_ms",
                    "anchor_monotonic_ms",
                    "anchor_unix_ms",
                    "sample_frames",
                    "beat",
                    "fade_progress",
                    "current_energy",
                ] {
                    fields.remove(key);
                }
                for value in fields.values_mut() {
                    clean(value);
                }
            }
            Value::Array(values) => {
                for value in values {
                    clean(value);
                }
            }
            _ => (),
        }
    }
    let mut value = value.clone();
    if value["amp"]["fade_state"] == "running"
        && let Some(amp) = value["amp"].as_object_mut()
    {
        amp.remove("crossfader");
    }
    clean(&mut value);
    if value["clock"]
        .as_object()
        .is_some_and(|clock| clock.is_empty())
        && let Some(root) = value.as_object_mut()
    {
        root.remove("clock");
    }
    value
}
fn snapshot(s: &Shared) -> Value {
    let mut value = s.snapshot.borrow().clone();
    value["control"] = protocol(s);
    value
}
async fn info(State(s): State<Arc<Shared>>, h: HeaderMap) -> axum::response::Response {
    if !authorized(&s, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(protocol(&s)).into_response()
}
// Same public identity as LAN discovery; no state, library or control access.
async fn identity(State(s): State<Arc<Shared>>, h: HeaderMap) -> axum::response::Response {
    if h.contains_key("origin") || h.get("sec-fetch-site").is_some_and(|v| v != "none") {
        return StatusCode::FORBIDDEN.into_response();
    }
    Json(protocol(&s)).into_response()
}
/// Rejects browser requests addressed to an internet domain (DNS rebinding).
async fn local_host_only(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let headers = request.headers();
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let host = header("host").or_else(|| request.uri().authority().map(|a| a.to_string()));
    if amp_core::local_host::from_browser(header)
        && host.is_some_and(|host| !amp_core::local_host::is_local(&host))
    {
        return axum::http::StatusCode::MISDIRECTED_REQUEST.into_response();
    }
    next.run(request).await
}
async fn require_paired_lan(
    State(s): State<Arc<Shared>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let path = request.uri().path();
    if !s.paired_lan || !path.starts_with("/api/v1/") || path == "/api/v1/identity" {
        return next.run(request).await;
    }
    if !request
        .headers()
        .contains_key(amp_core::device_auth::DEVICE)
    {
        return pairing_required();
    }
    let session = if path == "/api/v1/info" {
        String::new()
    } else if request
        .headers()
        .get("x-amp-session")
        .and_then(|value| value.to_str().ok())
        == Some(s.session.as_str())
    {
        s.session.clone()
    } else {
        return pairing_required();
    };
    let (mut parts, body) = request.into_parts();
    let bytes = match tokio::time::timeout(
        Duration::from_secs(1),
        axum::body::to_bytes(body, COMMAND_BYTES),
    )
    .await
    {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(_)) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
        Err(_) => return StatusCode::REQUEST_TIMEOUT.into_response(),
    };
    let headers = parts.headers.clone();
    let method = parts.method.clone();
    let target = parts.uri.clone();
    let signed_body = bytes.clone();
    let peer = peer_check(move || {
        crate::remote_peer_trust::authorize(
            &headers,
            method.as_str(),
            target.path_and_query()?.as_str(),
            &session,
            &signed_body,
        )
    })
    .await
    .flatten();
    let Some(peer) = peer else {
        return pairing_required();
    };
    parts.extensions.insert(peer);
    next.run(axum::http::Request::from_parts(
        parts,
        axum::body::Body::from(bytes),
    ))
    .await
}

async fn peer_check<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    static CHECKS: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    let admission = CHECKS
        .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(4)))
        .clone()
        .try_acquire_owned()
        .ok()?;
    tokio::task::spawn_blocking(move || {
        let _admission = admission;
        work()
    })
    .await
    .ok()
}

fn pairing_required() -> axum::response::Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({"error":"Pair both devices with the same server to use Remote."})),
    )
        .into_response()
}

fn authorized(s: &Shared, h: &HeaderMap) -> bool {
    if h.get("x-amp-session")
        .is_some_and(|value| value.to_str().ok() != Some(s.session.as_str()))
    {
        return false;
    }

    if h.get("sec-fetch-site")
        .is_some_and(|v| v != "same-origin" && v != "none")
    {
        return false;
    }
    if let Some(origin) = h.get("origin") {
        let host = h.get("host").and_then(|v| v.to_str().ok()).unwrap_or("");
        if origin.to_str().ok() != Some(&format!("http://{host}")) {
            return false;
        }
    }
    s.password.as_ref().is_none_or(|p| {
        h.get("x-amp-password")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|provided| amp_core::credential::matches(p, provided))
    })
}
async fn request_page() -> axum::response::Html<&'static str> {
    axum::response::Html(include_str!("../web/requests.html"))
}
async fn remote_page() -> axum::response::Html<&'static str> {
    axum::response::Html(include_str!("../web/remote.html"))
}
async fn remote_script() -> impl IntoResponse {
    (
        [("content-type", "text/javascript; charset=utf-8")],
        include_str!("../web/remote.js"),
    )
}
async fn request_script() -> impl IntoResponse {
    (
        [("content-type", "text/javascript; charset=utf-8")],
        include_str!("../web/requests.js"),
    )
}
async fn request_songs(State(s): State<Arc<Shared>>, h: HeaderMap) -> axum::response::Response {
    if !authorized(&s, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let songs = s
        .catalog
        .lock()
        .ok()
        .and_then(|catalog| {
            catalog["songs"].as_array().map(|songs| {
                songs
                    .iter()
                    .filter_map(|song| {
                        let mut compact =
                            json!({"id":song["id"].as_str()?,"title":song["title"].as_str()?});
                        for field in ["artist", "album"] {
                            if let Some(value) = song[field]
                                .as_str()
                                .filter(|value| !value.trim().is_empty())
                            {
                                compact[field] = json!(value);
                            }
                        }
                        Some(compact)
                    })
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default();
    Json(json!({"session":s.session,"songs":songs})).into_response()
}
async fn state(State(s): State<Arc<Shared>>, h: HeaderMap) -> axum::response::Response {
    if !authorized(&s, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(snapshot(&s)).into_response()
}
async fn catalog(State(s): State<Arc<Shared>>, h: HeaderMap) -> axum::response::Response {
    if !authorized(&s, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(s.catalog.lock().map(|v| v.clone()).unwrap_or(Value::Null)).into_response()
}
fn playlist_summaries(catalog: &Value) -> Vec<Value> {
    [("playlists", "smart"), ("regular_playlists", "playlist")]
        .into_iter()
        .flat_map(|(key, kind)| {
            catalog[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(move |p| {
                    Some(json!({"id":p["id"].as_str()?,"name":p["name"].as_str()?,"kind":kind}))
                })
        })
        .collect()
}
#[cfg(test)]
#[test]
fn remote_playlist_names_do_not_include_library_or_rules() {
    let catalog = json!({"songs":vec![json!({"title":"Song","cues":[1,2,3]});14000],"playlists":[{"id":"smart","name":"Rock","source_folders":["private"],"tracks":vec!["song";14000]}],"regular_playlists":[{"id":"regular_one","name":"Party"}]});
    let lists = playlist_summaries(&catalog);
    assert_eq!(
        lists,
        vec![
            json!({"id":"smart","name":"Rock","kind":"smart"}),
            json!({"id":"regular_one","name":"Party","kind":"playlist"})
        ]
    );
    assert!(serde_json::to_vec(&lists).unwrap().len() < 256);
}
async fn playlists(State(s): State<Arc<Shared>>, h: HeaderMap) -> axum::response::Response {
    if !authorized(&s, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let lists = s
        .catalog
        .lock()
        .map(|c| playlist_summaries(&c))
        .unwrap_or_default();
    Json(json!({"playlists":lists,"session":s.session})).into_response()
}
async fn resources(
    State(s): State<Arc<Shared>>,
    h: HeaderMap,
    Query(query): Query<crate::resources::Query>,
) -> axum::response::Response {
    if !authorized(&s, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let result = s
        .catalog
        .lock()
        .map_err(|_| "Catalog temporarily unavailable".to_string())
        .and_then(|c| crate::resources::page(&c, &query));
    match result {
        Ok(mut value) => {
            value["session"] = json!(s.session);
            Json(value).into_response()
        }
        Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error}))).into_response(),
    }
}
async fn resource_scenes(State(s): State<Arc<Shared>>, h: HeaderMap) -> axum::response::Response {
    if !authorized(&s, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let scenes = s
        .catalog
        .lock()
        .ok()
        .and_then(|c| c["scenes"].as_array().cloned())
        .unwrap_or_default();
    Json(json!({"scenes":scenes,"session":s.session})).into_response()
}
async fn resource_playlists(
    State(s): State<Arc<Shared>>,
    h: HeaderMap,
) -> axum::response::Response {
    if !authorized(&s, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let lists: Vec<Value> = s
        .catalog
        .lock()
        .ok()
        .and_then(|c| c["resource_playlists"].as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p["available"] == true)
        .map(|mut p| {
            p.as_object_mut().unwrap().remove("tracks");
            p
        })
        .collect();
    Json(json!({"playlists":lists,"session":s.session})).into_response()
}
fn event_token(value: &str) -> Option<String> {
    if value.len() > 1024 || !value.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..value.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(value.get(at..at + 2)?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    String::from_utf8(bytes).ok()
}
async fn send_source_event(
    socket: &mut axum::extract::ws::WebSocket,
    message: Message,
    stopped: &mut watch::Receiver<bool>,
) -> bool {
    tokio::select! {_=stopped.changed()=>false,result=socket.send(message)=>result.is_ok()}
}
async fn events(
    State(s): State<Arc<Shared>>,
    peer: Option<Extension<crate::remote_peer_trust::Peer>>,
    mut h: HeaderMap,
    ws: WebSocketUpgrade,
) -> axum::response::Response {
    if let Some(protocols) = h
        .get("sec-websocket-protocol")
        .and_then(|value| value.to_str().ok())
    {
        let tokens = protocols.split(',').map(str::trim).collect::<Vec<_>>();
        if tokens.len() != 3 || tokens[0] != "amp-control-v1" {
            return StatusCode::BAD_REQUEST.into_response();
        }
        let Some(session) = tokens[1].strip_prefix("amp-session-").and_then(event_token) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let Some(password) = tokens[2]
            .strip_prefix("amp-password-")
            .and_then(event_token)
        else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let Ok(session) = axum::http::HeaderValue::from_str(&session) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let Ok(password) = axum::http::HeaderValue::from_str(&password) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        h.insert("x-amp-session", session);
        h.insert("x-amp-password", password);
    }
    if h.get("x-amp-session").and_then(|value| value.to_str().ok()) != Some(s.session.as_str()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !authorized(&s, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if s.shutdown.load(Ordering::Relaxed) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    ws.protocols(["amp-control-v1"]).on_upgrade(move|mut socket|async move{
        let mut states=s.snapshot.subscribe();let mut stopped=s.shutdown_events.subscribe();
        if *stopped.borrow() {return;}
        let mut initial=states.borrow_and_update().clone();initial["control"]=protocol(&s);if !send_source_event(&mut socket,Message::Text(initial.to_string().into()),&mut stopped).await{return;}
        loop {
            tokio::select! {
                _=stopped.changed()=>break,
                changed=states.changed()=>{
                    if changed.is_err(){break;}
                    if let Some(Extension(peer)) = peer.clone()
                        && peer_check(move || peer.still_allowed()).await != Some(true)
                    {
                        break;
                    }
                    let mut value=states.borrow_and_update().clone();value["control"]=protocol(&s);
                    if !send_source_event(&mut socket,Message::Text(value.to_string().into()),&mut stopped).await{break;}
                },
                message=socket.recv()=>{match message{Some(Ok(Message::Ping(value)))=>{if !send_source_event(&mut socket,Message::Pong(value),&mut stopped).await{break;}},Some(Ok(Message::Pong(_)))=>(),_=>break}},
            }
        }
    }).into_response()
}
fn command_body(request: &Request) -> Option<String> {
    let body = serde_json::to_string(request).ok()?;
    (body.len() <= COMMAND_BYTES).then_some(body)
}
async fn command(
    State(s): State<Arc<Shared>>,
    h: HeaderMap,
    Json(request): Json<Request>,
) -> axum::response::Response {
    if !authorized(&s, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if request.id.is_empty() || request.id.len() > 128 {
        return (
            StatusCode::BAD_REQUEST,
            "A request id of 1–128 bytes is required",
        )
            .into_response();
    }
    let Some(body) = command_body(&request) else {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            "Control command exceeds its size limit",
        )
            .into_response();
    };
    let mut receiver = {
        let mut cache = match s.cache.lock() {
            Ok(c) => c,
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };
        if let Some(entry) = cache.entries.get(&request.id) {
            if entry.body != body {
                return (
                    StatusCode::CONFLICT,
                    "Request id reused with different command",
                )
                    .into_response();
            }
            entry.result.clone()
        } else {
            if cache.order.len() >= 512 {
                let old = cache.order.front().cloned().unwrap();
                if cache
                    .entries
                    .get(&old)
                    .is_some_and(|e| e.result.borrow().is_none())
                {
                    return (StatusCode::SERVICE_UNAVAILABLE, "Command history is busy")
                        .into_response();
                }
                cache.order.pop_front();
                cache.entries.remove(&old);
            }
            let (result, receiver) = watch::channel(None);
            let id = request.id.clone();
            cache.order.push_back(id.clone());
            cache.entries.insert(
                id.clone(),
                Entry {
                    body,
                    result: receiver.clone(),
                },
            );
            let (reply, answer) = oneshot::channel();
            let sent = s.commands.try_send(Envelope {
                request,
                reply,
                deadline: Instant::now() + Duration::from_secs(4),
            });
            if sent.is_err() {
                result.send_replace(Some(Reply {
                    id,
                    ok: false,
                    status: "rejected".into(),
                    error: Some("Engine command queue is busy".into()),
                }));
            } else {
                s.ctx.request_repaint();
                tokio::spawn(async move {
                    let response = match tokio::time::timeout(Duration::from_secs(5), answer).await
                    {
                        Ok(Ok(v)) => v,
                        _ => Reply {
                            id,
                            ok: false,
                            status: "expired".into(),
                            error: Some(
                                "Engine did not process the command before its deadline".into(),
                            ),
                        },
                    };
                    result.send_replace(Some(response));
                });
            }
            receiver
        }
    };
    loop {
        let response = receiver.borrow().clone();
        if let Some(response) = response {
            let status = if response.ok {
                StatusCode::OK
            } else {
                StatusCode::CONFLICT
            };
            return (status, Json(response)).into_response();
        }
        if receiver.changed().await.is_err() {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_cache_admission_bounds_bytes_without_changing_normal_requests() {
        let mut request = Request {
            id: "request".into(),
            command: Action::SaveMusicScene {
                name: "Meeting".into(),
            },
        };
        assert_eq!(
            command_body(&request).unwrap(),
            serde_json::to_string(&request).unwrap()
        );
        request.command = Action::SaveMusicScene {
            name: "x".repeat(COMMAND_BYTES),
        };
        assert!(command_body(&request).is_none());
    }
    #[test]
    fn source_events_are_idle_until_one_semantic_intent_changes_and_close_without_retry() {
        let control =
            Control::start(&eframe::egui::Context::default(), "127.0.0.1:0", None).unwrap();
        let snapshot = |intent, position| json!({"amp":{"playback_state":"playing","position":position},"source_intents":[intent],"clock":{"sample_frames":position}});
        assert!(control.publish(snapshot(0, 0)));
        let (tx, rx) = std::sync::mpsc::channel();
        let subscription = crate::remote_subscription::Subscription::start(
            &format!("http://{}", control.address),
            "",
            &control.shared.session,
            move |value| {
                let _ = tx.send(value);
            },
        )
        .unwrap();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap().unwrap()["source_intents"][0],
            0
        );
        assert!(matches!(
            rx.recv_timeout(Duration::from_millis(100)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
        assert!(!control.publish(snapshot(0, 10)));
        assert!(matches!(
            rx.recv_timeout(Duration::from_millis(100)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
        assert!(control.publish(snapshot(1, 10)));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(1)).unwrap().unwrap()["source_intents"][0],
            1
        );
        assert!(matches!(
            rx.recv_timeout(Duration::from_millis(100)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
        drop(control);
        assert!(rx.recv_timeout(Duration::from_secs(1)).unwrap().is_err());
        assert!(matches!(
            rx.recv_timeout(Duration::from_millis(100)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        ));
        drop(subscription);
    }
    #[test]
    fn browser_subscription_tokens_are_bounded_header_credentials_not_urls() {
        assert_eq!(event_token("73657373696f6e").as_deref(), Some("session"));
        assert_eq!(event_token("").as_deref(), Some(""));
        assert!(event_token("bad").is_none());
        assert!(event_token("zz").is_none());
    }
    #[test]
    fn six_deck_and_cast_commands_have_round_trip_contracts() {
        for value in [
            json!({"action":"google_cast","operation":{"operation":"discover"}}),
            json!({"action":"google_cast","operation":{"operation":"start","receiver":"speaker-id","address":"127.0.0.1:8787"}}),
            json!({"action":"google_cast","operation":{"operation":"volume","level":0.3,"muted":false}}),
            json!({"action":"deck_key_lock","deck":"b3","enabled":true}),
            json!({"action":"deck_stems","deck":"a2","levels":[0,1,1]}),
        ] {
            let action: Action = serde_json::from_value(value).unwrap();
            let encoded = serde_json::to_value(action).unwrap();
            serde_json::from_value::<Action>(encoded).unwrap();
        }
    }
    #[test]
    fn auxiliary_commands_preserve_existing_protocol() {
        let request: Request = serde_json::from_value(
            json!({"id":"cue","action":"cue_deck","side":1,"operation":{"operation":"seek","seconds":12.5}}),
        )
        .unwrap();
        assert!(
            matches!(request.command, Action::CueDeck { side:1, operation:crate::side_deck::Operation::Seek {seconds} } if seconds == 12.5)
        );
        let request: Request =
            serde_json::from_value(json!({"id":"pad","action":"side_sampler","side":1,"pad":9}))
                .unwrap();
        assert!(matches!(
            request.command,
            Action::SideSampler { side: 1, pad: 9 }
        ));
    }
    #[test]
    fn load_only_is_default_and_actions_validate() {
        let r: Request =
            serde_json::from_value(json!({"id":"one","action":"call_song","song":"a"})).unwrap();
        assert!(matches!(
            r.command,
            Action::CallSong {
                execution: Execution::LoadOnly,
                deck: Deck::Auto,
                ..
            }
        ));
        assert!(serde_json::from_value::<Request>(json!({"id":"x","action":"invented"})).is_err());
    }
    #[test]
    fn web_request_page_uses_authenticated_compact_catalog_and_current_dj_queue() {
        let control = Control::start(
            &eframe::egui::Context::default(),
            "127.0.0.1:0",
            Some("secret".into()),
        )
        .unwrap();
        control.catalog(json!({"songs":[{"id":"song-one","title":"A song","path":"private/path.mp3","cues":[1,2]},{"id":"tagged-song","title":"Tagged song","artist":"Known artist","album":"Known album","path":"private/other.mp3"}]}));
        let base = format!("http://{}", control.address);
        let html = ureq::get(&format!("{base}/requests"))
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        assert!(html.contains("id=\"search\""));
        let remote = ureq::get(&format!("{base}/remote"))
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        assert!(remote.contains("/remote.js") && remote.contains("id=\"auto\""));
        let script = ureq::get(&format!("{base}/remote.js"))
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        assert!(script.contains("x-amp-session"));
        assert!(ureq::get(&format!("{base}/api/v1/state")).call().is_err());
        assert!(
            ureq::get(&format!("{base}/api/v1/request-songs"))
                .call()
                .is_err()
        );
        let info: Value = ureq::get(&format!("{base}/api/v1/info"))
            .header("x-amp-password", "secret")
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        let session = info["session"].as_str().unwrap();
        let catalog: Value = ureq::get(&format!("{base}/api/v1/request-songs"))
            .header("x-amp-password", "secret")
            .header("x-amp-session", session)
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(
            catalog["songs"],
            json!([{"id":"song-one","title":"A song"},{"id":"tagged-song","title":"Tagged song","artist":"Known artist","album":"Known album"}])
        );
        assert_eq!(catalog["session"], session);
        assert!(
            ureq::get(&format!("{base}/api/v1/request-songs"))
                .header("x-amp-password", "secret")
                .header("x-amp-session", "stale")
                .call()
                .is_err()
        );
        let worker = std::thread::spawn(move || {
            let envelope = control
                .commands
                .recv_timeout(Duration::from_secs(3))
                .unwrap();
            assert!(
                matches!(&envelope.request.command,Action::RequestSong { song, within:3 } if song=="song-one")
            );
            envelope
                .reply
                .send(Reply {
                    id: envelope.request.id,
                    ok: true,
                    status: "accepted".into(),
                    error: None,
                })
                .unwrap();
            std::thread::sleep(Duration::from_millis(50));
        });
        let reply:Value=ureq::post(&format!("{base}/api/v1/command")).header("x-amp-password","secret").header("x-amp-session",session).send_json(json!({"id":"web-request-test","action":"request_song","song":"song-one","within":3})).unwrap().body_mut().read_json().unwrap();
        assert_eq!(reply["ok"], true);
        worker.join().unwrap();
    }
    #[test]
    fn retries_return_same_reply_without_replaying() {
        let ctx = eframe::egui::Context::default();
        let control = Control::start(&ctx, "127.0.0.1:0", Some("secret".into())).unwrap();
        let address = control.address.clone();
        let worker = std::thread::spawn(move || {
            let envelope = control
                .commands
                .recv_timeout(Duration::from_secs(3))
                .unwrap();
            let id = envelope.request.id.clone();
            envelope
                .reply
                .send(Reply {
                    id,
                    ok: true,
                    status: "accepted".into(),
                    error: None,
                })
                .unwrap();
            std::thread::sleep(Duration::from_millis(200));
            assert!(control.commands.try_recv().is_err());
        });
        let request = json!({"id":"unique-press","action":"pause"});
        for _ in 0..2 {
            let v: Value = ureq::post(&format!("http://{address}/api/v1/command"))
                .header("x-amp-password", "secret")
                .send_json(&request)
                .unwrap()
                .body_mut()
                .read_json()
                .unwrap();
            assert_eq!(v["ok"], true);
        }
        assert!(
            ureq::get(&format!("http://{address}/api/v1/state"))
                .call()
                .is_err()
        );
        worker.join().unwrap();
    }
    #[test]
    fn password_free_lan_listeners_require_pairing_for_control() {
        let control = Control::start(&eframe::egui::Context::default(), "0.0.0.0:0", None).unwrap();
        let bound: std::net::SocketAddr = control.address.parse().unwrap();
        let base = format!("http://127.0.0.1:{}", bound.port());
        let identity: Value = ureq::get(format!("{base}/api/v1/identity"))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert!(identity["session"].is_string());
        assert!(matches!(
            ureq::post(format!("{base}/api/v1/command"))
                .header("x-amp-session", identity["session"].as_str().unwrap())
                .send_json(json!({"id":"unpaired-test","action":"pause"})),
            Err(ureq::Error::StatusCode(403))
        ));
        assert!(control.commands.try_recv().is_err());
    }

    #[test]
    fn authenticated_protocol_identifies_session_and_rejects_stale_target() {
        let control = Control::start(
            &eframe::egui::Context::default(),
            "127.0.0.1:0",
            Some("secret".into()),
        )
        .unwrap();
        let base = format!("http://{}", control.address);
        assert!(ureq::get(format!("{base}/api/v1/info")).call().is_err());
        let value: Value = ureq::get(format!("{base}/api/v1/info"))
            .header("x-amp-password", "secret")
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(value["protocol"], 1);
        assert_eq!(value["service"], "amp-control");
        assert!(!value["session"].as_str().unwrap().is_empty());
        assert!(
            ureq::get(format!("{base}/api/v1/state"))
                .header("x-amp-password", "secret")
                .header("x-amp-session", "stale-session")
                .call()
                .is_err()
        );
        let state: Value = ureq::get(format!("{base}/api/v1/state"))
            .header("x-amp-password", "secret")
            .header("x-amp-session", value["session"].as_str().unwrap())
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(state["control"]["session"], value["session"]);
    }
    #[test]
    fn source_events_identity_survives_restart_while_command_session_changes() {
        let first = Control::start(
            &eframe::egui::Context::default(),
            "127.0.0.1:0",
            Some("local-test-password".into()),
        )
        .unwrap();
        let identity: Value = ureq::get(format!("http://{}/api/v1/identity", first.address))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(identity["name"], local_name());
        assert!(!identity["source_id"].as_str().unwrap().is_empty());
        assert!(first.commands.try_recv().is_err());
        let second = Control::start(
            &eframe::egui::Context::default(),
            "127.0.0.1:0",
            Some("local-test-password".into()),
        )
        .unwrap();
        let restarted: Value = ureq::get(format!("http://{}/api/v1/identity", second.address))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(identity["source_id"], restarted["source_id"]);
        assert_ne!(identity["session"], restarted["session"]);
        assert!(second.commands.try_recv().is_err());
        assert!(
            ureq::get(format!("http://{}/api/v1/state", second.address))
                .call()
                .is_err()
        );
    }
}
