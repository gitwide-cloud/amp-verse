pub mod analysis_worker;
mod browser_session;
mod casting;
pub mod catalog;
mod catalog_reload;
pub mod config;
mod convert_queue;
mod device_catalogs;
mod devices;
mod dlna_cast;
mod genius;
mod google_cast;
mod hls;
mod import_place;
mod ingest_analysis;
mod ingestion;
mod knowledge;
mod library_events;
mod library_peers;
mod library_read;
mod live;
mod live_presence;
mod paired_receiver;
mod pairing_link;
mod player_control;
mod playlist_access;
mod playlist_sync;
mod playlist_versions;
mod podcasts_web;
mod radio;
mod reanalysis;
mod recovery;
mod server_output;
pub mod sharing;
mod song_requests;
pub mod startup_catalog;
mod station_control;
mod status_events;
pub mod studio;
mod transition_reports;
pub mod updater;
pub mod web_directory;
pub mod windows_layout;
use amp_core::{Library, Track};
use axum::{
    Json, Router,
    body::Body,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post, put},
};
use bytes::Bytes;
use serde::Serialize;
use std::{path::PathBuf, sync::Arc};
use tokio::{
    io::AsyncReadExt,
    sync::{Mutex, broadcast},
    task::JoinHandle,
};

#[derive(Default, Serialize)]
pub(crate) struct Station {
    name: Option<String>,
    audio_ready: bool,
    #[serde(skip)]
    generation: u64,
    source: String,
    #[serde(skip)]
    live_token: Option<String>,
    #[serde(skip)]
    live_next_sequence: u64,
    #[serde(skip)]
    live_last_hash: Option<String>,
    #[serde(skip)]
    live_resume_from: Option<String>,
    #[serde(skip)]
    live_seen: Option<std::time::Instant>,
    running: bool,
    now_playing: Option<String>,
    current_index: Option<usize>,
    mix_revision: u64,
    error: Option<String>,
    player_failures: usize,
    player_last_issue: Option<String>,
    #[serde(skip)]
    worker: Option<JoinHandle<()>>,
}
#[derive(Clone)]
pub struct Cast {
    pub web_pages: web_directory::Directory,
    pub(crate) status_events: Arc<status_events::Hub>,
    pub(crate) ingest_analysis: Arc<ingest_analysis::Worker>,
    pub(crate) refresh_analysis: Arc<ingest_analysis::Worker>,
    pub(crate) library_events: Arc<library_events::Hub>,
    pub updater: Arc<updater::Updater>,
    operation: Arc<Mutex<()>>,
    google_cast: Arc<google_cast::Service>,
    dlna_cast: Arc<dlna_cast::Service>,
    casting_leases: Arc<std::sync::Mutex<casting::Leases>>,
    player_intent: Arc<std::sync::atomic::AtomicU64>,
    pub listen_address: Arc<std::sync::Mutex<Option<std::net::SocketAddr>>>,
    server_output: Arc<std::sync::Mutex<Option<server_output::Output>>>,
    paired_receiver: Arc<Mutex<Option<paired_receiver::Session>>>,
    presence: Arc<Mutex<live_presence::Presence>>,
    server_output_error: Arc<status_events::Tracked<Option<String>>>,
    server_id: String,
    library_id: Option<String>,
    /// Network locations of the music folder, for clients that can open it directly.
    music_locations: Vec<String>,
    pub config_dir: Arc<std::sync::Mutex<Option<PathBuf>>>,
    devices: Arc<devices::Registry>,
    pairing_link: Arc<pairing_link::Link>,
    reports: Arc<transition_reports::Reports>,
    station_id: String,
    station_name: String,
    pub analysis: Arc<analysis_worker::Worker>,
    pub sharing: Arc<std::sync::atomic::AtomicBool>,
    root: PathBuf,
    tracks: Arc<Vec<Track>>,
    catalog_ready: bool,
    password: Option<String>,
    station: Arc<status_events::StationState>,
    audio: broadcast::Sender<Bytes>,
    recovery: Arc<recovery::Recovery>,
    hls: Arc<hls::Hls>,
    selection: Arc<status_events::Tracked<Option<serde_json::Value>>>,
    mix: Arc<status_events::Tracked<station_control::MixSettings>>,
    requests: Arc<status_events::Tracked<song_requests::Queue>>,
}
impl Cast {
    pub fn load_pairing_link(&self, directory: &std::path::Path) -> Result<(), String> {
        self.pairing_link.load(directory, &self.server_id)
    }

