//! Server-owned update: official GitHub feed, verified core package, graceful restart.
use super::*;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
pub struct Updater {
    busy: AtomicBool,
    cancel: AtomicBool,
    state: status_events::Tracked<Value>,
    committed: AtomicBool,
    pub exit: tokio::sync::Notify,
    #[cfg(target_os = "linux")]
    handoff: std::sync::Mutex<Option<std::process::Command>>,
}
impl Default for Updater {
    fn default() -> Self {
        Self {
            busy: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            state: status_events::Tracked::detached(Value::Null, status_events::Topic::Update),
            committed: AtomicBool::new(false),
            exit: tokio::sync::Notify::new(),
            #[cfg(target_os = "linux")]
            handoff: std::sync::Mutex::new(None),
        }
    }
}
impl Updater {
    pub(crate) fn attach_events(&self, hub: &Arc<status_events::Hub>) {
        self.state.attach(hub);
    }
}

fn available() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.file_name().map(|n| {
                n == if cfg!(windows) {
                    "amp-cast.exe"
                } else {
                    "amp-cast"
                }
            })
        })
        .unwrap_or(false)
}
pub fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/update", get(status))
        .route("/api/update/install", post(install))
        .route("/api/update/cancel", post(cancel))
        .route("/api/server/stop", post(stop))
}
/// Header the tray manager sends with Stop. A custom header makes browsers ask
/// first (CORS preflight), which this server never allows, so a web page open
/// on this PC can't stop the server.
pub const MANAGER_HEADER: &str = "x-amp-manager";

