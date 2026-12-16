//! Display-only casting ownership. Navigation never starts or redirects audio.
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
pub(super) struct Casting {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub owner_server_id: String,
    #[serde(default)]
    pub owner_station_id: String,
    #[serde(default)]
    pub host_label: String,
    #[serde(default)]
    pub source_label: String,
    #[serde(default)]
    pub control_target: String,
    #[serde(default)]
    pub outputs: Vec<Output>,
}
#[derive(Clone, Debug, Default, Deserialize)]
pub(super) struct Output {
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub receiver_name: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub confirmed_active: bool,
    #[serde(default)]
    pub controller_active: bool,
}
impl Casting {
    pub fn bound_to(&self, server: &str, station: &str) -> bool {
        self.version == 1
            && !server.is_empty()
            && !station.is_empty()
            && self.owner_server_id == server
            && self.owner_station_id == station
    }
    pub fn control_url(&self, address: &str, server: &str, station: &str) -> Option<String> {
        if !self.bound_to(server, station)
            || address
                .chars()
                .any(|c| c.is_whitespace() || "/\\@?#".contains(c))
        {
            return None;
        }
        let (host, port) = address.rsplit_once(':')?;
        if host.is_empty() || port.parse::<u16>().ok()? == 0 {
            return None;
        }
        let target = match self.control_target.as_str() {
            "player" => "player",
            "station" => "cast",
            _ => return None,
        };
        if target == "player" {
            Some(format!("http://{address}/?control=source#player"))
        } else {
            Some(format!("http://{address}/#{target}"))
        }
    }
}
impl Output {
    pub fn label(&self) -> Option<&'static str> {
        match self.protocol.as_str() {
            "google_cast" => Some("Google"),
            "dlna" => Some("DLNA"),
            _ => None,
        }
    }
    pub fn active(&self) -> bool {
        self.label().is_some()
            && !self.receiver_name.trim().is_empty()
            && self.confirmed_active
            && self.controller_active
            && self.state == "playing"
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn route() -> Casting {
        serde_json::from_str(r#"{"version":1,"owner_server_id":"s","owner_station_id":"t","host_label":"Office","source_label":"R&B","control_target":"station","outputs":[{"protocol":"google_cast","receiver_name":"Bigo","state":"playing","controller_active":true,"confirmed_active":true}]}"#).unwrap()
    }
    #[test]
    fn source_controls_are_bound_to_identity_and_trusted_authority() {
        let mut value = route();
        assert_eq!(
            value.control_url("officecomp:8787", "s", "t").as_deref(),
            Some("http://officecomp:8787/#cast")
        );
        assert!(value.control_url("officecomp:8787", "other", "t").is_none());
        for authority in [
            "evil/a:8787",
            "user@office:8787",
            "office:8787?next=evil",
            "office:0",
            "office:abc",
        ] {
            assert!(value.control_url(authority, "s", "t").is_none());
        }
        value.control_target = "https://untrusted.invalid".into();
        assert!(value.control_url("officecomp:8787", "s", "t").is_none());
        value.control_target = "player".into();
        assert_eq!(
            value.control_url("officecomp:8787", "s", "t").as_deref(),
            Some("http://officecomp:8787/?control=source#player")
        );
    }
    #[test]
    fn paused_stale_failed_and_unknown_protocols_cannot_show_active_badges() {
        let mut value = route().outputs.remove(0);
        assert!(value.active());
        for state in ["paused", "connecting", "unconfirmed", "error", "buffering"] {
            value.state = state.into();
            assert!(!value.active());
        }
        value.state = "playing".into();
        value.confirmed_active = false;
        assert!(!value.active());
        value.confirmed_active = true;
        value.controller_active = false;
        assert!(!value.active());
        value.controller_active = true;
        value.protocol = "unknown".into();
        assert!(!value.active());
        value.protocol = "dlna".into();
        assert!(value.active());
    }
}

use super::{Client, Dashboard, Status, failure};
use eframe::egui;
#[cfg(test)]
use std::sync::mpsc;
use std::time::Duration;

pub(super) struct RouteProbe {
    pub(super) address: String,
    pub(super) server_id: String,
    pub(super) station_id: String,
    pub(super) casting: Option<Casting>,
    pub(super) running: bool,
}
pub(super) struct RouteWatch {
    latest: std::sync::Arc<crate::cast_events::Latest<RouteProbe>>,
    _subscription: crate::cast_events::Subscription,
}
fn route_key(server: &amp_core::discovery::Found) -> String {
    format!(
        "{}|{}|{}",
        server.info.server_id, server.info.station_id, server.address
    )
}
impl Dashboard {
    /// Drain local observations and maintain one push subscription per visible saved station.
    pub(super) fn poll_station_routes(&mut self) {
        let servers: Vec<_> = self.servers.iter().take(16).cloned().collect();
        self.route_watches
            .retain(|key, _| servers.iter().any(|server| route_key(server) == *key));
        self.station_routes.retain(|route| {
            servers.iter().any(|server| {
                server.address == route.address
                    && server.info.server_id == route.server_id
                    && server.info.station_id == route.station_id
            })
        });
        for server in servers {
            let watch = self
                .route_watches
                .entry(route_key(&server))
                .or_insert_with(|| {
                    let latest = std::sync::Arc::new(crate::cast_events::Latest::default());
                    let pending = latest.clone();
                    let repaint = self.repaint.clone();
                    let subscription = crate::cast_events::Subscription::start(
                        format!("http://{}", server.address),
                        server.info.server_id.clone(),
                        server.info.station_id.clone(),
                        move |result| {
                            let base = format!("http://{}", server.address);
                            match &result {
                                Ok((status, _)) => {
                                    let _ = crate::saved_servers::observed(&base, status);
                                }
                                Err(_) => {
                                    let _ = crate::saved_servers::disconnected(
                                        &base,
                                        &server.info.server_id,
                                    );
                                }
                            }
                            let status = result.ok().and_then(|(value, _)| {
                                serde_json::from_value::<Status>(value).ok()
                            });
                            let (casting, running) = status.map_or((None, false), |status| {
                                let casting = status.casting.filter(|value| {
                                    value.bound_to(&status.server_id, &status.station_id)
                                });
                                (casting, status.running)
                            });
                            pending.publish(RouteProbe {
                                address: server.address.clone(),
                                server_id: server.info.server_id.clone(),
                                station_id: server.info.station_id.clone(),
                                casting,
                                running,
                            });
                            if let Some(context) = repaint.lock().unwrap().as_ref() {
                                context.request_repaint();
                            }
                        },
                    );
                    RouteWatch {
                        latest,
                        _subscription: subscription,
                    }
                });
            if let Some(route) = watch.latest.take() {
                self.station_routes
                    .retain(|old| old.server_id != route.server_id);
                self.station_routes.push(route);
            }
        }
    }
}

/// Paint the activity marker so platform font coverage cannot hide it.
pub(super) fn active_protocol(ui: &mut egui::Ui, protocol: &str) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(8.0, ui.text_style_height(&egui::TextStyle::Body)),
        egui::Sense::hover(),
    );
    ui.painter()
        .circle_filled(rect.center(), 3.0, egui::Color32::LIGHT_GREEN);
    ui.colored_label(egui::Color32::LIGHT_GREEN, protocol);
}