    pub fn new(root: PathBuf, library: Library, password: Option<String>) -> Arc<Self> {
        Self::with_identity(
            root,
            library,
            password,
            amp_core::coordination::token(),
            amp_core::coordination::token(),
            "AMP Radio".into(),
        )
    }
    pub fn with_identity(
        root: PathBuf,
        library: Library,
        password: Option<String>,
        server_id: String,
        station_id: String,
        station_name: String,
    ) -> Arc<Self> {
        let root = root.canonicalize().unwrap_or(root);
        let library_id = amp_core::coordination::library_id(&root).ok();
        Self::snapshot(
            root,
            library,
            password,
            server_id,
            station_id,
            station_name,
            library_id,
        )
    }
    fn snapshot(
        root: PathBuf,
        library: Library,
        password: Option<String>,
        server_id: String,
        station_id: String,
        station_name: String,
        library_id: Option<String>,
    ) -> Arc<Self> {
        let (audio, _) = broadcast::channel(256);
        let status_events = status_events::Hub::new();
        let config_dir = Arc::new(std::sync::Mutex::new(None));
        let reports = transition_reports::Reports::new(config_dir.clone(), status_events.clone());
        let cast = Arc::new(Self {
            web_pages: Default::default(),
            status_events: status_events.clone(),
            updater: Arc::new(Default::default()),
            ingest_analysis: ingest_analysis::Worker::new(),
            refresh_analysis: ingest_analysis::Worker::refresh(),
            library_events: Arc::new(library_events::Hub::new()),
            operation: Arc::new(Mutex::new(())),
            google_cast: Arc::new(Default::default()),
            dlna_cast: Arc::new(Default::default()),
            casting_leases: Arc::new(Default::default()),
            player_intent: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            listen_address: Arc::new(std::sync::Mutex::new(None)),
            server_output: Arc::new(std::sync::Mutex::new(None)),
            paired_receiver: Arc::new(Mutex::new(None)),
            presence: Arc::new(Mutex::new(live_presence::Presence::default())),
            server_output_error: Arc::new(status_events::Tracked::new(
                None,
                &status_events,
                status_events::Topic::Status,
            )),
            music_locations: amp_core::music_location::advertised(&root),
            library_id,
            config_dir,
            devices: Arc::new(Default::default()),
            pairing_link: Arc::new(Default::default()),
            reports,
            server_id,
            station_id,
            station_name,
            analysis: analysis_worker::Worker::new(),
            sharing: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            root,
            tracks: Arc::new(library.tracks),
            catalog_ready: true,
            password,
            station: Arc::new(status_events::StationState::new(&status_events)),
            audio,
            recovery: Arc::new(Default::default()),
            hls: Arc::new(Default::default()),
            selection: Arc::new(status_events::Tracked::new(
                None,
                &status_events,
                status_events::Topic::Status,
            )),
            requests: Arc::new(status_events::Tracked::new(
                Default::default(),
                &status_events,
                status_events::Topic::Status,
            )),
            mix: Arc::new(status_events::Tracked::new(
                Default::default(),
                &status_events,
                status_events::Topic::Status,
            )),
        });
        cast.analysis.attach_events(&status_events);
        cast.ingest_analysis.attach_events(&status_events);
        cast.refresh_analysis.attach_events(&status_events);
        cast.updater.attach_events(&status_events);
        cast
    }
    pub async fn shutdown(&self) {
        station_control::stop_output(self);
        let worker = {
            let mut station = self.station.lock().await;
            station.running = false;
            station.generation = station.generation.wrapping_add(1);
            station.live_token = None;
            station.live_resume_from = None;
            station.now_playing = None;
            station.current_index = None;
            station.worker.take()
        };
        if let Some(worker) = worker {
            worker.abort();
            let _ = worker.await;
        }
        self.recovery.reset();
        self.hls.reset().await;
        self.ingest_analysis.wake(false);
        self.refresh_analysis.wake(false);
        self.analysis.wake(false, false);
    }
    fn authorized(&self, headers: &HeaderMap) -> bool {
        self.request_allowed(headers)
            && self.password.as_ref().is_none_or(|p| {
                headers
                    .get("x-amp-password")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|provided| amp_core::credential::matches(p, provided))
                    || browser_session::authorized(self, headers)
            })
    }
    /// Syncing playlists to the server and sending it music: allowed with the
    /// server password or from a paired device.
    pub(crate) fn device_write_allowed(&self, headers: &HeaderMap) -> bool {
        self.authorized(headers)
            || (self.request_allowed(headers) && devices::verified(headers).is_some())
    }
    /// Reads (listening, syncing from the server, downloading songs) need no
    /// access code. A supplied code must still be correct, so clients learn
    /// about a wrong saved code before their first write.
    fn can_read(&self, headers: &HeaderMap) -> bool {
        self.request_allowed(headers)
            && self.password.as_ref().is_none_or(|p| {
                // Clients without a saved code send an empty header.
                headers
                    .get("x-amp-password")
                    .filter(|v| !v.is_empty())
                    .is_none_or(|v| {
                        v.to_str()
                            .ok()
                            .is_some_and(|provided| amp_core::credential::matches(p, provided))
                    })
            })
    }
    /// Identity and cross-site checks shared by reads and writes.
    fn request_allowed(&self, headers: &HeaderMap) -> bool {
        if headers
            .get("x-amp-server")
            .is_some_and(|v| v.to_str().ok() != Some(self.server_id.as_str()))
            || headers
                .get("x-amp-station")
                .is_some_and(|v| v.to_str().ok() != Some(self.station_id.as_str()))
        {
            return false;
        }
        // Reject browser cross-site requests even for password-free trusted-LAN operation.
        if headers
            .get("sec-fetch-site")
            .is_some_and(|v| v != "same-origin" && v != "none")
        {
            return false;
        }
        if let Some(origin) = headers.get("origin") {
            let host = headers
                .get("host")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if ![format!("http://{host}"), format!("https://{host}")]
                .iter()
                .any(|allowed| origin.to_str().ok() == Some(allowed.as_str()))
            {
                return false;
            }
        }
        true
    }
}
/// Rejects browser requests addressed to an internet domain (DNS rebinding).
/// Apps and speakers are not browsers and are unaffected.
pub(crate) async fn local_host_only(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let headers = request.headers();
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    // Browsers always name the site they think they are talking to.
    let host = header("host").or_else(|| request.uri().authority().map(|a| a.to_string()));
    if amp_core::local_host::from_browser(header)
        && host.is_some_and(|host| !amp_core::local_host::is_local(&host))
    {
        return (
            StatusCode::MISDIRECTED_REQUEST,
            "Open AMP Verse by its IP address or local name. Add other names to AMP_ALLOWED_HOSTS.",
        )
            .into_response();
    }
    next.run(request).await
}
/// Human computer identity shared by public status and LAN discovery.
pub fn host_label() -> String {
    casting::host_label()
}
pub fn router(cast: Arc<Cast>) -> Router {
    cast.status_events.follow(&cast);
    Router::new()
        .merge(updater::routes())
        .merge(playlist_sync::routes())
        .merge(playlist_access::routes())
        .merge(live_presence::routes())
        .merge(player_control::routes())
        .merge(transition_reports::routes())
        .merge(google_cast::routes())
        .merge(dlna_cast::routes())
        .merge(casting::routes())
        .route(
            "/",
            get(|| async { Html(include_str!("../web/studio.html")) }),
        )
        .route("/cast", get(|| async { Redirect::temporary("/#cast") }))
        .route(
            "/reanalysis.js",
            get(|| async {
                (
                    [
                        ("content-type", "text/javascript; charset=utf-8"),
                        ("cache-control", "no-cache"),
                    ],
                    include_str!("../web/reanalysis.js"),
                )
            }),
        )
        .route(
            "/studio.js",
            get(|| async {
                (
                    [
                        ("content-type", "text/javascript; charset=utf-8"),
                        ("cache-control", "no-cache"),
                    ],
                    include_str!("../web/studio.js"),
                )
            }),
        )
        .route(
            "/studio.css",
            get(|| async {
                (
                    [
                        ("content-type", "text/css; charset=utf-8"),
                        ("cache-control", "no-cache"),
                    ],
                    include_str!("../web/studio.css"),
                )
            }),
        )
        .merge(studio::routes())
        .merge(podcasts_web::routes())
        .merge(sharing::routes())
        .merge(live::routes())
        .merge(paired_receiver::routes())
        .merge(recovery::routes())
        .merge(hls::routes())
        .merge(knowledge::routes())
        .merge(station_control::routes())
        .merge(song_requests::routes())
        .merge(devices::routes())
        .merge(device_catalogs::routes())
        .merge(playlist_versions::routes())
        .merge(convert_queue::routes())
        .merge(pairing_link::routes())
        .route("/api/status", get(status))
        .route("/api/web-pages", get(web_directory::pages))
        .merge(status_events::routes())
        .route(
            "/app-icon.png",
            get(|| async {
                (
                    [
                        ("content-type", "image/png"),
                        ("cache-control", "public, max-age=86400"),
                    ],
                    include_bytes!("../../../assets/amp-verse-icon.png").as_slice(),
                )
            }),
        )
        .merge(reanalysis::routes())
        .route("/api/analysis/pause", post(pause_analysis))
        .route("/api/analysis/resume", post(resume_analysis))
        .route("/health", get(|| async { "ok" }))
        .route("/api/playlist", get(playlist))
        .route("/api/start", post(start))
        .route("/api/stop", post(stop))
        .route("/listen.mp3", get(listen))
        .with_state(cast.clone())
        .layer(axum::middleware::from_fn(local_host_only))
        .layer(axum::middleware::from_fn_with_state(
            cast,
            devices::verify_device,
        ))
}
async fn status(State(cast): State<Arc<Cast>>) -> Json<serde_json::Value> {
    let station = cast.station.lock().await;
    let hls = cast.hls.snapshot();
    let mut analysis = cast.analysis.snapshot();
    analysis.paused_for_radio = analysis.enabled
        && station.running
        && cast
            .analysis
            .pause_for_radio
            .load(std::sync::atomic::Ordering::Relaxed);
    let capabilities = serde_json::json!({"mix_reports":1,"full_web_ui":1,"status_events":1,"library_events":1,"coordination_version":1,"stations_per_server":1,"live_dj":true,"host_master_launch":true,"server_output_control":true,"paired_receiver":1,"live_presence":1,"signed_device_roster":1,"live_upload_sequence":true,"live_guarded_resume":true,"song_requests":1,"device_pairing":1,"playlist_playback":true,"player_queue":1,"player_track_refs":"library_path_v1","private_audio":"library_path_v1","playlist_snapshot":"library_path_v1","playlist_contents":1,"loudness_target":1,"content_review":1,"playlist_preparation":"playback_v2","google_cast":true,"google_cast_server_owned":true,"dlna_cast_server_owned":true,"hls":hls["ready"],"reliable_audio":1,"dual_path":true,"smart_sharing":cast.sharing.load(std::sync::atomic::Ordering::Relaxed)});
    Json(
        serde_json::json!({"server_role":"library_server","resident_bytes":amp_core::memory::resident_bytes(),"mix_report":cast.reports.snapshot(),"casting":casting::summary(&cast, &station),"catalog_state":if cast.catalog_ready {"ready"} else {"loading"},"build":{"version":env!("CARGO_PKG_VERSION"),"release_channel":if env!("CARGO_PKG_VERSION").contains('-') {"rc"} else {"stable"}},"hls":hls,"hls_url":"/api/audio/hls/master.m3u8","mix_requested":cast.mix.lock().unwrap().clone(),"mix_applied_revision":station.mix_revision,"library_id":cast.library_id,"music_locations":cast.music_locations,"source":station.source,"current_source":if station.source=="live_dj" {serde_json::json!("Player/DJ master")} else {cast.selection.lock().unwrap().as_ref().map_or(serde_json::Value::Null,|v|v["name"].clone())},"capabilities":capabilities,"server_id":cast.server_id,"station_id":cast.station_id,"owner_server_id":cast.server_id,"station_name":station.name.as_ref().unwrap_or(&cast.station_name),"analysis":analysis,"ingest_analysis":cast.ingest_analysis.snapshot(),"refresh_analysis":cast.refresh_analysis.snapshot(),"running":station.running && (station.source!="live_dj" || station.audio_ready),"on_air":station.running && station.audio_ready,"preparing":station.running && !station.audio_ready,"server_output":station_control::output_running(&cast),"server_output_error":cast.server_output_error.lock().unwrap().clone(),"now_playing":station.now_playing,"current_index":station.current_index,"player_failures":station.player_failures,"player_last_issue":station.player_last_issue,"error":station.error,"tracks":cast.tracks.len(),"listeners":cast.audio.receiver_count()+cast.recovery.listeners(),"password_required":cast.password.is_some(),"update":updater::summary(&cast)}),
    )
}
async fn pause_analysis(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Some(dir) = cast.config_dir.lock().unwrap().as_ref()
        && let Err(e) = config::Config::set_analysis(dir, false)
    {
        return (StatusCode::SERVICE_UNAVAILABLE, e).into_response();
    }
    cast.analysis
        .enabled
        .store(false, std::sync::atomic::Ordering::Relaxed);
    cast.status_events.publish(status_events::Topic::Status);
    StatusCode::NO_CONTENT.into_response()
}
async fn resume_analysis(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Some(dir) = cast.config_dir.lock().unwrap().as_ref()
        && let Err(e) = config::Config::set_analysis(dir, true)
    {
        return (StatusCode::SERVICE_UNAVAILABLE, e).into_response();
    }
    cast.analysis
        .enabled
        .store(true, std::sync::atomic::Ordering::Relaxed);
    cast.analysis.wake(true, true);
    cast.status_events.publish(status_events::Topic::Status);
    StatusCode::NO_CONTENT.into_response()
}
async fn playlist(State(cast): State<Arc<Cast>>) -> Json<serde_json::Value> {
    let live = cast.station.lock().await.source == "live_dj";
    let selection = cast.selection.lock().unwrap().clone();
    let selected = selection.as_ref().and_then(|v| v["tracks"].as_array());
    Json(
        serde_json::json!({"tracks":cast.tracks.iter().enumerate().filter(|(i,_)|!live&&selected.is_none_or(|list|list.iter().any(|v|v.as_u64()==Some(*i as u64)))).map(|(index,track)|serde_json::json!({"index":index,"title":track.title,"cue_in":track.preparation.cue_in,"cue_out":track.preparation.cue_out,"bpm":track.preparation.bpm})).collect::<Vec<_>>()}),
    )
}
async fn start(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    let _operation = cast.operation.lock().await;
    start_unlocked(State(cast.clone()), headers).await
}
async fn start_unlocked(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.authorized(&headers) {
        return (
            StatusCode::UNAUTHORIZED,
            "Password required or cross-site control denied",
        )
            .into_response();
    }
    let mut station = cast.station.lock().await;
    if station.running {
        return StatusCode::NO_CONTENT.into_response();
    }
    if cast.tracks.is_empty() {
        return (StatusCode::CONFLICT, "Music folder is empty").into_response();
    }
    station.running = true;
    station.audio_ready = false;
    station.generation = station.generation.wrapping_add(1);
    let owner = station.generation;
    station.source = if cast
        .selection
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|v| v["finite"] == true)
    {
        "player_queue"
    } else {
        "smart_radio"
    }
    .into();
    station.error = None;
    station.player_failures = cast
        .selection
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|v| v["failed_occurrences"].as_u64())
        .unwrap_or(0) as usize;
    station.player_last_issue = (station.player_failures > 0).then(|| {
        "Skipped unavailable playlist songs before starting; saved references were kept.".into()
    });
    let worker_cast = cast.clone();
    let task = tokio::spawn(async move {
        let outcome = broadcast_tracks(worker_cast.clone(), owner).await;
        let mut station = worker_cast.station.lock().await;
        if station.generation != owner {
            return;
        }
        station.running = false;
        worker_cast.analysis.wake(false, false);
        worker_cast.ingest_analysis.wake(false);
        worker_cast.refresh_analysis.wake(false);
        station.now_playing = None;
        station.current_index = None;
        station.error = outcome.err();
        station.worker = None;
        if station.source == "player_queue" {
            station_control::stop_output(&worker_cast);
        }
    });
    station.worker = Some(task);
    StatusCode::NO_CONTENT.into_response()
}
async fn stop(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let _operation = cast.operation.lock().await;
    cast.shutdown().await;
    StatusCode::NO_CONTENT.into_response()
}
async fn broadcast_tracks(cast: Arc<Cast>, owner: u64) -> Result<(), String> {
    radio::broadcast(cast, owner).await
}
async fn listen(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.request_allowed(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut rx = cast.audio.subscribe();
    if !cast.station.lock().await.running {
        return (StatusCode::SERVICE_UNAVAILABLE, "Station stopped").into_response();
    }
    let stream = async_stream::stream! {
        loop {
            tokio::select! {
                message = rx.recv() => match message {
                    Ok(bytes) => yield Ok::<Bytes,std::io::Error>(bytes),
                    Err(_) => break, // disconnect slow listeners instead of accumulating memory
                },
                _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {
                    if !cast.station.lock().await.running { break; }
                }
            }
        }
    };
    (
        [
            ("content-type", "audio/mpeg"),
            ("cache-control", "no-store"),
            ("access-control-allow-origin", "*"),
        ],
        Body::from_stream(stream),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use tower::ServiceExt;
    fn app(password: Option<String>) -> Router {
        let root = tempfile::tempdir().unwrap();
        let library = amp_core::scan(root.path()).unwrap();
        router(Cast::new(root.path().into(), library, password))
    }
    #[tokio::test]
    async fn browser_requests_for_internet_domains_are_refused() {
        let app = app(None);
        for (host, browser, refused) in [
            ("evil.example.com:8787", true, true),
            ("evil.example.com:8787", false, false),
            ("192.168.1.20:8787", true, false),
            ("music-pc:8787", true, false),
            ("nas.local:8787", true, false),
        ] {
            let mut request = Request::get("/api/status").header("host", host);
            if browser {
                request = request
                    .header("user-agent", "Mozilla/5.0")
                    .header("sec-fetch-site", "same-origin");
            }
            let status = app
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap()
                .status();
            assert_eq!(
                status == StatusCode::MISDIRECTED_REQUEST,
                refused,
                "{host} browser={browser}"
            );
        }
    }
    #[tokio::test]
    async fn listener_uses_shared_request_context_without_requiring_a_password() {
        let app = app(Some("fixture-only".into()));
        for (origin, site, expected) in [
            (None, None, StatusCode::SERVICE_UNAVAILABLE),
            (
                Some("http://music-box:8787"),
                Some("same-origin"),
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (
                Some("http://other.invalid"),
                Some("cross-site"),
                StatusCode::FORBIDDEN,
            ),
            (Some("null"), None, StatusCode::FORBIDDEN),
            (None, Some("cross-site"), StatusCode::FORBIDDEN),
        ] {
            let mut request = Request::get("/listen.mp3").header("host", "music-box:8787");
            if let Some(origin) = origin {
                request = request.header("origin", origin);
            }
            if let Some(site) = site {
                request = request.header("sec-fetch-site", site);
            }
            assert_eq!(
                app.clone()
                    .oneshot(request.body(Body::empty()).unwrap())
                    .await
                    .unwrap()
                    .status(),
                expected
            );
        }
    }
    #[tokio::test]
    async fn station_mix_is_revision_checked_independent_and_does_not_restart_audio() {
        let root = tempfile::tempdir().unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let other = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        {
            let mut station = cast.station.lock().await;
            station.running = true;
            station.generation = 42;
            station.current_index = Some(7);
        }
        let app = router(cast.clone());
        let body =
            serde_json::json!({"revision":0,"target":8,"style":"hype","transitions":4,"hold":true});
        let update = || {
            Request::post("/api/station/mix")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap()
        };
        assert_eq!(app.clone().oneshot(update()).await.unwrap().status(), 200);
        assert_eq!(app.oneshot(update()).await.unwrap().status(), 409);
        assert_eq!(other.mix.lock().unwrap().revision, 0);
        assert_eq!(cast.mix.lock().unwrap().revision, 1);
        let station = cast.station.lock().await;
        assert!(station.running);
        assert_eq!(station.generation, 42);
        assert_eq!(station.current_index, Some(7));
    }
    #[tokio::test]
    async fn public_casting_status_is_read_only_and_has_no_false_output() {
        let root = tempfile::tempdir().unwrap();
        let cast = Cast::with_identity(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            Some("secret".into()),
            "server-a".into(),
            "station-a".into(),
            "Office radio".into(),
        );
        {
            let mut station = cast.station.lock().await;
            station.source = "player_queue".into();
            station.running = true;
            station.current_index = Some(7);
            station.generation = 42;
        }
        let response = router(cast.clone())
            .oneshot(Request::get("/api/status").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let status: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(status["server_role"], "library_server");
        assert_eq!(status["capabilities"]["full_web_ui"], 1);
        assert_eq!(status["casting"]["owner_server_id"], "server-a");
        assert_eq!(status["casting"]["owner_station_id"], "station-a");
        assert_eq!(status["casting"]["control_target"], "player");
        assert_eq!(status["casting"]["source_kind"], "player");
        assert_eq!(status["casting"]["outputs"], serde_json::json!([]));
        let mut station = cast.station.lock().await;
        assert!(station.running);
        assert_eq!(station.current_index, Some(7));
        assert_eq!(station.generation, 42);
        station.source = "live_dj".into();
        let unknown_owner = casting::summary(&cast, &station);
        assert_eq!(unknown_owner["source_kind"], "live_dj");
        assert_eq!(unknown_owner["source_label"], "Live DJ master");
        assert_eq!(unknown_owner["control_target"], "station");
        station.live_token = Some("private-upload-token".into());
        let uploaded = casting::summary(&cast, &station);
        assert_eq!(uploaded["source_kind"], "live_dj");
        assert_eq!(uploaded["control_target"], "station");
        assert!(!uploaded.to_string().contains("private-upload-token"));
    }
    #[tokio::test]
    async fn password_control_and_public_listener() {
        let app = app(Some("secret".into()));
        let response = app
            .clone()
            .oneshot(Request::post("/api/stop").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 401);
        let response = app
            .clone()
            .oneshot(
                Request::post("/api/stop")
                    .header("x-amp-password", "secret")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 204);
        let response = app
            .clone()
            .oneshot(Request::get("/api/status").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let response = app
            .oneshot(Request::get("/listen.mp3").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 503);
    }
    #[tokio::test]
    async fn empty_station_and_cross_site_denied() {
        let app = app(None);
        let response = app
            .clone()
            .oneshot(Request::post("/api/start").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 409);
        let response = app
            .oneshot(
                Request::post("/api/stop")
                    .header("sec-fetch-site", "cross-site")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 401);
    }

    #[tokio::test]
    async fn origin_is_checked_with_optional_password_disabled() {
        let app = app(None);
        for (origin, expected) in [
            ("http://radio.local:8787", 204),
            ("http://other.local", 401),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::post("/api/stop")
                        .header("host", "radio.local:8787")
                        .header("origin", origin)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
        }
    }
}

#[cfg(test)]
#[ctor::ctor]
fn isolate_test_profile() {
    amp_core::test_profile::isolate();
}

#[cfg(test)]
mod profile_isolation_tests {
    #[test]
    fn tests_use_a_temporary_profile() {
        let temp = std::env::temp_dir();
        for path in [
            amp_core::coordination::device_config_dir().unwrap(),
            std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap()),
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap()),
        ] {
            assert!(path.starts_with(&temp), "{}", path.display());
        }
    }
}
