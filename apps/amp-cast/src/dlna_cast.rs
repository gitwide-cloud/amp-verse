use super::*;
use amp_core::dlna;
use axum::extract::Path;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::sync::watch;

#[derive(Default)]
pub(super) struct Service {
    discovery: Mutex<Option<Discovery>>,
    discovering: tokio::sync::Mutex<()>,
    outputs: Mutex<HashMap<String, Arc<Output>>>,
}

struct Discovery {
    completed: Instant,
    devices: HashMap<String, dlna::Renderer>,
}

struct Output {
    renderer: dlna::Renderer,
    token: String,
    stop: watch::Sender<bool>,
    view: Mutex<View>,
}

struct View {
    state: &'static str,
    message: String,
}

impl Service {
    fn streaming(&self, token: &str) -> Option<Arc<Output>> {
        self.outputs
            .lock()
            .unwrap()
            .values()
            .find(|output| output.token == token && !*output.stop.borrow())
            .cloned()
    }
    pub(super) fn public_outputs(&self) -> Vec<serde_json::Value> {
        self.outputs
            .lock()
            .unwrap()
            .iter()
            .map(|(id, output)| {
                let view = output.view.lock().unwrap();
                let active = matches!(view.state, "connecting" | "playing");
                serde_json::json!({
                    "protocol":"dlna", "device_id":id, "receiver_name":output.renderer.name,
                    "state":view.state, "controller_active":active,
                    "confirmed_active":view.state == "playing", "confirmation_origin":"server",
                    "message":&view.message
                })
            })
            .collect()
    }
}

impl Output {
    fn update(&self, cast: &Cast, state: &'static str, message: &str) {
        let mut view = self.view.lock().unwrap();
        if view.state != state || view.message != message {
            *view = View {
                state,
                message: message.into(),
            };
            drop(view);
            cast.status_events.publish(status_events::Topic::Status);
        }
    }
}

pub(super) fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/dlna/discover", post(discover))
        .route("/api/dlna/start/{id}", post(start))
        .route("/api/dlna/stop/{id}", post(stop))
        .route("/api/dlna/stream/{token}", get(stream))
}

fn device_id(renderer: &dlna::Renderer) -> String {
    format!("{:x}", Sha256::digest(renderer.control.as_bytes()))
}

fn error(code: StatusCode, message: &str) -> Response {
    (code, Json(serde_json::json!({"error":message}))).into_response()
}

async fn discover(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(_discovery) = cast.dlna_cast.discovering.try_lock() else {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "The server is already looking for speakers.",
        );
    };
    let devices = match tokio::task::spawn_blocking(dlna::discover).await {
        Ok(Ok(devices)) => devices,
        _ => {
            return error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Could not look for DLNA speakers.",
            );
        }
    };
    let listed: Vec<_> = devices.iter().map(|device| {
        serde_json::json!({"id":device_id(device),"name":device.name,"protocol":"dlna"})
    }).collect();
    let devices = devices
        .into_iter()
        .map(|device| (device_id(&device), device))
        .collect();
    *cast.dlna_cast.discovery.lock().unwrap() = Some(Discovery {
        completed: Instant::now(),
        devices,
    });
    Json(serde_json::json!({"devices":listed})).into_response()
}

async fn start(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let device = cast
        .dlna_cast
        .discovery
        .lock()
        .unwrap()
        .as_ref()
        .filter(|discovery| discovery.completed.elapsed() < Duration::from_secs(120))
        .and_then(|discovery| discovery.devices.get(&id))
        .cloned();
    let Some(renderer) = device else {
        return error(
            StatusCode::NOT_FOUND,
            "Find the DLNA speaker again before choosing it.",
        );
    };
    if !cast.station.lock().await.running {
        return error(
            StatusCode::CONFLICT,
            "Start a server playlist before casting.",
        );
    }
    let (Some(listener), Ok(device_ip)) = (
        *cast.listen_address.lock().unwrap(),
        renderer.host.parse::<IpAddr>(),
    ) else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            "The LAN connection is unavailable.",
        );
    };
    let address = match google_cast::lan_stream_address(listener, SocketAddr::new(device_ip, 1900))
    {
        Ok(address) => address,
        Err(message) => return error(StatusCode::CONFLICT, &message),
    };
    let token = amp_core::coordination::token();
    let url = format!("http://{address}/api/dlna/stream/{token}");
    let output = Arc::new(Output {
        renderer,
        token,
        stop: watch::channel(false).0,
        view: Mutex::new(View {
            state: "connecting",
            message: "Connecting to the DLNA speaker.".into(),
        }),
    });
    {
        let mut outputs = cast.dlna_cast.outputs.lock().unwrap();
        if outputs.get(&id).is_some_and(|current| {
            matches!(
                current.view.lock().unwrap().state,
                "connecting" | "playing" | "stopping"
            )
        }) {
            return error(
                StatusCode::CONFLICT,
                "This speaker already has a Cast connection.",
            );
        }
        outputs.retain(|_, previous| {
            matches!(
                previous.view.lock().unwrap().state,
                "connecting" | "playing" | "stopping"
            )
        });
        if outputs.len() >= 16 {
            return error(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many DLNA speakers are connected.",
            );
        }
        outputs.insert(id, output.clone());
    }
    cast.status_events.publish(status_events::Topic::Status);
    tokio::spawn(run_output(cast, output, url));
    (
        StatusCode::ACCEPTED,
        Json(serde_json::json!({"state":"connecting"})),
    )
        .into_response()
}

