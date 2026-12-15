//! Selected Library notifications. Public identity fields are consistency checks, not peer authentication.
use crate::library_assets::{Authority, Http, Source};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
/// A dedicated ureq pool per subscription. Shutdown interrupts active TCP/TLS body reads.
/// Cancellation is latched before socket shutdown, including cancel-before-connect races.
#[derive(Clone)]
pub struct Cancellation {
    cancelled: Arc<AtomicBool>,
    agent: ureq::Agent,
}
impl Default for Cancellation {
    fn default() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            agent: ureq::Agent::config_builder()
                .max_redirects(0)
                .proxy(None)
                .timeout_resolve(Some(std::time::Duration::from_secs(5)))
                .timeout_connect(Some(std::time::Duration::from_secs(5)))
                .build()
                .into(),
        }
    }
}
impl Cancellation {
    pub(crate) fn agent(&self) -> ureq::Agent {
        self.agent.clone()
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.agent.clone().shutdown();
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes {
    pub playlists: u64,
    pub catalog: u64,
    pub preparation: u64,
    pub analysis: u64,
    pub library: u64,
}
#[derive(Clone, Debug)]
pub struct Notice {
    pub epoch: String,
    pub revision: u64,
    pub changes: Changes,
}
impl Notice {
    pub fn read(value: Value, a: &Authority) -> Result<Self, String> {
        if value["version"] != 1
            || value["server_id"] != a.server
            || value["library_id"] != a.library
        {
            return Err("Library notification identity changed".into());
        }
        if value["watch_state"] != "ready" {
            return Err("Library live updates are unavailable; reconnect explicitly".into());
        }
        let epoch = value["epoch"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("Library event epoch missing")?
            .to_owned();
        let count = |key: &str| {
            value["changes"][key]
                .as_u64()
                .ok_or_else(|| format!("Library event counter {key} missing"))
        };
        Ok(Self {
            epoch,
            revision: value["revision"]
                .as_u64()
                .ok_or("Library event revision missing")?,
            changes: Changes {
                playlists: count("playlists")?,
                catalog: count("catalog")?,
                preparation: count("preparation")?,
                analysis: count("analysis")?,
                library: count("library")?,
            },
        })
    }
    pub fn definitions_changed(&self, previous: Option<&Self>) -> bool {
        previous.is_none_or(|p| {
            p.epoch != self.epoch
                || p.changes.playlists != self.changes.playlists
                || p.changes.catalog != self.changes.catalog
                || p.changes.library != self.changes.library
        })
    }
}
pub struct PlaylistView {
    pub documents: Vec<Value>,
    pub paired_devices: Vec<Value>,
    pub sharing: bool,
}

pub enum Update {
    Documents(PlaylistView),
    Preparation,
}
pub fn subscribe(
    a: &Authority,
    cancel: Cancellation,
    mut receive: impl FnMut(Update),
) -> Result<(), String> {
    let agent = cancel.agent.clone();
    let mut response = agent
        .get(format!(
            "{}/api/library/events",
            a.base.trim_end_matches('/')
        ))
        .header("Accept", "text/event-stream")
        .header("x-amp-server", &a.server)
        .header("x-amp-library", &a.library)
        .call()
        .map_err(|e| format!("Library live connection unavailable: {e}"))?;
    if !response
        .headers()
        .get("content-type")
        .and_then(|s| s.to_str().ok())
        .is_some_and(|s| s.starts_with("text/event-stream"))
    {
        return Err("This Library server does not support live updates".into());
    }
    let mut reader = BufReader::new(response.body_mut().as_reader());
    let mut event = String::new();
    let mut data = String::new();
    let mut line = String::new();
    let mut previous: Option<Notice> = None;
    loop {
        if cancel.is_cancelled() {
            return Ok(());
        }
        line.clear();
        if reader
            .by_ref()
            .take(65537)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?
            == 0
        {
            return Err("Library disconnected. Reconnect to continue online playback.".into());
        }
        if line.len() > 65536 || data.len() > 65536 {
            return Err("Library notification exceeds limit".into());
        }
        let text = line.trim_end_matches(['\r', '\n']);
        if text.is_empty() {
            if matches!(event.as_str(), "ready" | "changed") {
                let notice =
                    Notice::read(serde_json::from_str(&data).map_err(|e| e.to_string())?, a)?;
                if cancel.is_cancelled() {
                    return Ok(());
                }
                if previous
                    .as_ref()
                    .is_some_and(|p| p.epoch == notice.epoch && notice.revision < p.revision)
                {
                    return Err("Library notification revision moved backwards".into());
                }
                if notice.definitions_changed(previous.as_ref()) {
                    let snapshot =
                        Http::with_agent(agent.clone()).json(a, "/api/sync/v1/playlists", true)?;
                    if snapshot["server_id"] != a.server || snapshot["library_id"] != a.library {
                        return Err("Library playlist identity changed".into());
                    }
                    let mut documents: Vec<_> = snapshot["documents"]
                        .as_array()
                        .ok_or("Library playlists missing")?
                        .iter()
                        .filter(|d| d["document"]["phone_sync"]["kind"] != "source")
                        .cloned()
                        .collect();
                    if let Some(locked) = snapshot["locked_playlists"].as_array() {
                        documents.extend(locked.iter().filter(|d| d["locked"] == true).cloned());
                    }
                    receive(Update::Documents(PlaylistView {
                        documents,
                        paired_devices: snapshot["paired_devices"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default(),
                        sharing: snapshot["playlist_access"] == true,
                    }));
                } else if previous.as_ref().is_some_and(|p| {
                    p.changes.preparation != notice.changes.preparation
                        || p.changes.analysis != notice.changes.analysis
                }) {
                    receive(Update::Preparation);
                }
                previous = Some(notice);
            }
            data.clear();
            event.clear();
        } else if let Some(value) = text.strip_prefix("event:") {
            event = value.trim_start().into();
        } else if let Some(value) = text.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(value.trim_start());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn a() -> Authority {
        Authority {
            base: "http://example".into(),
            server: "s".into(),
            library: "l".into(),
            password: String::new(),
        }
    }
    fn notice() -> Value {
        serde_json::json!({"version":1,"server_id":"s","library_id":"l","epoch":"e","revision":1,"watch_state":"ready","changes":{"playlists":1,"catalog":2,"preparation":3,"analysis":4,"library":5}})
    }
    #[test]
    fn cancel_interrupts_idle_stream_socket_and_worker_without_server_event() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            sync::mpsc,
            time::Duration,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut authority = a();
        authority.base = format!("http://{}", listener.local_addr().unwrap());
        let (headers_tx, headers_rx) = mpsc::channel();
        let (closed_tx, closed_rx) = mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0; 1];
            while !request.ends_with(b"\r\n\r\n") {
                socket.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap();
            socket.flush().unwrap();
            headers_tx.send(()).unwrap();
            // Deliberately never emit an SSE event, heartbeat, or response-body byte.
            let closed = socket.read(&mut byte).map_or(true, |n| n == 0);
            closed_tx.send(closed).unwrap();
        });
        let cancellation = Cancellation::default();
        let worker_cancel = cancellation.clone();
        let (done_tx, done_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let result = subscribe(&authority, worker_cancel, |_| {
                panic!("Idle server emitted no update")
            });
            done_tx.send(result).unwrap();
        });
        headers_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        cancellation.cancel();
        done_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("cancel must interrupt blocked body read")
            .ok();
        assert!(
            closed_rx.recv_timeout(Duration::from_secs(3)).unwrap(),
            "transport must close, not just detach its worker"
        );
        worker.join().unwrap();
        server.join().unwrap();
    }
    #[test]
    fn cancel_before_subscription_prevents_connection() {
        let cancellation = Cancellation::default();
        cancellation.cancel();
        assert!(cancellation.is_cancelled());
        assert!(
            subscribe(&a(), cancellation, |_| panic!(
                "Cancelled stream updated UI"
            ))
            .is_err()
        );
    }
    #[test]
    fn counters_survive_coalesced_analysis() {
        let first = Notice::read(notice(), &a()).unwrap();
        let mut v = notice();
        v["changes"]["analysis"] = 99.into();
        let next = Notice::read(v.clone(), &a()).unwrap();
        assert!(!next.definitions_changed(Some(&first)));
        v["changes"]["playlists"] = 2.into();
        assert!(
            Notice::read(v, &a())
                .unwrap()
                .definitions_changed(Some(&first))
        );
    }
    #[test]
    fn new_epoch_requires_snapshot_but_unready_never_permits_it() {
        let first = Notice::read(notice(), &a()).unwrap();
        let mut v = notice();
        v["epoch"] = "restarted".into();
        assert!(
            Notice::read(v, &a())
                .unwrap()
                .definitions_changed(Some(&first))
        );
        let mut v = notice();
        v["watch_state"] = "starting".into();
        assert!(Notice::read(v, &a()).is_err());
    }
    #[test]
    fn rejects_missing_counter_and_wrong_authority() {
        let mut v = notice();
        v["changes"].as_object_mut().unwrap().remove("catalog");
        assert!(Notice::read(v, &a()).is_err());
        let mut v = notice();
        v["server_id"] = "other".into();
        assert!(Notice::read(v, &a()).is_err());
    }
}
