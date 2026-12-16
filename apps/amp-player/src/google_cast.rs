//! Native Cast V2 output; no analysis engine or Python is required.
use eframe::egui;
use std::{
    net::{IpAddr, SocketAddr, ToSocketAddrs, UdpSocket},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, Instant},
};
#[derive(Clone, Debug, serde::Serialize)]
struct Device {
    id: String,
    name: String,
    host: String,
    port: u16,
}
fn discover() -> Result<Vec<Device>, String> {
    let daemon = mdns_sd::ServiceDaemon::new().map_err(|e| e.to_string())?;
    let events = daemon
        .browse("_googlecast._tcp.local.")
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    let mut devices = Vec::new();
    while started.elapsed() < Duration::from_secs(5) {
        if let Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) =
            events.recv_timeout(Duration::from_millis(200))
            && let Some(host) = info
                .get_addresses_v4()
                .into_iter()
                .find(|ip| !ip.is_loopback() && !ip.is_unspecified())
        {
            let name = info
                .get_property_val_str("fn")
                .unwrap_or(info.get_fullname())
                .to_string();
            if !devices
                .iter()
                .any(|d: &Device| d.host == host.to_string() && d.port == info.get_port())
            {
                devices.push(Device {
                    id: info
                        .get_property_val_str("id")
                        .unwrap_or(info.get_fullname())
                        .to_owned(),
                    name,
                    host: host.to_string(),
                    port: info.get_port(),
                });
            }
        }
    }
    let _ = daemon.shutdown();
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(devices)
}
pub(super) fn stream_url(address: &str, device: &str) -> Result<String, String> {
    let (host, port) = address
        .rsplit_once(':')
        .ok_or("Connect to an AMP Cast server first")?;
    let host = if host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
        let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
        socket.connect((device, 8009)).map_err(|e| e.to_string())?;
        socket
            .local_addr()
            .map_err(|e| e.to_string())?
            .ip()
            .to_string()
    } else {
        host.to_string()
    };
    Ok(format!("http://{host}:{port}/listen.mp3"))
}
// A Windows-friendly short hostname may resolve on this PC but not on a
// Google speaker. Resolve on the background Cast worker and advertise the actual
// source address, never the receiver address or a hostname the receiver must guess.
fn resolved_media_url(url: &str) -> Result<String, String> {
    let uri: ureq::http::Uri = url.parse().map_err(|_| "Invalid station stream address")?;
    if uri.scheme_str() != Some("http") || uri.path() != "/listen.mp3" || uri.query().is_some() {
        return Err("Invalid station stream address".into());
    }
    let host = uri.host().ok_or("Missing station host")?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port = uri.port_u16().ok_or("Missing station port")?;
    if let Ok(ip) = host.parse::<IpAddr>() {
        if ip.is_loopback() || ip.is_unspecified() {
            return Err("The station has no address reachable by this Google speaker.".into());
        }
        return Ok(url.into());
    }
    let addresses: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(
            |_| "Cannot find this AMP station on the network. Reconnect to the station and retry.",
        )?
        .collect();
    media_url_from_addresses(&addresses)
}
fn media_url_from_addresses(addresses: &[SocketAddr]) -> Result<String, String> {
    let usable =
        |address: &&SocketAddr| !address.ip().is_loopback() && !address.ip().is_unspecified();
    let address = addresses
        .iter()
        .filter(usable)
        .find(|a| a.is_ipv4())
        .or_else(|| addresses.iter().find(usable))
        .ok_or("The station has no address reachable by this Google speaker.")?;
    Ok(format!("http://{address}/listen.mp3"))
}
type ReceiverVolume = Arc<Mutex<Option<(Option<f32>, Option<bool>)>>>;
struct Session {
    device: Device,
    playback: Arc<Mutex<Option<String>>>,
    volume: ReceiverVolume,
    commands: mpsc::Sender<(f32, bool)>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<String>>,
    done: Arc<AtomicBool>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}
