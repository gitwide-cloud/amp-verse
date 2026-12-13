//! Primary app-managed shared-library event transport. Native filesystem notifications
//! are supplementary. Connections are opened once on startup/discovery or explicit
//! reconnect, never on a timer. This transport cannot issue playback/control requests.
use super::*;
use axum::extract::ConnectInfo;
use hmac::{Hmac, Mac};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sha2::Sha256;
use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, SocketAddr},
    sync::Mutex as StdMutex,
    time::Duration,
};
const MAX_PEERS: usize = 16;
const MAX_EVENT: usize = 16 * 1024;
type Signature = Hmac<Sha256>;
#[derive(Clone, Copy, PartialEq)]
enum Link {
    Connecting,
    Connected,
    Disconnected,
}
#[derive(Clone, Copy)]
enum PeerAdmission {
    Discovered,
    Authenticated,
}
struct Peer {
    authenticated: bool,
    address: SocketAddr,
    link: Link,
    inbound: usize,
    inbound_generation: u64,
    inbound_cancel: Option<tokio::sync::oneshot::Sender<()>>,
    generation: u64,
    task: Option<tokio::task::JoinHandle<()>>,
}
#[derive(Default)]
pub(super) struct Peers {
    peers: StdMutex<HashMap<String, Peer>>,
    nonces: StdMutex<VecDeque<(String, String, u64)>>,
    commits: StdMutex<HashMap<(String, String), Cursor>>,
    stopped: std::sync::atomic::AtomicBool,
}
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn private(address: SocketAddr) -> bool {
    address.port() > 0
        && match address.ip() {
            IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
            IpAddr::V6(ip) => {
                ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
            }
        }
}
fn message(target: &str, sender: &str, library: &str, port: u16, nonce: &str, time: u64) -> String {
    format!("AMP_LIBRARY_EVENTS_V1\n{target}\n{sender}\n{library}\n{port}\n{nonce}\n{time}")
}
fn signature(key: &str, message: &str) -> String {
    let mut mac =
        Signature::new_from_slice(key.as_bytes()).expect("HMAC accepts arbitrary key size");
    mac.update(message.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn verify_signature(key: &str, message: &str, encoded: &str) -> bool {
    if encoded.len() != 64 {
        return false;
    }
    let mut bytes = [0u8; 32];
    for (index, chunk) in encoded.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let Some(high) = (chunk[0] as char).to_digit(16) else {
            return false;
        };
        let Some(low) = (chunk[1] as char).to_digit(16) else {
            return false;
        };
        bytes[index] = ((high << 4) | low) as u8;
    }
    let mut mac =
        Signature::new_from_slice(key.as_bytes()).expect("HMAC accepts arbitrary key size");
    mac.update(message.as_bytes());
    mac.verify_slice(&bytes).is_ok()
}
impl Peers {
    fn status(&self, host: &catalog::Catalog) {
        let peers = self.peers.lock().unwrap();
        let connected = peers
            .values()
            .filter(|p| p.link == Link::Connected && p.inbound > 0)
            .count();
        let state = if peers.is_empty() {
            "none"
        } else if peers.values().any(|p| p.link == Link::Disconnected) {
            "disconnected"
        } else if connected == peers.len() {
            "connected"
        } else {
            "connecting"
        };
        host.events
            .peer_state(state, peers.len() as u32, connected as u32);
    }
    fn update_link(&self, id: &str, generation: u64, link: Link) {
        let mut peers = self.peers.lock().unwrap();
        if let Some(peer) = peers.get_mut(id)
            && peer.generation == generation
        {
            peer.link = link;
            peer.authenticated |= link == Link::Connected;
            if link == Link::Disconnected && !peer.authenticated && peer.inbound == 0 {
                peers.remove(id);
            }
        }
    }
    fn set_link(&self, host: &catalog::Catalog, id: &str, generation: u64, link: Link) {
        self.update_link(id, generation, link);
        self.status(host);
    }
    pub fn stop(&self) {
        self.stopped
            .store(true, std::sync::atomic::Ordering::Release);
        for peer in self.peers.lock().unwrap().values_mut() {
            if let Some(task) = peer.task.take() {
                task.abort();
            }
            peer.link = Link::Disconnected;
            if let Some(cancel) = peer.inbound_cancel.take() {
                let _ = cancel.send(());
            }
        }
    }
    fn remember_nonce(&self, sender: &str, nonce: &str, time: u64) -> bool {
        let Ok(now) = amp_core::coordination::now() else {
            return false;
        };
        let mut seen = self.nonces.lock().unwrap();
        seen.retain(|entry| now.abs_diff(entry.2) <= 60000);
        if seen.len() >= MAX_PEERS * 64
            || seen
                .iter()
                .any(|entry| entry.0 == sender && entry.1 == nonce)
        {
            return false;
        }
        seen.push_back((sender.to_owned(), nonce.to_owned(), time));
        true
    }
    fn connect(
        self: &Arc<Self>,
        host: &Arc<catalog::Catalog>,
        id: String,
        address: SocketAddr,
        reconnect: bool,
        admission: PeerAdmission,
    ) -> Result<(), String> {
        if self.stopped.load(std::sync::atomic::Ordering::Acquire)
            || !safe_id(&id)
            || !private(address)
            || id == host.current().server_id
        {
            return Err("Invalid event peer".into());
        }
        let mut peers = self.peers.lock().unwrap();
        let generation = if let Some(old) = peers.get_mut(&id) {
            old.authenticated |= matches!(admission, PeerAdmission::Authenticated);
            if old.address == address && old.link != Link::Disconnected {
                return Ok(());
            }
            if !reconnect {
                if old.address == address {
                    return Ok(());
                }
                return Err("Event peer origin changed; explicit reconnect required".into());
            }
            if let Some(task) = old.task.take() {
                task.abort();
            }
            old.generation.saturating_add(1)
        } else {
            if peers.len() >= MAX_PEERS {
                return Err("Event peer limit reached".into());
            }
            1
        };
        let authenticated = matches!(admission, PeerAdmission::Authenticated)
            || peers.get(&id).is_some_and(|peer| peer.authenticated);
        let inbound = peers.get(&id).map_or(0, |p| p.inbound);
        let inbound_generation = peers.get(&id).map_or(0, |p| p.inbound_generation);
        let inbound_cancel = peers.get_mut(&id).and_then(|p| p.inbound_cancel.take());
        peers.insert(
            id.clone(),
            Peer {
                authenticated,
                address,
                link: Link::Connecting,
                inbound,
                inbound_generation,
                inbound_cancel,
                generation,
                task: None,
            },
        );
        let manager = self.clone();
        let weak = Arc::downgrade(host);
        let task_id = id.clone();
        let task = tokio::spawn(async move {
            let result = subscribe(&weak, &manager, &task_id, address, generation).await;
            if let Some(host) = weak.upgrade() {
                manager.set_link(&host, &task_id, generation, Link::Disconnected);
                if result.is_err() {
                    eprintln!(
                        "Shared Library event peer disconnected; explicit reconnect is required"
                    );
                }
            }
        });
        peers.get_mut(&id).unwrap().task = Some(task);
        drop(peers);
        self.status(host);
        Ok(())
    }
    pub async fn discover(
        self: &Arc<Self>,
        host: &Arc<catalog::Catalog>,
        reconnect: bool,
    ) -> Result<(), String> {
        let port = std::env::var("AMP_CAST_DISCOVERY_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(amp_core::discovery::PORT);
        if port == 0 {
            host.events.peer_state("discovery_disabled", 0, 0);
            return Err("Peer discovery is disabled".into());
        }
        let socket = tokio::net::UdpSocket::bind("0.0.0.0:0")
            .await
            .map_err(|e| e.to_string())?;
        socket.set_broadcast(true).map_err(|e| e.to_string())?;
        // One bounded discovery action. No repeat sends and no periodic rediscovery.
        for ip in ["255.255.255.255", "127.0.0.1"] {
            socket
                .send_to(amp_core::discovery::QUERY, format!("{ip}:{port}"))
                .await
                .map_err(|e| e.to_string())?;
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        let mut packet = [0u8; 2048];
        let mut seen = std::collections::HashSet::new();
        while let Ok(Ok((length, peer))) =
            tokio::time::timeout_at(deadline, socket.recv_from(&mut packet)).await
        {
            let Some(found) = amp_core::discovery::parse_reply(&packet[..length], peer) else {
                continue;
            };
            if !seen.insert(found.info.server_id.clone()) || seen.len() > MAX_PEERS {
                continue;
            }
            let Ok(address) = found.address.parse::<SocketAddr>() else {
                continue;
            };
            if found.info.server_id != host.current().server_id && private(address) {
                let _ = self.connect(
                    host,
                    found.info.server_id,
                    address,
                    reconnect,
                    PeerAdmission::Discovered,
                );
            }
        }
        Ok(())
    }
}
struct Connection(tokio::task::JoinHandle<()>);
impl Drop for Connection {
    fn drop(&mut self) {
        self.0.abort();
    }
}
async fn http_request(
    address: SocketAddr,
    request: axum::http::Request<Body>,
) -> Result<(hyper::Response<hyper::body::Incoming>, Connection), String> {
    let stream = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::net::TcpStream::connect(address),
    )
    .await
    .map_err(|_| "Event peer connect timed out")?
    .map_err(|e| e.to_string())?;
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(stream))
            .await
            .map_err(|e| e.to_string())?;
    let connection = Connection(tokio::spawn(async move {
        let _ = connection.await;
    }));
    let response = tokio::time::timeout(Duration::from_secs(5), sender.send_request(request))
        .await
        .map_err(|_| "Event peer handshake timed out")?
        .map_err(|e| e.to_string())?;
    Ok((response, connection))
}
async fn public_identity(address: SocketAddr) -> Result<Value, String> {
    let request = axum::http::Request::builder()
        .uri("/api/status")
        .header("host", address.to_string())
        .body(Body::empty())
        .map_err(|e| e.to_string())?;
    let (response, _connection) = http_request(address, request).await?;
    if response.status() != StatusCode::OK {
        return Err("Event peer identity unavailable".into());
    }
    let body = tokio::time::timeout(
        Duration::from_secs(5),
        axum::body::to_bytes(Body::new(response.into_body()), 65536),
    )
    .await
    .map_err(|_| "Event peer identity timed out")?
    .map_err(|e| e.to_string())?;
    serde_json::from_slice(&body).map_err(|e| e.to_string())
}
fn counter(value: &Value, name: &str) -> Result<u64, String> {
    value["changes"][name]
        .as_u64()
        .ok_or_else(|| "Invalid event peer counters".into())
}
#[derive(Default)]
struct Cursor {
    epoch: Option<String>,
    revision: u64,
    changes: HashMap<&'static str, u64>,
}
impl Cursor {
    fn accept(
        &mut self,
        event: &str,
        id: &str,
        value: &Value,
        server: &str,
        library: &str,
    ) -> Result<Vec<&'static str>, String> {
        let epoch = value["epoch"]
            .as_str()
            .filter(|e| e.len() == 36)
            .ok_or("Invalid event peer epoch")?;
        let revision = value["revision"]
            .as_u64()
            .ok_or("Invalid event peer revision")?;
        if value["version"] != 1
            || value["server_id"] != server
            || value["library_id"] != library
            || value["watch_state"] != "ready"
            || id != format!("{epoch}:{revision}")
        {
            return Err("Event peer identity or protocol changed".into());
        }
        let first = self.epoch.is_none();
        if (first && event != "ready") || (!first && event != "changed") {
            return Err("Invalid event peer sequence".into());
        }
        if !first && (self.epoch.as_deref() != Some(epoch) || revision < self.revision) {
            return Err("Event peer cursor moved backwards".into());
        }
        let mut changed = vec![];
        let mut next = HashMap::new();
        for name in [
            "playlists",
            "catalog",
            "preparation",
            "analysis",
            "tasks",
            "library",
        ] {
            let count = counter(value, name)?;
            if let Some(old) = self.changes.get(name) {
                if count < *old {
                    return Err("Event peer counters moved backwards".into());
                }
                if count > *old {
                    changed.push(name);
                }
            }
            next.insert(name, count);
        }
        self.epoch = Some(epoch.to_owned());
        self.revision = revision;
        self.changes = next;
        if first {
            Ok(vec!["library"])
        } else {
            Ok(changed)
        }
    }
}
async fn subscribe(
    weak: &std::sync::Weak<catalog::Catalog>,
    manager: &Arc<Peers>,
    peer_id: &str,
    address: SocketAddr,
    generation: u64,
) -> Result<(), String> {
    let host = weak.upgrade().ok_or("Server closed")?;
    let cast = host.current();
    let identity = public_identity(address).await?;
    if identity["server_id"] != peer_id
        || identity["library_id"].as_str() != cast.library_id.as_deref()
        || identity["capabilities"]["library_events"] != 1
    {
        return Err("Event peer Library identity unsupported".into());
    }
    let root = cast.root.clone();
    let library = cast.library_id.clone().ok_or("Library not ready")?;
    let key_library = library.clone();
    let key =
        tokio::task::spawn_blocking(move || library_events::read_event_key(&root, &key_library))
            .await
            .map_err(|e| e.to_string())??;
    let port = cast
        .listen_address
        .lock()
        .unwrap()
        .ok_or("Server event address unavailable")?
        .port();
    let sender = cast.server_id.clone();
    let nonce = amp_core::coordination::token();
    let time = amp_core::coordination::now()?;
    let signed = signature(
        &key,
        &message(peer_id, &sender, &library, port, &nonce, time),
    );
    let request = axum::http::Request::builder()
        .uri("/api/library/peer-events")
        .header("host", address.to_string())
        .header("x-amp-peer-library", &library)
        .header("x-amp-peer-target", peer_id)
        .header("x-amp-peer-server", &sender)
        .header("x-amp-peer-port", port.to_string())
        .header("x-amp-peer-nonce", &nonce)
        .header("x-amp-peer-time", time.to_string())
        .header("x-amp-peer-signature", signed)
        .body(Body::empty())
        .map_err(|e| e.to_string())?;
    drop(cast);
    drop(host);
    let (response, _connection) = http_request(address, request).await?;
    if response.status() != StatusCode::OK
        || !response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/event-stream"))
    {
        return Err("Event peer refused subscription".into());
    }
    let mut body = response.into_body();
    let mut pending = Vec::<u8>::new();
    let mut data = String::new();
    let mut event = String::new();
    let mut id = String::new();
    let mut cursor = Cursor::default();
    let initial_deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let frame = if cursor.epoch.is_none() {
            tokio::time::timeout_at(initial_deadline, body.frame())
                .await
                .map_err(|_| "Event peer initial frame timed out")?
        } else {
            body.frame().await
        };
        let Some(frame) = frame else { break };

        let frame = frame.map_err(|e| e.to_string())?;
        let Ok(bytes) = frame.into_data() else {
            continue;
        };
        if pending.len() + bytes.len() > MAX_EVENT * 2 {
            return Err("Event peer frame exceeds bound".into());
        }
        pending.extend_from_slice(&bytes);
        while let Some(end) = pending.iter().position(|b| *b == b'\n') {
            let line = String::from_utf8(pending.drain(..=end).collect())
                .map_err(|_| "Invalid peer event text")?;
            let line = line.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                if !data.is_empty() {
                    let envelope: Value = serde_json::from_str(&data).map_err(|e| e.to_string())?;
                    let payload = envelope["payload"]
                        .as_str()
                        .ok_or("Missing signed event payload")?;
                    let proof = envelope["signature"]
                        .as_str()
                        .ok_or("Missing event signature")?;
                    if !verify_signature(
                        &key,
                        &format!("AMP_LIBRARY_EVENTS_FRAME_V1\n{nonce}\n{event}\n{id}\n{payload}"),
                        proof,
                    ) {
                        return Err("Event peer frame signature rejected".into());
                    }
                    let value: Value = serde_json::from_str(payload).map_err(|e| e.to_string())?;
                    let changed = cursor.accept(&event, &id, &value, peer_id, &library)?;
                    let host = weak.upgrade().ok_or("Server closed")?;
                    playlist_sync::verify_library(&host.current())?;
                    manager.set_link(&host, peer_id, generation, Link::Connected);
                    for kind in changed {
                        host.events.verified_peer(kind);
                    }
                }
                data.clear();
                event.clear();
                id.clear();
            } else if let Some(value) = line.strip_prefix("data:") {
                if data.len() + value.len() > MAX_EVENT {
                    return Err("Event peer data exceeds bound".into());
                }
                if !data.is_empty() {
                    data.push('\n');
                }
                data.push_str(value.trim_start_matches(' '));
            } else if let Some(value) = line.strip_prefix("event:") {
                event = value.trim().to_owned();
            } else if let Some(value) = line.strip_prefix("id:") {
                id = value.trim().to_owned();
            }
        }
    }
    Err("Event peer stream closed".into())
}
struct Inbound {
    manager: std::sync::Weak<Peers>,
    host: std::sync::Weak<catalog::Catalog>,
    id: String,
    generation: u64,
}
impl Drop for Inbound {
    fn drop(&mut self) {
        if let (Some(manager), Some(host)) = (self.manager.upgrade(), self.host.upgrade()) {
            if let Some(peer) = manager.peers.lock().unwrap().get_mut(&self.id)
                && peer.inbound_generation == self.generation
            {
                peer.inbound = 0;
                peer.inbound_cancel.take();
            }
            manager.status(&host);
        }
    }
}
pub(super) fn routes(host: Arc<catalog::Catalog>) -> Router {
    Router::new()
        .route("/api/library/peer-events", get(incoming))
        .route("/api/library/peer-change", post(commit_change))
        .route("/api/library/peers/reconnect", post(reconnect))
        .with_state(host)
}
async fn reconnect(State(host): State<Arc<catalog::Catalog>>, headers: HeaderMap) -> Response {
    if let Some(response) = playlist_sync::authority_failure(&host.current(), &headers) {
        return response;
    }
    let peers = host.peers.clone();
    match peers.discover(&host, true).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(
                json!({"error":"Library peer discovery unavailable; no alternate route was used"}),
            ),
        )
            .into_response(),
    }
}
/// Authenticated notification only: it contains no playlist content, media or commands.
async fn commit_change(
    State(host): State<Arc<catalog::Catalog>>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    if !private(remote) || headers.contains_key("origin") || headers.contains_key("sec-fetch-site")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    };
    let target = header("x-amp-peer-target");
    let sender = header("x-amp-peer-server");
    let library = header("x-amp-peer-library");
    let nonce = header("x-amp-peer-nonce");
    let Ok(time) = header("x-amp-peer-time").parse::<u64>() else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let cast = host.current();
    if !safe_id(sender)
        || !safe_id(target)
        || !safe_id(library)
        || nonce.len() != 36
        || !safe_id(nonce)
        || target != cast.server_id
        || Some(library) != cast.library_id.as_deref()
        || amp_core::coordination::now().map_or(true, |now| now.abs_diff(time) > 60000)
        || playlist_sync::verify_library(&cast).is_err()
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let root = cast.root.clone();
    let wanted = library.to_owned();
    let Ok(Ok(key)) =
        tokio::task::spawn_blocking(move || library_events::read_event_key(&root, &wanted)).await
    else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let Ok(bytes) = axum::body::to_bytes(body, 8192).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    use sha2::Digest;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let proof =
        format!("AMP_LIBRARY_CHANGE_V1\n{target}\n{sender}\n{library}\n{nonce}\n{time}\n{digest}");
    if !verify_signature(&key, &proof, header("x-amp-peer-signature"))
        || !host.peers.remember_nonce(sender, nonce, time)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(epoch) = value["process_epoch"]
        .as_str()
        .filter(|s| s.len() == 36 && safe_id(s))
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(sequence) = value["sequence"].as_u64().filter(|v| *v > 0) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if value["version"] != 1 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let normalized = json!({"version":1,"server_id":sender,"library_id":library,"epoch":epoch,"revision":sequence,"watch_state":"ready","changes":value["changes"]});
    let changed = {
        let mut cursors = host.peers.commits.lock().unwrap();
        let index = (sender.to_owned(), epoch.to_owned());
        if !cursors.contains_key(&index) && cursors.len() >= 128 {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        let cursor = cursors.entry(index).or_default();
        let event = if cursor.epoch.is_none() {
            "ready"
        } else {
            "changed"
        };
        match cursor.accept(
            event,
            &format!("{epoch}:{sequence}"),
            &normalized,
            sender,
            library,
        ) {
            Ok(kinds) => kinds,
            Err(_) => return StatusCode::CONFLICT.into_response(),
        }
    };
    for kind in changed {
        host.events.publish(kind);
    }
    let acknowledgment = signature(
        &key,
        &format!(
            "AMP_LIBRARY_CHANGE_ACK_V1\n{target}\n{sender}\n{library}\n{nonce}\n{time}\n{digest}\n{epoch}\n{sequence}"
        ),
    );
    Json(json!({"accepted":true,"server_id":target,"library_id":library,"process_epoch":epoch,"sequence":sequence,"ack_signature":acknowledgment})).into_response()
}

