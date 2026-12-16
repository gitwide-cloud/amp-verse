//! SSDP discovery and UPnP AVTransport output using the existing MP3 live stream.
use amp_core::dlna::{Renderer, discover, soap, transport_playing};
#[cfg(test)]
use amp_core::dlna::{description, escape, receiver_name};
use eframe::egui;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
fn play(device: &Renderer, address: &str) -> Result<String, String> {
    let url = crate::google_cast::stream_url(address, &device.host)?;
    amp_core::dlna::play(device, &url)?;
    Ok(url)
}
// A route is bound to the authority and stream actually sent, never the current UI selection.
struct Route {
    device: Renderer,
    authority: String,
    observation: Arc<Mutex<Option<Instant>>>,
    cancel: Arc<AtomicBool>,
}
/// Read-only status handle. Dropping it never changes receiver ownership.
#[derive(Clone)]
pub struct RouteObserver {
    authority: String,
    receiver: String,
    observation: Arc<Mutex<Option<Instant>>>,
    cancel: Arc<AtomicBool>,
}
impl RouteObserver {
    pub fn authority(&self) -> &str {
        &self.authority
    }
    pub fn receiver(&self) -> &str {
        &self.receiver
    }
    pub fn confirmed(&self) -> bool {
        !self.cancel.load(Ordering::Relaxed)
            && self
                .observation
                .lock()
                .unwrap()
                .is_some_and(|seen| seen.elapsed() <= Duration::from_secs(10))
    }
    pub fn same_route(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.observation, &other.observation)
    }
}
impl Drop for Route {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
fn observe(observation: &Mutex<Option<Instant>>, result: Result<bool, String>, now: Instant) {
    match result {
        Ok(true) => *observation.lock().unwrap() = Some(now),
        Ok(false) => *observation.lock().unwrap() = None,
        Err(_) => {}
    }
}
impl Route {
    fn monitor(device: Renderer, authority: String, uri: String) -> Self {
        let route = Self {
            device,
            authority,
            observation: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let device = route.device.clone();
        let observation = route.observation.clone();
        let cancel = route.cancel.clone();
        std::thread::spawn(move || {
            while !cancel.load(Ordering::Relaxed) {
                let result = transport_playing(&device, &uri);
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                observe(&observation, result, Instant::now());
                for _ in 0..20 {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
        route
    }
    fn observer(&self) -> RouteObserver {
        RouteObserver {
            authority: self.authority.clone(),
            receiver: self.device.name.clone(),
            observation: self.observation.clone(),
            cancel: self.cancel.clone(),
        }
    }
    fn confirmed(&self) -> bool {
        !self.cancel.load(Ordering::Relaxed)
            && self
                .observation
                .lock()
                .unwrap()
                .is_some_and(|seen| seen.elapsed() <= Duration::from_secs(10))
    }
    #[cfg(test)]
    fn invalidate(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        *self.observation.lock().unwrap() = None;
    }
}
enum Update {
    Devices(Result<Vec<Renderer>, String>),
    Played(Result<Route, String>),
    Stopped(String, Result<(), String>),
}
#[derive(Default)]
pub struct Output {
    devices: Vec<Renderer>,
    job: Option<mpsc::Receiver<Update>>,
    active: Vec<Route>,
    message: String,
}
impl Output {
    #[cfg(test)]
    pub fn active_route(&self) -> Option<(&str, &str)> {
        self.active_routes().next()
    }

    pub fn active_routes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.active
            .iter()
            .filter(|route| route.confirmed())
            .map(|route| (route.authority.as_str(), route.device.name.as_str()))
    }

    #[cfg(test)]
    pub fn observer(&self) -> Option<RouteObserver> {
        self.observers().next()
    }

    pub fn observers(&self) -> impl Iterator<Item = RouteObserver> + '_ {
        self.active.iter().map(Route::observer)
    }

    pub fn poll(&mut self) {
        if let Some(rx) = &self.job
            && let Ok(update) = rx.try_recv()
        {
            match update {
                Update::Devices(Ok(devices)) => {
                    self.message = format!("{} DLNA renderers found", devices.len());
                    self.devices = devices;
                }
                Update::Played(Ok(route)) => {
                    self.message = format!("Checking playback on {}", route.device.name);
                    self.active
                        .retain(|old| old.device.control != route.device.control);
                    self.active.push(route);
                }
                Update::Stopped(control, Ok(())) => {
                    self.message = "DLNA speaker stopped".into();
                    self.active.retain(|route| route.device.control != control);
                }
                Update::Devices(Err(e)) | Update::Played(Err(e)) | Update::Stopped(_, Err(e)) => {
                    self.message = e
                }
            }
            self.job = None;
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, address: &str, running: bool) {
        self.poll();
        ui.heading("UPnP / DLNA speakers & TVs");
        ui.weak("Choose one or more DLNA speakers for the same stream.");
        if ui
            .add_enabled(self.job.is_none(), egui::Button::new("Find DLNA devices"))
            .clicked()
        {
            let (tx, rx) = mpsc::channel();
            self.job = Some(rx);
            self.message = "Searching LAN…".into();
            std::thread::spawn(move || {
                let _ = tx.send(Update::Devices(discover()));
            });
        }
        let mut selected = None;
        for device in &self.devices {
            let already_playing = self
                .active
                .iter()
                .any(|route| route.device.control == device.control);
            ui.horizontal_wrapped(|ui| {
                ui.label(&device.name);
                if ui
                    .add_enabled(
                        running && !already_playing && self.job.is_none(),
                        egui::Button::new("Play here"),
                    )
                    .clicked()
                {
                    selected = Some(device.clone());
                }
            });
        }
        if let Some(device) = selected {
            let address = address.to_owned();
            let (tx, rx) = mpsc::channel();
            self.job = Some(rx);
            std::thread::spawn(move || {
                let result =
                    play(&device, &address).map(|uri| Route::monitor(device, address, uri));
                let _ = tx.send(Update::Played(result));
            });
        }
        let mut stopped = None;
        for route in &self.active {
            ui.horizontal_wrapped(|ui| {
                if route.confirmed() {
                    ui.colored_label(egui::Color32::GREEN, &route.device.name);
                } else {
                    ui.weak(format!("{} · Playback not confirmed", route.device.name));
                }
                if ui
                    .add_enabled(self.job.is_none(), egui::Button::new("Stop"))
                    .clicked()
                {
                    stopped = Some(route.device.clone());
                }
            });
        }
        if let Some(device) = stopped {
            let (tx, rx) = mpsc::channel();
            self.job = Some(rx);
            std::thread::spawn(move || {
                let result = soap(&device, "Stop", "").map(|_| ());
                let _ = tx.send(Update::Stopped(device.control, result));
            });
        }
        ui.label(&self.message);
        if self.job.is_some() {
            ui.spinner();
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        if !running {
            ui.weak("Start the player/DJ live broadcast before selecting a device.");
        }
    }
}
/// Test ownership fixture; transport verification is covered by the SOAP fixtures below.
#[cfg(test)]
pub(crate) fn observed_test_route(authority: &str, receiver: &str) -> (Output, RouteObserver) {
    let route = Route {
        device: Renderer {
            name: receiver.into(),
            control: "http://127.0.0.1/control".into(),
            service: "urn:schemas-upnp-org:service:AVTransport:1".into(),
            host: "127.0.0.1".into(),
        },
        authority: authority.into(),
        observation: Arc::new(Mutex::new(Some(Instant::now()))),
        cancel: Arc::new(AtomicBool::new(false)),
    };
    let observer = route.observer();
    (
        Output {
            active: vec![route],
            ..Output::default()
        },
        observer,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(responses: Vec<String>) -> (Renderer, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for body in responses {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some((key, value)) = line.split_once(':')
                        && key.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse::<usize>().unwrap();
                    }
                }
                let mut bytes = vec![0; length];
                reader.read_exact(&mut bytes).unwrap();
                requests.push(String::from_utf8(bytes).unwrap());
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
            }
            requests
        });
        (
            Renderer {
                name: "Fixture speaker".into(),
                control: format!("http://{address}/control"),
                service: "urn:schemas-upnp-org:service:AVTransport:1".into(),
                host: "127.0.0.1".into(),
            },
            worker,
        )
    }
    fn state_xml(state: &str) -> String {
        format!("<root><CurrentTransportState>{state}</CurrentTransportState></root>")
    }
    #[test]
    fn receiver_state_and_exact_media_uri_are_required_for_playing() {
        for state in [
            "STOPPED",
            "PAUSED_PLAYBACK",
            "TRANSITIONING",
            "NO_MEDIA_PRESENT",
        ] {
            let (device, worker) = fixture(vec![state_xml(state)]);
            assert!(!transport_playing(&device, "http://station:8787/listen.mp3").unwrap());
            assert!(worker.join().unwrap()[0].contains("GetTransportInfo"));
        }
        for (uri, expected) in [
            ("http://station:8787/listen.mp3", true),
            ("http://other:8787/listen.mp3", false),
        ] {
            let (device, worker) = fixture(vec![
                state_xml("PLAYING"),
                format!("<root><CurrentURI>{uri}</CurrentURI></root>"),
            ]);
            assert_eq!(
                transport_playing(&device, "http://station:8787/listen.mp3").unwrap(),
                expected
            );
            assert!(worker.join().unwrap()[1].contains("GetMediaInfo"));
        }
        let (device, worker) = fixture(vec!["<root/>".into()]);
        assert!(transport_playing(&device, "http://station:8787/listen.mp3").is_err());
        worker.join().unwrap();
        let (device, worker) = fixture(vec![
            "<root><Fault><faultstring>Unavailable</faultstring></Fault></root>".into(),
        ]);
        assert!(transport_playing(&device, "http://station:8787/listen.mp3").is_err());
        worker.join().unwrap();
    }
    #[test]
    fn adding_and_stopping_one_speaker_keeps_the_other_route_confirmed() {
        fn post(output: &mut Output, update: Update) {
            let (tx, rx) = mpsc::channel();
            output.job = Some(rx);
            tx.send(update).unwrap();
            output.poll();
        }
        let (mut output, first) = observed_test_route("server:8787", "Kitchen");
        let (mut next, second) = observed_test_route("server:8787", "Office");
        let one = output.active[0].device.control.clone();
        next.active[0].device.control = "http://127.0.0.2/control".into();
        let other = next.active[0].device.control.clone();
        post(&mut output, Update::Played(Ok(next.active.pop().unwrap())));
        assert_eq!(output.active_routes().count(), 2);
        post(
            &mut output,
            Update::Stopped(other.clone(), Err("offline".into())),
        );
        assert!(first.confirmed());
        assert!(second.confirmed());
        post(&mut output, Update::Stopped(other, Ok(())));
        assert!(first.confirmed());
        assert!(!second.confirmed());
        assert_eq!(output.active[0].device.control, one);
    }

    #[test]
    fn confirmed_route_preserves_sent_authority_and_expires_without_ui_polling() {
        let (device, worker) = fixture(vec![
            state_xml("PLAYING"),
            "<root><CurrentURI>http://original:8787/listen.mp3</CurrentURI></root>".into(),
        ]);
        let confirmed = transport_playing(&device, "http://original:8787/listen.mp3").unwrap();
        worker.join().unwrap();
        let route = Route {
            device,
            authority: "original:8787".into(),
            observation: Arc::new(Mutex::new(confirmed.then(Instant::now))),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let output = Output {
            active: vec![route],
            ..Output::default()
        };
        assert_eq!(
            output.active_route(),
            Some(("original:8787", "Fixture speaker"))
        );
        let observer = output.observer().unwrap();
        let cloned = observer.clone();
        assert!(observer.same_route(&cloned));
        assert_eq!(observer.authority(), "original:8787");
        assert_eq!(observer.receiver(), "Fixture speaker");
        drop(cloned);
        assert!(observer.confirmed());
        let another = RouteObserver {
            authority: observer.authority.clone(),
            receiver: observer.receiver.clone(),
            observation: Arc::new(Mutex::new(Some(Instant::now()))),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        assert!(!observer.same_route(&another));

        // A newly selected station must compare against this authority, not relabel this route.
        assert_ne!(output.active_route().unwrap().0, "new-selection:8787");
        let route = output.active.first().unwrap();
        *route.observation.lock().unwrap() = Some(Instant::now() - Duration::from_secs(11));
        assert!(output.active_route().is_none());
        assert!(!observer.confirmed());
        *route.observation.lock().unwrap() = Some(Instant::now());
        assert!(observer.confirmed());
        route.invalidate();
        assert!(output.active_route().is_none());
        assert!(!observer.confirmed());
        drop(output);
        assert!(!observer.confirmed());
    }
    #[test]
    fn global_poll_exposes_observer_and_only_route_owner_drop_cancels() {
        let route = Route {
            device: Renderer {
                name: "Kitchen".into(),
                control: "http://127.0.0.1/control".into(),
                service: "urn:schemas-upnp-org:service:AVTransport:1".into(),
                host: "127.0.0.1".into(),
            },
            authority: "original:8787".into(),
            observation: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let (tx, rx) = mpsc::channel();
        let mut output = Output {
            job: Some(rx),
            ..Output::default()
        };
        tx.send(Update::Played(Ok(route))).unwrap();
        output.poll();
        let observer = output.observer().unwrap();
        assert!(!observer.confirmed());
        *observer.observation.lock().unwrap() = Some(Instant::now());
        let clone = observer.clone();
        drop(clone);
        assert!(observer.confirmed());
        drop(output);
        assert!(!observer.confirmed());
    }
    #[test]
    fn transient_protocol_error_retains_recent_confirmation_but_explicit_state_clears_it() {
        let expected = "http://station:8787/listen.mp3";
        let (device, worker) = fixture(vec![
            state_xml("PLAYING"),
            format!("<root><CurrentURI>{expected}</CurrentURI></root>"),
            "<root><Fault><faultstring>Temporary failure</faultstring></Fault></root>".into(),
            state_xml("PAUSED_PLAYBACK"),
        ]);
        let observation = Mutex::new(None);
        let now = Instant::now();
        observe(&observation, transport_playing(&device, expected), now);
        assert_eq!(*observation.lock().unwrap(), Some(now));
        observe(
            &observation,
            transport_playing(&device, expected),
            now + Duration::from_secs(1),
        );
        assert_eq!(*observation.lock().unwrap(), Some(now));
        let observer = RouteObserver {
            authority: "station:8787".into(),
            receiver: "Kitchen".into(),
            observation: Arc::new(Mutex::new(*observation.lock().unwrap())),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        assert!(observer.confirmed());
        *observer.observation.lock().unwrap() = Some(Instant::now() - Duration::from_secs(11));
        assert!(!observer.confirmed());
        observe(
            &observation,
            transport_playing(&device, expected),
            now + Duration::from_secs(2),
        );
        assert!(observation.lock().unwrap().is_none());
        worker.join().unwrap();
    }
    #[test]
    fn description_normalizes_receiver_labels_without_exposing_network_locations() {
        let xml = |name: &str| {
            format!(
                "<root><device><friendlyName>{name}</friendlyName><serviceList><service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/control</controlURL></service></serviceList></device></root>"
            )
        };
        let device = description(
            "http://192.168.1.2/desc",
            &xml("192.168.1.2 - Sonos One / Kitchen"),
        )
        .unwrap();
        assert_eq!(device.name, "Sonos One · Kitchen");
        assert_eq!(receiver_name("[fe80::1]:1400 - Living room"), "Living room");
        for name in [
            "",
            "http://192.168.1.2/private",
            "user@example.com",
            "/private/path",
            "private/path",
            "bad\nname",
            "192.168.1.2",
            "token=secret",
        ] {
            let device = description("http://192.168.1.2/desc", &xml(&escape(name))).unwrap();
            assert_eq!(device.name, "DLNA speaker", "{name}");
        }
        assert_eq!(receiver_name(&"x".repeat(161)), "DLNA speaker");
    }
    #[test]
    fn sends_standard_transport_requests_to_real_http_endpoint() {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':')
                        && k.eq_ignore_ascii_case("content-length")
                    {
                        length = v.trim().parse::<usize>().unwrap();
                    }
                }
                let mut bytes = vec![0; length];
                reader.read_exact(&mut bytes).unwrap();
                tx.send(String::from_utf8(bytes).unwrap()).unwrap();
                let body = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body/></s:Envelope>"#;
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
            }
        });
        let device = Renderer {
            name: "Test renderer".into(),
            control: format!("http://{address}/control"),
            service: "urn:schemas-upnp-org:service:AVTransport:1".into(),
            host: "127.0.0.1".into(),
        };
        play(&device, "127.0.0.1:8787").unwrap();
        soap(&device, "Stop", "").unwrap();
        worker.join().unwrap();
        let requests: Vec<_> = rx.try_iter().collect();
        assert_eq!(requests.len(), 3);
        for request in &requests {
            assert!(roxmltree::Document::parse(request).is_ok());
            assert!(request.contains("<InstanceID>0</InstanceID>"));
        }
        assert!(requests[0].contains("SetAVTransportURI"));
        assert!(requests[0].contains("listen.mp3"));
        assert!(requests[1].contains("<Speed>1</Speed>"));
        assert!(requests[2].contains("u:Stop"));
    }
    #[test]
    fn renderer_description_resolves_relative_services_and_rejects_external_control() {
        let xml = r#"<root xmlns="urn:schemas-upnp-org:device-1-0"><device><friendlyName>Test stereo</friendlyName><serviceList><service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/av/control</controlURL></service></serviceList></device></root>"#;
        let r = description("http://192.168.1.2:123/description.xml", xml).unwrap();
        assert_eq!(r.control, "http://192.168.1.2:123/av/control");
        assert_eq!(r.name, "Test stereo");
        assert!(
            description(
                "http://192.168.1.2/desc",
                &xml.replace("/av/control", "http://example.com/control")
            )
            .is_err()
        );
        assert_eq!(escape("a&<b>"), "a&amp;&lt;b&gt;");
    }
}
