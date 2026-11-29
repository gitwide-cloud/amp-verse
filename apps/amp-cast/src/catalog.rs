//! HTTP readiness before network-backed catalog/identity I/O.
//!
//! Publish exactly one initial catalog. A warm refresh still updates disk only:
//! external numeric track IDs and active queue indices cannot safely be reindexed
//! until every external reader/writer has stable path IDs or version checks.
use super::*;
use std::sync::RwLock;
use tower::ServiceExt;

pub struct Catalog {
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
        Arc::new(Self {
            current: RwLock::new((cast.clone(), super::router(cast))),
            failed: std::sync::atomic::AtomicBool::new(false),
            analysis_options: Default::default(),
        })
    }
    pub fn current(&self) -> Arc<Cast> {
        self.current.read().unwrap().0.clone()
    }
    pub fn configure_analysis(&self, workers: usize, interval: u64, pause_for_radio: bool) {
        *self.analysis_options.lock().unwrap() = Some((workers, interval, pause_for_radio));
    }
    pub async fn publish_initial(&self, root: PathBuf, library: Library, library_id: String) {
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
        *self.current.write().unwrap() = (next.clone(), app);
        if let Some((workers, interval, pause_for_radio)) = *self.analysis_options.lock().unwrap() {
            next.analysis
                .start(&next, workers, interval, pause_for_radio);
        }
        self.failed
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn router(self: &Arc<Self>) -> Router {
        let host = self.clone();
        Router::new().fallback_service(tower::service_fn(move |request: axum::extract::Request| {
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
                    if !public_audio && !matches!(path, "/api/status" | "/api/playlist" | "/listen.mp3" | "/amp-protected.mp3") && !cast.authorized(request.headers()) {
                        return Ok(StatusCode::UNAUTHORIZED.into_response());
                    }
                    return Ok((StatusCode::SERVICE_UNAVAILABLE, [("retry-after", "2"), ("cache-control", "no-store")],
                        Json(serde_json::json!({"code":if host.failed.load(std::sync::atomic::Ordering::Relaxed) {"catalog_unavailable"} else {"catalog_loading"},"catalog_state":if host.failed.load(std::sync::atomic::Ordering::Relaxed) {"unavailable"} else {"loading"},"server_id":cast.server_id,"station_id":cast.station_id,"error":if host.failed.load(std::sync::atomic::Ordering::Relaxed) {"The server cannot read its music library. Check that the music source is online; the server will retry."} else {"The server music library is loading. Retry shortly."}}))).into_response());
                }
                app.oneshot(request).await
            }
        }))
    }
}
/// The injected loader is the production blocking scan/identity seam.
pub async fn serve<F>(
    listener: tokio::net::TcpListener,
    host: Arc<Catalog>,
    mut load: F,
) -> std::io::Result<()>
where
    F: FnMut() -> Result<(PathBuf, Library, String), String> + Send + 'static,
{
    let initial = host.current();
    let loader_host = host.clone();
    let bootstrap = tokio::spawn(async move {
        loop {
            match tokio::task::spawn_blocking(move || {
                let result = load();
                (load, result)
            })
            .await
            {
                Ok((next_load, outcome)) => {
                    load = next_load;
                    match outcome {
                        Ok((root, library, identity)) => {
                            loader_host.publish_initial(root, library, identity).await;
                            break;
                        }
                        Err(error) => {
                            loader_host
                                .failed
                                .store(true, std::sync::atomic::Ordering::Relaxed);
                            eprintln!("Catalog unavailable; last ready snapshot retained: {error}");
                            if loader_host.current().catalog_ready {
                                break;
                            }
                        }
                    }
                }
                Err(error) => {
                    loader_host
                        .failed
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    eprintln!("Catalog worker failed: {error}");
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });
    let result = updater::serve_router(listener, initial, host.router()).await;
    bootstrap.abort();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let mut entered = Some(entered);
        let task = tokio::spawn(serve(listener, host.clone(), move || {
            entered.take().unwrap().send(()).unwrap();
            blocked.recv().unwrap();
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
        for route in ["/health", "/", "/cast", "/studio.js"] {
            assert_eq!(
                response(&app, "GET", route, None, None).await.status(),
                200,
                "{route}"
            );
        }
        let status = response(&app, "GET", "/api/status", None, None).await;
        assert_eq!(status.status(), 503);
        assert_eq!(status.headers()["retry-after"], "2");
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
}
