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
        Some(format!("http://{address}/#{target}"))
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
            Some("http://officecomp:8787/#player")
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
use std::{sync::mpsc, time::Duration};

pub(super) struct RouteProbe {
    pub(super) address: String,
    pub(super) server_id: String,
    pub(super) station_id: String,
    pub(super) casting: Option<Casting>,
    pub(super) running: bool,
    pub(super) checked_at: std::time::Instant,
}

fn station_route(server: &amp_core::discovery::Found) -> RouteProbe {
    use std::io::Read;
    let casting = (|| {
        let client = Client::new(&server.address, String::new()).ok()?;
        let mut response = client
            .agent
            .get(format!("{}/api/status", client.base))
            .call()
            .ok()?;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(65537)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > 65536 {
            return None;
        }
        let status: Status = serde_json::from_slice(&bytes).ok()?;
        if status.server_id != server.info.server_id || status.station_id != server.info.station_id
        {
            return None;
        }
        let casting = status.casting?;
        if !casting.bound_to(&status.server_id, &status.station_id) {
            return None;
        }
        Some((casting, status.running))
    })();
    let (casting, running) = casting.map_or((None, false), |(c, r)| (Some(c), r));
    RouteProbe {
        address: server.address.clone(),
        server_id: server.info.server_id.clone(),
        station_id: server.info.station_id.clone(),
        casting,
        running,
        checked_at: std::time::Instant::now(),
    }
}

impl Dashboard {
    pub(super) fn poll_station_routes(&mut self) {
        let mut disconnected = false;
        if let Some(rx) = &self.station_routes_rx {
            loop {
                match rx.try_recv() {
                    Ok(route) => {
                        if self.servers.iter().any(|s| {
                            s.address == route.address
                                && s.info.server_id == route.server_id
                                && s.info.station_id == route.station_id
                        }) {
                            self.station_routes
                                .retain(|old| old.address != route.address);
                            self.station_routes.push(route);
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
        }
        if disconnected {
            self.station_routes_rx = None;
        }
        if self.servers.is_empty()
            || self.station_routes_rx.is_some()
            || self
                .last_route_poll
                .is_some_and(|time| time.elapsed() < Duration::from_secs(8))
        {
            return;
        }
        let servers: Vec<_> = self.servers.iter().take(16).cloned().collect();
        let (tx, rx) = mpsc::channel();
        self.station_routes_rx = Some(rx);
        self.last_route_poll = Some(std::time::Instant::now());
        std::thread::spawn(move || {
            std::thread::scope(|scope| {
                for lane in 0..4 {
                    let servers = &servers;
                    let tx = tx.clone();
                    scope.spawn(move || {
                        for server in servers.iter().skip(lane).step_by(4) {
                            if tx.send(station_route(server)).is_err() {
                                break;
                            }
                        }
                    });
                }
            });
        });
    }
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
                ui.colored_label(egui::Color32::LIGHT_GREEN, format!("● {protocol}"));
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
            ui.label(format!("{} → {}", casting.host_label, output.receiver_name));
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
                "confirmed_active":report.playing}))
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
        let Some(observer) = self.dlna.observer() else {
            self.receiver_publisher = None;
            return;
        };
        let Some(context) = self
            .source_contexts
            .iter()
            .find(|context| context.address == observer.authority())
            .cloned()
        else {
            return;
        };
        if self
            .receiver_publisher
            .as_ref()
            .is_some_and(|current| current.matches(&observer, &context))
        {
            return;
        }
        self.receiver_publisher = Some(ReceiverPublisher::start(
            observer,
            context,
            self.receiver_sender_id.clone(),
        ));
    }
}
