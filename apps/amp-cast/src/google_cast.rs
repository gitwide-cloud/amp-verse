//! Server-owned Google Cast V2 controller. Browsers only send bounded control requests.
use super::*;
use axum::extract::Path;
use protobuf::Message;
use rust_cast::cast::cast_channel::{
    CastMessage,
    cast_message::{PayloadType, ProtocolVersion},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest;
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{IpAddr, SocketAddr, TcpStream, UdpSocket},
    sync::{
        Arc, Mutex as StdMutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const MEDIA: &str = "urn:x-cast:com.google.cast.media";
const APP: &str = "CC1AD845";
#[derive(Clone)]
struct Device {
    id: String,
    name: String,
    address: SocketAddr,
}
#[derive(Clone, Serialize)]
struct ReceiverTransition {
    state: String,
    elapsed_ms: u64,
}
#[derive(Clone, Serialize)]
struct View {
    state: String,
    device: Option<String>,
    player_state: Option<String>,
    #[serde(skip)]
    media_seen: Option<Instant>,
    confirmed_playing: bool,
    confirmed_stopped: bool,
    controller_active: bool,
    message: String,
    receiver_history: Vec<ReceiverTransition>,
    stream_requests: u64,
    stream_chunks: u64,
    stream_lagged_chunks: u64,
    last_stream_chunk_age_ms: Option<u64>,
}
impl Default for View {
    fn default() -> Self {
        Self {
            state: "stopped".into(),
            device: None,
            player_state: None,
            media_seen: None,
            confirmed_playing: false,
            confirmed_stopped: false,
            controller_active: false,
            message: "No Google speaker selected.".into(),
            receiver_history: Vec::new(),
            stream_requests: 0,
            stream_chunks: 0,
            stream_lagged_chunks: 0,
            last_stream_chunk_age_ms: None,
        }
    }
}
struct Shared {
    view: status_events::Tracked<View>,
    cancel: AtomicBool,
    valid: AtomicBool,
    revoked: tokio::sync::watch::Sender<bool>,
    done: AtomicBool,
    socket: StdMutex<Option<TcpStream>>,
    diagnostics: Diagnostics,
}
struct Diagnostics {
    started: Instant,
    requests: AtomicU64,
    chunks: AtomicU64,
    lagged: AtomicU64,
    last_chunk: AtomicU64,
}
impl Default for Diagnostics {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            requests: AtomicU64::new(0),
            chunks: AtomicU64::new(0),
            lagged: AtomicU64::new(0),
            last_chunk: AtomicU64::new(0),
        }
    }
}
impl Shared {
    fn revoke(&self) {
        self.valid.store(false, Relaxed);
        self.revoked.send_replace(true);
    }
    fn snapshot(&self) -> View {
        let mut v = self.view.lock().unwrap().clone();
        v.stream_requests = self.diagnostics.requests.load(Relaxed);
        v.stream_chunks = self.diagnostics.chunks.load(Relaxed);
        v.stream_lagged_chunks = self.diagnostics.lagged.load(Relaxed);
        let last = self.diagnostics.last_chunk.load(Relaxed);
        v.last_stream_chunk_age_ms = (last != 0).then(|| {
            (self.diagnostics.started.elapsed().as_millis() as u64 + 1).saturating_sub(last)
        });
        v
    }
    fn observe_receiver(&self, state: &str) {
        // Only bounded protocol states, never media URLs, tokens or session IDs.
        let mut v = self.view.lock().unwrap();
        if v.receiver_history
            .last()
            .is_some_and(|old| old.state == state)
        {
            return;
        }
        if v.receiver_history.len() == 32 {
            v.receiver_history.remove(0);
        }
        v.receiver_history.push(ReceiverTransition {
            state: state.into(),
            elapsed_ms: self.diagnostics.started.elapsed().as_millis() as u64,
        });
    }
}
struct Controller {
    device_id: String,
    owner: Option<String>,
    shared: Arc<Shared>,
    token: String,
}
impl Drop for Controller {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Relaxed);
        self.shared.revoke();
        if let Some(socket) = self.shared.socket.lock().unwrap().as_ref() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
    }
}
#[derive(Default)]
pub(super) struct Service {
    devices: StdMutex<HashMap<String, Device>>,
    discovered: StdMutex<Option<Instant>>,
    discovering: AtomicBool,
    controllers: StdMutex<Vec<Controller>>,
}
fn public_view(view: &View) -> Value {
    let fresh = view
        .media_seen
        .is_some_and(|seen| seen.elapsed() <= Duration::from_secs(15));
    let active = view.controller_active
        && view.confirmed_playing
        && view.player_state.as_deref() == Some("PLAYING")
        && view.state == "playing"
        && fresh;
    json!({
        "protocol":"google_cast",
        "receiver_name":super::casting::safe_label(view.device.as_deref().unwrap_or(""), "Google speaker"),
        "state":if view.state == "playing" && !fresh {"unconfirmed"} else {view.state.as_str()},
        "confirmed_active":active,
        "controller_active":view.controller_active
    })
}
impl Service {
    pub(super) fn public_outputs(&self) -> Vec<Value> {
        self.controllers
            .lock()
            .unwrap()
            .iter()
            .filter_map(|controller| {
                let view = controller.shared.snapshot();
                view.device.as_ref()?;
                Some(public_view(&view))
            })
            .collect()
    }

    fn json(&self) -> Value {
        let controllers = self.controllers.lock().unwrap();
        let sessions: Vec<_> = controllers.iter().map(|controller| {
            json!({"device_id":controller.device_id,"session":controller.shared.snapshot()})
        }).collect();
        json!({
            "server_owned": true,
            "session": controllers.last().map_or_else(View::default, |last| last.shared.snapshot()),
            "sessions": sessions,
        })
    }

    fn stream_for(&self, token: &str) -> Option<Arc<Shared>> {
        self.controllers
            .lock()
            .unwrap()
            .iter()
            .find(|controller| controller.token == token && controller.shared.valid.load(Relaxed))
            .map(|controller| controller.shared.clone())
    }

    fn stop(&self, device: Option<&str>, access: &Access) -> bool {
        let controllers = self.controllers.lock().unwrap();
        let selected = controllers.iter().rev().find(|controller| {
            device.is_none_or(|id| id == controller.device_id) && access.owns(controller)
        });
        let Some(controller) = selected else {
            return false;
        };
        controller.shared.revoke();
        controller.shared.cancel.store(true, Relaxed);
        let mut view = controller.shared.view.lock().unwrap();
        if !["stopped", "error", "idle"].contains(&view.state.as_str()) {
            view.state = "stopping".into();
            view.confirmed_playing = false;
            view.message = "Stopping Google speaker. Waiting for confirmation.".into();
        }
        true
    }
}
pub(super) fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/google-cast/discover", post(discover))
        .route("/api/google-cast/start", post(start))
        .route("/api/google-cast/status", get(status))
        .route("/api/google-cast/stop", post(stop))
        .route("/api/google-cast/stop/{device_id}", post(stop_device))
        .route("/api/google-cast/stream/{token}", get(stream))
}
fn failure(code: StatusCode, message: &str) -> Response {
    (code, Json(json!({"error":message}))).into_response()
}
enum Access {
    Admin,
    Paired(String),
}
impl Access {
    fn owns(&self, controller: &Controller) -> bool {
        match self {
            Self::Admin => true,
            Self::Paired(device) => controller.owner.as_ref() == Some(device),
        }
    }

    fn owner(self) -> Option<String> {
        match self {
            Self::Admin => None,
            Self::Paired(device) => Some(device),
        }
    }
}