async fn incoming(
    State(host): State<Arc<catalog::Catalog>>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let rejected = || StatusCode::FORBIDDEN.into_response();
    if !private(remote) || headers.contains_key("origin") || headers.contains_key("sec-fetch-site")
    {
        return rejected();
    }
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    };
    let target = header("x-amp-peer-target");
    let sender = header("x-amp-peer-server");
    let library = header("x-amp-peer-library");
    let nonce = header("x-amp-peer-nonce");
    let Ok(port) = header("x-amp-peer-port").parse::<u16>() else {
        return rejected();
    };
    let Ok(time) = header("x-amp-peer-time").parse::<u64>() else {
        return rejected();
    };
    let cast = host.current();
    if port == 0
        || !safe_id(sender)
        || !safe_id(target)
        || !safe_id(library)
        || nonce.len() != 36
        || !safe_id(nonce)
        || sender == target
        || target != cast.server_id
        || Some(library) != cast.library_id.as_deref()
        || amp_core::coordination::now().map_or(true, |now| now.abs_diff(time) > 60000)
    {
        return rejected();
    }
    if playlist_sync::verify_library(&cast).is_err() {
        return rejected();
    }
    let root = cast.root.clone();
    let key_library = library.to_owned();
    let Ok(Ok(key)) =
        tokio::task::spawn_blocking(move || library_events::read_event_key(&root, &key_library))
            .await
    else {
        return rejected();
    };
    if !verify_signature(
        &key,
        &message(target, sender, library, port, nonce, time),
        header("x-amp-peer-signature"),
    ) || !host.peers.remember_nonce(sender, nonce, time)
    {
        return rejected();
    }
    let address = SocketAddr::new(remote.ip(), port);
    if host
        .peers
        .connect(
            &host,
            sender.to_owned(),
            address,
            true,
            PeerAdmission::Authenticated,
        )
        .is_err()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let (cancel, mut cancelled) = tokio::sync::oneshot::channel();
    let generation = {
        let mut peers = host.peers.peers.lock().unwrap();
        let peer = peers.get_mut(sender).unwrap();
        if let Some(old) = peer.inbound_cancel.replace(cancel) {
            let _ = old.send(());
        }
        peer.inbound_generation = peer.inbound_generation.saturating_add(1);
        peer.inbound = 1;
        peer.inbound_generation
    };
    host.peers.status(&host);
    let guard = Inbound {
        manager: Arc::downgrade(&host.peers),
        host: Arc::downgrade(&host),
        id: sender.to_owned(),
        generation,
    };
    let mut changes = host.events.subscribe_local();
    let server_id = cast.server_id.clone();
    let library_id = library.to_owned();
    let session_nonce = nonce.to_owned();
    let stream = async_stream::stream! {
        let _guard=guard;let mut first=true;
        loop{
            let revision=changes.borrow_and_update().clone();
            let mut value=serde_json::to_value(&revision).expect("revision serialization");
            value["server_id"]=json!(server_id);value["library_id"]=json!(library_id);
            let name=if first{"ready"}else{"changed"};
            let id=format!("{}:{}",revision.epoch,revision.revision);
            let payload=serde_json::to_string(&value).expect("revision serialization");
            let proof=signature(&key,&format!("AMP_LIBRARY_EVENTS_FRAME_V1\n{session_nonce}\n{name}\n{id}\n{payload}"));
            yield axum::response::sse::Event::default().event(name).id(id)
                .json_data(json!({"payload":payload,"signature":proof})).map_err(std::io::Error::other);
            first=false;
            tokio::select! {
                result=changes.changed()=>{if result.is_err(){break;}},
                _=&mut cancelled=>break,
            }
        }
    };
    axum::response::sse::Sse::new(stream).into_response()
}
pub(super) fn start(host: &Arc<catalog::Catalog>) -> tokio::task::JoinHandle<()> {
    let weak = Arc::downgrade(host);
    let mut events = host.events.subscribe();
    tokio::spawn(async move {
        loop {
            let Some(host) = weak.upgrade() else { return };
            if host.current().catalog_ready {
                let peers = host.peers.clone();
                if peers.discover(&host, false).await.is_err() {
                    host.events.peer_state("discovery_failed", 0, 0);
                }
                return;
            }
            drop(host);
            if events.changed().await.is_err() {
                return;
            }
            events.borrow_and_update();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;
    fn pending_peer(authenticated: bool, generation: u64) -> Peer {
        Peer {
            authenticated,
            address: "127.0.0.1:1".parse().unwrap(),
            link: Link::Connecting,
            inbound: 0,
            inbound_generation: 0,
            inbound_cancel: None,
            generation,
            task: None,
        }
    }
    #[test]
    fn failed_unverified_candidates_release_capacity() {
        let peers = Peers::default();
        for n in 0..MAX_PEERS {
            peers
                .peers
                .lock()
                .unwrap()
                .insert(n.to_string(), pending_peer(false, 1));
        }
        for n in 0..MAX_PEERS {
            peers.update_link(&n.to_string(), 1, Link::Disconnected);
        }
        assert!(peers.peers.lock().unwrap().is_empty());
    }
    #[test]
    fn verified_peer_stays_listed_after_disconnect() {
        let peers = Peers::default();
        peers
            .peers
            .lock()
            .unwrap()
            .insert("peer".into(), pending_peer(false, 2));
        peers.update_link("peer", 2, Link::Connected);
        peers.update_link("peer", 2, Link::Disconnected);
        let entries = peers.peers.lock().unwrap();
        assert!(entries["peer"].authenticated);
        assert!(entries["peer"].link == Link::Disconnected);
    }
    #[test]
    fn obsolete_failure_does_not_remove_new_candidate() {
        let peers = Peers::default();
        peers
            .peers
            .lock()
            .unwrap()
            .insert("peer".into(), pending_peer(false, 3));
        peers.update_link("peer", 2, Link::Disconnected);
        assert!(peers.peers.lock().unwrap()["peer"].link == Link::Connecting);
    }
    #[tokio::test]
    async fn authenticated_inbound_upgrades_existing_candidate_before_return() {
        let root = tempfile::tempdir().unwrap();
        let host = fixture(root.path(), "server-a").await;
        let candidate = pending_peer(false, 1);
        let address = candidate.address;
        host.peers
            .peers
            .lock()
            .unwrap()
            .insert("server-b".into(), candidate);
        host.peers
            .connect(
                &host,
                "server-b".into(),
                address,
                true,
                PeerAdmission::Authenticated,
            )
            .unwrap();
        host.peers.update_link("server-b", 1, Link::Disconnected);
        assert!(host.peers.peers.lock().unwrap()["server-b"].authenticated);
    }
    fn revision(
        server: &str,
        library: &str,
        epoch: &str,
        rev: u64,
        playlists: u64,
        prep: u64,
    ) -> Value {
        json!({"version":1,"server_id":server,"library_id":library,"epoch":epoch,"revision":rev,
            "watch_state":"ready","changes":{"playlists":playlists,"catalog":0,"preparation":prep,
                "analysis":0,"tasks":0,"library":0}})
    }
    #[test]
    fn hmac_binds_every_authority_field_and_replay_memory_never_evicts_live_nonce() {
        let key = "event-only-key";
        let time = amp_core::coordination::now().unwrap();
        let text = message("target", "sender", "library", 8787, "nonce", time);
        let signed = signature(key, &text);
        assert!(verify_signature(key, &text, &signed));
        let frame = "AMP_LIBRARY_EVENTS_FRAME_V1\nnonce\nchanged\nid\n{payload}";
        let frame_signature = signature(key, frame);
        assert!(verify_signature(key, frame, &frame_signature));
        assert!(!verify_signature(
            key,
            &frame.replace("{payload}", "{tampered}"),
            &frame_signature
        ));
        assert!(!verify_signature(
            key,
            &frame.replace("nonce", "other-session"),
            &frame_signature
        ));
        assert!(!verify_signature("other-root", &text, &signed));
        for altered in [
            message("other", "sender", "library", 8787, "nonce", time),
            message("target", "sender", "other", 8787, "nonce", time),
            message("target", "sender", "library", 8788, "nonce", time),
            message("target", "sender", "library", 8787, "other", time),
        ] {
            assert!(!verify_signature(key, &altered, &signed));
        }
        let peers = Peers::default();
        assert!(peers.remember_nonce("peer", "first", time));
        assert!(!peers.remember_nonce("peer", "first", time));
        for index in 1..MAX_PEERS * 64 {
            assert!(peers.remember_nonce("peer", &index.to_string(), time));
        }
        assert!(!peers.remember_nonce("peer", "overflow", time));
        assert!(!peers.remember_nonce("peer", "first", time));
    }
    #[test]
    fn peer_cursor_retains_all_coalesced_kinds_and_rejects_regression_or_identity_change() {
        let epoch = amp_core::coordination::token();
        let mut cursor = Cursor::default();
        let first = revision("peer", "library", &epoch, 7, 4, 2);
        assert_eq!(
            cursor
                .accept("ready", &format!("{epoch}:7"), &first, "peer", "library")
                .unwrap(),
            ["library"]
        );
        let next = revision("peer", "library", &epoch, 20, 5, 12);
        assert_eq!(
            cursor
                .accept("changed", &format!("{epoch}:20"), &next, "peer", "library")
                .unwrap(),
            ["playlists", "preparation"]
        );
        let backwards = revision("peer", "library", &epoch, 21, 3, 12);
        assert!(
            cursor
                .accept(
                    "changed",
                    &format!("{epoch}:21"),
                    &backwards,
                    "peer",
                    "library"
                )
                .is_err()
        );
        assert!(
            cursor
                .accept(
                    "changed",
                    &format!("{epoch}:20"),
                    &next,
                    "replacement",
                    "library"
                )
                .is_err()
        );
        assert!(
            cursor
                .accept(
                    "changed",
                    &format!("{epoch}:19"),
                    &revision("peer", "library", &epoch, 19, 5, 12),
                    "peer",
                    "library"
                )
                .is_err()
        );
    }
    async fn fixture(root: &std::path::Path, server: &str) -> Arc<catalog::Catalog> {
        std::fs::create_dir_all(root.join("ampdj")).unwrap();
        std::fs::write(
            root.join("ampdj/library.json"),
            r#"{"version":1,"id":"library"}"#,
        )
        .unwrap();
        let host = catalog::Catalog::loading(
            root.into(),
            Some("user-playback-password".into()),
            server.into(),
            format!("station-{server}"),
            "Station".into(),
        );
        host.publish_initial(root.into(), amp_core::scan(root).unwrap(), "library".into())
            .await;
        host.events.disable_external();
        host
    }
    #[tokio::test]
    async fn peer_route_requires_event_hmac_identity_fresh_nonce_and_non_browser_origin() {
        let root = tempfile::tempdir().unwrap();
        let host = fixture(root.path(), "target").await;
        let key = library_events::read_event_key(root.path(), "library").unwrap();
        let nonce = amp_core::coordination::token();
        let time = amp_core::coordination::now().unwrap();
        let request = |key: &str, library: &str, origin: bool| {
            let mut request = axum::http::Request::builder()
                .uri("/api/library/peer-events")
                .extension(ConnectInfo(
                    "127.0.0.1:32123".parse::<SocketAddr>().unwrap(),
                ))
                .header("x-amp-peer-target", "target")
                .header("x-amp-peer-server", "sender")
                .header("x-amp-peer-library", library)
                .header("x-amp-peer-port", "1")
                .header("x-amp-peer-nonce", &nonce)
                .header("x-amp-peer-time", time.to_string())
                .header(
                    "x-amp-peer-signature",
                    signature(key, &message("target", "sender", library, 1, &nonce, time)),
                );
            if origin {
                request = request.header("origin", "http://127.0.0.1");
            }
            request.body(Body::empty()).unwrap()
        };
        for request in [
            request("wrong", "library", false),
            request(&key, "replacement", false),
            request(&key, "library", true),
        ] {
            assert_eq!(
                host.router().oneshot(request).await.unwrap().status(),
                StatusCode::FORBIDDEN
            );
        }
        assert!(host.peers.peers.lock().unwrap().is_empty());
        let response = host
            .router()
            .oneshot(request(&key, "library", false))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        drop(response);
        assert_eq!(
            host.router()
                .oneshot(request(&key, "library", false))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert!(!host.current().station.lock().await.running);
        host.peers.stop();
    }
    #[tokio::test]
    async fn signed_desktop_commit_notifies_once_without_audio_or_document_mutation() {
        use sha2::Digest;
        let root = tempfile::tempdir().unwrap();
        let host = fixture(root.path(), "target").await;
        let key = library_events::read_event_key(root.path(), "library").unwrap();
        let epoch = amp_core::coordination::token();
        let time = amp_core::coordination::now().unwrap();
        let payload=serde_json::to_vec(&json!({"version":1,"process_epoch":epoch,"sequence":1,"changes":{"playlists":1,"catalog":0,"preparation":0,"analysis":0,"tasks":0,"library":0}})).unwrap();
        let request = |secret: &str, nonce: &str, origin: bool| {
            let digest = format!("{:x}", Sha256::digest(&payload));
            let proof = format!(
                "AMP_LIBRARY_CHANGE_V1\ntarget\nsender\nlibrary\n{nonce}\n{time}\n{digest}"
            );
            let mut request = axum::http::Request::post("/api/library/peer-change")
                .extension(ConnectInfo("127.0.0.1:1234".parse::<SocketAddr>().unwrap()))
                .header("x-amp-peer-target", "target")
                .header("x-amp-peer-server", "sender")
                .header("x-amp-peer-library", "library")
                .header("x-amp-peer-nonce", nonce)
                .header("x-amp-peer-time", time.to_string())
                .header("x-amp-peer-signature", signature(secret, &proof));
            if origin {
                request = request.header("origin", "http://evil.example");
            }
            request.body(Body::from(payload.clone())).unwrap()
        };
        for (secret, origin) in [("wrong", false), (key.as_str(), true)] {
            assert_eq!(
                host.router()
                    .oneshot(request(secret, &amp_core::coordination::token(), origin))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }
        let before = host.events.state().changes.library;
        let nonce = amp_core::coordination::token();
        let response = host
            .router()
            .oneshot(request(&key, &nonce, false))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let answer: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(answer["accepted"], true);
        assert_eq!(answer["process_epoch"], epoch);
        assert_eq!(answer["sequence"], 1);
        assert_eq!(host.events.state().changes.library, before + 1);
        assert_eq!(
            host.router()
                .oneshot(request(&key, &amp_core::coordination::token(), false))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        assert_eq!(
            host.events.state().changes.library,
            before + 1,
            "fresh transport nonce must not duplicate the same commit"
        );
        assert_eq!(
            host.router()
                .oneshot(request(&key, &nonce, false))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert!(!host.current().station.lock().await.running);
        assert!(!root.path().join("ampdj/smart-playlists.json").exists());
    }
    async fn wait_for(
        hub: &Arc<library_events::Hub>,
        predicate: impl Fn(&library_events::Revision) -> bool,
    ) {
        let mut events = hub.subscribe();
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                if predicate(&events.borrow_and_update()) {
                    return;
                }
                events.changed().await.unwrap();
            }
        })
        .await
        .expect("real peer event was not delivered");
    }
    #[tokio::test]
    async fn two_http_hosts_exchange_actual_push_without_native_watch_password_audio_or_polling() {
        let root = tempfile::tempdir().unwrap();
        let first = fixture(root.path(), "server-a").await;
        let second = fixture(root.path(), "server-b").await;
        let listener_a = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let listener_b = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_a = listener_a.local_addr().unwrap();
        let addr_b = listener_b.local_addr().unwrap();
        *first.current().listen_address.lock().unwrap() = Some(addr_a);
        *second.current().listen_address.lock().unwrap() = Some(addr_b);
        let requests = Arc::new(StdMutex::new(Vec::<String>::new()));
        let log = requests.clone();
        let observe = axum::middleware::from_fn(
            move |request: axum::extract::Request, next: axum::middleware::Next| {
                let log = log.clone();
                async move {
                    assert!(!request.headers().contains_key("x-amp-password"));
                    let path = request.uri().path().to_owned();
                    assert!(
                        matches!(path.as_str(), "/api/status" | "/api/library/peer-events"),
                        "event transport attempted {path}"
                    );
                    log.lock().unwrap().push(path);
                    next.run(request).await
                }
            },
        );
        let router_a = first.router().layer(observe.clone());
        let router_b = second.router().layer(observe);
        let server_a = tokio::spawn(async move {
            axum::serve(
                listener_a,
                router_a.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .unwrap();
        });
        let server_b = tokio::spawn(async move {
            axum::serve(
                listener_b,
                router_b.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .unwrap();
        });
        // Only A is asked to connect. The authenticated inbound edge establishes
        // B's reverse subscription, which is essential for startup ordering.
        first
            .peers
            .connect(
                &first,
                "server-b".into(),
                addr_b,
                false,
                PeerAdmission::Discovered,
            )
            .unwrap();
        wait_for(&first.events, |r| r.peer_state == "connected").await;
        wait_for(&second.events, |r| r.peer_state == "connected").await;
        assert_eq!(first.events.state().external_watch_state, "unsupported");
        assert_eq!(second.events.state().external_watch_state, "unsupported");
        let previous = second.events.state().changes.playlists;
        first.events.publish("playlists");
        wait_for(&second.events, |r| r.changes.playlists > previous).await;
        assert_eq!(first.events.subscribe_local().borrow().changes.playlists, 1);
        assert_eq!(
            second.events.subscribe_local().borrow().changes.playlists,
            0,
            "remote injection must never echo"
        );
        let previous = first.events.state().changes.catalog;
        second.events.publish("catalog");
        wait_for(&first.events, |r| r.changes.catalog > previous).await;
        assert!(!first.current().station.lock().await.running);
        assert!(!second.current().station.lock().await.running);
        assert_eq!(
            requests.lock().unwrap().len(),
            4,
            "exactly one identity GET and one SSE per direction"
        );
        first.peers.stop();
        wait_for(&second.events, |r| r.peer_state == "disconnected").await;
        assert_eq!(
            requests.lock().unwrap().len(),
            4,
            "disconnect must not start an automatic retry"
        );
        second.peers.stop();
        server_a.abort();
        server_b.abort();
    }
}
