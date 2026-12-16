//! A paired sender may cast to idle server speakers without managing server playback.
use super::*;
use sha2::{Digest, Sha256};
use tokio::{
    sync::watch,
    time::{Duration, Instant},
};

const IDLE: Duration = Duration::from_secs(8);
const TOKEN_HEADER: &str = "x-amp-live-session";
const NEXT_HEADER: &str = "x-amp-live-next-sequence";

pub(super) struct Session {
    owner: String,
    token: String,
    next: u64,
    last_frame: Option<[u8; 32]>,
    frames: broadcast::Sender<Bytes>,
    activity: watch::Sender<Instant>,
    output: server_output::Output,
}

impl Session {
    fn owns(&self, device: &str, headers: &HeaderMap) -> bool {
        self.owner == device
            && headers.get(TOKEN_HEADER).and_then(|v| v.to_str().ok()) == Some(self.token.as_str())
    }
}

pub(super) fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/receiver/start", post(start))
        .route("/api/receiver/audio", post(audio))
        .route("/api/receiver/stop", post(stop))
        .layer(axum::extract::DefaultBodyLimit::max(65_536))
}

pub(super) fn paired<'a>(cast: &Cast, headers: &'a HeaderMap) -> Option<&'a str> {
    let linked = headers
        .get(devices::LINKED_RECEIVER)
        .and_then(|value| value.to_str().ok());
    let device = devices::verified(headers).or(linked)?;
    let dir = cast.config_dir.lock().ok()?.clone()?;
    (cast.request_allowed(headers)
        && headers.get("x-amp-server").and_then(|v| v.to_str().ok())
            == Some(cast.server_id.as_str())
        && (linked.is_some() || cast.devices.status(&dir, device) == Some(devices::Status::Paired)))
    .then_some(device)
}

fn missing_pair() -> Response {
    (
        StatusCode::FORBIDDEN,
        "Pair this device before casting to these speakers",
    )
        .into_response()
}

async fn start(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    let mut command = amp_core::command("ffplay");
    command.args([
        "-nodisp",
        "-autoexit",
        "-loglevel",
        "error",
        "-f",
        "mp3",
        "-i",
        "pipe:0",
    ]);
    start_with(cast, headers, command).await
}

async fn start_with(
    cast: Arc<Cast>,
    headers: HeaderMap,
    command: std::process::Command,
) -> Response {
    let Some(owner) = paired(&cast, &headers) else {
        return missing_pair();
    };
    let _operation = cast.operation.lock().await;
    if station_control::output_running(&cast) {
        return (StatusCode::CONFLICT, "Server speakers are already playing").into_response();
    }
    let mut active = cast.paired_receiver.lock().await;
    let previous = headers
        .get("x-amp-previous-session")
        .and_then(|v| v.to_str().ok());
    if let Some(session) = active.as_mut()
        && session.activity.borrow().elapsed() < IDLE
        && session.output.running()
    {
        if session.owner == owner && previous == Some(session.token.as_str()) {
            session.activity.send_replace(Instant::now());
            return started(&session.token, session.next);
        }
        return (
            StatusCode::CONFLICT,
            "Another cast is already using these speakers",
        )
            .into_response();
    }
    if previous.is_some() {
        return (
            StatusCode::CONFLICT,
            "The previous cast ended. Select the receiver again.",
        )
            .into_response();
    }
    if let Some(previous) = active.take() {
        drop(active);
        stop_session(previous).await;
        active = cast.paired_receiver.lock().await;
    }
    let (frames, source) = broadcast::channel(16);
    let token = amp_core::coordination::token();
    let Ok(output) = server_output::Output::spawn(command, source, cast.status_events.clone())
    else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Could not start audio on these speakers",
        )
            .into_response();
    };
    let (activity, observed) = watch::channel(Instant::now());
    *active = Some(Session {
        owner: owner.into(),
        token: token.clone(),
        next: 0,
        last_frame: None,
        frames,
        activity,
        output,
    });
    drop(active);
    tokio::spawn(expire(cast.clone(), token.clone(), observed));
    started(&token, 0)
}

fn started(token: &str, next: u64) -> Response {
    Json(serde_json::json!({"session":token,"upload_sequence":true,"guarded_resume":true,"next_sequence":next})).into_response()
}

async fn audio(State(cast): State<Arc<Cast>>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(device) = paired(&cast, &headers) else {
        return missing_pair();
    };
    let Some(sequence) = headers
        .get("x-amp-live-sequence")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|n| *n < u64::MAX)
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if body.is_empty() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut active = cast.paired_receiver.lock().await;
    let Some(session) = active.as_mut().filter(|s| s.owns(device, &headers)) else {
        return StatusCode::CONFLICT.into_response();
    };
    if session.activity.borrow().elapsed() >= IDLE || !session.output.running() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "The receiver stopped. Reconnect to cast again.",
        )
            .into_response();
    }
    let hash = Sha256::digest(&body).into();
    if sequence == session.next {
        if session.frames.send(body).is_err() {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        session.next += 1;
        session.last_frame = Some(hash);
    } else if sequence.checked_add(1) != Some(session.next) || Some(hash) != session.last_frame {
        return (StatusCode::CONFLICT, "Receiver audio sequence changed").into_response();
    }
    session.activity.send_replace(Instant::now());
    (
        StatusCode::NO_CONTENT,
        [(NEXT_HEADER, session.next.to_string())],
    )
        .into_response()
}

