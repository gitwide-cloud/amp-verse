//! Public Cast status: one cancellable subscription, identity checked, no polling or retry.
use crate::library_events::Cancellation;
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub struct Latest<T> {
    value: Mutex<Option<T>>,
    queued: AtomicBool,
}
impl<T> Default for Latest<T> {
    fn default() -> Self {
        Self {
            value: Mutex::new(None),
            queued: AtomicBool::new(false),
        }
    }
}
impl<T> Latest<T> {
    pub fn publish(&self, value: T) -> bool {
        let mut slot = self.value.lock().unwrap();
        *slot = Some(value);
        !self.queued.swap(true, Ordering::AcqRel)
    }
    pub fn merge(&self, value: T, combine: impl FnOnce(T, T) -> T) -> bool {
        let mut slot = self.value.lock().unwrap();
        *slot = Some(match slot.take() {
            Some(previous) => combine(previous, value),
            None => value,
        });
        !self.queued.swap(true, Ordering::AcqRel)
    }
    pub fn take(&self) -> Option<T> {
        let mut slot = self.value.lock().unwrap();
        self.queued.store(false, Ordering::Release);
        slot.take()
    }
}
struct Cursor {
    server: String,
    station: String,
    epoch: Option<String>,
    revision: u64,
    status_revision: Option<u64>,
}
impl Cursor {
    fn accept(&mut self, event: &str, value: Value) -> Result<Option<(Value, bool)>, String> {
        if value["version"] != 1
            || value["server_id"] != self.server
            || value["station_id"] != self.station
        {
            return Err("The selected server changed. Connect again.".into());
        }
        let epoch = value["epoch"]
            .as_str()
            .filter(|v| !v.is_empty() && v.len() <= 128)
            .ok_or("The server sent an incomplete playback update.")?;
        let revision = value["revision"]
            .as_u64()
            .ok_or("The server sent an incomplete playback update.")?;
        if let Some(old) = &self.epoch {
            if event != "changed" || old != epoch || revision < self.revision {
                return Err(
                    "The server restarted or the connection changed. Connect again.".into(),
                );
            }
            if revision == self.revision {
                return Ok(None);
            }
        } else if event != "ready" {
            return Err("The server did not send its playback status.".into());
        }
        let counter = value["changes"]["status"]
            .as_u64()
            .ok_or("The server sent an incomplete playback update.")?;
        let metadata = self.status_revision != Some(counter);
        self.epoch = Some(epoch.into());
        self.revision = revision;
        if !metadata {
            return Ok(None);
        }
        let status = value["status"].clone();
        if status["server_id"] != self.server || status["station_id"] != self.station {
            return Err("The selected server changed. Connect again.".into());
        }
        self.status_revision = Some(counter);
        Ok(Some((status, metadata)))
    }
}
pub struct Subscription {
    cancel: Cancellation,
}
impl Drop for Subscription {
    fn drop(&mut self) {
        self.cancel.cancel()
    }
}
impl Subscription {
    pub fn start(
        base: String,
        server: String,
        station: String,
        receive: impl Fn(Result<(Value, bool), String>) + Send + 'static,
    ) -> Self {
        Self::start_with_presence(base, server, station, receive, |_| {})
    }