async fn stop(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> StatusCode {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED;
    }
    let output = cast.dlna_cast.outputs.lock().unwrap().get(&id).cloned();
    let Some(output) = output else {
        return StatusCode::NOT_FOUND;
    };
    output.stop.send_replace(true);
    StatusCode::NO_CONTENT
}

async fn run_output(cast: Arc<Cast>, output: Arc<Output>, url: String) {
    let mut cancellation = output.stop.subscribe();
    let mut events = cast.status_events.subscribe();
    let receiver = output.renderer.clone();
    let target = url.clone();
    let played = tokio::task::spawn_blocking(move || dlna::play(&receiver, &target)).await;
    if !matches!(played, Ok(Ok(()))) {
        output.stop.send_replace(true);
        output.update(&cast, "error", "The DLNA speaker could not start playback.");
        return;
    }
    let mut confirmations = tokio::time::interval(Duration::from_secs(2));
    let start = Instant::now();
    let mut last_confirmed = None::<Instant>;
    loop {
        if *cancellation.borrow() {
            break;
        }
        if !cast.station.lock().await.running {
            break;
        }
        tokio::select! {
            changed=cancellation.changed()=>{if changed.is_err(){break}},
            event=events.changed()=>{if event.is_err(){break}},
            _=confirmations.tick()=>{
                let receiver=output.renderer.clone();
                let target=url.clone();
                match tokio::task::spawn_blocking(move || dlna::transport_playing(&receiver, &target)).await {
                    Ok(Ok(true)) => {
                        last_confirmed = Some(Instant::now());
                        output.update(&cast, "playing", "Playing on this DLNA speaker.");
                    }
                    _ if last_confirmed.map_or_else(
                        || start.elapsed() < Duration::from_secs(10),
                        |last| last.elapsed() < Duration::from_secs(6),
                    ) => {}
                    _=>break,
                }
            }
        }
    }
    let cancelled = *cancellation.borrow();
    let stopped_by_request = cancelled || !cast.station.lock().await.running;
    output.stop.send_replace(true);
    output.update(&cast, "stopping", "Disconnecting the DLNA speaker.");
    let receiver = output.renderer.clone();
    let _ = tokio::task::spawn_blocking(move || {
        // A speaker switched away by its owner must keep its new source.
        if dlna::media_uri_matches(&receiver, &url) == Ok(true) {
            dlna::soap(&receiver, "Stop", "")?;
        }
        Ok::<_, String>(())
    })
    .await;
    if stopped_by_request {
        output.update(&cast, "stopped", "DLNA speaker disconnected.");
    } else {
        output.update(&cast, "error", "Lost the connection to this DLNA speaker.");
    }
}