fn access(c: &Cast, h: &HeaderMap) -> Option<Access> {
    if !h
        .get("x-amp-library")
        .is_none_or(|value| value.to_str().ok() == c.library_id.as_deref())
    {
        return None;
    }
    if c.authorized(h) {
        Some(Access::Admin)
    } else {
        super::paired_receiver::paired(c, h).map(|device| Access::Paired(device.into()))
    }
}

fn allowed(c: &Cast, h: &HeaderMap) -> bool {
    access(c, h).is_some()
}

async fn status(State(c): State<Arc<Cast>>, h: HeaderMap) -> Response {
    if !allowed(&c, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(c.google_cast.json()).into_response()
}

async fn stop(State(c): State<Arc<Cast>>, h: HeaderMap) -> Response {
    let Some(access) = access(&c, &h) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    c.google_cast.stop(None, &access);
    Json(c.google_cast.json()).into_response()
}

async fn stop_device(State(c): State<Arc<Cast>>, h: HeaderMap, Path(id): Path<String>) -> Response {
    let Some(access) = access(&c, &h) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !c.google_cast.stop(Some(&id), &access) {
        return failure(
            StatusCode::NOT_FOUND,
            "This device has no Cast output on that speaker.",
        );
    }
    Json(c.google_cast.json()).into_response()
}

fn lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}
fn devices() -> Result<Vec<Device>, String> {
    let daemon =
        mdns_sd::ServiceDaemon::new().map_err(|_| "Google speaker discovery could not start.")?;
    let events = match daemon.browse("_googlecast._tcp.local.") {
        Ok(e) => e,
        Err(_) => {
            let _ = daemon.shutdown();
            return Err("Google speaker discovery is unavailable.".into());
        }
    };
    let began = Instant::now();
    let mut found = HashMap::new();
    while began.elapsed() < Duration::from_secs(5) {
        if let Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) =
            events.recv_timeout(Duration::from_millis(100))
            && let Some(ip) = info
                .get_addresses_v4()
                .into_iter()
                .find(|ip| lan(IpAddr::V4(*ip)))
        {
            let address = SocketAddr::new(IpAddr::V4(ip), info.get_port());
            if address.port() == 0 {
                continue;
            }
            let id = format!(
                "{:x}",
                sha2::Sha256::digest(
                    format!(
                        "{}:{address}",
                        info.get_property_val_str("id")
                            .unwrap_or(info.get_fullname())
                    )
                    .as_bytes()
                )
            );
            let name = info
                .get_property_val_str("fn")
                .unwrap_or("Google speaker")
                .chars()
                .take(160)
                .collect();
            found.insert(id.clone(), Device { id, name, address });
            if found.len() >= 64 {
                break;
            }
        }
    }
    let _ = daemon.shutdown();
    let mut found: Vec<_> = found.into_values().collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}
async fn discover(State(c): State<Arc<Cast>>, h: HeaderMap) -> Response {
    if !allowed(&c, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if c.google_cast.discovering.swap(true, Relaxed) {
        return failure(
            StatusCode::CONFLICT,
            "Speaker discovery is already running.",
        );
    }
    struct Reset<'a>(&'a AtomicBool);
    impl Drop for Reset<'_> {
        fn drop(&mut self) {
            self.0.store(false, Relaxed)
        }
    }
    let _reset = Reset(&c.google_cast.discovering);
    let result = tokio::task::spawn_blocking(devices).await;
    c.google_cast.discovering.store(false, Relaxed);
    match result {
        Ok(Ok(found)) => {
            let response: Vec<_> = found
                .iter()
                .map(|d| json!({"id":d.id,"name":d.name}))
                .collect();
            *c.google_cast.devices.lock().unwrap() =
                found.into_iter().map(|d| (d.id.clone(), d)).collect();
            *c.google_cast.discovered.lock().unwrap() = Some(Instant::now());
            Json(json!({"devices":response,"expires_in":120})).into_response()
        }
        _ => failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "Google speaker discovery failed. Check multicast access on this private LAN.",
        ),
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    device_id: String,
}
fn source_address(listener: SocketAddr, route: IpAddr) -> Result<SocketAddr, &'static str> {
    if listener.port() == 0 || listener.ip().is_loopback() {
        return Err(
            "This server listens only locally. Enable its private LAN listener before casting.",
        );
    }
    if listener.is_ipv4() != route.is_ipv4() {
        return Err("Use the server IPv4 LAN listener for this speaker.");
    }
    let ip = if listener.ip().is_unspecified() {
        route
    } else {
        listener.ip()
    };
    if !lan(ip) || !lan(route) || ip.is_ipv4() != route.is_ipv4() {
        return Err("No private LAN stream address reaches this speaker.");
    }
    Ok(SocketAddr::new(ip, listener.port()))
}
pub(super) fn lan_stream_address(
    listener: SocketAddr,
    device: SocketAddr,
) -> Result<SocketAddr, String> {
    let socket = UdpSocket::bind(if device.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    })
    .map_err(|_| "Cannot choose the server LAN interface.")?;
    socket
        .connect(device)
        .map_err(|_| "No LAN route to this speaker.")?;
    let route = socket
        .local_addr()
        .map_err(|_| "No LAN route to this speaker.")?
        .ip();
    source_address(listener, route).map_err(str::to_owned)
}
fn media_url(listener: SocketAddr, device: SocketAddr, token: &str) -> Result<String, String> {
    let source = lan_stream_address(listener, device)?;
    Ok(format!("http://{source}/api/google-cast/stream/{token}"))
}
async fn start(State(c): State<Arc<Cast>>, h: HeaderMap, Json(request): Json<Start>) -> Response {
    let Some(access) = access(&c, &h) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if c.google_cast
        .discovered
        .lock()
        .unwrap()
        .is_none_or(|t| t.elapsed() > Duration::from_secs(120))
    {
        return failure(
            StatusCode::CONFLICT,
            "Find Google speakers again before selecting one.",
        );
    }
    let device = c
        .google_cast
        .devices
        .lock()
        .unwrap()
        .get(&request.device_id)
        .cloned();
    let Some(device) = device else {
        return failure(
            StatusCode::NOT_FOUND,
            "That speaker is not in the current discovery results.",
        );
    };
    if !c.station.lock().await.running {
        return failure(
            StatusCode::CONFLICT,
            "Start a server playlist or broadcast before casting.",
        );
    }
    let Some(listener) = *c.listen_address.lock().unwrap() else {
        return failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "The server LAN listener is not ready.",
        );
    };
    let token = amp_core::coordination::token();
    let url = match media_url(listener, device.address, &token) {
        Ok(url) => url,
        Err(error) => return failure(StatusCode::CONFLICT, &error),
    };
    let mut controllers = c.google_cast.controllers.lock().unwrap();
    if controllers
        .iter()
        .any(|old| old.device_id == device.id && !old.shared.done.load(Relaxed))
    {
        return failure(
            StatusCode::CONFLICT,
            "This speaker already has a Cast connection.",
        );
    }
    // Keep currently connected speakers intact when starting another route.
    controllers.retain(|old| !old.shared.done.load(Relaxed));
    if controllers.len() >= 16 {
        return failure(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many Google speakers are already connected.",
        );
    }
    let shared = Arc::new(Shared {
        view: status_events::Tracked::new(
            View {
                state: "connecting".into(),
                controller_active: true,
                device: Some(device.name.clone()),
                message: "Connecting to the selected Google speaker.".into(),
                ..View::default()
            },
            &c.status_events,
            status_events::Topic::Status,
        ),
        cancel: AtomicBool::new(false),
        valid: AtomicBool::new(true),
        revoked: tokio::sync::watch::channel(false).0,
        done: AtomicBool::new(false),
        socket: StdMutex::new(None),
        diagnostics: Diagnostics::default(),
    });
    controllers.push(Controller {
        device_id: device.id.clone(),
        owner: access.owner(),
        shared: shared.clone(),
        token,
    });
    drop(controllers);
    c.status_events.publish(status_events::Topic::Status);
    std::thread::spawn(move || {
        let result = control(device, url, shared.clone());
        shared.revoke();
        shared.socket.lock().unwrap().take();
        if let Err(error) = result {
            let mut view = shared.view.lock().unwrap();
            view.state = "error".into();
            view.confirmed_playing = false;
            view.message = error;
        }
        shared.view.lock().unwrap().controller_active = false;
        shared.done.store(true, Relaxed);
    });
    Json(c.google_cast.json()).into_response()
}