    pub fn start_with_presence(
        base: String,
        server: String,
        station: String,
        receive: impl Fn(Result<(Value, bool), String>) + Send + 'static,
        presence: impl Fn(u64) + Send + 'static,
    ) -> Self {
        let cancel = Cancellation::default();
        let pending = cancel.clone();
        std::thread::spawn(move || {
            let result = stream(&base, &server, &station, &pending, &receive, &presence);
            if !pending.is_cancelled()
                && let Err(error) = result
            {
                receive(Err(error));
            }
        });
        Self { cancel }
    }
}
fn stream(
    base: &str,
    server: &str,
    station: &str,
    cancel: &Cancellation,
    receive: &impl Fn(Result<(Value, bool), String>),
    presence: &impl Fn(u64),
) -> Result<(), String> {
    if cancel.is_cancelled() {
        return Ok(());
    }
    let mut response = cancel
        .agent()
        .get(format!("{base}/api/status/events"))
        .header("Accept", "text/event-stream")
        .call()
        .map_err(|e| format!("Could not get playback updates: {e}"))?;
    if !response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/event-stream"))
    {
        return Err("Update this server to receive live status".into());
    }
    let mut reader = BufReader::new(response.body_mut().as_reader());
    let mut event = String::new();
    let mut data = String::new();
    let mut line = String::new();
    let mut cursor = Cursor {
        server: server.into(),
        station: station.into(),
        epoch: None,
        revision: 0,
        status_revision: None,
    };
    let mut presence_revision = None;
    loop {
        if cancel.is_cancelled() {
            return Ok(());
        }
        line.clear();
        if reader
            .by_ref()
            .take(524289)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?
            == 0
        {
            return Err("The server disconnected. Connect again when it is available.".into());
        }
        if line.len() > 524288 || data.len() > 524288 {
            return Err("The server sent too much playback data.".into());
        }
        let text = line.trim_end_matches(['\r', '\n']);
        if text.is_empty() {
            if !data.is_empty() {
                let frame: Value =
                    serde_json::from_str(&data).map_err(|error| error.to_string())?;
                let next_presence = frame["changes"]["presence"].as_u64();
                let previous = cursor.revision;
                let initial = cursor.epoch.is_none();
                let status = cursor.accept(&event, frame)?;
                if !cancel.is_cancelled() {
                    if let Some(status) = status {
                        receive(Ok(status));
                    }
                    if (initial || cursor.revision != previous)
                        && next_presence != presence_revision
                        && let Some(revision) = next_presence
                    {
                        presence_revision = next_presence;
                        presence(revision);
                    }
                }
            }
            event.clear();
            data.clear();
        } else if let Some(value) = text.strip_prefix("event:") {
            event = value.trim_start().into();
        } else if let Some(value) = text.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n')
            }
            data.push_str(value.trim_start());
        } else if !text.starts_with(':') && !text.starts_with("id:") {
            return Err("This playback update uses an unsupported format.".into());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn frame(revision: u64, status: u64) -> Value {
        json!({"version":1,"server_id":"office","station_id":"radio","epoch":"session","revision":revision,"changes":{"status":status},"status":{"server_id":"office","station_id":"radio","library_id":null}})
    }
    fn cursor() -> Cursor {
        Cursor {
            server: "office".into(),
            station: "radio".into(),
            epoch: None,
            revision: 0,
            status_revision: None,
        }
    }
    #[test]
    fn ready_then_actual_changes_skip_duplicate_and_task_only_metadata_fetch() {
        let mut cursor = cursor();
        assert!(cursor.accept("ready", frame(1, 0)).unwrap().unwrap().1);
        let mut task = frame(2, 0);
        task.as_object_mut().unwrap().remove("status");
        assert!(cursor.accept("changed", task).unwrap().is_none());
        assert!(cursor.accept("changed", frame(3, 1)).unwrap().unwrap().1);
        assert!(cursor.accept("changed", frame(3, 1)).unwrap().is_none());
    }
    #[test]
    fn different_host_or_restarted_session_never_takes_over() {
        let mut cursor = cursor();
        cursor.accept("ready", frame(1, 0)).unwrap();
        let mut replacement = frame(2, 1);
        replacement["server_id"] = json!("other");
        assert!(cursor.accept("changed", replacement).is_err());
        let mut restart = frame(2, 1);
        restart["epoch"] = json!("restarted");
        assert!(cursor.accept("changed", restart).is_err());
    }
    #[test]
    fn minimized_views_keep_only_latest_state_instead_of_an_unbounded_queue() {
        let state = Latest::default();
        let mut wakes = 0;
        for value in 0..10000 {
            if state.publish(value) {
                wakes += 1
            }
        }
        assert_eq!(wakes, 1);
        assert_eq!(state.take(), Some(9999));
        assert!(state.publish(10000));
        assert_eq!(state.take(), Some(10000));
    }
    #[test]
    fn coalescing_keeps_metadata_invalidation() {
        let state = Latest::default();
        assert!(state.merge((1, true), |(_, old), (next, new)| (next, old || new)));
        assert!(!state.merge((2, false), |(_, old), (next, new)| (next, old || new)));
        assert_eq!(state.take(), Some((2, true)));
    }
    #[test]
    fn public_subscription_uses_one_request_and_cancels_an_idle_socket() {
        use std::{io::Write, net::TcpListener, sync::mpsc, time::Duration};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (requests, request_rx) = mpsc::channel();
        let (closed, closed_rx) = mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(socket.try_clone().unwrap());
            let mut request = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                request.push_str(&line);
            }
            requests.send(request).unwrap();
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\nevent: ready\ndata: {}\n\nevent: changed\ndata: {}\n\n",frame(1,0),frame(2,1)).unwrap();
            socket.flush().unwrap();
            let mut byte = [0];
            let result = reader.read(&mut byte);
            closed
                .send(match result {
                    Ok(n) => n == 0,
                    Err(error) => !matches!(
                        error.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ),
                })
                .unwrap();
            listener.set_nonblocking(true).unwrap();
            assert!(
                listener.accept().is_err(),
                "No idle polling/retry requests permitted"
            );
        });
        let (events, event_rx) = mpsc::channel();
        let subscription =
            Subscription::start(base, "office".into(), "radio".into(), move |event| {
                let _ = events.send(event);
            });
        let request = request_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(request.starts_with("GET /api/status/events HTTP/1.1"));
        assert!(!request.to_lowercase().contains("password"));
        assert!(
            event_rx
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap()
                .1
        );
        assert!(
            event_rx
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap()
                .1
        );
        assert!(event_rx.recv_timeout(Duration::from_millis(100)).is_err());
        drop(subscription);
        assert!(closed_rx.recv_timeout(Duration::from_secs(6)).unwrap());
        server.join().unwrap();
    }
}
