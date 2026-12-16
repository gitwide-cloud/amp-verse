use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Server {
    pub base: String,
    pub id: String,
    pub library: String,
    pub station: String,
}

#[derive(Deserialize)]
pub(super) struct Peer {
    pub device_id: String,
    pub name: String,
    pub joinable: String,
    pub now_playing: Playing,
}

#[derive(Deserialize)]
pub(super) struct Playing {
    pub title: String,
}

#[derive(Deserialize)]
pub(super) struct Request {
    pub id: String,
    pub peer_name: String,
    pub incoming: bool,
    pub status: String,
    pub stream: Option<String>,
}

#[derive(Default)]
pub(super) struct View {
    pub devices: Vec<Peer>,
    pub requests: Vec<Request>,
}

#[derive(Deserialize)]
struct Devices {
    devices: Vec<Peer>,
}

#[derive(Deserialize)]
struct Requests {
    requests: Vec<Request>,
}

pub(super) enum Action {
    Refresh,
    Ask(String),
    Leave(String),
    Publish(Option<(String, String)>),
    Answer(String, Option<(u16, String)>),
}

pub(super) struct ResultView {
    pub view: View,
    pub asked: Option<String>,
    local: Option<std::net::IpAddr>,
}

impl Server {
    pub fn run(&self, agent: &ureq::Agent, action: Action) -> Result<ResultView, String> {
        use crate::device_pairing::{Pairing, ensure};
        if ensure(agent, &self.base, &self.id) != Pairing::Paired {
            return Err("Connect to a paired server to listen together.".into());
        }
        let asked = match action {
            Action::Refresh => None,
            Action::Ask(device) => {
                let payload = json!({"device_id": device});
                let mut response = self.send_payload(agent, "POST", "/api/join", payload)?;
                let receipt: Value = response.body_mut().read_json().map_err(failure)?;
                Some(
                    receipt["id"]
                        .as_str()
                        .filter(|id| valid_id(id))
                        .ok_or("The server did not acknowledge the request.")?
                        .into(),
                )
            }
            Action::Leave(id) => {
                if !valid_id(&id) {
                    return Err("Invalid listen-together request.".into());
                }
                let url = format!("{}/api/join/{id}", self.base);
                self.signed(&url, "DELETE", agent.delete(&url))
                    .call()
                    .map_err(failure)?;
                None
            }
            Action::Publish(song) => {
                let playing = song.map(|(title, artist)| json!({"title": title, "artist": artist}));
                let payload = json!({"now_playing": playing, "joinable": if playing.is_some() {"ask"} else {"off"}});
                self.send_payload(agent, "PUT", "/api/presence", payload)?;
                None
            }
            Action::Answer(id, output) => {
                if !valid_id(&id) {
                    return Err("Invalid listen-together request.".into());
                }
                let payload = output.map_or_else(
                    || json!({}),
                    |(port, token)| json!({"port": port, "token": token}),
                );
                self.send_payload(agent, "PUT", &format!("/api/join/{id}"), payload)?;
                None
            }
        };
        let devices: Devices = self.get(agent, "/api/presence")?;
        let requests: Requests = self.get(agent, "/api/join")?;
        Ok(ResultView {
            view: View {
                devices: devices.devices,
                requests: requests.requests,
            },
            asked,
            local: self.local_address(),
        })
    }

    fn send_payload(
        &self,
        agent: &ureq::Agent,
        method: &str,
        path: &str,
        value: Value,
    ) -> Result<ureq::http::Response<ureq::Body>, String> {
        let bytes = serde_json::to_vec(&value).map_err(|error| error.to_string())?;
        let url = format!("{}{path}?sha256={:x}", self.base, Sha256::digest(&bytes));
        let request = if method == "PUT" {
            agent.put(&url)
        } else {
            agent.post(&url)
        };
        self.signed(&url, method, request)
            .header("content-type", "application/json")
            .send(&bytes)
            .map_err(failure)
    }