fn cast(device: Device, url: String) -> Session {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let stop = Arc::new(AtomicBool::new(false));
    let cancel = stop.clone();
    let status = Arc::new(Mutex::new("Connecting to Google Cast…".into()));
    let message = status.clone();
    let done = Arc::new(AtomicBool::new(false));
    let ended = done.clone();
    let receiver_device = device.clone();
    let playback = Arc::new(Mutex::new(None));
    let actual = playback.clone();
    let volume = Arc::new(Mutex::new(None));
    let actual_volume = volume.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| -> Result<(), String> {
            let url = resolved_media_url(&url)?;
            let ip = device
                .host
                .parse::<std::net::IpAddr>()
                .map_err(|_| "Invalid speaker address")?;
            std::net::TcpStream::connect_timeout(&std::net::SocketAddr::new(ip,device.port),Duration::from_secs(5))
                .map_err(|_|format!("{} is visible but unreachable. Check that the speaker and computer can reach each other on the LAN.",device.name))?;
            let cast =
                rust_cast::CastDevice::connect_without_host_verification(device.host, device.port)
                    .map_err(|e| e.to_string())?;
            *message.lock().unwrap() = "Opening Google Cast receiver connection…".into();
            cast.connection
                .connect("receiver-0")
                .map_err(|e| e.to_string())?;
            cast.heartbeat.ping().map_err(|e| e.to_string())?;
            if let Ok(status) = cast.receiver.get_status() {
                *actual_volume.lock().unwrap() = Some((status.volume.level, status.volume.muted));
            }
            *message.lock().unwrap() = "Launching Google Cast audio receiver…".into();
            let app = cast
                .receiver
                .launch_app(&rust_cast::channels::receiver::CastDeviceApp::DefaultMediaReceiver)
                .map_err(|e| e.to_string())?;
            cast.connection
                .connect(&app.transport_id)
                .map_err(|e| e.to_string())?;
            cast.media
                .load(
                    &app.transport_id,
                    &app.session_id,
                    &rust_cast::channels::media::Media {
                        content_id: url,
                        content_type: "audio/mpeg".into(),
                        stream_type: rust_cast::channels::media::StreamType::Live,
                        duration: None,
                        metadata: None,
                    },
                )
                .map_err(|e| e.to_string())?;
            *message.lock().unwrap() =
                format!("{} accepted the stream; waiting for playback", device.name);
            while !cancel.load(Relaxed) {
                while let Ok((level, muted)) = rx.try_recv() {
                    let confirmed = cast
                        .receiver
                        .set_volume(rust_cast::channels::receiver::Volume {
                            level: Some(level),
                            muted: Some(muted),
                        })
                        .map_err(|e| e.to_string())?;
                    *actual_volume.lock().unwrap() = Some((confirmed.level, confirmed.muted));
                }
                match cast.receive().map_err(|e| e.to_string())? {
                    rust_cast::ChannelMessage::Receiver(
                        rust_cast::channels::receiver::ReceiverResponse::Status(status),
                    ) => {
                        *actual_volume.lock().unwrap() =
                            Some((status.volume.level, status.volume.muted));
                    }
                    rust_cast::ChannelMessage::Connection(
                        rust_cast::channels::connection::ConnectionResponse::Close,
                    ) => return Err("Speaker closed the Cast session".into()),
                    rust_cast::ChannelMessage::Heartbeat(
                        rust_cast::channels::heartbeat::HeartbeatResponse::Ping,
                    ) => cast.heartbeat.pong().map_err(|e| e.to_string())?,
                    rust_cast::ChannelMessage::Media(
                        rust_cast::channels::media::MediaResponse::Status(status),
                    ) => {
                        if let Some(entry) = status.entries.first() {
                            *actual.lock().unwrap() = Some(entry.player_state.to_string());
                            *message.lock().unwrap() =
                                format!("{} · {}", device.name, entry.player_state);
                            if entry.idle_reason.is_some() {
                                return Err(format!(
                                    "Speaker stopped playback: {:?}",
                                    entry.idle_reason
                                ));
                            }
                        }
                    }
                    rust_cast::ChannelMessage::Media(
                        rust_cast::channels::media::MediaResponse::LoadFailed(_)
                        | rust_cast::channels::media::MediaResponse::Error(_),
                    ) => return Err(
                        "Speaker could not play this stream. Check LAN access to the Cast server."
                            .into(),
                    ),
                    _ => {}
                }
            }
            cast.receiver
                .stop_app(&app.session_id)
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        *message.lock().unwrap() = result.map_or_else(
            |e| format!("Google Cast: {e}"),
            |()| "Google Cast stopped".into(),
        );
        *actual.lock().unwrap() = None;
        ended.store(true, Relaxed);
    });
    Session {
        device: receiver_device,
        playback,
        volume,
        commands: tx,
        stop,
        status,
        done,
    }
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Operation {
    Discover,
    Start {
        receiver: String,
        address: String,
    },
    Stop,
    Volume {
        level: f32,
        #[serde(default)]
        muted: bool,
    },
}
#[derive(Default)]
pub struct Output {
    devices: Vec<Device>,
    scan: Option<mpsc::Receiver<Result<Vec<Device>, String>>>,
    sessions: Vec<Session>,
    manual: String,
    message: String,
}
impl Output {
    pub fn poll(&mut self) {
        if let Some(rx) = &self.scan
            && let Ok(result) = rx.try_recv()
        {
            match result {
                Ok(devices) => {
                    self.message = format!("{} Google Cast devices found", devices.len());
                    self.devices = devices;
                }
                Err(e) => self.message = e,
            }
            self.scan = None;
        }
    }
    pub fn snapshot(&self) -> serde_json::Value {
        use serde_json::json;
        let session = self
            .sessions
            .iter()
            .rfind(|s| !s.done.load(Relaxed))
            .or_else(|| self.sessions.last());
        json!({"receivers":self.devices,"discovering":self.scan.is_some(),"active_receivers":self.sessions.iter().filter(|s| !s.done.load(Relaxed)).map(|s| &s.device).collect::<Vec<_>>(),"receiver":session.map(|s|&s.device),"playback_state":session.and_then(|s|s.playback.lock().ok()?.clone()),"volume":session.and_then(|s|*s.volume.lock().ok()?),"status":session.and_then(|s|s.status.lock().ok().map(|s|s.clone())).unwrap_or_else(||self.message.clone()),"stopping":session.is_some_and(|s|s.stop.load(Relaxed)&&!s.done.load(Relaxed))})
    }
    pub fn remote(&mut self, operation: Operation) -> Result<(), String> {
        match operation {
            Operation::Discover => {
                if self.scan.is_none() {
                    let (tx, rx) = mpsc::channel();
                    self.scan = Some(rx);
                    std::thread::spawn(move || {
                        let _ = tx.send(discover());
                    });
                }
            }
            Operation::Start { receiver, address } => {
                let device = self
                    .devices
                    .iter()
                    .find(|d| d.id == receiver)
                    .cloned()
                    .ok_or("Receiver unavailable; discover receivers again")?;
                self.start(device, &address)?;
            }
            Operation::Stop => {
                for s in &self.sessions {
                    s.stop.store(true, Relaxed);
                }
            }
            Operation::Volume { level, muted } => {
                if !level.is_finite() || !(0. ..=1.).contains(&level) {
                    return Err("Receiver level must be 0–1".into());
                }
                self.sessions
                    .iter()
                    .rfind(|s| !s.done.load(Relaxed))
                    .ok_or("No active Google Cast receiver")?
                    .commands
                    .send((level, muted))
                    .map_err(|_| "Receiver session ended")?;
            }
        }
        Ok(())
    }
    fn active(&self, device: &Device) -> bool {
        self.sessions.iter().any(|session| {
            session.device.host == device.host
                && session.device.port == device.port
                && !session.done.load(Relaxed)
        })
    }

