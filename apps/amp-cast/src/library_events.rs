//! Authoritative event-driven Library notifications. No periodic refresh.
use super::*;
use axum::response::sse::{Event, Sse};
use serde_json::json;
use std::sync::Mutex as StdMutex;
use tokio::sync::watch;

#[derive(Clone, Default, Serialize)]
pub(super) struct Changes {
    pub playlists: u64,
    pub catalog: u64,
    pub preparation: u64,
    pub analysis: u64,
    pub tasks: u64,
    pub library: u64,
}
#[derive(Clone, Serialize)]
pub(super) struct Revision {
    pub version: u8,
    pub epoch: String,
    pub revision: u64,
    pub watch_state: &'static str,
    pub external_watch_state: &'static str,
    pub peer_state: &'static str,
    pub peer_count: u32,
    pub peer_connected: u32,
    pub kind: &'static str,
    pub changes: Changes,
}
pub(super) struct Hub {
    tx: watch::Sender<Revision>,
    local: watch::Sender<Revision>,
    watcher: StdMutex<Option<notify::RecommendedWatcher>>,
}
impl Hub {
    pub fn new() -> Self {
        let initial = Revision {
            version: 1,
            epoch: amp_core::coordination::token(),
            revision: 0,
            watch_state: "starting",
            external_watch_state: "starting",
            peer_state: "none",
            peer_count: 0,
            peer_connected: 0,
            kind: "library",
            changes: Changes::default(),
        };
        let (tx, _) = watch::channel(initial.clone());
        let (local, _) = watch::channel(initial);
        Self {
            tx,
            local,
            watcher: StdMutex::new(None),
        }
    }
    fn advance(sender: &watch::Sender<Revision>, kind: &'static str) {
        sender.send_modify(|r| {
            r.revision = r.revision.saturating_add(1);
            r.kind = kind;
            let counter = match kind {
                "playlists" => &mut r.changes.playlists,
                "catalog" => &mut r.changes.catalog,
                "preparation" => &mut r.changes.preparation,
                "analysis" => &mut r.changes.analysis,
                "tasks" => &mut r.changes.tasks,
                _ => &mut r.changes.library,
            };
            *counter = counter.saturating_add(1);
        });
    }
    pub fn publish(&self, kind: &'static str) {
        Self::advance(&self.tx, kind);
        Self::advance(&self.local, kind);
    }
    /// Peer transport subscribes ONLY to locally-originated changes. Peer injection
    /// must never be reflected back onto the outbound stream.
    pub fn subscribe_local(&self) -> watch::Receiver<Revision> {
        self.local.subscribe()
    }
    pub fn subscribe(&self) -> watch::Receiver<Revision> {
        self.tx.subscribe()
    }
    /// Only the authenticated peer transport may invoke this after validating HMAC,
    /// library identity and a new peer cursor. It performs no audio/control action.
    pub fn verified_peer(&self, kind: &str) {
        Self::advance(
            &self.tx,
            match kind {
                "catalog" => "catalog",
                "playlists" => "playlists",
                "preparation" => "preparation",
                "analysis" => "analysis",
                "tasks" => "tasks",
                _ => "library",
            },
        );
    }
    pub fn peer_state(&self, state: &'static str, count: u32, connected: u32) {
        self.tx.send_if_modified(|r| {
            if r.peer_state == state && r.peer_count == count && r.peer_connected == connected {
                return false;
            }
            r.peer_state = state;
            r.peer_count = count;
            r.peer_connected = connected;
            r.revision = r.revision.saturating_add(1);
            true
        });
    }
    #[cfg(test)]
    pub fn disable_external(&self) {
        self.watcher.lock().unwrap().take();
        self.tx
            .send_modify(|r| r.external_watch_state = "unsupported");
    }
    #[cfg(test)]
    pub fn state(&self) -> Revision {
        self.tx.borrow().clone()
    }
    pub fn ready(&self) {
        for sender in [&self.tx, &self.local] {
            sender.send_modify(|r| {
                r.watch_state = "ready";
                r.revision = r.revision.saturating_add(1);
            });
        }
    }
    pub fn start_external(self: &Arc<Self>, root: &std::path::Path) {
        use notify::Watcher;
        let mut owned = self.watcher.lock().unwrap();
        if owned.is_some() {
            return;
        }
        let weak = Arc::downgrade(self);
        let result = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Some(events) = weak.upgrade() else { return };
            match event {
                Ok(event) if !matches!(event.kind, notify::EventKind::Access(_)) => {
                    for path in event.paths {
                        if let Some(kind) = external_kind(&path) {
                            events.publish(kind);
                        }
                    }
                }
                Ok(_) => (),
                Err(_) => events.tx.send_modify(|r| {
                    r.external_watch_state = "failed";
                    r.revision = r.revision.saturating_add(1);
                }),
            }
        })
        .and_then(|mut watcher| {
            watcher.watch(root, notify::RecursiveMode::Recursive)?;
            Ok(watcher)
        });
        match result {
            Ok(watcher) => {
                *owned = Some(watcher);
                self.tx
                    .send_modify(|r| r.external_watch_state = "native_unqualified");
            }
            Err(_) => self
                .tx
                .send_modify(|r| r.external_watch_state = "unsupported"),
        }
    }
}
/// Event-only shared secret. Never reused for audio, control or user authentication.
/// Creation is serialized on the shared root; replaced-library keys are rejected.
fn verify_event_root(root: &std::path::Path, library_id: &str) -> Result<(), String> {
    // A cached catalog is not evidence that its mount is online. Never create
    // a replacement local directory at a missing NAS path.
    if !root.is_dir() || !root.join("ampdj").is_dir() {
        return Err("Shared Library source unavailable".into());
    }
    let canonical_root = root
        .canonicalize()
        .map_err(|_| "Shared Library source unavailable")?;
    let canonical_metadata = root
        .join("ampdj")
        .canonicalize()
        .map_err(|_| "Shared Library metadata unavailable")?;
    if !canonical_metadata.starts_with(&canonical_root) {
        return Err("Library metadata left its root".into());
    }
    let path = root.join("ampdj/library.json");
    let metadata =
        std::fs::symlink_metadata(&path).map_err(|_| "Canonical Library identity unavailable")?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > 65536 {
        return Err("Canonical Library identity unavailable".into());
    }
    let file = std::fs::File::open(path).map_err(|_| "Canonical Library identity unavailable")?;
    let identity: serde_json::Value =
        serde_json::from_reader(file).map_err(|_| "Canonical Library identity unavailable")?;
    if identity["id"].as_str() != Some(library_id) {
        return Err("Mounted Library identity changed".into());
    }
    Ok(())
}
pub(super) fn read_event_key(root: &std::path::Path, library_id: &str) -> Result<String, String> {
    verify_event_root(root, library_id)?;
    let path = root.join("ampdj/library-events.key");
    let metadata = std::fs::symlink_metadata(&path).map_err(|_| "Library event key unavailable")?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("Library event key is not a regular owned record".into());
    }
    let file = std::fs::File::open(&path).map_err(|_| "Library event key unavailable")?;
    if file.metadata().map_err(|e| e.to_string())?.len() > 1024 {
        return Err("Event key record exceeds bound".into());
    }
    let record: serde_json::Value = serde_json::from_reader(file).map_err(|e| e.to_string())?;
    if record["library_id"].as_str() != Some(library_id) {
        return Err("Event key belongs to another library".into());
    }
    record["key"]
        .as_str()
        .filter(|key| key.len() == 72 && key.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        .map(str::to_owned)
        .ok_or_else(|| "Invalid event key record".into())
}
pub(super) fn event_key(root: &std::path::Path, library_id: &str) -> Result<String, String> {
    verify_event_root(root, library_id)?;
    let metadata = root.join("ampdj");
    amp_core::coordination::directory(&metadata)?;
    let _guard =
        amp_core::coordination::Lock::acquire(&metadata.join("library-event-key-publication"))?;
    verify_event_root(root, library_id)?;
    let path = metadata.join("library-events.key");
    if path.exists() {
        return read_event_key(root, library_id);
    }
    let key = format!(
        "{}{}",
        amp_core::coordination::token(),
        amp_core::coordination::token()
    );
    let mut file = tempfile::NamedTempFile::new_in(&metadata).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    serde_json::to_writer(
        &mut file,
        &json!({"version":1,"library_id":library_id,"key":key}),
    )
    .map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist_noclobber(path).map_err(|e| e.to_string())?;
    Ok(key)
}
// App-managed catalog DB/queue/lock activity is delivered through the app event bus,
// not guessed from WAL writes (which would turn every analysis update into a full snapshot).
fn external_kind(path: &std::path::Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?;
    if name == "music-preparation.generation" {
        return Some("preparation");
    }
    if name == "analysis-tasks.changed" {
        return Some("tasks");
    }
    let in_metadata = path.components().any(|part| part.as_os_str() == "ampdj");
    if !in_metadata
        && path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "mp3"
                        | "flac"
                        | "wav"
                        | "m4a"
                        | "ogg"
                        | "opus"
                        | "aac"
                        | "aif"
                        | "aiff"
                        | "wma"
                )
            })
    {
        return Some("catalog");
    }

    if name == "library.json" || name == "playback.json" {
        return Some("library");
    }
    if name == "music-ingest.generation" {
        return Some("catalog");
    }
    if path.extension().and_then(|s| s.to_str()) != Some("json") {
        return None;
    }
    if path
        .components()
        .any(|part| part.as_os_str() == "playlists")
    {
        return Some("playlists");
    }
    if path
        .components()
        .any(|part| part.as_os_str() == "preparation")
    {
        return Some("preparation");
    }
    None
}
pub(super) fn routes(host: Arc<catalog::Catalog>) -> Router {
    Router::new()
        .route("/api/library/events", get(stream))
        .with_state(host)
}
async fn stream(State(host): State<Arc<catalog::Catalog>>, headers: HeaderMap) -> Response {
    let cast = host.current();
    if let Some(response) = super::playlist_sync::authority_failure(&cast, &headers) {
        return response;
    }
    if let Err(error) = super::playlist_sync::verify_library(&cast) {
        return (StatusCode::CONFLICT, Json(json!({"error":error}))).into_response();
    }
    let mut changes = host.events.subscribe();
    let server_id = cast.server_id.clone();
    let library_id = cast.library_id.clone().unwrap();
    let stream = async_stream::stream! {
        let mut first = true;
        loop {
            let revision = changes.borrow_and_update().clone();
            let mut value = serde_json::to_value(&revision).expect("revision serialization");
            value["server_id"] = json!(server_id);
            value["library_id"] = json!(library_id);
            yield Event::default().event(if first {"ready"} else {"changed"})
                .id(format!("{}:{}", revision.epoch, revision.revision)).json_data(value).map_err(std::io::Error::other);
            first = false;
            if changes.changed().await.is_err() { break; }
        }
    };
    Sse::new(stream).into_response()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn subscription_coalesces_without_losing_latest_revision() {
        let events = Hub::new();
        let mut reader = events.subscribe();
        let first = reader.borrow_and_update().clone();
        events.publish("playlists");
        events.publish("catalog");
        reader.changed().await.unwrap();
        let latest = reader.borrow_and_update().clone();
        assert_eq!(latest.epoch, first.epoch);
        assert_eq!(latest.revision, first.revision + 2);
        assert_eq!(latest.kind, "catalog");
        assert_eq!(latest.changes.playlists, 1);
        assert_eq!(latest.changes.catalog, 1);
        assert_eq!(latest.changes.preparation, 0);
        assert!(!reader.has_changed().unwrap());
    }
    #[test]
    fn shared_event_key_is_stable_private_and_library_bound() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("ampdj")).unwrap();
        std::fs::write(
            root.path().join("ampdj/library.json"),
            r#"{"version":1,"id":"library-one"}"#,
        )
        .unwrap();
        let key = event_key(root.path(), "library-one").unwrap();
        assert_eq!(key.len(), 72);
        assert_eq!(event_key(root.path(), "library-one").unwrap(), key);
        assert!(event_key(root.path(), "library-two").is_err());
        assert!(
            !serde_json::to_string(&Hub::new().state())
                .unwrap()
                .contains(&key)
        );
    }
    #[test]
    fn native_analysis_and_queue_writes_do_not_trigger_definition_refresh() {
        for name in [
            "catalog.ampdb-wal",
            "catalog.ampdb",
            "analysis.owner",
            "library-events.key",
        ] {
            assert_eq!(
                external_kind(&std::path::Path::new("ampdj").join(name)),
                None
            );
        }
        assert_eq!(
            external_kind(std::path::Path::new("ampdj/playlists/test.json")),
            Some("playlists")
        );
        assert_eq!(
            external_kind(std::path::Path::new("ampdj/music-ingest.generation")),
            Some("catalog")
        );
        assert_eq!(
            external_kind(std::path::Path::new("ampdj/music-preparation.generation")),
            Some("preparation")
        );
        assert_eq!(
            external_kind(std::path::Path::new("ampdj/analysis-tasks.changed")),
            Some("tasks")
        );
        assert_eq!(
            external_kind(std::path::Path::new("Album/Song.flac")),
            Some("catalog")
        );
    }
    #[tokio::test]
    async fn real_router_requires_auth_identity_and_origin_before_stream() {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("ampdj")).unwrap();
        std::fs::write(
            root.path().join("ampdj/library.json"),
            r#"{"version":1,"id":"library"}"#,
        )
        .unwrap();
        let host = catalog::Catalog::loading(
            root.path().into(),
            Some("secret".into()),
            "server".into(),
            "station".into(),
            "Station".into(),
        );
        host.publish_initial(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            "library".into(),
        )
        .await;
        let request = |password: &str, library: &str, origin: Option<&str>| {
            let mut request = axum::http::Request::builder()
                .uri("/api/library/events")
                .header("x-amp-password", password)
                .header("x-amp-server", "server")
                .header("x-amp-library", library);
            if let Some(origin) = origin {
                request = request.header("origin", origin);
            }
            request.body(Body::empty()).unwrap()
        };
        assert_eq!(
            host.router()
                .oneshot(request("wrong", "library", None))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            host.router()
                .oneshot(request("secret", "other", None))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            host.router()
                .oneshot(request(
                    "secret",
                    "library",
                    Some("https://attacker.invalid")
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let response = host
            .router()
            .oneshot(request("secret", "library", None))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        let mut body = response.into_body();
        let first = body.frame().await.unwrap().unwrap().into_data().unwrap();
        let text = std::str::from_utf8(&first).unwrap();
        assert!(text.contains("event: ready"));
        assert!(text.contains(r#""server_id":"server""#));
        assert!(text.contains(r#""library_id":"library""#));
        assert!(text.contains(r#""playlists":0"#));
        assert!(!text.contains("secret"));
        host.events.publish("playlists");
        host.events.publish("preparation");
        let next = body.frame().await.unwrap().unwrap().into_data().unwrap();
        let text = std::str::from_utf8(&next).unwrap();
        assert!(text.contains("event: changed"));
        assert!(text.contains(r#""playlists":1"#));
        assert!(text.contains(r#""preparation":1"#));
    }
    #[tokio::test]
    async fn verified_peer_changes_notify_clients_without_echoing_to_peers() {
        let hub = Hub::new();
        let mut client = hub.subscribe();
        let mut peers = hub.subscribe_local();
        client.borrow_and_update();
        peers.borrow_and_update();
        hub.verified_peer("playlists");
        assert!(client.has_changed().unwrap());
        assert!(!peers.has_changed().unwrap());
        assert_eq!(client.borrow_and_update().changes.playlists, 1);
        hub.publish("preparation");
        assert!(peers.has_changed().unwrap());
        let local = peers.borrow_and_update().clone();
        assert_eq!(local.changes.playlists, 0);
        assert_eq!(local.changes.preparation, 1);
        let all = client.borrow_and_update().clone();
        assert_eq!(all.changes.playlists, 1);
        assert_eq!(all.changes.preparation, 1);
    }
    #[test]
    fn missing_or_replaced_library_never_creates_event_key_or_mount_path() {
        let parent = tempfile::tempdir().unwrap();
        let missing = parent.path().join("offline-mount");
        assert!(event_key(&missing, "expected").is_err());
        assert!(!missing.exists());
        std::fs::create_dir(&missing).unwrap();
        assert!(event_key(&missing, "expected").is_err());
        assert!(!missing.join("ampdj").exists());
        std::fs::create_dir(missing.join("ampdj")).unwrap();
        std::fs::write(
            missing.join("ampdj/library.json"),
            r#"{"version":1,"id":"replacement"}"#,
        )
        .unwrap();
        assert!(event_key(&missing, "expected").is_err());
        assert!(!missing.join("ampdj/library-events.key").exists());
    }
    #[cfg(unix)]
    #[test]
    fn event_key_rejects_metadata_and_key_symlink_escape_without_outside_writes() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(
            outside.path().join("library.json"),
            r#"{"version":1,"id":"library"}"#,
        )
        .unwrap();
        symlink(outside.path(), root.path().join("ampdj")).unwrap();
        assert!(event_key(root.path(), "library").is_err());
        assert!(!outside.path().join("library-events.key").exists());
        assert!(
            !outside
                .path()
                .join("library-event-key-publication.lock")
                .exists()
        );
        std::fs::remove_file(root.path().join("ampdj")).unwrap();
        std::fs::create_dir(root.path().join("ampdj")).unwrap();
        std::fs::write(
            root.path().join("ampdj/library.json"),
            r#"{"version":1,"id":"library"}"#,
        )
        .unwrap();
        let target = outside.path().join("external.key");
        std::fs::write(
            &target,
            serde_json::to_vec(&json!({"library_id":"library","key":"a".repeat(72)})).unwrap(),
        )
        .unwrap();
        symlink(&target, root.path().join("ampdj/library-events.key")).unwrap();
        assert!(read_event_key(root.path(), "library").is_err());
        assert!(event_key(root.path(), "library").is_err());
    }
}