pub(super) fn render_cast_route(
    ui: &mut egui::Ui,
    casting: &Casting,
    server: &str,
    station: &str,
    running: bool,
    address: &str,
    fresh: bool,
) {
    if !casting.bound_to(server, station) || casting.outputs.is_empty() {
        return;
    }
    for output in &casting.outputs {
        let Some(protocol) = output.label() else {
            continue;
        };
        ui.horizontal_wrapped(|ui| {
            if fresh && running && output.active() {
                active_protocol(ui, protocol);
            } else {
                ui.weak(format!(
                    "{protocol} · {}",
                    if fresh {
                        output.state.as_str()
                    } else {
                        "Status unavailable"
                    }
                ));
            }
            ui.label(format!(
                "{} to {}",
                casting.host_label, output.receiver_name
            ));
            if fresh
                && let Some(url) = casting.control_url(address, server, station)
                && ui.button("Control source").clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        });
    }
    ui.weak(format!("Playing from {}", casting.source_label));
}

pub(super) struct ReceiverReport {
    address: String,
    server_id: String,
    station_id: String,
    sender_id: String,
    receiver_name: String,
    playing: bool,
    generation: u64,
}
impl Client {
    pub(super) fn report_receiver(&self, report: &ReceiverReport) -> Result<(), String> {
        if self.base != format!("http://{}", report.address) {
            return Ok(());
        }
        let identity = self
            .identity
            .lock()
            .map_err(|_| "Station identity lock failed")?
            .clone();
        if identity.as_ref() != Some(&(report.server_id.clone(), report.station_id.clone())) {
            return Ok(());
        }
        if !self.report_identity_matches(report) {
            return Ok(());
        }
        self.agent.post(format!("{}/api/casting/receiver-state",self.base))
            .header("x-amp-password", &self.password)
            .header("x-amp-server", &report.server_id)
            .header("x-amp-station", &report.station_id)
            .send_json(serde_json::json!({"protocol":"dlna","sender_id":report.sender_id,
                "receiver_name":report.receiver_name,"state":if report.playing {"playing"} else {"unconfirmed"},
                "confirmed_active":report.playing,"generation":report.generation}))
            .map_err(failure)?;
        Ok(())
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct SourceContext {
    address: String,
    password: String,
    server_id: String,
    station_id: String,
}
pub(super) fn remember_source(
    contexts: &mut Vec<SourceContext>,
    address: &str,
    password: &str,
    status: &Status,
) {
    if !status
        .casting
        .as_ref()
        .is_some_and(|casting| casting.bound_to(&status.server_id, &status.station_id))
    {
        return;
    }
    contexts.retain(|old| old.address != address);
    if contexts.len() == 16 {
        contexts.remove(0);
    }
    contexts.push(SourceContext {
        address: address.into(),
        password: password.into(),
        server_id: status.server_id.clone(),
        station_id: status.station_id.clone(),
    });
}
pub(super) struct ReceiverPublisher {
    observer: crate::dlna::RouteObserver,
    context: SourceContext,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl Drop for ReceiverPublisher {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
impl ReceiverPublisher {
    fn matches(&self, observer: &crate::dlna::RouteObserver, context: &SourceContext) -> bool {
        self.observer.same_route(observer) && self.context == *context
    }
    fn start(
        observer: crate::dlna::RouteObserver,
        context: SourceContext,
        sender_id: String,
    ) -> Self {
        static NEXT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let generation = NEXT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let sender_id = format!("{sender_id}-{generation}");
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let result = Self {
            observer: observer.clone(),
            context: context.clone(),
            cancel: cancel.clone(),
        };
        std::thread::spawn(move || {
            let Ok(client) = Client::new(&context.address, context.password.clone()) else {
                return;
            };
            *client.identity.lock().unwrap() =
                Some((context.server_id.clone(), context.station_id.clone()));
            loop {
                let ending = cancel.load(std::sync::atomic::Ordering::Relaxed);
                let report = ReceiverReport {
                    address: context.address.clone(),
                    server_id: context.server_id.clone(),
                    station_id: context.station_id.clone(),
                    sender_id: sender_id.clone(),
                    receiver_name: observer.receiver().into(),
                    playing: !ending && observer.confirmed(),
                    generation,
                };
                let _ = client.report_receiver(&report);
                if ending {
                    break;
                }
                for _ in 0..30 {
                    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
        result
    }
}
impl Client {
    fn report_identity_matches(&self, report: &ReceiverReport) -> bool {
        use std::io::Read;
        let Ok(mut response) = self.agent.get(format!("{}/api/status", self.base)).call() else {
            return false;
        };
        let mut bytes = Vec::new();
        if response
            .body_mut()
            .as_reader()
            .take(65537)
            .read_to_end(&mut bytes)
            .is_err()
            || bytes.len() > 65536
        {
            return false;
        }
        serde_json::from_slice::<Status>(&bytes).is_ok_and(|status| {
            status.server_id == report.server_id
                && status.station_id == report.station_id
                && status
                    .casting
                    .as_ref()
                    .is_some_and(|c| c.bound_to(&report.server_id, &report.station_id))
        })
    }
}
impl Dashboard {
    pub(super) fn report_verified_receiver(&mut self) {
        self.dlna.poll();
        let bindings: Vec<_> = self
            .dlna
            .observers()
            .filter_map(|observer| {
                let context = self
                    .source_contexts
                    .iter()
                    .find(|context| context.address == observer.authority())?
                    .clone();
                Some((observer, context))
            })
            .collect();
        self.receiver_publishers.retain(|current| {
            bindings
                .iter()
                .any(|(observer, context)| current.matches(observer, context))
        });
        for (observer, context) in bindings {
            if !self
                .receiver_publishers
                .iter()
                .any(|current| current.matches(&observer, &context))
            {
                self.receiver_publishers.push(ReceiverPublisher::start(
                    observer,
                    context,
                    self.receiver_sender_id.clone(),
                ));
            }
        }
    }
}

#[cfg(test)]
mod publication_tests {
    use super::*;
    use std::io::{BufRead, Read, Write};

    fn configure_fixture_stream(stream: &std::net::TcpStream) {
        // Windows can inherit the nonblocking listener mode. HTTP parsing below uses
        // blocking reads, so reset the accepted socket before applying its deadline.
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
    }

    #[test]
    fn fixture_reads_delayed_fragmented_request_from_nonblocking_accepted_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let client = std::thread::spawn(move || {
            let mut stream = std::net::TcpStream::connect(address).unwrap();
            ready_rx.recv_timeout(Duration::from_secs(3)).unwrap();
            std::thread::sleep(Duration::from_millis(30));
            stream.write_all(b"GET /api/").unwrap();
            std::thread::sleep(Duration::from_millis(30));
            stream.write_all(b"status HTTP/1.1\r\n").unwrap();
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("fixture client did not connect: {error}"),
            }
        };
        // Exercise Windows-style inherited mode on every test platform.
        stream.set_nonblocking(true).unwrap();
        configure_fixture_stream(&stream);
        let mut reader = std::io::BufReader::new(stream);
        ready_tx.send(()).unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "GET /api/status HTTP/1.1\r\n");
        client.join().unwrap();
    }

    fn api_fixture(
        server: &'static str,
        requests: usize,
    ) -> (
        String,
        mpsc::Receiver<serde_json::Value>,
        std::thread::JoinHandle<usize>,
    ) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        listener.set_nonblocking(true).unwrap();
        let (tx, rx) = mpsc::channel();
        let task = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(16);
            let mut posts = 0;
            for _ in 0..requests {
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(value) => break value,
                        Err(error)
                            if error.kind() == std::io::ErrorKind::WouldBlock
                                && std::time::Instant::now() < deadline =>
                        {
                            std::thread::sleep(Duration::from_millis(5))
                        }
                        Err(error) => panic!("status publication request did not arrive: {error}"),
                    }
                };
                configure_fixture_stream(&stream);
                let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut headers = String::new();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    assert!(!line.is_empty() && headers.len() < 8192);
                    if let Some((key, value)) = line.split_once(':')
                        && key.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse::<usize>().unwrap();
                    }
                    headers.push_str(&line.to_ascii_lowercase());
                }
                if first.starts_with("GET /api/status ") {
                    assert!(
                        !headers.contains("x-amp-password"),
                        "identity probe must not transmit the saved access code"
                    );
                    let body=serde_json::json!({"server_id":server,"station_id":"t","library_id":null,"running":true,"now_playing":null,"error":null,"tracks":1,"listeners":0,"password_required":true,"capabilities":{},"casting":{"version":1,"owner_server_id":server,"owner_station_id":"t","host_label":"Office","source_label":"R&B","control_target":"station","outputs":[]}}).to_string();
                    write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
                    if server != "s" {
                        let _ = tx.send(serde_json::json!({"probe":true}));
                    }
                } else {
                    assert!(
                        first.starts_with("POST /api/casting/receiver-state "),
                        "publisher must not call any audio action: {first}"
                    );
                    assert!(headers.contains("x-amp-password: fixture-code"));
                    assert!(
                        headers.contains("x-amp-server: s") && headers.contains("x-amp-station: t")
                    );
                    assert!(length <= 4096);
                    let mut bytes = vec![0; length];
                    reader.read_exact(&mut bytes).unwrap();
                    let body = serde_json::from_slice(&bytes).unwrap();
                    write!(
                        stream,
                        "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap();
                    tx.send(body).unwrap();
                    posts += 1;
                }
            }
            posts
        });
        (address, rx, task)
    }
    #[test]
    fn publication_continues_without_window_frames_or_current_browsing_source() {
        let (address, events, server) = api_fixture("s", 4);
        let (owner, _) = crate::dlna::observed_test_route(&address, "Living room");
        let context = SourceContext {
            address: address.clone(),
            password: "fixture-code".into(),
            server_id: "s".into(),
            station_id: "t".into(),
        };
        let mut dashboard = Dashboard {
            dlna: owner,
            connected_address: address.clone(),
            ..Default::default()
        };
        dashboard.source_contexts.push(context);
        dashboard.report_verified_receiver();
        let first = events.recv_timeout(Duration::from_secs(8)).unwrap();
        assert_eq!(first["receiver_name"], "Living room");
        assert_eq!(first["protocol"], "dlna");
        // Switching the browsing host must not redirect the existing source's reports.
        let other = SourceContext {
            address: "another-host:8787".into(),
            password: "different-code".into(),
            server_id: "other".into(),
            station_id: "other-station".into(),
        };
        dashboard.connected_address = other.address.clone();
        dashboard.connected_password = other.password.clone();
        dashboard.source_contexts.push(other);
        dashboard.report_verified_receiver();
        // No further UI frames or poll calls are made while the second report arrives.
        let second = events.recv_timeout(Duration::from_secs(8)).unwrap();
        assert_eq!(second["receiver_name"], "Living room");
        assert_eq!(second["sender_id"], first["sender_id"]);
        assert_eq!(second["generation"], first["generation"]);
        drop(dashboard);
        assert_eq!(server.join().unwrap(), 2);
    }
    #[test]
    fn changed_host_identity_receives_no_saved_password_or_status_mutation() {
        let (address, events, server) = api_fixture("replacement-server", 2);
        let (_owner, observer) = crate::dlna::observed_test_route(&address, "Living room");
        let context = SourceContext {
            address,
            password: "fixture-code".into(),
            server_id: "s".into(),
            station_id: "t".into(),
        };
        let publisher = ReceiverPublisher::start(observer, context, "fixture-sender".into());
        assert_eq!(
            events.recv_timeout(Duration::from_secs(8)).unwrap()["probe"],
            true
        );
        drop(publisher);
        assert_eq!(
            events.recv_timeout(Duration::from_secs(8)).unwrap()["probe"],
            true
        );
        assert_eq!(server.join().unwrap(), 0);
    }
}