    fn start(&mut self, device: Device, address: &str) -> Result<(), String> {
        if self.active(&device) {
            return Err("This speaker already has a Cast connection.".into());
        }
        let url = stream_url(address, &device.host)?;
        self.install(cast(device, url));
        Ok(())
    }

    fn install(&mut self, next: Session) {
        self.sessions.retain(|session| {
            session.device.host != next.device.host || session.device.port != next.device.port
        });
        self.sessions.push(next);
    }

    pub fn show(&mut self, ui: &mut egui::Ui, address: &str, running: bool) {
        self.poll();
        ui.heading("Google Home / Chromecast");
        ui.weak("Choose one or more Google speakers for the same stream.");
        if ui
            .add_enabled(
                self.scan.is_none(),
                egui::Button::new("Find Google speakers"),
            )
            .clicked()
        {
            let (tx, rx) = mpsc::channel();
            self.scan = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(discover());
            });
        }
        let mut selected = None;
        for device in &self.devices {
            ui.horizontal(|ui| {
                ui.label(&device.name);
                if ui
                    .add_enabled(
                        running && !self.active(device),
                        egui::Button::new("Cast here"),
                    )
                    .clicked()
                {
                    selected = Some(device.clone());
                }
            });
        }
        ui.collapsing("Speaker IP address", |ui| {
            ui.text_edit_singleline(&mut self.manual);
            if ui
                .add_enabled(running, egui::Button::new("Cast to this speaker"))
                .clicked()
            {
                if self.manual.parse::<std::net::Ipv4Addr>().is_ok() {
                    selected = Some(Device {
                        id: format!("manual:{}", self.manual),
                        name: self.manual.clone(),
                        host: self.manual.clone(),
                        port: 8009,
                    });
                } else {
                    self.message = "Enter the Google speaker's IP address".into();
                }
            }
        });
        if let Some(device) = selected
            && let Err(error) = self.start(device, address)
        {
            self.message = error;
        }
        for session in &self.sessions {
            ui.push_id(&session.device.id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(&session.device.name);
                    ui.label(session.status.lock().unwrap().as_str());
                    let active = !session.done.load(Relaxed);
                    if ui.add_enabled(active, egui::Button::new("Stop")).clicked() {
                        session.stop.store(true, Relaxed);
                    }
                    if active {
                        ui.ctx().request_repaint_after(Duration::from_millis(200));
                    }
                });
            });
        }
        if self.scan.is_some() {
            ui.spinner();
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        ui.label(&self.message);
        if !running {
            ui.weak("Play a playlist or start your DJ mix first.");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn updating_one_google_speaker_keeps_other_speakers_connected() {
        fn session(host: &str) -> Session {
            Session {
                device: Device {
                    id: host.into(),
                    host: host.into(),
                    port: 8009,
                    name: host.into(),
                },
                playback: Arc::default(),
                volume: Arc::default(),
                commands: mpsc::channel().0,
                stop: Arc::new(AtomicBool::new(false)),
                status: Arc::default(),
                done: Arc::new(AtomicBool::new(false)),
            }
        }

        let mut output = Output::default();
        let kitchen = session("192.0.2.15");
        let office = session("192.0.2.16");
        let kitchen_stop = kitchen.stop.clone();
        let office_stop = office.stop.clone();
        output.install(kitchen);
        output.install(office);
        assert_eq!(
            output.snapshot()["active_receivers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        output.install(session("192.0.2.15"));
        assert_eq!(output.sessions.len(), 2);
        assert!(kitchen_stop.load(Relaxed));
        assert!(!office_stop.load(Relaxed));
    }

    #[test]
    fn remote_station_url_is_preserved() {
        assert_eq!(
            stream_url("192.168.1.20:8787", "192.168.1.30").unwrap(),
            "http://192.168.1.20:8787/listen.mp3"
        );
    }
    #[test]
    fn station_hostname_is_resolved_to_source_ipv4_for_speaker_playback() {
        let addresses = [
            "[fd00::20]:8787".parse().unwrap(),
            "127.0.0.1:8787".parse().unwrap(),
            "192.168.1.178:8787".parse().unwrap(),
        ];
        assert_eq!(
            media_url_from_addresses(&addresses).unwrap(),
            "http://192.168.1.178:8787/listen.mp3"
        );
        assert_eq!(
            media_url_from_addresses(&addresses[..1]).unwrap(),
            "http://[fd00::20]:8787/listen.mp3"
        );
        assert!(media_url_from_addresses(&["127.0.0.1:8787".parse().unwrap()]).is_err());
        assert!(media_url_from_addresses(&["0.0.0.0:8787".parse().unwrap()]).is_err());
    }
    #[test]
    fn numeric_source_is_preserved_and_arbitrary_stream_urls_are_not_advertised() {
        assert!(resolved_media_url("http://127.0.0.1:8787/listen.mp3").is_err());
        assert!(resolved_media_url("http://0.0.0.0:8787/listen.mp3").is_err());
        assert_eq!(
            resolved_media_url("http://192.168.1.178:8787/listen.mp3").unwrap(),
            "http://192.168.1.178:8787/listen.mp3"
        );
        assert!(
            resolved_media_url("http://192.168.1.178:8787/listen.mp3?password=private").is_err()
        );
        assert!(resolved_media_url("https://example.invalid/private").is_err());
    }
    #[test]
    #[ignore = "LAN discovery"]
    fn discover_local_speakers() {
        eprintln!("{:?}", discover().unwrap());
    }
    #[test]
    #[ignore = "audible hardware test; requires explicitly selected AMP_GOOGLE_TEST_HOST and running station"]
    fn selected_speaker_plays_station_and_stops() {
        let host = std::env::var("AMP_GOOGLE_TEST_HOST").expect("Select a test speaker explicitly");
        let url = stream_url("127.0.0.1:8787", &host).unwrap();
        let session = cast(
            Device {
                id: "test-speaker".into(),
                name: "Selected test speaker".into(),
                host,
                port: 8009,
            },
            url,
        );
        let start = Instant::now();
        let mut playing = false;
        while start.elapsed() < Duration::from_secs(30) {
            let status = session.status.lock().unwrap().clone();
            if status.contains("PLAYING") {
                playing = true;
                break;
            }
            if session.done.load(Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        eprintln!("{}", session.status.lock().unwrap());
        session.stop.store(true, Relaxed);
        let stop = Instant::now();
        while !session.done.load(Relaxed) && stop.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(playing, "{}", session.status.lock().unwrap());
        assert!(session.done.load(Relaxed), "Speaker did not confirm stop");
    }
}