    fn local_address(&self) -> Option<std::net::IpAddr> {
        use std::net::{ToSocketAddrs, UdpSocket};
        let url = url::Url::parse(&self.base).ok()?;
        let remote = (url.host_str()?, url.port_or_known_default()?)
            .to_socket_addrs()
            .ok()?
            .next()?;
        let socket = UdpSocket::bind(if remote.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        })
        .ok()?;
        socket.connect(remote).ok()?;
        Some(socket.local_addr().ok()?.ip())
    }

    fn get<T: serde::de::DeserializeOwned>(
        &self,
        agent: &ureq::Agent,
        path: &str,
    ) -> Result<T, String> {
        let url = format!("{}{path}", self.base);
        self.signed(&url, "GET", agent.get(&url))
            .call()
            .map_err(failure)?
            .body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_json()
            .map_err(failure)
    }

    fn signed<B>(
        &self,
        url: &str,
        method: &str,
        request: ureq::RequestBuilder<B>,
    ) -> ureq::RequestBuilder<B> {
        crate::device_pairing::sign(request, method, url)
            .header("x-amp-server", &self.id)
            .header("x-amp-library", &self.library)
    }
}

fn failure(error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(403) => "Connect to a paired server to listen together.",
        ureq::Error::StatusCode(404) => "This live audio is no longer available.",
        ureq::Error::StatusCode(429) => "Too many requests. Try again later.",
        _ => "Couldn't connect to Listen together. Check the server and try again.",
    }
    .into()
}

fn valid_id(id: &str) -> bool {
    (8..=128).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
}

pub(super) fn listen_url(raw: &str) -> Option<&str> {
    let parsed = url::Url::parse(raw).ok()?;
    if parsed.scheme() != "http"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || parsed.port_or_known_default().is_none()
    {
        return None;
    }
    let allowed = match parsed.host()? {
        url::Host::Ipv4(ip) => {
            let [a, b, _, _] = ip.octets();
            ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || (a == 100 && (64..128).contains(&b))
        }
        url::Host::Ipv6(ip) => {
            ip.is_unique_local() || ip.is_loopback() || ip.is_unicast_link_local()
        }
        url::Host::Domain(_) => false,
    };
    let token = parsed.path().strip_prefix("/live/")?.strip_suffix(".mp3")?;
    (allowed
        && token.len() == 36
        && token.bytes().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        }))
    .then_some(raw)
}

use eframe::egui;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

pub(crate) enum HostAction {
    Open(String, std::net::IpAddr),
    Close(String),
}

#[derive(Default)]
pub(super) struct Panel {
    server: Option<Server>,
    changes: Arc<AtomicBool>,
    events: Option<crate::cast_events::Subscription>,
    pending: Option<mpsc::Receiver<Result<ResultView, String>>>,
    status: String,
    view: View,
    joining: Option<String>,
    playing: Option<(String, crate::station_receiver::Receiver)>,
    local: Option<std::net::IpAddr>,
    share: bool,
    last_presence: Option<(String, String)>,
    presence_sent: Option<std::time::Instant>,
    host_outputs: std::collections::BTreeMap<String, String>,
    host_actions: std::collections::VecDeque<HostAction>,
    answer: Option<Action>,
    answering: Option<String>,
}

impl Panel {
    pub fn active(&self) -> bool {
        self.playing.is_some()
    }