/// Graceful stop, as for an update: playback ends, analysis stops and the
/// process exits. Allowed from this computer with the manager header, or for
/// a signed-in caller. Restart is the tray's Stop followed by Start.
async fn stop(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let local = request
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .is_some_and(|c| c.0.ip().is_loopback())
        && headers
            .get(MANAGER_HEADER)
            .is_some_and(|v| v.as_bytes() == b"stop");
    if !local && !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if cast.updater.busy.load(Ordering::SeqCst) {
        return (
            StatusCode::CONFLICT,
            Json(json!({"error":"An update is in progress; the server restarts by itself when it finishes."})),
        )
            .into_response();
    }
    let exit = cast.clone();
    tokio::spawn(async move {
        // Let this reply reach the caller first.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        exit.updater.exit.notify_one();
    });
    (
        StatusCode::ACCEPTED,
        Json(json!({"status":"Stopping the server…"})),
    )
        .into_response()
}
/// Short update status for the tray (no account details).
pub(crate) fn summary(cast: &Cast) -> Value {
    let state = cast.updater.state.lock().unwrap().clone();
    json!({"busy":cast.updater.busy.load(Ordering::SeqCst),"status":state.get("status").cloned().unwrap_or(Value::Null)})
}
async fn status(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut state = cast.updater.state.lock().unwrap().clone();
    if state.is_null()
        && let Some(dir) = cast.config_dir.lock().unwrap().as_ref()
        && let Ok(message) = std::fs::read_to_string(dir.join("updates/last-result.txt"))
    {
        state = json!({"status":message});
    }
    Json(json!({"version":env!("CARGO_PKG_VERSION"),"available":available(),"busy":cast.updater.busy.load(Ordering::Relaxed),"update":state})).into_response()
}
async fn cancel(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if cast.updater.committed.load(Ordering::SeqCst) {
        return (
            StatusCode::CONFLICT,
            "Installation has started; server is restarting",
        )
            .into_response();
    }
    if !cast.updater.cancel.swap(true, Ordering::Relaxed) {
        cast.status_events.publish(status_events::Topic::Update);
    }
    Json(json!({"status":"Cancelling update; installed files are retained"})).into_response()
}
async fn install(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !available() {
        return (
            StatusCode::CONFLICT,
            "Update the desktop host from its Add-ons tab",
        )
            .into_response();
    }
    if cast.updater.busy.swap(true, Ordering::SeqCst) {
        return (StatusCode::CONFLICT, "An update is already in progress").into_response();
    }
    cast.updater.cancel.store(false, Ordering::Relaxed);
    *cast.updater.state.lock().unwrap() = json!({"status":"Checking for updates…"});
    tokio::task::spawn_blocking(move || {
        let result = prepare(&cast);
        if let Err(error) = result {
            *cast.updater.state.lock().unwrap() = json!({"status":error,"failed":true});
        }
        if !cast.updater.committed.load(Ordering::SeqCst) {
            cast.updater.busy.store(false, Ordering::SeqCst);
            cast.status_events.publish(status_events::Topic::Update);
        }
    });
    (
        StatusCode::ACCEPTED,
        Json(json!({"status":"Checking for updates…"})),
    )
        .into_response()
}
fn prepare(cast: &Cast) -> Result<(), String> {
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let destination = executable
        .parent()
        .ok_or("Server application folder unavailable")?
        .to_path_buf();
    let desktop_folder =
        destination.join("amp-player.exe").is_file() || destination.join("amp-player").is_file();
    let core = format!("server-{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let installed = format!(
        "server-installed-{}-{}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    // A Windows server takes the package with its launcher and tray; releases
    // published before that package existed still resolve to core-only.
    let keys: Vec<&str> = if cfg!(windows) && !desktop_folder {
        vec![&installed, &core]
    } else {
        vec![&core]
    };
    let Some(update) = amp_updater::delivery::resolve_first(
        env!("CARGO_PKG_VERSION"),
        &keys,
        &cast.updater.cancel,
    )?
    else {
        *cast.updater.state.lock().unwrap() = json!({"status":"Server is up to date"});
        return Ok(());
    };
    *cast.updater.state.lock().unwrap() =
        json!({"status":format!("Downloading {}…",update.version)});
    let root = cast
        .config_dir
        .lock()
        .unwrap()
        .clone()
        .ok_or("Server settings folder unavailable")?
        .join("updates");
    let (temp, files) = amp_updater::delivery::extract(&update, &root, &cast.updater.cancel)?;
    let helper = if cfg!(windows) {
        "amp-server-update.exe"
    } else {
        "amp-server-update"
    };
    let server = if cfg!(windows) {
        "amp-cast.exe"
    } else {
        "amp-cast"
    };
    if !files.contains(&PathBuf::from(helper)) || !files.contains(&PathBuf::from(server)) {
        return Err("Server update package is incomplete; installed files retained".into());
    }
    let mut files = installable(files, cfg!(windows), desktop_folder)?;
    let probe = tempfile::NamedTempFile::new_in(&destination)
        .map_err(|e| format!("Server folder is not writable: {e}"))?;
    drop(probe);
    let stage = temp.path().join("files");
    isolate_build_record(&stage, &destination, &mut files)?;
    let runner = temp.path().join(helper);
    std::fs::copy(stage.join(helper), &runner).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&runner, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    let job = temp.path().join("job.json");
    let plan = amp_updater::helper::Job {
        parent: std::process::id(),
        destination,
        stage,
        files,
        result: root.join("last-result.txt"),
        server: true,
        arguments: vec![cast.root.to_string_lossy().into_owned()],
    };
    std::fs::write(&job, serde_json::to_vec(&plan).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if cast.updater.cancel.load(Ordering::Relaxed) {
        return Err("Update cancelled; installed files retained".into());
    }
    let mut command = std::process::Command::new(runner);
    command.arg(&job);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    #[cfg(target_os = "linux")]
    {
        // A systemd service must keep its main PID alive: exiting would kill
        // every child in its cgroup before the transaction could complete.
        command = amp_updater::helper::in_place_command(command, &job);
        *cast.updater.handoff.lock().unwrap() = Some(command);
    }
    #[cfg(not(target_os = "linux"))]
    command
        .spawn()
        .map_err(|e| format!("Could not start updater: {e}"))?;
    let _ = temp.keep();
    cast.updater.committed.store(true, Ordering::SeqCst);
    *cast.updater.state.lock().unwrap() =
        json!({"status":"Installing update and restarting the server…"});
    cast.updater.exit.notify_one();
    Ok(())
}
const CORE: &[&str] = &[
    "amp-cast",
    "amp-cast.exe",
    "amp-server-update",
    "amp-server-update.exe",
    "amp-engine",
    "amp-engine.exe",
    "amp-prepare",
    "amp-prepare.exe",
    "build.json",
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
];
/// Windows server packages also carry the launcher and the tray manager, so a
/// server installed the old way ends up as the one installed layout.
const WINDOWS_LAYOUT: &[&str] = &[
    crate::windows_layout::LAUNCHER,
    "Start AMP Verse Server.ps1",
    "Open AMP Verse Server.cmd",
    "Server Tray.cmd",
    "Run Server Console.cmd",
];
/// The files a server update installs. Anything unexpected refuses the update.
/// A desktop folder that also hosts the server keeps the desktop's own launcher.
pub(crate) fn installable(
    files: Vec<PathBuf>,
    windows: bool,
    desktop_folder: bool,
) -> Result<Vec<PathBuf>, String> {
    let mut kept = Vec::new();
    for path in files {
        let parts: Vec<_> = path.components().collect();
        let single = match parts.as_slice() {
            [std::path::Component::Normal(name)] => name.to_str(),
            _ => None,
        };
        let manager = parts.len() > 1
            && parts[0] == std::path::Component::Normal("manager".as_ref())
            && parts
                .iter()
                .all(|part| matches!(part, std::path::Component::Normal(_)));
        if single.is_some_and(|name| CORE.contains(&name)) {
            kept.push(path);
        } else if windows && (manager || single.is_some_and(|name| WINDOWS_LAYOUT.contains(&name)))
        {
            if !desktop_folder {
                kept.push(path);
            }
        } else {
            return Err("Server core update contains unexpected files".into());
        }
    }
    Ok(kept)
}
fn is_core(path: &std::path::Path) -> bool {
    path.components().count() == 1 && path.to_str().is_some_and(|name| CORE.contains(&name))
}
/// A Windows server that was installed the old way, or updated by a server too
/// old to bring the launcher and tray, fetches them from the release it already
/// runs. Its own server files are not touched. Returns whether anything changed.
pub fn complete_layout(
    app_dir: &std::path::Path,
    updates: &std::path::Path,
) -> Result<bool, String> {
    if !cfg!(windows)
        || app_dir.join(crate::windows_layout::LAUNCHER).is_file()
        || app_dir.join("amp-player.exe").is_file()
    {
        return Ok(false);
    }
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let key = format!(
        "server-installed-{}-{}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let update = amp_updater::delivery::current(env!("CARGO_PKG_VERSION"), &[&key], &cancel)?;
    let (temp, files) = amp_updater::delivery::extract(&update, updates, &cancel)?;
    let layout = layout_only(installable(files, true, false)?)?;
    #[cfg(windows)]
    if layout.iter().any(|p| p.components().count() > 1) {
        amp_updater::helper::close_tray(app_dir);
    }
    amp_updater::package::install(&temp.path().join("files"), app_dir, &layout)?;
    Ok(true)
}
/// The launcher and tray files of an installed package, without server files.
fn layout_only(files: Vec<PathBuf>) -> Result<Vec<PathBuf>, String> {
    let layout: Vec<PathBuf> = files.into_iter().filter(|p| !is_core(p)).collect();
    if !layout
        .iter()
        .any(|p| p.as_path() == std::path::Path::new(crate::windows_layout::LAUNCHER))
    {
        return Err("This release's server package has no launcher".into());
    }
    Ok(layout)
}
// Desktop and server can share one application folder. Updating the server
// must not replace the desktop's release identity with a server build record.
fn isolate_build_record(
    stage: &std::path::Path,
    destination: &std::path::Path,
    files: &mut [PathBuf],
) -> Result<(), String> {
    if (destination.join("amp-player.exe").is_file() || destination.join("amp-player").is_file())
        && let Some(path) = files
            .iter_mut()
            .find(|p| p.as_path() == std::path::Path::new("build.json"))
    {
        std::fs::rename(stage.join("build.json"), stage.join("server-build.json"))
            .map_err(|e| e.to_string())?;
        *path = PathBuf::from("server-build.json");
    }
    Ok(())
}

// Bound HTTP draining: a radio listener can otherwise keep its stream open forever
// and prevent the verified helper from replacing the exited server process.
async fn drain(
    listener: tokio::net::TcpListener,
    app: Router,
    signal: impl std::future::Future<Output = ()> + Send + 'static,
    grace: std::time::Duration,
) -> std::io::Result<()> {
    let started = Arc::new(tokio::sync::Notify::new());
    let notify = started.clone();
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        signal.await;
        notify.notify_one();
    });
    let serving = std::future::IntoFuture::into_future(server);
    tokio::pin!(serving);
    tokio::select! {
        result=&mut serving=>result,
        _=started.notified()=>match tokio::time::timeout(grace,&mut serving).await {Ok(result)=>result,Err(_)=>Ok(())}
    }
}
// A Windows server launched without a console has no Ctrl+C source. Treat an
// unavailable optional signal as disabled, never as a request to stop serving.
async fn optional_signal<E>(signal: impl std::future::Future<Output = Result<(), E>>) {
    if signal.await.is_err() {
        std::future::pending::<()>().await;
    }
}
pub async fn serve(listener: tokio::net::TcpListener, cast: Arc<Cast>) -> std::io::Result<()> {
    serve_router(listener, cast.clone(), super::router(cast)).await
}
pub(crate) async fn serve_router(
    listener: tokio::net::TcpListener,
    cast: Arc<Cast>,
    app: Router,
) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    let shutdown_cast = cast.clone();
    let result = drain(listener,app,async move {
        #[cfg(unix)] {
            let mut terminate=tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
            tokio::select!{_=optional_signal(tokio::signal::ctrl_c())=>{},_=terminate.recv()=>{},_=cast.updater.exit.notified()=>{}}
        }
        #[cfg(not(unix))]
        tokio::select!{_=optional_signal(tokio::signal::ctrl_c())=>{},_=cast.updater.exit.notified()=>{}};
        cast.analysis.stop();cast.ingest_analysis.stop();cast.shutdown().await;
    },std::time::Duration::from_secs(3)).await;
    #[cfg(target_os = "linux")]
    if let Some(mut command) = shutdown_cast.updater.handoff.lock().unwrap().take() {
        use std::os::unix::process::CommandExt;
        return Err(command.exec());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    #[tokio::test]
    async fn only_this_computer_or_a_signed_in_caller_can_stop_the_server() {
        let dir = tempfile::tempdir().unwrap();
        let library = amp_core::scan(dir.path()).unwrap();
        let cast = Cast::new(dir.path().to_path_buf(), library, Some("secret".into()));
        let app = router(cast.clone());
        let request = |peer: &str, header: bool| {
            let mut r = axum::http::Request::builder()
                .method("POST")
                .uri("/api/server/stop");
            if header {
                r = r.header(MANAGER_HEADER, "stop");
            }
            let mut r = r.body(axum::body::Body::empty()).unwrap();
            r.extensions_mut().insert(axum::extract::ConnectInfo(
                peer.parse::<std::net::SocketAddr>().unwrap(),
            ));
            r
        };
        let status = |r: axum::http::Request<axum::body::Body>| {
            let app = app.clone();
            async move { app.oneshot(r).await.unwrap().status() }
        };
        assert_eq!(
            status(request("192.168.1.9:5000", true)).await,
            StatusCode::UNAUTHORIZED,
            "another computer"
        );
        assert_eq!(
            status(request("127.0.0.1:5000", false)).await,
            StatusCode::UNAUTHORIZED,
            "a page without the manager header"
        );
        assert_eq!(
            status(request("127.0.0.1:5000", true)).await,
            StatusCode::ACCEPTED
        );
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            cast.updater.exit.notified(),
        )
        .await
        .expect("the server is asked to exit");
    }
    // Invoked as an isolated service main process by the process lifecycle
    // harness. This uses the real serve/drain/exec path, with no production hooks.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "process fixture for tools/test_linux_service_update.py"]
    async fn linux_service_handoff_fixture() {
        let Ok(helper) = std::env::var("AMP_UPDATER_TEST_HELPER") else {
            return;
        };
        let job = PathBuf::from(std::env::var_os("AMP_UPDATER_TEST_JOB").unwrap());
        let root = tempfile::tempdir().unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let command =
            amp_updater::helper::in_place_command(std::process::Command::new(helper), &job);
        *cast.updater.handoff.lock().unwrap() = Some(command);
        cast.updater.exit.notify_one();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        serve(listener, cast).await.unwrap();
        panic!("service handoff returned without replacing its process");
    }
    #[tokio::test]
    async fn cross_site_and_wrong_password_cannot_start_an_update() {
        for (name, value) in [
            ("sec-fetch-site", "cross-site"),
            ("x-amp-password", "wrong"),
        ] {
            let root = tempfile::tempdir().unwrap();
            let cast = Cast::new(
                root.path().into(),
                amp_core::scan(root.path()).unwrap(),
                Some("private".into()),
            );
            let app = super::super::router(cast.clone());
            let request = axum::http::Request::builder()
                .method("POST")
                .uri("/api/update/install")
                .header(name, value)
                .body(Body::empty())
                .unwrap();
            assert_eq!(
                app.oneshot(request).await.unwrap().status(),
                StatusCode::UNAUTHORIZED
            );
            assert!(!cast.updater.busy.load(Ordering::Relaxed));
        }
    }
    #[tokio::test]
    async fn held_stream_cannot_block_a_server_update_forever() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let app = Router::new().route(
            "/held",
            get(|| async {
                Body::from_stream(async_stream::stream! {
                    yield Ok::<Bytes,std::convert::Infallible>(Bytes::from_static(b"ready"));
                    std::future::pending::<()>().await;
                })
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(drain(
            listener,
            app,
            async move {
                let _ = rx.await;
            },
            std::time::Duration::from_millis(50),
        ));
        let mut client = tokio::net::TcpStream::connect(address).await.unwrap();
        client
            .write_all(b"GET /held HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .await
            .unwrap();
        let mut bytes = [0; 1024];
        assert!(client.read(&mut bytes).await.unwrap() > 0);
        tx.send(()).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), server)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
    #[tokio::test]
    async fn missing_console_cannot_trigger_server_shutdown() {
        assert!(
            tokio::time::timeout(
                std::time::Duration::from_millis(5),
                optional_signal(std::future::ready(Err::<(), ()>(())))
            )
            .await
            .is_err()
        );
    }
    #[test]
    fn windows_updates_bring_the_launcher_and_tray_but_never_anything_else() {
        let files = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        let package = files(&[
            "amp-cast.exe",
            "amp-server-update.exe",
            "build.json",
            "launch-windows-installed.ps1",
            "Server Tray.cmd",
            "manager/amp-server-manager.exe",
            "manager/runtimes/win-x64/native/x.dll",
        ]);
        assert_eq!(installable(package.clone(), true, false).unwrap(), package);
        assert_eq!(
            installable(package.clone(), true, true).unwrap(),
            files(&["amp-cast.exe", "amp-server-update.exe", "build.json"])
        );
        assert!(installable(package.clone(), false, false).is_err());
        assert_eq!(
            layout_only(package).unwrap(),
            files(&[
                "launch-windows-installed.ps1",
                "Server Tray.cmd",
                "manager/amp-server-manager.exe",
                "manager/runtimes/win-x64/native/x.dll",
            ])
        );
        assert!(layout_only(files(&["amp-cast.exe", "Server Tray.cmd"])).is_err());
        for bad in [
            "server.json",
            "nested/amp-cast.exe",
            "manager",
            "settings/manager/x",
        ] {
            assert!(
                installable(files(&["amp-cast.exe", bad]), true, false).is_err(),
                "{bad}"
            );
        }
    }
    #[test]
    fn shared_install_keeps_desktop_build_identity() {
        let root = tempfile::tempdir().unwrap();
        let stage = root.path().join("stage");
        let destination = root.path().join("app");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::create_dir_all(&destination).unwrap();
        std::fs::write(destination.join("amp-player.exe"), b"desktop").unwrap();
        std::fs::write(destination.join("build.json"), b"desktop release").unwrap();
        std::fs::write(stage.join("build.json"), b"server release").unwrap();
        let mut files = vec![PathBuf::from("build.json")];
        isolate_build_record(&stage, &destination, &mut files).unwrap();
        amp_updater::package::install(&stage, &destination, &files).unwrap();
        assert_eq!(
            std::fs::read(destination.join("build.json")).unwrap(),
            b"desktop release"
        );
        assert_eq!(
            std::fs::read(destination.join("server-build.json")).unwrap(),
            b"server release"
        );
    }
}