async fn stop(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    let Some(device) = paired(&cast, &headers) else {
        return missing_pair();
    };
    let _operation = cast.operation.lock().await;
    let mut active = cast.paired_receiver.lock().await;
    if !active.as_ref().is_some_and(|s| s.owns(device, &headers)) {
        return StatusCode::CONFLICT.into_response();
    }
    if let Some(session) = active.take() {
        drop(active);
        stop_session(session).await;
    }
    StatusCode::NO_CONTENT.into_response()
}

pub(super) async fn release_speakers(cast: &Cast) {
    let session = cast.paired_receiver.lock().await.take();
    if let Some(session) = session {
        stop_session(session).await;
    }
}

async fn stop_session(session: Session) {
    let _ = tokio::task::spawn_blocking(move || drop(session)).await;
}

async fn expire(cast: Arc<Cast>, token: String, mut observed: watch::Receiver<Instant>) {
    loop {
        let deadline = *observed.borrow_and_update() + IDLE;
        tokio::select! {
            event = observed.changed() => if event.is_err() { return },
            () = tokio::time::sleep_until(deadline) => {
                let _operation = cast.operation.lock().await;
                let mut active = cast.paired_receiver.lock().await;
                let Some(session) = active.as_ref().filter(|s| s.token == token) else { return };
                if session.activity.borrow().elapsed() >= IDLE {
                    if let Some(session) = active.take() {
                        drop(active);
                        stop_session(session).await;
                    }
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use amp_core::device_auth::DeviceKey;
    use axum::http::Request;
    use tower::ServiceExt;

    fn silent_output() -> std::process::Command {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--ignored",
                "--exact",
                "paired_receiver::tests::drain_test_audio",
            ])
            .env("AMP_RECEIVER_TEST", "1");
        command
    }

    #[test]
    #[ignore = "silent child process for receiver tests"]
    fn drain_test_audio() {
        if std::env::var("AMP_RECEIVER_TEST").as_deref() == Ok("1") {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        }
    }

    #[tokio::test]
    async fn paired_cast_claim_leaves_server_playback_and_other_devices_outside_the_session() {
        let fixture = tempfile::tempdir().unwrap();
        let music = fixture.path().join("music");
        let private = fixture.path().join("server");
        std::fs::create_dir_all(&music).unwrap();
        let cast = Cast::new(
            music.clone(),
            amp_core::scan(&music).unwrap(),
            Some("fixture-only".into()),
        );
        *cast.config_dir.lock().unwrap() = Some(private);
        let app = router(cast.clone());

        for name in ["phone-one", "phone-two"] {
            let key = DeviceKey::load_from(&fixture.path().join(name), name.into()).unwrap();
            let path = "/api/devices/pair";
            let mut builder = Request::post(path).header("content-type", "application/json");
            for (name, value) in key.headers("POST", path) {
                builder = builder.header(name, value);
            }
            let response = app
                .clone()
                .oneshot(
                    builder
                        .body(Body::from(
                            serde_json::json!({"name":name,"public_key":key.public_key()})
                                .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }
        let mut first = HeaderMap::new();
        first.insert(
            "x-amp-server",
            HeaderValue::from_str(&cast.server_id).unwrap(),
        );
        assert_eq!(
            start_with(cast.clone(), first.clone(), silent_output())
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
        first.insert(devices::VERIFIED, HeaderValue::from_static("phone-one"));
        let mut second = first.clone();
        second.insert(devices::VERIFIED, HeaderValue::from_static("phone-two"));
        let response = start_with(cast.clone(), first.clone(), silent_output()).await;
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let data: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let token = data["session"].as_str().unwrap();
        first.insert(TOKEN_HEADER, HeaderValue::from_str(token).unwrap());
        second.insert(TOKEN_HEADER, HeaderValue::from_str(token).unwrap());
        assert_eq!(
            stop(State(cast.clone()), second.clone()).await.status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            start_with(cast.clone(), second, silent_output())
                .await
                .status(),
            StatusCode::CONFLICT
        );
        first.insert("x-amp-live-sequence", HeaderValue::from_static("0"));
        let frame = Bytes::from_static(b"synthetic audio");
        for _ in 0..2 {
            let response = audio(State(cast.clone()), first.clone(), frame.clone()).await;
            assert_eq!(response.status(), StatusCode::NO_CONTENT);
            assert_eq!(response.headers()[NEXT_HEADER], "1");
        }
        assert!(!cast.station.lock().await.running);
        assert_eq!(
            stop(State(cast.clone()), first).await.status(),
            StatusCode::NO_CONTENT
        );
        assert!(cast.paired_receiver.lock().await.is_none());
    }
}