    pub fn bind(&mut self, server: Option<Server>, ctx: &egui::Context) {
        if self.server == server {
            return;
        }
        if let Some((id, player)) = self.playing.take() {
            player.stop();
            if let Some(old) = self.server.take() {
                // The old connection remains the only recipient of the leave.
                std::thread::spawn(move || {
                    let _ = old.run(&agent(), Action::Leave(id));
                });
            }
        }
        for (_, token) in std::mem::take(&mut self.host_outputs) {
            self.host_actions.push_back(HostAction::Close(token));
        }
        self.local = None;
        self.last_presence = None;
        self.presence_sent = None;
        self.answer = None;
        self.answering = None;
        self.server = server;
        self.view = View::default();
        self.pending = None;
        self.joining = None;
        self.events = None;
        self.status.clear();
        self.changes = Arc::new(AtomicBool::new(false));
        if let Some(server) = &self.server {
            let changes = self.changes.clone();
            let repaint = ctx.clone();
            self.events = Some(crate::cast_events::Subscription::start_with_presence(
                server.base.clone(),
                server.id.clone(),
                server.station.clone(),
                |_| {},
                move |_| {
                    changes.store(true, Ordering::Release);
                    repaint.request_repaint();
                },
            ));
            self.send(Action::Refresh, ctx);
        }
    }

    fn send(&mut self, action: Action, ctx: &egui::Context) {
        let Some(server) = self.server.clone() else {
            return;
        };
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        self.pending = Some(rx);
        self.answering = match &action {
            Action::Answer(id, Some(_)) => Some(id.clone()),
            _ => None,
        };
        std::thread::spawn(move || {
            let _ = tx.send(server.run(&agent(), action));
            repaint.request_repaint();
        });
    }

    pub fn host_action(&mut self) -> Option<HostAction> {
        self.host_actions.pop_front()
    }

    pub fn host_result(&mut self, id: String, output: Result<(u16, String), String>) {
        match output {
            Ok((port, token)) => {
                self.host_outputs.insert(id.clone(), token.clone());
                self.answer = Some(Action::Answer(id, Some((port, token))));
            }
            Err(error) => self.status = error,
        }
    }

