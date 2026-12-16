//! HTTP readiness before network-backed catalog/identity I/O.
//!
//! Requests own immutable catalog snapshots. Live publication only appends new paths:
//! existing numeric IDs and active queue indices retain their original meaning.
use super::*;
use std::sync::RwLock;
use tower::ServiceExt;

pub struct Catalog {
    commits: amp_core::library_commits::Receiver,
    pub(super) peers: Arc<super::library_peers::Peers>,
    pub(super) events: Arc<super::library_events::Hub>,
    pub(super) ingestion: Mutex<()>,
    pub(super) reload: tokio::sync::Notify,
    current: RwLock<(Arc<Cast>, Router)>,
    failed: std::sync::atomic::AtomicBool,
    analysis_options: std::sync::Mutex<Option<(usize, u64, bool)>>,
}
impl Catalog {
    pub fn loading(
        root: PathBuf,
        password: Option<String>,
        server_id: String,
        station_id: String,
        station_name: String,
    ) -> Arc<Self> {
        let library = Library {
            tracks: vec![],
            tree: amp_core::Folder {
                name: String::new(),
                tracks: vec![],
                folders: vec![],
            },
        };
        let mut cast = Cast::snapshot(
            root,
            library,
            password,
            server_id,
            station_id,
            station_name,
            None,
        );
        Arc::get_mut(&mut cast).unwrap().catalog_ready = false;
        let events = cast.library_events.clone();
        let host = Arc::new(Self {
            commits: amp_core::library_commits::subscribe(),
            ingestion: Mutex::new(()),
            reload: tokio::sync::Notify::new(),
            events,
            peers: Arc::new(Default::default()),
            current: RwLock::new((cast.clone(), super::router(cast))),
            failed: std::sync::atomic::AtomicBool::new(false),
            analysis_options: Default::default(),
        });
        let receiver = host.commits.clone();
        let weak = Arc::downgrade(&host);
        std::thread::spawn(move || {
            while let Some(commit) = receiver.recv() {
                let Some(host) = weak.upgrade() else { return };
                let cast = host.current();
                if cast.catalog_ready
                    && cast.root.canonicalize().ok() == commit.root.canonicalize().ok()
                    && cast.root.is_dir()
                {
                    for kind in commit.kinds {
                        host.events.publish(kind.as_str());
                    }
                }
            }
        });
        host
    }
    pub fn current(&self) -> Arc<Cast> {
        self.current.read().unwrap().0.clone()
    }
    pub fn configure_analysis(&self, workers: usize, interval: u64, pause_for_radio: bool) {
        *self.analysis_options.lock().unwrap() = Some((workers, interval, pause_for_radio));
    }
    pub async fn publish_initial(
        self: &Arc<Self>,
        root: PathBuf,
        library: Library,
        library_id: String,
    ) {
        let anchor = self.current();
        let _operation = anchor.operation.lock().await;
        let previous = self.current();
        // An initial cached catalog can already be playing while its disk-only
        // refresh finishes. Never replace that live index space or its controls.
        if previous.catalog_ready {
            return;
        }
        let mut next = (*previous).clone();
        next.root = root;
        next.tracks = Arc::new(library.tracks);
        next.library_id = Some(library_id);
        next.catalog_ready = true;
        let next = Arc::new(next);
        let app = super::router(next.clone());
        let event_root = next.root.clone();
        let event_library = next.library_id.clone().unwrap();
        if !matches!(
            tokio::task::spawn_blocking(move || super::library_events::event_key(
                &event_root,
                &event_library
            ))
            .await,
            Ok(Ok(_))
        ) {
            self.events.peer_state("key_unavailable", 0, 0);
        }
        self.events.start_external(&next.root);
        *self.current.write().unwrap() = (next.clone(), app);
        next.status_events.follow(&next);
        next.status_events
            .publish(super::status_events::Topic::Status);
        self.events.ready();
        next.ingest_analysis.start(self);
        next.refresh_analysis.start(self);
        if let Some((workers, interval, pause_for_radio)) = *self.analysis_options.lock().unwrap() {
            next.analysis
                .start(&next, workers, interval, pause_for_radio);
        }
        self.failed
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }
    /// Publish newly discovered paths without moving or replacing any existing index.
    /// Existing requests and audio workers continue using their immutable snapshots.
    pub async fn append(
        &self,
        root: &std::path::Path,
        library: Library,
        library_id: &str,
    ) -> Result<usize, String> {
        let anchor = self.current();
        let verify = anchor.clone();
        tokio::task::spawn_blocking(move || super::playlist_sync::verify_library(&verify))
            .await
            .map_err(|_| "Library identity check failed".to_owned())??;
        let _operation = anchor.operation.lock().await;
        let previous = self.current();
        if !previous.catalog_ready
            || previous.root != root
            || previous.library_id.as_deref() != Some(library_id)
        {
            return Err("Catalog identity changed; existing playback was retained".into());
        }
        let (tracks, changed) = appended_tracks(&previous.tracks, library.tracks)?;
        let added = tracks.len() - previous.tracks.len();
        if !changed {
            return Ok(0);
        }
        let mut next = (*previous).clone();
        next.tracks = Arc::new(tracks);
        let next = Arc::new(next);
        let app = super::router(next.clone());
        next.analysis.follow(&next);
        next.status_events.follow(&next);
        next.status_events
            .publish(super::status_events::Topic::Status);
        *self.current.write().unwrap() = (next, app);
        self.events
            .publish(if added > 0 { "catalog" } else { "preparation" });
        Ok(added)
    }
    pub fn router(self: &Arc<Self>) -> Router {
        let host = self.clone();
        Router::new().merge(super::catalog_reload::routes(self.clone())).merge(super::ingestion::routes(self.clone())).merge(super::library_events::routes(self.clone())).merge(super::library_peers::routes(self.clone())).fallback_service(tower::service_fn(move |request: axum::extract::Request| {
            let host = host.clone();
            async move {
                let (cast, app) = host.current.read().unwrap().clone();
                let path = request.uri().path();
                if !cast.catalog_ready && (path.starts_with("/api/") || path == "/listen.mp3" || path == "/amp-protected.mp3")
                    && !matches!(path, "/api/stop" | "/api/output/stop") {
                    // Public status/playlist stay public. All control/private APIs still
                    // reject wrong credentials/origin before reporting dependency state.
                    let public_audio = path.starts_with("/api/audio/");
                    if public_audio && [("x-amp-server", &cast.server_id), ("x-amp-station", &cast.station_id)].iter().any(|(key, expected)| request.headers().get(*key).is_some_and(|v| v.to_str().ok() != Some(expected.as_str()))) {
                        return Ok(StatusCode::CONFLICT.into_response());
                    }
                    let permitted = if super::library_read::route(request.method(), path) {
                        cast.can_read(request.headers())
                    } else {
                        cast.authorized(request.headers())
                    };
                    if !public_audio && !matches!(path, "/api/status" | "/api/status/events" | "/api/playlist" | "/listen.mp3" | "/amp-protected.mp3") && !permitted {
                        return Ok(StatusCode::UNAUTHORIZED.into_response());
                    }
                    let failed = host.failed.load(std::sync::atomic::Ordering::Relaxed);
                    return Ok((StatusCode::SERVICE_UNAVAILABLE, [("cache-control", "no-store")],
                        Json(serde_json::json!({"code":if failed {"catalog_unavailable"} else {"catalog_loading"},"catalog_state":if failed {"unavailable"} else {"loading"},"server_id":cast.server_id,"station_id":cast.station_id,"error":if failed {"The server cannot read its music library. Check that the music source is online, then reload Library explicitly."} else {"The server music library is loading. Wait for Library loading to finish."}}))).into_response());
                }
                app.oneshot(request).await
            }
        })).layer(axum::middleware::from_fn(super::local_host_only))
        .layer(axum::middleware::from_fn_with_state(self.current(), super::devices::verify_device))
    }
}
impl Drop for Catalog {
    fn drop(&mut self) {
        self.commits.close();
        self.peers.stop();
        // Wake the sleeping worker so dropping a server cannot leave a durable
        // local queue lock and its task alive until an unrelated event.
        if let Ok(current) = self.current.get_mut() {
            current.0.ingest_analysis.stop();
            current.0.refresh_analysis.stop();
            current.0.analysis.stop();
        }
    }
}

