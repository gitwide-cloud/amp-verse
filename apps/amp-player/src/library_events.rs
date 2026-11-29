//! Authenticated Library notifications. One stream, no timed requests or reconnect fallback.
use crate::library_assets::{Authority, Http, Source};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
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
pub enum Update {
    Documents(Vec<Value>),
    Preparation,
}
pub fn subscribe(
    a: &Authority,
    cancel: Arc<AtomicBool>,
    mut receive: impl FnMut(Update),
) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .proxy(None)
        .timeout_connect(Some(std::time::Duration::from_secs(5)))
        .build()
        .into();
    let mut response = agent
        .get(format!(
            "{}/api/library/events",
            a.base.trim_end_matches('/')
        ))
        .header("Accept", "text/event-stream")
        .header("x-amp-password", &a.password)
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
        if cancel.load(Ordering::Acquire) {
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
                if cancel.load(Ordering::Acquire) {
                    return Ok(());
                }
                if previous
                    .as_ref()
                    .is_some_and(|p| p.epoch == notice.epoch && notice.revision < p.revision)
                {
                    return Err("Library notification revision moved backwards".into());
                }
                if notice.definitions_changed(previous.as_ref()) {
                    let snapshot = Http::default().json(a, "/api/sync/v1/playlists", true)?;
                    if snapshot["server_id"] != a.server || snapshot["library_id"] != a.library {
                        return Err("Library playlist identity changed".into());
                    }
                    let documents = snapshot["documents"]
                        .as_array()
                        .ok_or("Library playlists missing")?
                        .iter()
                        .filter(|d| d["document"]["phone_sync"]["kind"] != "source")
                        .cloned()
                        .collect();
                    receive(Update::Documents(documents));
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