    fn receive(&mut self) {
        let complete = self.pending.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err("The connection closed. Try Refresh.".into()))
            }
            Err(mpsc::TryRecvError::Empty) => None,
        });
        if let Some(result) = complete {
            self.pending = None;
            match result {
                Ok(result) => {
                    self.local = result.local;
                    self.view = result.view;
                    self.status.clear();
                    if let Some(id) = result.asked {
                        self.joining = Some(id);
                    }
                }
                Err(error) => {
                    self.status = error;
                    if let Some(id) = self.answering.take()
                        && let Some(token) = self.host_outputs.remove(&id)
                    {
                        self.host_actions.push_back(HostAction::Close(token));
                    }
                }
            }
        }
    }

    pub fn share_song(&mut self, mut song: Option<(String, String)>, ctx: &egui::Context) {
        self.receive();
        if self
            .playing
            .as_mut()
            .is_some_and(|(_, player)| player.status().finished)
            && let Some((id, _)) = self.playing.take()
        {
            self.joining = None;
            if self.pending.is_none() {
                self.send(Action::Leave(id), ctx);
            }
        }
        if self.server.is_none() || self.pending.is_some() {
            return;
        }
        if let Some(answer) = self.answer.take() {
            self.send(answer, ctx);
            return;
        }
        if !self.share {
            song = None;
        }
        if self.changes.swap(false, Ordering::AcqRel) {
            self.send(Action::Refresh, ctx);
            return;
        }
        let renew = self
            .presence_sent
            .is_some_and(|last| last.elapsed() >= std::time::Duration::from_secs(60));
        if song == self.last_presence && (!renew || song.is_none()) {
            return;
        }
        self.last_presence = song.clone();
        self.presence_sent = Some(std::time::Instant::now());
        if song.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_secs(60));
        }
        self.send(Action::Publish(song), ctx);
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        busy_audio: bool,
        gate: &Arc<crate::output_admission::Gate>,
    ) {
        if self.server.is_none() {
            return;
        }
        let mut action = None;
        if let Some((id, player)) = &mut self.playing {
            let visible = self
                .view
                .requests
                .iter()
                .any(|request| request.id == *id && request.status == "ready");
            let status = player.status();
            if status.finished || !visible {
                player.stop();
                self.status = if visible {
                    status.message
                } else {
                    "The other device stopped sharing its audio.".into()
                };
                if self.pending.is_none() && visible {
                    action = Some(Action::Leave(id.clone()));
                }
                self.playing = None;
                self.joining = None;
            }
        }
        self.host_outputs.retain(|id, token| {
            let visible = self.share
                && self.view.requests.iter().any(|request| {
                    request.incoming
                        && request.id == *id
                        && matches!(request.status.as_str(), "ready" | "pending")
                });
            if !visible {
                self.host_actions
                    .push_back(HostAction::Close(token.clone()));
            }
            visible
        });
        ui.collapsing("Listen together", |ui| {
            ui.checkbox(&mut self.share, "Show what I'm listening to");
            if self.share {
                for request in &self.view.requests {
                    if request.incoming && request.status == "pending" && self.pending.is_none() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("{} wants to listen with you.", request.peer_name));
                            if let Some(ip) = self.local
                                && ui.button("Allow").clicked()
                            {
                                self.host_actions
                                    .push_back(HostAction::Open(request.id.clone(), ip));
                            }
                            if ui.button("Not now").clicked() {
                                action = Some(Action::Answer(request.id.clone(), None));
                            }
                        });
                    }
                }
            }
            ui.add_enabled_ui(self.pending.is_none(), |ui| {
                if ui.button("Refresh").clicked() {
                    action = Some(Action::Refresh);
                }
                if let Some((id, player)) = &mut self.playing {
                    ui.label(player.status().message);
                    if ui.button("Leave").clicked() {
                        player.stop();
                        action = Some(Action::Leave(id.clone()));
                        self.playing = None;
                        self.joining = None;
                    }
                }
                if !self.status.is_empty() {
                    ui.label(&self.status);
                }
                for peer in &self.view.devices {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} · {}", peer.name, peer.now_playing.title));
                        if peer.joinable != "off"
                            && self.playing.is_none()
                            && ui.button("Join").clicked()
                        {
                            action = Some(Action::Ask(peer.device_id.clone()));
                        }
                    });
                }
            });
        });

        // Reaching a ready offer only starts playback after this computer requested it.
        if self.playing.is_none()
            && !busy_audio
            && let Some(id) = &self.joining
            && let Some(request) = self
                .view
                .requests
                .iter()
                .find(|request| !request.incoming && request.id == *id)
        {
            match request.status.as_str() {
                "ready" => {
                    self.joining = None;
                    if let Some(url) = request.stream.as_deref().and_then(listen_url) {
                        match crate::station_receiver::Receiver::start_join(url, gate.clone()) {
                            Ok(player) => self.playing = Some((request.id.clone(), player)),
                            Err(error) => self.status = error,
                        }
                    }
                }
                "declined" | "left" => {
                    self.status = format!("{} isn't sharing their audio.", request.peer_name);
                    self.joining = None;
                }
                _ => self.status = format!("Waiting for {}.", request.peer_name),
            }
        }
        if let Some(action) = action {
            self.send(action, ui.ctx());
        } else if self.pending.is_none() && self.changes.swap(false, Ordering::AcqRel) {
            self.send(Action::Refresh, ui.ctx());
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(4)))
        .max_redirects(0)
        .proxy(None)
        .build()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_join_offer_is_a_local_tokenized_stream() {
        let suffix = "/live/1513ccdf-8254-4411-936a-a556686785b2.mp3";
        let good = format!("http://192.168.1.12:32100{suffix}");
        assert_eq!(listen_url(&good), Some(good.as_str()));
        for candidate in [
            format!("http://192.168.1.12:32100{suffix}?q=1"),
            format!("http://192.168.1.12:32100{suffix}#hint"),
            format!("http://user@192.168.1.12:32100{suffix}"),
            format!("http://example.test:32100{suffix}"),
            format!("http://192.0.2.12:32100{suffix}"),
            "http://192.168.1.12:32100/listen.mp3".into(),
        ] {
            assert_eq!(listen_url(&candidate), None);
        }
    }
}