fn appended_tracks(
    previous: &[Track],
    discovered: Vec<Track>,
) -> Result<(Vec<Track>, bool), String> {
    let mut paths = std::collections::HashMap::new();
    for (index, track) in previous.iter().enumerate() {
        if paths.insert(track.path.clone(), index).is_some() {
            return Err("Existing catalog contains duplicate path identities".into());
        }
    }
    let mut next = previous.to_vec();
    let mut changed = false;
    for track in discovered {
        if track.path.is_absolute()
            || track
                .path
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err("Discovered track path left the music library".into());
        }
        if let Some(&index) = paths.get(&track.path) {
            if serde_json::to_value(&next[index]).map_err(|e| e.to_string())?
                != serde_json::to_value(&track).map_err(|e| e.to_string())?
            {
                next[index] = track;
                changed = true;
            }
        } else {
            paths.insert(track.path.clone(), next.len());
            next.push(track);
            changed = true;
        }
    }
    Ok((next, changed))
}
/// The injected loader is the production blocking scan/identity seam.
pub async fn serve<F>(
    listener: tokio::net::TcpListener,
    host: Arc<Catalog>,
    load: F,
) -> std::io::Result<()>
where
    F: Fn() -> Result<(PathBuf, Library, String), String> + Send + Sync + 'static,
{
    let initial = host.current();
    let loader_host = host.clone();
    // Retain a reusable loader outside the task that can panic. A JoinError must
    // not destroy the only copy and strand an otherwise healthy HTTP service.
    let load = Arc::new(load);
    let bootstrap = tokio::spawn(async move {
        loop {
            loader_host
                .failed
                .store(false, std::sync::atomic::Ordering::Relaxed);
            let attempt = load.clone();
            let failure = match tokio::task::spawn_blocking(move || attempt()).await {
                Ok(Ok((root, library, identity))) => {
                    loader_host.publish_initial(root, library, identity).await;
                    break;
                }
                Ok(Err(error)) => format!("Catalog source unavailable: {error}"),
                Err(error) => format!("Catalog blocking worker failed: {error}"),
            };
            // A warm refresh failure cannot change ready state or initiate a
            // second live publication. A cold failure waits for an explicit reload.
            if loader_host.current().catalog_ready {
                eprintln!("{failure}; ready catalog retained, disk refresh stopped");
                break;
            }
            loader_host
                .failed
                .store(true, std::sync::atomic::Ordering::Relaxed);
            eprintln!("{failure}; catalog reload requires an explicit request");
            loader_host.reload.notified().await;
        }
    });
    let ingest_watcher = super::ingestion::watch(&host);
    let analysis_watcher = super::analysis_worker::watch(&host);
    let peer_start = super::library_peers::start(&host);
    let result = updater::serve_router(listener, initial, host.router()).await;
    ingest_watcher.abort();
    analysis_watcher.abort();
    peer_start.abort();
    bootstrap.abort();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    async fn get(address: std::net::SocketAddr, path: &str) -> String {
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        stream
            .write_all(
                format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        let mut result = String::new();
        stream.read_to_string(&mut result).await.unwrap();
        result
    }
    #[tokio::test]
    async fn append_preserves_old_indices_runtime_and_inflight_snapshots() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("ampdj")).unwrap();
        std::fs::write(
            root.path().join("ampdj/library.json"),
            r#"{"version":1,"id":"library"}"#,
        )
        .unwrap();
        let host = Catalog::loading(
            root.path().into(),
            None,
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        host.publish_initial(root.path().into(), library(&["B", "A"]), "library".into())
            .await;
        let old = host.current();
        {
            let mut station = old.station.lock().await;
            station.running = true;
            station.current_index = Some(1);
            station.generation = 42;
        }
        assert_eq!(
            host.append(root.path(), library(&["A", "C", "B"]), "library")
                .await
                .unwrap(),
            1
        );
        let current = host.current();
        assert_eq!(
            current
                .tracks
                .iter()
                .map(|t| t.title.as_str())
                .collect::<Vec<_>>(),
            ["B", "A", "C"]
        );
        assert_eq!(old.tracks.len(), 2);
        assert!(Arc::ptr_eq(&old.station, &current.station));
        let station = current.station.lock().await;
        assert!(station.running);
        assert_eq!(station.current_index, Some(1));
        assert_eq!(station.generation, 42);
        drop(station);
        assert!(
            host.append(root.path(), library(&["D"]), "other-library")
                .await
                .is_err()
        );
        assert_eq!(host.current().tracks.len(), 3);
        assert_eq!(
            host.append(root.path(), library(&["C"]), "library")
                .await
                .unwrap(),
            0
        );
        assert_eq!(host.current().tracks[0].title, "B");
    }
    #[test]
    fn append_rejects_external_paths_and_refreshes_metadata_without_moving_indices() {
        let before = library(&["A"]).tracks;
        let mut scanned = library(&["A", "B"]).tracks;
        scanned[0].title = "Changed".into();
        assert_eq!(
            appended_tracks(&before, scanned).unwrap().0[0].title,
            "Changed"
        );
        let mut invalid = library(&["B"]).tracks;
        invalid[0].path = "../outside.wav".into();
        assert!(appended_tracks(&before, invalid).is_err());
    }
    #[tokio::test]
    async fn loading_library_reads_use_read_access_and_writes_keep_control_access() {
        let root = tempfile::tempdir().unwrap();
        let host = Catalog::loading(
            root.path().into(),
            Some("control-code".into()),
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        let app = host.router();
        for path in [
            "/api/sync/v1/playlists",
            "/api/player/audio",
            "/api/player/metadata",
            "/api/player/playlist",
            "/api/library/playback",
            "/api/library/content",
            "/api/smart/manifest",
            "/api/smart/tracks/2/preparation",
            "/api/station/playlists",
        ] {
            for method in [axum::http::Method::GET, axum::http::Method::HEAD] {
                let response = app
                    .clone()
                    .oneshot(
                        Request::builder()
                            .method(method)
                            .uri(path)
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
            }
            let response = app
                .clone()
                .oneshot(
                    Request::get(path)
                        .header("x-amp-password", "wrong")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
        }
        for (method, path) in [
            (axum::http::Method::POST, "/api/library/playback"),
            (axum::http::Method::POST, "/api/player/play"),
            (axum::http::Method::GET, "/api/studio/tracks"),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(path)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
        }
    }
    #[tokio::test]
    async fn health_answers_while_production_loader_is_blocked() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().to_path_buf();
        let host = Catalog::loading(
            path.clone(),
            None,
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel();
        let entered = std::sync::Mutex::new(Some(entered));
        let blocked = std::sync::Mutex::new(blocked);
        let task = tokio::spawn(serve(listener, host.clone(), move || {
            entered.lock().unwrap().take().unwrap().send(()).unwrap();
            blocked.lock().unwrap().recv().unwrap();
            Ok((path.clone(), library(&["A", "B"]), "library".into()))
        }));
        ready.await.unwrap();
        let response = tokio::time::timeout(
            std::time::Duration::from_millis(500),
            get(address, "/health"),
        )
        .await;
        if response.is_ok() {
            let loading = get(address, "/api/status").await;
            assert!(loading.starts_with("HTTP/1.1 503"));
            assert!(loading.contains("catalog_loading"));
        }
        release.send(()).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while !host.current().catalog_ready {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let ready = get(address, "/api/status").await;
        assert!(ready.starts_with("HTTP/1.1 200"));
        assert!(ready.contains("\"tracks\":2"));
        assert!(ready.contains("\"server_id\":\"server\""));
        assert!(ready.contains("\"station_id\":\"station\""));
        let queue = get(address, "/api/playlist").await;
        assert!(queue.contains("\"title\":\"A\""));
        assert!(queue.contains("\"title\":\"B\""));
        task.abort();
        let _ = task.await;
        assert!(
            response.is_ok(),
            "health waited for the blocked catalog loader"
        );
        assert!(response.unwrap().starts_with("HTTP/1.1 200"));
    }
    fn library(names: &[&str]) -> Library {
        Library {
            tracks: names
                .iter()
                .map(|name| Track {
                    path: format!("{name}.wav").into(),
                    title: (*name).into(),
                    preparation: Default::default(),
                })
                .collect(),
            tree: amp_core::Folder {
                name: "Music".into(),
                tracks: (0..names.len()).collect(),
                folders: vec![],
            },
        }
    }
    async fn response(
        app: &Router,
        method: &str,
        path: &str,
        password: Option<&str>,
        origin: Option<&str>,
    ) -> Response {
        let mut request = axum::http::Request::builder()
            .method(method)
            .uri(path)
            .header("host", "localhost");
        if let Some(password) = password {
            request = request.header("x-amp-password", password);
        }
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        app.clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }
    async fn json(response: Response) -> serde_json::Value {
        serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap()
    }
    #[tokio::test]
    async fn loading_is_not_an_empty_library_and_auth_guards_still_run_first() {
        // This root does not exist. Creating the listener/router/loading state must
        // not canonicalize, scan, enroll or create library identity on it.
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("offline-share");
        let host = Catalog::loading(
            path.clone(),
            Some("secret".into()),
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        let app = host.router();
        for route in ["/health", "/", "/studio.js"] {
            assert_eq!(
                response(&app, "GET", route, None, None).await.status(),
                200,
                "{route}"
            );
        }
        let cast = response(&app, "GET", "/cast", None, None).await;
        assert_eq!(cast.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(cast.headers()["location"], "/#cast");
        let status = response(&app, "GET", "/api/status", None, None).await;
        assert_eq!(status.status(), 503);
        assert!(!status.headers().contains_key("retry-after"));
        let body = json(status).await;
        assert_eq!(body["catalog_state"], "loading");
        assert_eq!(body["server_id"], "server");
        assert_eq!(body["station_id"], "station");
        assert!(body.get("library_id").is_none());
        assert!(body.get("tracks").is_none());
        for route in [
            "/api/playlist",
            "/listen.mp3",
            "/api/player/audio?library_id=anything&path=a.wav",
        ] {
            assert_eq!(
                response(&app, "GET", route, Some("secret"), None)
                    .await
                    .status(),
                503,
                "{route}"
            );
        }
        for route in [
            "/api/start",
            "/api/player/play",
            "/api/sync/v1/apply",
            "/api/studio/tracks/0/preparation",
        ] {
            assert_eq!(
                response(&app, "POST", route, None, None).await.status(),
                401,
                "{route}"
            );
            assert_eq!(
                response(
                    &app,
                    "POST",
                    route,
                    Some("secret"),
                    Some("http://evil.example")
                )
                .await
                .status(),
                401,
                "{route}"
            );
            assert_eq!(
                response(&app, "POST", route, Some("secret"), None)
                    .await
                    .status(),
                503,
                "{route}"
            );
        }
        for route in ["/api/audio/hls/master.m3u8", "/api/audio/manifest"] {
            assert_eq!(response(&app, "GET", route, None, None).await.status(), 503);
            let request = axum::http::Request::get(route)
                .header("x-amp-station", "wrong")
                .body(Body::empty())
                .unwrap();
            assert_eq!(app.clone().oneshot(request).await.unwrap().status(), 409);
        }
        for (header, value) in [
            ("x-amp-server", "wrong"),
            ("x-amp-station", "wrong"),
            ("sec-fetch-site", "cross-site"),
        ] {
            let request = axum::http::Request::post("/api/start")
                .header("x-amp-password", "secret")
                .header(header, value)
                .body(Body::empty())
                .unwrap();
            assert_eq!(app.clone().oneshot(request).await.unwrap().status(), 401);
        }
        assert!(!path.exists());
        host.publish_initial(path.clone(), library(&["A", "B"]), "library".into())
            .await;
        let ready = json(response(&app, "GET", "/api/status", None, None).await).await;
        assert_eq!(ready["catalog_state"], "ready");
        assert_eq!(ready["tracks"], 2);
        assert_eq!(ready["server_id"], body["server_id"]);
        assert_eq!(ready["station_id"], body["station_id"]);
        assert_eq!(ready["library_id"], "library");
        let queue = json(response(&app, "GET", "/api/playlist", None, None).await).await;
        assert_eq!(queue["tracks"][0]["title"], "A");
        assert_eq!(queue["tracks"][1]["title"], "B");
        assert!(!path.exists());
    }
    #[tokio::test]
    async fn loaded_empty_library_keeps_existing_conflict_semantics() {
        let root = tempfile::tempdir().unwrap();
        let host = Catalog::loading(
            root.path().into(),
            None,
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        host.publish_initial(root.path().into(), library(&[]), "library".into())
            .await;
        let app = host.router();
        assert_eq!(
            response(&app, "POST", "/api/start", None, None)
                .await
                .status(),
            409
        );
        assert_eq!(
            response(&app, "GET", "/api/playlist", None, None)
                .await
                .status(),
            200
        );
        let status = json(response(&app, "GET", "/api/status", None, None).await).await;
        assert_eq!(status["catalog_state"], "ready");
        assert_eq!(status["tracks"], 0);
    }
    #[tokio::test]
    async fn warm_refresh_cannot_reindex_a_live_catalog_or_replace_playback_services() {
        let root = tempfile::tempdir().unwrap();
        let host = Catalog::loading(
            root.path().into(),
            None,
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        host.publish_initial(root.path().into(), library(&["A", "B"]), "library".into())
            .await;
        let active = host.current();
        {
            let mut station = active.station.lock().await;
            station.running = true;
            station.audio_ready = true;
            station.generation = 42;
            station.current_index = Some(0);
            station.now_playing = Some("A".into());
            station.worker = Some(tokio::spawn(std::future::pending()));
        }
        let mut audio = active.audio.subscribe();
        // A fresh scan may reorder tracks, add songs or report a different identity.
        // Until external numeric IDs are made safe, none can replace live state.
        host.publish_initial(
            root.path().into(),
            library(&["B", "A", "C"]),
            "replacement-library".into(),
        )
        .await;
        let current = host.current();
        assert!(Arc::ptr_eq(&active, &current));
        assert!(Arc::ptr_eq(&active.google_cast, &current.google_cast));
        assert!(Arc::ptr_eq(&active.server_output, &current.server_output));
        assert_eq!(current.library_id.as_deref(), Some("library"));
        assert_eq!(current.tracks[0].title, "A");
        assert_eq!(current.tracks.len(), 2);
        current
            .audio
            .send(Bytes::from_static(b"same audio timeline"))
            .unwrap();
        assert_eq!(
            audio.recv().await.unwrap(),
            Bytes::from_static(b"same audio timeline")
        );
        let app = host.router();
        let status = json(response(&app, "GET", "/api/status", None, None).await).await;
        assert_eq!(status["current_index"], 0);
        assert_eq!(status["now_playing"], "A");
        let queue = json(response(&app, "GET", "/api/playlist", None, None).await).await;
        assert_eq!(queue["tracks"][0]["title"], "A");
        {
            let station = current.station.lock().await;
            assert_eq!(station.generation, 42);
            assert!(!station.worker.as_ref().unwrap().is_finished());
        }
        current.shutdown().await;
    }
    #[tokio::test]
    async fn scan_failure_keeps_health_alive_and_reports_unavailable_without_identity() {
        let host = Catalog::loading(
            "/unavailable-library".into(),
            None,
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(serve(listener, host.clone(), || {
            Err("offline fixture".into())
        }));
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while !host.failed.load(std::sync::atomic::Ordering::Relaxed) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(get(address, "/health").await.starts_with("HTTP/1.1 200"));
        let status = get(address, "/api/status").await;
        assert!(status.starts_with("HTTP/1.1 503"));
        assert!(status.contains("catalog_unavailable"));
        assert!(!status.contains("library_id"));
        task.abort();
        let _ = task.await;
    }
    #[tokio::test]
    async fn loader_panic_waits_for_identity_bound_explicit_reload_without_timer_retry() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let root = tempfile::tempdir().unwrap();
        let path = root.path().to_path_buf();
        let host = Catalog::loading(
            path.clone(),
            None,
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let attempts = Arc::new(AtomicUsize::new(0));
        let observed = attempts.clone();
        let (release, blocked) = std::sync::mpsc::channel();
        let blocked = std::sync::Mutex::new(blocked);
        let task = tokio::spawn(serve(listener, host.clone(), move || {
            if observed.fetch_add(1, Ordering::SeqCst) == 0 {
                panic!("injected catalog panic");
            }
            blocked.lock().unwrap().recv().unwrap();
            Ok((path.clone(), library(&["Recovered"]), "library".into()))
        }));
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while !host.failed.load(Ordering::Relaxed) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        assert_eq!(
            attempts.load(Ordering::SeqCst),
            1,
            "a failed bootstrap must remain idle without a request"
        );
        assert!(get(address, "/health").await.starts_with("HTTP/1.1 200"));
        let unavailable = get(address, "/api/status").await;
        assert!(unavailable.starts_with("HTTP/1.1 503"));
        assert!(unavailable.contains("catalog_unavailable"));
        let request = |server: &str| {
            axum::http::Request::builder()
                .method("POST")
                .uri("/api/library/reload")
                .header("x-amp-server", server)
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            host.router()
                .oneshot(request("other"))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
        assert_eq!(
            host.router()
                .oneshot(request("server"))
                .await
                .unwrap()
                .status(),
            StatusCode::ACCEPTED
        );
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while attempts.load(Ordering::SeqCst) < 2 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        release.send(()).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while !host.current().catalog_ready {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(
            get(address, "/api/status")
                .await
                .starts_with("HTTP/1.1 200")
        );
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        assert_eq!(
            host.router()
                .oneshot(request("server"))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        task.abort();
        let _ = task.await;
    }
}
