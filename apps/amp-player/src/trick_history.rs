//! Event-driven technique history. Disk work never runs on the handoff thread.
use crate::transition_styles::Decision;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub timestamp_ms: u64,
    pub outgoing_id: String,
    pub incoming_id: String,
    pub outgoing: String,
    pub incoming: String,
    pub decision: Decision,
}
enum Event {
    Record(Record),
    Flush(mpsc::SyncSender<Result<(), String>>),
}
#[derive(Default)]
pub struct History {
    sender: Option<mpsc::SyncSender<Event>>,
    error: Arc<Mutex<Option<String>>>,
}
impl History {
    pub fn load() -> Self {
        if cfg!(test) {
            return Self::default();
        }
        crate::theme::settings_path()
            .map(|p| Self::at(p.with_file_name("transition-tricks.json")))
            .unwrap_or_default()
    }
    fn at(path: PathBuf) -> Self {
        let (sender, receiver) = mpsc::sync_channel(512);
        let error: Arc<Mutex<Option<String>>> = Arc::default();
        let errors = error.clone();
        std::thread::spawn(move || {
            let mut journal = Journal::read(path);
            let mut last_result = journal.read_error.clone().map_or(Ok(()), Err);
            if let Ok(mut error) = errors.lock() {
                *error = last_result.as_ref().err().cloned();
            }
            while let Ok(first) = receiver.recv() {
                let mut flushes = Vec::new();
                let mut changed = false;
                let mut accept = |event| match event {
                    Event::Record(record) => {
                        journal.records.push_back(record);
                        while journal.records.len() > 500 {
                            journal.records.pop_front();
                        }
                        changed = true;
                    }
                    Event::Flush(done) => flushes.push(done),
                };
                accept(first);
                while let Ok(event) = receiver.try_recv() {
                    accept(event);
                }
                if changed && journal.read_error.is_none() {
                    last_result =
                        amp_core::coordination::atomic_write(&journal.path, &journal.records);
                }
                if let Ok(mut error) = errors.lock() {
                    *error = last_result.as_ref().err().cloned();
                }
                for done in flushes {
                    let _ = done.send(last_result.clone());
                }
            }
        });
        Self {
            sender: Some(sender),
            error,
        }
    }
    pub fn failure(&self) -> Option<String> {
        self.error.lock().ok().and_then(|e| e.clone())
    }
    pub fn record(
        &self,
        out: &amp_core::Track,
        next: &amp_core::Track,
        decision: Decision,
    ) -> Result<(), String> {
        let Some(sender) = &self.sender else {
            return Ok(());
        };
        sender
            .try_send(Event::Record(Record {
                timestamp_ms: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis()
                    .min(u64::MAX as u128) as u64,
                outgoing_id: amp_core::show::song_id(out),
                incoming_id: amp_core::show::song_id(next),
                outgoing: out.title.chars().take(256).collect(),
                incoming: next.title.chars().take(256).collect(),
                decision,
            }))
            .map_err(|_| {
                "Technique history queue is busy; this decision could not be saved".to_string()
            })?;
        self.failure().map_or(Ok(()), Err)
    }
    fn flush(&self) -> Result<(), String> {
        if let Some(sender) = &self.sender {
            let (done, result) = mpsc::sync_channel(1);
            sender
                .try_send(Event::Flush(done))
                .map_err(|_| "Technique history queue is busy")?;
            result
                .recv_timeout(std::time::Duration::from_secs(2))
                .map_err(|_| "Technique history save did not finish")??;
        }
        Ok(())
    }
}
impl Drop for History {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}
struct Journal {
    path: PathBuf,
    records: VecDeque<Record>,
    read_error: Option<String>,
}
impl Journal {
    fn read(path: PathBuf) -> Self {
        use std::io::Read;
        let result = (|| {
            let file = match std::fs::File::open(&path) {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(VecDeque::new()),
                Err(e) => return Err(e.to_string()),
            };
            let mut bytes = Vec::new();
            file.take(8 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > 8 * 1024 * 1024 {
                return Err("Technique history exceeds its size limit".into());
            }
            serde_json::from_slice::<VecDeque<Record>>(&bytes).map_err(|e| e.to_string())
        })();
        match result {
            Ok(mut records) => {
                while records.len() > 500 {
                    records.pop_front();
                }
                Self {
                    path,
                    records,
                    read_error: None,
                }
            }
            Err(error) => Self {
                path,
                records: VecDeque::new(),
                read_error: Some(format!("History retained without replacement: {error}")),
            },
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn track() -> amp_core::Track {
        amp_core::Track {
            path: "song.wav".into(),
            title: "Song".into(),
            preparation: Default::default(),
        }
    }
    #[test]
    fn decisions_survive_restart_and_keep_only_the_last_500() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tricks.json");
        let history = History::at(path.clone());
        let track = track();
        for i in 0..502 {
            history
                .record(
                    &track,
                    &track,
                    Decision {
                        reason: i.to_string(),
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        history
            .record(
                &track,
                &track,
                Decision {
                    reason: "last".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        history.flush().unwrap();
        let journal = Journal::read(path);
        assert_eq!(journal.records.len(), 500);
        assert_eq!(journal.records.front().unwrap().decision.reason, "3");
        assert_eq!(journal.records.back().unwrap().decision.reason, "last");
    }
    #[test]
    fn damaged_history_is_reported_and_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tricks.json");
        std::fs::write(&path, b"damaged").unwrap();
        let history = History::at(path.clone());
        let _ = history.record(&track(), &track(), Decision::default());
        assert!(history.flush().is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"damaged");
    }
    #[test]
    fn recording_uses_bounded_nonblocking_admission() {
        let (sender, _held_receiver) = mpsc::sync_channel(1);
        let mut history = History {
            sender: Some(sender),
            error: Arc::default(),
        };
        history
            .record(&track(), &track(), Decision::default())
            .unwrap();
        assert!(
            history
                .record(&track(), &track(), Decision::default())
                .is_err()
        );
        history.sender = None;
    }
}