async fn stream(State(cast): State<Arc<Cast>>, Path(token): Path<String>) -> Response {
    let output = cast.dlna_cast.streaming(&token);
    let Some(output) = output else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !cast.station.lock().await.running {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let mut rx = cast.audio.subscribe();
    let mut cancelled = output.stop.subscribe();
    let mut changes = cast.status_events.subscribe();
    let bytes = async_stream::stream! {
        loop {
            if *cancelled.borrow() { break; }
            tokio::select! {
                _=cancelled.changed()=>break,
                change=changes.changed()=>{if change.is_err() || !cast.station.lock().await.running {break}},
                data=rx.recv()=>match data {
                    Ok(packet)=>yield Ok::<Bytes,std::io::Error>(packet),
                    Err(broadcast::error::RecvError::Lagged(_))=>continue,
                    Err(broadcast::error::RecvError::Closed)=>break,
                }
            }
        }
    };
    (
        [
            ("content-type", "audio/mpeg"),
            ("cache-control", "no-store"),
        ],
        Body::from_stream(bytes),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str, token: &str) -> Arc<Output> {
        Arc::new(Output {
            renderer: dlna::Renderer {
                name: name.into(),
                control: "http://127.0.0.1/transport".into(),
                service: "urn:schemas-upnp-org:service:AVTransport:1".into(),
                host: "127.0.0.1".into(),
            },
            token: token.into(),
            stop: watch::channel(false).0,
            view: Mutex::new(View {
                state: "playing",
                message: "Playing".into(),
            }),
        })
    }

    #[tokio::test]
    async fn worker_checks_the_stream_and_disconnects_the_renderer() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = "http://127.0.0.1:56543/api/dlna/stream/fixture";
        let control = format!("http://{}/transport", listener.local_addr().unwrap());
        let requests = std::thread::spawn(move || {
            let mut actions = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                let mut stream = match listener.accept() {
                    Ok((socket, _)) => socket,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    Err(error) => panic!("DLNA fixture listener: {error}"),
                };
                // Windows can inherit nonblocking mode from the listener.
                // This fixture reads a complete request before it responds.
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut reader = BufReader::new(&mut stream);
                let mut action = String::new();
                let mut bytes = 0;
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    let Some((name, value)) = header.split_once(':') else {
                        if header.trim().is_empty() {
                            break;
                        }
                        continue;
                    };
                    if name.eq_ignore_ascii_case("content-length") {
                        bytes = value.trim().parse::<usize>().unwrap();
                    }
                    if name.eq_ignore_ascii_case("soapaction") {
                        action = value
                            .trim()
                            .trim_end_matches('"')
                            .rsplit('#')
                            .next()
                            .unwrap()
                            .into();
                    }
                }
                assert!(bytes < 65_536);
                let mut body = vec![0; bytes];
                reader.read_exact(&mut body).unwrap();
                if action == "SetAVTransportURI" {
                    assert!(String::from_utf8(body).unwrap().contains(url));
                }
                let payload = match action.as_str() {
                    "GetTransportInfo" => {
                        "<result><CurrentTransportState>PLAYING</CurrentTransportState></result>"
                            .into()
                    }
                    "GetMediaInfo" => format!("<result><CurrentURI>{url}</CurrentURI></result>"),
                    _ => String::from("<result/>"),
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK
Content-Length: {}
Connection: close

{payload}",
                    payload.len()
                )
                .unwrap();
                let terminal = action == "Stop";
                actions.push(action);
                if terminal {
                    return actions;
                }
            }
            panic!("Timed out waiting for the renderer stop");
        });
        let library = tempfile::tempdir().unwrap();
        let cast = Cast::new(
            library.path().into(),
            amp_core::scan(library.path()).unwrap(),
            None,
        );
        cast.station.lock().await.running = true;
        let mut output = fixture("Kitchen", "fixture");
        Arc::get_mut(&mut output).unwrap().renderer.control = control;
        output.update(&cast, "connecting", "Connecting");
        let worker = tokio::spawn(run_output(cast.clone(), output.clone(), url.into()));
        tokio::time::timeout(Duration::from_secs(5), async {
            while output.view.lock().unwrap().state != "playing" {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        output.stop.send_replace(true);
        tokio::time::timeout(Duration::from_secs(5), worker)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(output.view.lock().unwrap().state, "stopped");
        let actions = requests.join().unwrap();
        assert_eq!(&actions[..2], ["SetAVTransportURI", "Play"]);
        assert!(actions.iter().any(|action| action == "GetTransportInfo"));
        assert_eq!(actions.last().unwrap(), "Stop");
    }

    #[test]
    fn disconnecting_a_speaker_revokes_only_its_stream() {
        let service = Service::default();
        let kitchen = fixture("Kitchen", "kitchen-token");
        let den = fixture("Den", "den-token");
        service.outputs.lock().unwrap().extend([
            ("kitchen".into(), kitchen.clone()),
            ("den".into(), den.clone()),
        ]);
        assert!(service.streaming("unknown-token").is_none());
        assert!(Arc::ptr_eq(
            &service.streaming("kitchen-token").unwrap(),
            &kitchen
        ));
        kitchen.stop.send_replace(true);
        assert!(service.streaming("kitchen-token").is_none());
        assert!(Arc::ptr_eq(&service.streaming("den-token").unwrap(), &den));
    }
}