async fn stream(State(c): State<Arc<Cast>>, Path(token): Path<String>) -> Response {
    // A revocable capability grants only the current audio bytes.
    let Some(shared) = c.google_cast.stream_for(&token) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut rx = c.audio.subscribe();
    if !c.station.lock().await.running {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    shared.diagnostics.requests.fetch_add(1, Relaxed);
    let mut source_changes = c.status_events.subscribe();
    let mut revoked = shared.revoked.subscribe();
    let body = async_stream::stream! {loop{
     if !shared.valid.load(Relaxed){break}
     tokio::select!{chunk=rx.recv()=>match chunk{Ok(bytes)=>{shared.diagnostics.chunks.fetch_add(1,Relaxed);shared.diagnostics.last_chunk.store(shared.diagnostics.started.elapsed().as_millis() as u64+1,Relaxed);yield Ok::<Bytes,std::io::Error>(bytes)},Err(broadcast::error::RecvError::Lagged(skipped))=>{shared.diagnostics.lagged.fetch_add(skipped,Relaxed);continue},Err(broadcast::error::RecvError::Closed)=>break},_=revoked.changed()=>break,change=source_changes.changed()=>{if change.is_err()||!c.station.lock().await.running{break}}}
    }};
    (
        [
            ("content-type", "audio/mpeg"),
            ("cache-control", "no-store"),
            ("access-control-allow-origin", "*"),
            ("referrer-policy", "no-referrer"),
        ],
        Body::from_stream(body),
    )
        .into_response()
}
fn encoded(namespace: &str, destination: &str, value: &Value) -> Result<Vec<u8>, String> {
    let mut message = CastMessage::new();
    message.set_protocol_version(ProtocolVersion::CASTV2_1_0);
    message.set_source_id("sender-0".into());
    message.set_destination_id(destination.into());
    message.set_namespace(namespace.into());
    message.set_payload_type(PayloadType::STRING);
    message.set_payload_utf8(value.to_string());
    let payload = message
        .write_to_bytes()
        .map_err(|_| "Cannot encode Google Cast request.")?;
    let mut frame = (payload.len() as u32).to_be_bytes().to_vec();
    frame.extend(payload);
    Ok(frame)
}
fn decoded(buffer: &mut Vec<u8>) -> Result<Option<(String, Value)>, String> {
    if buffer.len() < 4 {
        return Ok(None);
    }
    let len = u32::from_be_bytes(buffer[..4].try_into().unwrap()) as usize;
    if len > 1024 * 1024 {
        return Err("Speaker sent an oversized Cast message.".into());
    }
    if buffer.len() < 4 + len {
        return Ok(None);
    }
    let message = CastMessage::parse_from_bytes(&buffer[4..4 + len])
        .map_err(|_| "Speaker sent an invalid Cast message.")?;
    let value = serde_json::from_str(message.payload_utf8())
        .map_err(|_| "Speaker sent an invalid Cast response.")?;
    buffer.drain(..4 + len);
    Ok(Some((message.namespace().into(), value)))
}
trait Wire {
    fn send(&mut self, namespace: &str, destination: &str, value: Value) -> Result<(), String>;
    fn receive(&mut self) -> Result<Option<(String, Value)>, String>;
}
struct Tls {
    stream: rustls::StreamOwned<rustls::ClientConnection, TcpStream>,
    buffer: Vec<u8>,
}
impl Wire for Tls {
    fn send(&mut self, namespace: &str, destination: &str, value: Value) -> Result<(), String> {
        self.stream
            .write_all(&encoded(namespace, destination, &value)?)
            .map_err(|_| "Speaker connection could not accept a Cast command.".into())
    }
    fn receive(&mut self) -> Result<Option<(String, Value)>, String> {
        if let Some(message) = decoded(&mut self.buffer)? {
            return Ok(Some(message));
        }
        let mut bytes = [0; 16384];
        match self.stream.read(&mut bytes) {
            Ok(0) => return Err("Speaker closed its Cast connection.".into()),
            Ok(n) => self.buffer.extend_from_slice(&bytes[..n]),
            Err(e)
                if [std::io::ErrorKind::WouldBlock, std::io::ErrorKind::TimedOut]
                    .contains(&e.kind()) =>
            {
                return Ok(None);
            }
            Err(_) => return Err("Speaker connection was lost.".into()),
        }
        decoded(&mut self.buffer)
    }
}
fn control(device: Device, url: String, shared: Arc<Shared>) -> Result<(), String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut socket = TcpStream::connect_timeout(&device.address, Duration::from_secs(3))
        .map_err(|_| "The selected Google speaker is unreachable on this LAN.")?;
    socket
        .set_nodelay(true)
        .map_err(|_| "Cannot configure the speaker connection.")?;
    socket
        .set_read_timeout(Some(Duration::from_millis(500)))
        .map_err(|_| "Cannot bound the speaker connection.")?;
    socket
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| "Cannot bound the speaker connection.")?;
    *shared.socket.lock().unwrap() = Some(
        socket
            .try_clone()
            .map_err(|_| "Cannot manage the speaker connection.")?,
    );
    if shared.cancel.load(Relaxed) {
        phase(&shared, "stopped", "Google Cast connection cancelled.");
        return Ok(());
    }
    let config = rustls::ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(rust_cast::NoCertificateVerification {}))
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::IpAddress(device.address.ip().into());
    let mut conn = rustls::ClientConnection::new(Arc::new(config), name)
        .map_err(|_| "Cannot initialize the Google Cast secure connection.")?;
    let handshake = Instant::now();
    while conn.is_handshaking() {
        if shared.cancel.load(Relaxed) {
            phase(&shared, "stopped", "Google Cast connection cancelled.");
            return Ok(());
        }
        if handshake.elapsed() > Duration::from_secs(5) {
            return Err("Google speaker secure connection timed out.".into());
        }
        match conn.complete_io(&mut socket) {
            Ok(_) => {}
            Err(e)
                if [std::io::ErrorKind::WouldBlock, std::io::ErrorKind::TimedOut]
                    .contains(&e.kind()) => {}
            Err(_) => return Err("Google speaker secure connection failed.".into()),
        }
    }
    let mut wire = Tls {
        stream: rustls::StreamOwned::new(conn, socket),
        buffer: vec![],
    };
    session(
        &mut wire,
        &url,
        &shared,
        Duration::from_secs(15),
        Duration::from_secs(30),
    )
}
fn phase(shared: &Shared, state: &str, message: &str) {
    let mut v = shared.view.lock().unwrap();
    v.state = state.into();
    v.message = message.into();
    v.confirmed_playing = false;
}
#[derive(Clone, Copy)]
struct Limits {
    opening: Duration,
    silence: Duration,
    heartbeat_interval: Duration,
    buffering: Duration,
    stop: Duration,
}
fn session(
    wire: &mut impl Wire,
    url: &str,
    shared: &Shared,
    opening: Duration,
    silence: Duration,
) -> Result<(), String> {
    session_with_limits(
        wire,
        url,
        shared,
        Limits {
            opening,
            silence,
            heartbeat_interval: Duration::from_secs(5),
            buffering: Duration::from_secs(30),
            stop: Duration::from_secs(2),
        },
    )
}
fn session_with_limits(
    wire: &mut impl Wire,
    url: &str,
    shared: &Shared,
    limits: Limits,
) -> Result<(), String> {
    session_with_clock(wire, url, shared, limits, Instant::now)
}
// The transport and timeout state machine are identical in production and fixtures.
// A monotonic fixture clock tests deadlines independently of OS thread scheduling.
fn session_with_clock(
    wire: &mut impl Wire,
    url: &str,
    shared: &Shared,
    limits: Limits,
    now: impl Fn() -> Instant,
) -> Result<(), String> {
    wire.send(
        CONNECTION,
        "receiver-0",
        json!({"type":"CONNECT","origin":{}}),
    )?;
    wire.send(HEARTBEAT, "receiver-0", json!({"type":"PING"}))?;
    wire.send(
        RECEIVER,
        "receiver-0",
        json!({"type":"GET_STATUS","requestId":1}),
    )?;
    phase(
        shared,
        "inspecting",
        "Checking Google speaker receiver ownership.",
    );
    let began = now();
    let mut seen = now();
    let mut ping = now();
    let mut app: Option<(String, String)> = None;
    let mut inspected = false;
    let mut launching = false;
    let mut prior: Option<String> = None;
    let mut releasing: Option<Instant> = None;
    let mut stopping: Option<Instant> = None;
    let mut loaded_at: Option<Instant> = None;
    let mut played = false;
    let mut buffering: Option<Instant> = None;
    loop {
        if shared.cancel.load(Relaxed) && stopping.is_none() {
            shared.revoke();
            if let Some((_, id)) = &app {
                wire.send(
                    RECEIVER,
                    "receiver-0",
                    json!({"type":"STOP","sessionId":id,"requestId":9}),
                )?;
                stopping = Some(now());
                phase(
                    shared,
                    "stopping",
                    "Stop sent to Google speaker; waiting for confirmation.",
                );
            } else if !launching {
                phase(
                    shared,
                    "stopped",
                    "Google Cast cancelled before receiver launch completed.",
                );
                return Ok(());
            }
        }
        if stopping.is_some_and(|t| now().saturating_duration_since(t) > limits.stop) {
            phase(
                shared,
                "stopped",
                "Google Cast detached; speaker stop was not confirmed.",
            );
            return Ok(());
        }
        if releasing.is_some_and(|t| now().saturating_duration_since(t) > limits.stop) {
            return Err("The speaker did not release its previous Cast session. Retry after stopping that controller.".into());
        }
        if app.is_none() && now().saturating_duration_since(began) > limits.opening {
            return Err("Speaker did not open its audio receiver in time.".into());
        }
        if !played
            && loaded_at.is_some_and(|t| now().saturating_duration_since(t) > limits.buffering)
        {
            return Err(
                "Speaker did not confirm media playback in time. Check server LAN access.".into(),
            );
        }
        if now().saturating_duration_since(seen) > limits.silence {
            return Err("Speaker heartbeat timed out. Check the private LAN connection.".into());
        }
        if now().saturating_duration_since(ping) > limits.heartbeat_interval {
            wire.send(HEARTBEAT, "receiver-0", json!({"type":"PING"}))?;
            ping = now();
        }
        if stopping.is_none()
            && buffering.is_some_and(|t| now().saturating_duration_since(t) > limits.buffering)
        {
            return Err("Google speaker buffered for too long. Check its LAN access and restart this Cast output.".into());
        }
        let Some((namespace, value)) = wire.receive()? else {
            continue;
        };
        seen = now();
        // The receiver sends state changes unsolicited. Heartbeats maintain the
        // connection lease; they never trigger a media/status request.
        {
            let mut view = shared.view.lock().unwrap();
            if view.player_state.is_some() {
                view.media_seen = Some(now());
            }
        }
        match (namespace.as_str(),value["type"].as_str().unwrap_or("")){
   (HEARTBEAT,"PING")=>wire.send(HEARTBEAT,"receiver-0",json!({"type":"PONG"}))?,
   (RECEIVER,"LAUNCH_ERROR")|(MEDIA,"LOAD_FAILED")|(MEDIA,"LOAD_CANCELLED")|(MEDIA,"INVALID_REQUEST")=>return Err("Google speaker rejected this stream. Check that it can reach the server on this private LAN.".into()),
   (CONNECTION,"CLOSE")=>{if stopping.is_some(){phase(shared,"stopped","Google speaker disconnected after Stop; receiver absence was not confirmed.");return Ok(())}return Err("Google speaker closed this Cast session.".into())},
   (RECEIVER,"RECEIVER_STATUS")=>{
    let applications=value["status"]["applications"].as_array();
    if stopping.is_some() {
     let owned=app.as_ref().map(|(_,id)|id.as_str());
     if !applications.is_some_and(|a|a.iter().any(|a|a["sessionId"].as_str()==owned)){let mut v=shared.view.lock().unwrap();v.state="stopped".into();v.confirmed_stopped=true;v.confirmed_playing=false;v.message="Google speaker confirmed this Cast session stopped.".into();return Ok(())}
    }else if app.is_none(){
     if !inspected{
      inspected=true;
      if let Some(old)=applications.and_then(|a|a.iter().find(|a|a["appId"]==APP)){
       let id=old["sessionId"].as_str().ok_or("Speaker omitted its previous session identity.")?.to_owned();
       wire.send(RECEIVER,"receiver-0",json!({"type":"STOP","sessionId":id,"requestId":2}))?;
       prior=Some(id);releasing=Some(now());phase(shared,"releasing","Releasing the previous sender's Google Cast receiver.");
      }else{
       wire.send(RECEIVER,"receiver-0",json!({"type":"LAUNCH","appId":APP,"requestId":3}))?;launching=true;phase(shared,"launching","Opening a server-owned Google Cast receiver.");
      }
     }else if releasing.is_some(){
      if !applications.is_some_and(|a|a.iter().any(|a|a["sessionId"].as_str()==prior.as_deref())){
       releasing=None;wire.send(RECEIVER,"receiver-0",json!({"type":"LAUNCH","appId":APP,"requestId":3}))?;launching=true;phase(shared,"launching","Opening a fresh server-owned Google Cast receiver.");
      }
     }else if launching&&let Some(active)=applications.and_then(|a|a.iter().find(|a|a["appId"]==APP)){
      let transport=active["transportId"].as_str().ok_or("Speaker omitted its receiver transport.")?.to_owned();let id=active["sessionId"].as_str().ok_or("Speaker omitted its receiver session.")?.to_owned();
      if prior.as_deref()==Some(id.as_str()){return Err("Speaker reused the old sender session. Stop the old controller and retry server Cast.".into())}
      app=Some((transport.clone(),id.clone()));launching=false;
      if !shared.cancel.load(Relaxed){
       wire.send(CONNECTION,&transport,json!({"type":"CONNECT","origin":{}}))?;
       wire.send(MEDIA,&transport,json!({"type":"LOAD","requestId":4,"sessionId":id,"autoplay":true,"currentTime":0,"media":{"contentId":url,"contentType":"audio/mpeg","streamType":"LIVE"}}))?;
       loaded_at=Some(now());phase(shared,"loading","Speaker accepted the fresh receiver; waiting for playback confirmation.");
      }
     }
    }else if let Some((_,id))=&app && applications.is_some() && !applications.is_some_and(|a|a.iter().any(|a|a["sessionId"]==*id)){return Err("Another controller replaced this speaker session.".into())}
   },
   (MEDIA,"MEDIA_STATUS")=>if stopping.is_none()&&app.is_some()&&let Some(entry)=value["status"].as_array().and_then(|a|a.first()){
    if let Some(content)=entry["media"]["contentId"].as_str()&&content!=url{return Err("Another controller changed this speaker media.".into())}
    let state=match entry["playerState"].as_str(){Some("PLAYING")=>"PLAYING",Some("PAUSED")=>"PAUSED",Some("BUFFERING")=>"BUFFERING",Some("IDLE")=>"IDLE",_=>"UNKNOWN"};
    shared.observe_receiver(state);
    if state=="BUFFERING"{if buffering.is_none(){buffering=Some(now());}}else{buffering=None;}
played|=state=="PLAYING";let mut v=shared.view.lock().unwrap();v.media_seen=Some(now());v.player_state=Some(state.into());v.confirmed_playing=state=="PLAYING";v.state=state.to_ascii_lowercase();v.message=match state{"PLAYING"=>"Speaker reports PLAYING. Physical audibility has not been verified.","BUFFERING"=>"Google speaker is buffering the server stream.","PAUSED"=>"Google speaker reports paused.",_=>"Google speaker is idle."}.into();
    if state=="IDLE"{
     if entry["idleReason"]=="ERROR"{return Err("Google speaker could not decode the server stream.".into())}
     if entry["idleReason"]=="INTERRUPTED"{return Err("Another controller interrupted this speaker stream.".into())}
     if entry["idleReason"]=="FINISHED"{shared.cancel.store(true,Relaxed);}
    }
   },
   _=>{}
  }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::to_bytes, http::Request};
    use tower::ServiceExt;
    fn shared() -> Arc<Shared> {
        Arc::new(Shared {
            view: status_events::Tracked::new(
                View::default(),
                &status_events::Hub::new(),
                status_events::Topic::Status,
            ),
            cancel: AtomicBool::new(false),
            valid: AtomicBool::new(true),
            revoked: tokio::sync::watch::channel(false).0,
            done: AtomicBool::new(false),
            socket: StdMutex::new(None),
            diagnostics: Diagnostics::default(),
        })
    }
    #[test]
    fn public_cast_status_requires_fresh_receiver_playing() {
        let mut view = View {
            device: Some("Kitchen".into()),
            state: "playing".into(),
            player_state: Some("PLAYING".into()),
            confirmed_playing: true,
            controller_active: true,
            media_seen: Some(Instant::now()),
            ..View::default()
        };
        assert_eq!(public_view(&view)["confirmed_active"], true);
        view.media_seen = Some(Instant::now() - Duration::from_secs(16));
        assert_eq!(public_view(&view)["confirmed_active"], false);
        assert_eq!(public_view(&view)["state"], "unconfirmed");
        view.media_seen = Some(Instant::now());
        for state in [
            "connecting",
            "loading",
            "paused",
            "buffering",
            "error",
            "stopping",
            "stopped",
        ] {
            view.state = state.into();
            assert_eq!(public_view(&view)["confirmed_active"], false, "{state}");
        }
        view.state = "playing".into();
        view.controller_active = false;
        assert_eq!(public_view(&view)["confirmed_active"], false);
        let exposed = public_view(&view).to_string();
        assert!(!exposed.contains("receiver_history"));
        assert!(!exposed.contains("media_seen"));
    }
    #[test]
    fn receiver_pause_history_is_bounded_and_does_not_resume_the_speaker() {
        let state = shared();
        state.observe_receiver("PLAYING");
        state.observe_receiver("PAUSED");
        state.observe_receiver("PAUSED");
        state.observe_receiver("PLAYING");
        let view = state.snapshot();
        assert_eq!(
            view.receiver_history
                .iter()
                .map(|v| v.state.as_str())
                .collect::<Vec<_>>(),
            ["PLAYING", "PAUSED", "PLAYING"]
        );
        assert!(!state.cancel.load(Relaxed));
        assert_eq!(view.last_stream_chunk_age_ms, None);
        for index in 0..100 {
            state.observe_receiver(if index % 2 == 0 {
                "BUFFERING"
            } else {
                "PLAYING"
            });
        }
        assert_eq!(state.snapshot().receiver_history.len(), 32);
        state.diagnostics.chunks.fetch_add(7, Relaxed);
        state.diagnostics.lagged.fetch_add(3, Relaxed);
        state.diagnostics.last_chunk.store(1, Relaxed);
        let view = state.snapshot();
        assert_eq!(view.stream_chunks, 7);
        assert_eq!(view.stream_lagged_chunks, 3);
        assert!(view.last_stream_chunk_age_ms.is_some());
        assert_eq!(view.stream_requests, 0);
    }
    #[test]
    fn numeric_private_listener_route_never_advertises_loopback_wildcard_or_hostnames() {
        let route = "192.168.2.8".parse().unwrap();
        assert_eq!(
            source_address("0.0.0.0:8790".parse().unwrap(), route).unwrap(),
            "192.168.2.8:8790".parse().unwrap()
        );
        for bind in ["127.0.0.1:8790", "0.0.0.0:0", "8.8.8.8:8790"] {
            assert!(source_address(bind.parse().unwrap(), route).is_err())
        }
        assert!(
            source_address(
                "0.0.0.0:8790".parse().unwrap(),
                "127.0.0.1".parse().unwrap()
            )
            .is_err()
        );
        assert!(!lan("224.0.0.1".parse().unwrap()));
        assert!(!lan("8.8.8.8".parse().unwrap()));
        assert!(lan("10.2.3.4".parse().unwrap()));
    }
    #[test]
    fn cast_frames_survive_fragmentation_and_reject_oversized_or_invalid_packets() {
        let frame = encoded(
            MEDIA,
            "receiver-fixture",
            &json!({"type":"MEDIA_STATUS","status":[{"playerState":"PLAYING"}]}),
        )
        .unwrap();
        let mut partial = vec![];
        for byte in &frame[..frame.len() - 1] {
            partial.push(*byte);
            assert!(decoded(&mut partial).unwrap().is_none())
        }
        partial.push(*frame.last().unwrap());
        let (namespace, data) = decoded(&mut partial).unwrap().unwrap();
        assert_eq!(namespace, MEDIA);
        assert_eq!(data["status"][0]["playerState"], "PLAYING");
        assert!(partial.is_empty());
        assert!(decoded(&mut ((1024u32 * 1024 + 1).to_be_bytes().to_vec())).is_err());
        assert!(decoded(&mut vec![0, 0, 0, 2, 255, 255]).is_err());
    }
    #[tokio::test]
    async fn control_auth_blocks_wrong_origin_password_identity_and_arbitrary_targets() {
        for password in [None, Some("secret".into())] {
            let root = tempfile::tempdir().unwrap();
            let cast = Cast::new(
                root.path().into(),
                amp_core::scan(root.path()).unwrap(),
                password.clone(),
            );
            let app = routes().with_state(cast.clone());
            for uri in [
                "/api/google-cast/status",
                "/api/google-cast/discover",
                "/api/google-cast/stop",
            ] {
                let method = if uri.ends_with("status") {
                    "GET"
                } else {
                    "POST"
                };
                let request = Request::builder()
                    .method(method)
                    .uri(uri)
                    .header("host", "server.local")
                    .header("origin", "http://evil.invalid")
                    .body(Body::empty())
                    .unwrap();
                assert_eq!(
                    app.clone().oneshot(request).await.unwrap().status(),
                    StatusCode::UNAUTHORIZED
                );
                if password.is_some() {
                    assert_eq!(
                        app.clone()
                            .oneshot(
                                Request::builder()
                                    .method(method)
                                    .uri(uri)
                                    .body(Body::empty())
                                    .unwrap()
                            )
                            .await
                            .unwrap()
                            .status(),
                        StatusCode::UNAUTHORIZED
                    )
                }
            }
            let mut request = Request::builder()
                .uri("/api/google-cast/status")
                .header("x-amp-server", "wrong");
            if let Some(p) = &password {
                request = request.header("x-amp-password", p)
            }
            assert_eq!(
                app.clone()
                    .oneshot(request.body(Body::empty()).unwrap())
                    .await
                    .unwrap()
                    .status(),
                StatusCode::UNAUTHORIZED
            );
            let mut request = Request::builder().uri("/api/google-cast/status");
            if let Some(p) = &password {
                request = request.header("x-amp-password", p)
            }
            let body = to_bytes(
                app.clone()
                    .oneshot(request.body(Body::empty()).unwrap())
                    .await
                    .unwrap()
                    .into_body(),
                65536,
            )
            .await
            .unwrap();
            let value: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(value["server_owned"], true);
            assert_eq!(value["session"]["confirmed_playing"], false);
            assert!(cast.google_cast.devices.lock().unwrap().is_empty());
            assert!(!cast.station.lock().await.running);
        }
    }
    #[tokio::test]
    async fn start_accepts_only_recent_discovered_device_ids_without_arbitrary_network_targets() {
        let root = tempfile::tempdir().unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let app = routes().with_state(cast.clone());
        let request = |value: Value| {
            Request::post("/api/google-cast/start")
                .header("content-type", "application/json")
                .body(Body::from(value.to_string()))
                .unwrap()
        };
        assert_eq!(
            app.clone()
                .oneshot(request(json!({"device_id":"missing"})))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        *cast.google_cast.discovered.lock().unwrap() = Some(Instant::now());
        assert_eq!(
            app.clone()
                .oneshot(request(json!({"device_id":"missing"})))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            app.oneshot(request(
                json!({"device_id":"missing","host":"127.0.0.1","port":22})
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert!(cast.google_cast.controllers.lock().unwrap().is_empty());
        assert!(!cast.station.lock().await.running);
    }
    #[test]
    fn paired_google_outputs_stop_independently() {
        let outputs = Service::default();
        for (id, owner) in [("kitchen", "phone"), ("office", "computer")] {
            outputs.controllers.lock().unwrap().push(Controller {
                device_id: id.into(),
                owner: Some(owner.into()),
                shared: shared(),
                token: id.into(),
            });
        }

        assert!(outputs.stream_for("kitchen").is_some());
        assert!(outputs.stream_for("office").is_some());
        assert!(!outputs.stop(Some("office"), &Access::Paired("phone".into())));
        assert!(outputs.stop(Some("kitchen"), &Access::Paired("phone".into())));
        assert!(outputs.stream_for("kitchen").is_none());
        assert!(outputs.stream_for("office").is_some());
        assert!(outputs.stop(Some("office"), &Access::Admin));
        assert!(outputs.stream_for("office").is_none());
    }

    #[tokio::test]
    async fn revocable_stream_only_contains_station_bytes_and_detach_keeps_owner_and_library() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("keep.txt"), "original").unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            Some("secret".into()),
        );
        {
            let mut station = cast.station.lock().await;
            station.running = true;
            station.generation = 42;
            station.source = "smart_radio".into();
        }
        let active = shared();
        cast.google_cast
            .controllers
            .lock()
            .unwrap()
            .push(Controller {
                device_id: "fixture-speaker".into(),
                owner: None,
                shared: active.clone(),
                token: "fixture-capability".into(),
            });
        let app = routes().with_state(cast.clone());
        assert_eq!(
            app.clone()
                .oneshot(
                    Request::get("/api/google-cast/stream/not-the-token")
                        .body(Body::empty())
                        .unwrap()
                )
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        let response = app
            .clone()
            .oneshot(
                Request::get("/api/google-cast/stream/fixture-capability")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "audio/mpeg");
        assert!(!response.headers().contains_key("content-length"));
        let reconnect = app
            .clone()
            .oneshot(
                Request::get("/api/google-cast/stream/fixture-capability")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reconnect.status(), StatusCode::OK);
        drop(reconnect);
        for _ in 0..300 {
            cast.audio.send(Bytes::from_static(b"x")).unwrap();
        }
        let body = tokio::spawn(async move { to_bytes(response.into_body(), 1024).await.unwrap() });
        cast.audio
            .send(Bytes::from_static(b"generated-mp3-fixture"))
            .unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        let stopped = app
            .clone()
            .oneshot(
                Request::post("/api/google-cast/stop")
                    .header("x-amp-password", "secret")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(stopped.status(), StatusCode::OK);
        let bytes = tokio::time::timeout(Duration::from_secs(2), body)
            .await
            .unwrap()
            .unwrap();
        assert!(bytes.ends_with(b"generated-mp3-fixture"));
        let diagnostics = active.snapshot();
        assert_eq!(diagnostics.stream_requests, 2);
        assert!(diagnostics.stream_lagged_chunks > 0);
        assert_eq!(
            diagnostics.stream_chunks as usize,
            bytes.len() - b"generated-mp3-fixture".len() + 1
        );
        assert!(diagnostics.last_stream_chunk_age_ms.is_some());
        let public = serde_json::to_string(&diagnostics).unwrap();
        assert!(!public.contains("fixture-capability"));
        assert!(!public.contains("secret"));
        assert!(
            bytes.len() > b"generated-mp3-fixture".len(),
            "Minor lag must skip old MP3 chunks rather than close the stream"
        );
        assert_eq!(
            app.oneshot(
                Request::get("/api/google-cast/stream/fixture-capability")
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .unwrap()
            .status(),
            StatusCode::NOT_FOUND
        );
        let state = cast.station.lock().await;
        assert!(state.running);
        assert_eq!(state.generation, 42);
        assert_eq!(state.source, "smart_radio");
        assert_eq!(
            std::fs::read_to_string(root.path().join("keep.txt")).unwrap(),
            "original"
        );
    }
    #[test]
    fn rejected_load_and_unresponsive_launch_never_claim_playback() {
        struct Script {
            events: std::collections::VecDeque<(String, Value)>,
        }
        impl Wire for Script {
            fn send(&mut self, _: &str, _: &str, _: Value) -> Result<(), String> {
                Ok(())
            }
            fn receive(&mut self) -> Result<Option<(String, Value)>, String> {
                std::thread::sleep(Duration::from_millis(1));
                Ok(self.events.pop_front())
            }
        }
        let state = shared();
        let mut wire = Script {
            events: std::collections::VecDeque::from([
                (
                    RECEIVER.into(),
                    json!({"type":"RECEIVER_STATUS","status":{"applications":[]}}),
                ),
                (
                    RECEIVER.into(),
                    json!({"type":"RECEIVER_STATUS","status":{"applications":[{"appId":APP,"transportId":"transport","sessionId":"session"}]}}),
                ),
                (MEDIA.into(), json!({"type":"LOAD_FAILED"})),
            ]),
        };
        let error = session(
            &mut wire,
            "http://192.168.1.9/stream",
            &state,
            Duration::from_millis(20),
            Duration::from_secs(1),
        )
        .unwrap_err();
        assert!(error.contains("rejected"));
        assert!(!state.view.lock().unwrap().confirmed_playing);
        let state = shared();
        let mut wire = Script {
            events: Default::default(),
        };
        let began = Instant::now();
        assert!(
            session(
                &mut wire,
                "http://192.168.1.9/stream",
                &state,
                Duration::from_millis(5),
                Duration::from_secs(1)
            )
            .is_err()
        );
        assert!(began.elapsed() < Duration::from_secs(1));
        assert!(!state.view.lock().unwrap().confirmed_playing);
    }
    #[test]
    fn receiver_transport_close_during_stop_is_detached_without_false_confirmation() {
        struct Closing {
            events: std::collections::VecDeque<(String, Value)>,
            state: Arc<Shared>,
        }
        impl Wire for Closing {
            fn send(&mut self, ns: &str, _: &str, v: Value) -> Result<(), String> {
                assert!(
                    v["type"] != "PLAY" && v["type"] != "PAUSE",
                    "Observing receiver status must not override the speaker's pause"
                );
                if ns == RECEIVER && v["type"] == "STOP" {
                    self.events
                        .push_back((CONNECTION.into(), json!({"type":"CLOSE"})))
                }
                Ok(())
            }
            fn receive(&mut self) -> Result<Option<(String, Value)>, String> {
                if let Some(value) = self.events.pop_front() {
                    Ok(Some(value))
                } else {
                    self.state.cancel.store(true, Relaxed);
                    Ok(None)
                }
            }
        }
        let state = shared();
        let mut wire = Closing {
            state: state.clone(),
            events: std::collections::VecDeque::from([
                (
                    RECEIVER.into(),
                    json!({"type":"RECEIVER_STATUS","status":{"applications":[]}}),
                ),
                (
                    RECEIVER.into(),
                    json!({"type":"RECEIVER_STATUS","status":{"applications":[{"appId":APP,"transportId":"transport","sessionId":"fresh"}]}}),
                ),
                (
                    MEDIA.into(),
                    json!({"type":"MEDIA_STATUS","status":[{"playerState":"PLAYING"}]}),
                ),
                (
                    MEDIA.into(),
                    json!({"type":"MEDIA_STATUS","status":[{"playerState":"PAUSED"}]}),
                ),
                (
                    MEDIA.into(),
                    json!({"type":"MEDIA_STATUS","status":[{"playerState":"PLAYING"}]}),
                ),
            ]),
        };
        session(
            &mut wire,
            "http://192.168.1.9/stream",
            &state,
            Duration::from_secs(1),
            Duration::from_secs(1),
        )
        .unwrap();
        let view = state.view.lock().unwrap();
        assert_eq!(view.state, "stopped");
        assert!(!view.confirmed_stopped);
        assert!(!view.confirmed_playing);
        assert_eq!(
            view.receiver_history
                .iter()
                .map(|v| v.state.as_str())
                .collect::<Vec<_>>(),
            ["PLAYING", "PAUSED", "PLAYING"]
        );
    }
    #[test]
    fn receiver_events_keep_idle_playing_and_bound_real_buffering_without_status_polling() {
        struct Push {
            events: std::collections::VecDeque<(String, Value)>,
            buffer: bool,
            pings: usize,
            snapshots: usize,
            loaded: bool,
            buffered: bool,
            elapsed_ms: std::rc::Rc<std::cell::Cell<u64>>,
        }
        impl Wire for Push {
            fn send(&mut self, namespace: &str, _: &str, value: Value) -> Result<(), String> {
                match(namespace,value["type"].as_str().unwrap_or("")){
                    (RECEIVER,"GET_STATUS")=>{self.snapshots+=1;assert_eq!(self.snapshots,1,"only the initial snapshot is allowed");self.events.push_back((RECEIVER.into(),json!({"type":"RECEIVER_STATUS","status":{"applications":[]}})));},
                    (RECEIVER,"LAUNCH")=>self.events.push_back((RECEIVER.into(),json!({"type":"RECEIVER_STATUS","status":{"applications":[{"appId":APP,"transportId":"transport","sessionId":"fresh"}]}}))),
                    (MEDIA,"LOAD")=>{self.loaded=true;self.events.push_back((MEDIA.into(),json!({"type":"MEDIA_STATUS","status":[{"mediaSessionId":77,"playerState":"PLAYING"}]})));},
                    (MEDIA,"GET_STATUS")=>panic!("media state must arrive through receiver events"),
                    (HEARTBEAT,"PING")=>{self.pings+=1;self.events.push_back((HEARTBEAT.into(),json!({"type":"PONG"})));if self.buffer&&self.loaded&&!self.buffered{self.buffered=true;self.events.push_back((MEDIA.into(),json!({"type":"MEDIA_STATUS","status":[{"mediaSessionId":77,"playerState":"BUFFERING"}]})));}},
                    _=>{}
                }
                Ok(())
            }
            fn receive(&mut self) -> Result<Option<(String, Value)>, String> {
                self.elapsed_ms.set(self.elapsed_ms.get() + 1);
                if self.elapsed_ms.get() > 1000 {
                    return Err("fixture deadline exceeded".into());
                }
                if !self.buffer && self.pings >= 4 && self.events.is_empty() {
                    return Err("fixture finished after healthy idle heartbeats".into());
                }
                Ok(self.events.pop_front())
            }
        }
        for buffer in [false, true] {
            let state = shared();
            let elapsed_ms = std::rc::Rc::new(std::cell::Cell::new(0u64));
            let began = Instant::now();
            let mut wire = Push {
                events: Default::default(),
                buffer,
                pings: 0,
                snapshots: 0,
                loaded: false,
                buffered: false,
                elapsed_ms: elapsed_ms.clone(),
            };
            let limits = Limits {
                opening: Duration::from_millis(100),
                silence: Duration::from_millis(100),
                heartbeat_interval: Duration::from_millis(2),
                buffering: Duration::from_millis(15),
                stop: Duration::from_millis(5),
            };
            let error = session_with_clock(
                &mut wire,
                "http://192.168.1.9/stream",
                &state,
                limits,
                || began + Duration::from_millis(elapsed_ms.get()),
            )
            .unwrap_err();
            assert_eq!(wire.snapshots, 1);
            assert!(wire.pings >= 2);
            assert_eq!(state.view.lock().unwrap().confirmed_playing, !buffer);
            assert!(
                error.contains(if buffer { "buffered" } else { "healthy idle" }),
                "{error}"
            );
        }
    }
    #[test]
    fn controlled_clock_still_expires_a_silent_receiver_without_status_polling() {
        struct Silent {
            elapsed: std::rc::Rc<std::cell::Cell<u64>>,
            snapshots: usize,
        }
        impl Wire for Silent {
            fn send(&mut self, namespace: &str, _: &str, value: Value) -> Result<(), String> {
                if value["type"] == "GET_STATUS" {
                    assert_eq!(namespace, RECEIVER);
                    self.snapshots += 1;
                    assert_eq!(self.snapshots, 1);
                }
                Ok(())
            }
            fn receive(&mut self) -> Result<Option<(String, Value)>, String> {
                self.elapsed.set(self.elapsed.get() + 1);
                assert!(
                    self.elapsed.get() < 100,
                    "Session must enforce its deadline"
                );
                Ok(None)
            }
        }
        let elapsed = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut wire = Silent {
            elapsed: elapsed.clone(),
            snapshots: 0,
        };
        let began = Instant::now();
        let limits = Limits {
            opening: Duration::from_millis(100),
            silence: Duration::from_millis(10),
            heartbeat_interval: Duration::from_millis(2),
            buffering: Duration::from_millis(15),
            stop: Duration::from_millis(5),
        };
        let error = session_with_clock(
            &mut wire,
            "http://192.168.1.9/stream",
            &shared(),
            limits,
            || began + Duration::from_millis(elapsed.get()),
        )
        .unwrap_err();
        assert!(error.contains("heartbeat timed out"), "{error}");
        assert_eq!(elapsed.get(), 11);
        assert_eq!(wire.snapshots, 1);
    }
    fn read_message(stream: &mut impl Read) -> (String, Value) {
        let mut header = [0; 4];
        stream.read_exact(&mut header).unwrap();
        let length = u32::from_be_bytes(header) as usize;
        assert!(length <= 1024 * 1024);
        let mut frame = header.to_vec();
        frame.resize(length + 4, 0);
        stream.read_exact(&mut frame[4..]).unwrap();
        decoded(&mut frame).unwrap().unwrap()
    }
    fn response(stream: &mut impl Write, namespace: &str, data: Value) {
        // Actual TLS records carry split Cast frames; controller must retain partial packets.
        let frame = encoded(namespace, "sender-0", &data).unwrap();
        for chunk in frame.chunks(7) {
            stream.write_all(chunk).unwrap();
        }
        stream.flush().unwrap();
    }
    #[test]
    fn actual_tls_receiver_confirms_playing_heartbeat_and_stop_without_browser_lifetime() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let cert = rcgen::generate_simple_self_signed(vec!["fixture.local".into()]).unwrap();
        let key = rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der());
        let config = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![cert.cert.der().clone()], key.into())
            .unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let heartbeat = Arc::new(AtomicBool::new(false));
        let observed = heartbeat.clone();
        let receiver = std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(5);
            let socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < until);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            socket
                .set_write_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            socket.set_nonblocking(false).unwrap();
            socket.set_nodelay(true).unwrap(); // Windows accepted sockets inherit listener mode.
            let config = Arc::new(config);
            let mut tls = rustls::StreamOwned::new(
                rustls::ServerConnection::new(config.clone()).unwrap(),
                socket,
            );
            let mut loaded = false;
            let mut pong = false;
            let mut released = false;
            let current = || json!({"type":"RECEIVER_STATUS","status":{"applications":[{"appId":APP,"transportId":"fixture-transport","sessionId":"fixture-session"}]}});
            loop {
                let (namespace, data) = read_message(&mut tls);
                match (namespace.as_str(), data["type"].as_str().unwrap_or("")) {
                    (RECEIVER, "GET_STATUS") => response(
                        &mut tls,
                        RECEIVER,
                        if loaded {
                            current()
                        } else if released {
                            json!({"type":"RECEIVER_STATUS","status":{"applications":[]}})
                        } else {
                            json!({"type":"RECEIVER_STATUS","status":{"applications":[{"appId":APP,"transportId":"old-laptop-transport","sessionId":"old-laptop-session"}]}})
                        },
                    ),
                    (RECEIVER, "STOP") if !loaded => {
                        assert_eq!(data["sessionId"], "old-laptop-session");
                        released = true;
                        response(
                            &mut tls,
                            RECEIVER,
                            json!({"type":"RECEIVER_STATUS","status":{"applications":[]}}),
                        );
                    }
                    (RECEIVER, "LAUNCH") => {
                        assert!(
                            released,
                            "Fresh server session must first release the old DMR"
                        );
                        assert_eq!(data["appId"], APP);
                        response(&mut tls, RECEIVER, current());
                    }
                    (MEDIA, "LOAD") => {
                        assert_eq!(data["sessionId"], "fixture-session");
                        assert_eq!(data["media"]["streamType"], "LIVE");
                        assert_eq!(
                            data["media"]["contentId"],
                            "http://192.168.1.9:8790/api/google-cast/stream/test-token"
                        );
                        loaded = true;
                        response(
                            &mut tls,
                            MEDIA,
                            json!({"type":"MEDIA_STATUS","status":[{"playerState":"IDLE"}]}),
                        );
                        response(
                            &mut tls,
                            MEDIA,
                            json!({"type":"MEDIA_STATUS","status":[{"playerState":"BUFFERING"}]}),
                        );
                        response(
                            &mut tls,
                            MEDIA,
                            json!({"type":"MEDIA_STATUS","status":[{"mediaSessionId":77,"playerState":"PLAYING"}]}),
                        );
                        // A second actual TLS sender models closing the old laptop after new LOAD.
                        let stale = std::thread::spawn(move || {
                            let socket =
                                TcpStream::connect_timeout(&address, Duration::from_secs(2))
                                    .unwrap();
                            socket
                                .set_read_timeout(Some(Duration::from_secs(3)))
                                .unwrap();
                            socket
                                .set_write_timeout(Some(Duration::from_secs(3)))
                                .unwrap();
                            let client = rustls::ClientConfig::builder()
                                .dangerous()
                                .with_custom_certificate_verifier(Arc::new(
                                    rust_cast::NoCertificateVerification {},
                                ))
                                .with_no_client_auth();
                            let conn = rustls::ClientConnection::new(
                                Arc::new(client),
                                rustls::pki_types::ServerName::IpAddress(address.ip().into()),
                            )
                            .unwrap();
                            let mut old = rustls::StreamOwned::new(conn, socket);
                            old.write_all(&encoded(RECEIVER,"receiver-0",&json!({"type":"STOP","requestId":99,"sessionId":"old-laptop-session"})).unwrap()).unwrap();
                            let (_, status) = read_message(&mut old);
                            assert_eq!(
                                status["status"]["applications"][0]["sessionId"],
                                "fixture-session"
                            );
                        });
                        let until = Instant::now() + Duration::from_secs(3);
                        let old_socket = loop {
                            match listener.accept() {
                                Ok((socket, _)) => break socket,
                                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                    assert!(Instant::now() < until);
                                    std::thread::sleep(Duration::from_millis(5));
                                }
                                Err(e) => panic!("{e}"),
                            }
                        };
                        old_socket.set_nonblocking(false).unwrap();
                        old_socket.set_nodelay(true).unwrap();
                        old_socket
                            .set_read_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        old_socket
                            .set_write_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        let mut old = rustls::StreamOwned::new(
                            rustls::ServerConnection::new(config.clone()).unwrap(),
                            old_socket,
                        );
                        let (ns, stop) = read_message(&mut old);
                        assert_eq!(ns, RECEIVER);
                        assert_eq!(stop["type"], "STOP");
                        assert_eq!(stop["sessionId"], "old-laptop-session");
                        assert_ne!(stop["sessionId"], "fixture-session");
                        response(&mut old, RECEIVER, current());
                        stale.join().unwrap();
                        response(&mut tls, RECEIVER, current());
                        response(
                            &mut tls,
                            MEDIA,
                            json!({"type":"MEDIA_STATUS","status":[{"mediaSessionId":77,"playerState":"PLAYING"}]}),
                        );
                        response(&mut tls, HEARTBEAT, json!({"type":"PING"}));
                    }
                    (MEDIA, "GET_STATUS") => {
                        assert_eq!(data["mediaSessionId"], 77);
                        response(
                            &mut tls,
                            MEDIA,
                            json!({"type":"MEDIA_STATUS","status":[{"mediaSessionId":77,"playerState":"PLAYING"}]}),
                        );
                    }
                    (HEARTBEAT, "PONG") => {
                        pong = true;
                        observed.store(true, Relaxed);
                    }
                    (RECEIVER, "STOP") => {
                        assert!(loaded && pong);
                        assert_eq!(data["sessionId"], "fixture-session");
                        response(
                            &mut tls,
                            RECEIVER,
                            json!({"type":"RECEIVER_STATUS","status":{"applications":[]}}),
                        );
                        break;
                    }
                    _ => {}
                }
            }
        });
        let state = shared();
        let worker_state = state.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let result = control(
                Device {
                    id: "fixture".into(),
                    name: "Generated speaker".into(),
                    address,
                },
                "http://192.168.1.9:8790/api/google-cast/stream/test-token".into(),
                worker_state,
            );
            tx.send(result).unwrap();
        });
        let until = Instant::now() + Duration::from_secs(8);
        loop {
            if state.view.lock().unwrap().confirmed_playing && heartbeat.load(Relaxed) {
                break;
            }
            assert!(Instant::now() < until, "receiver confirmation timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(state.view.lock().unwrap().state, "playing");
        state.cancel.store(true, Relaxed);
        rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        worker.join().unwrap();
        receiver.join().unwrap();
        let view = state.view.lock().unwrap();
        assert!(view.confirmed_stopped);
        assert!(!view.confirmed_playing);
        assert!(!state.valid.load(Relaxed));
    }
}
