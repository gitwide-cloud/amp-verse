//! Event-driven technique decisions. The full transition report (Task 23) can
//! join these records by song IDs and time; this file does not claim audio success.
use crate::transition_styles::Decision;
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, path::PathBuf};

#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub timestamp_ms: u64,
    pub outgoing_id: String,
    pub incoming_id: String,
    pub outgoing: String,
    pub incoming: String,
    pub decision: Decision,
}
#[derive(Default)]
pub struct History {
    records: VecDeque<Record>,
    path: Option<PathBuf>,
    error: Option<String>,
}
impl History {
    pub fn load() -> Self {
        if cfg!(test) {
            return Self::default();
        }
        let path =
            crate::theme::settings_path().map(|p| p.with_file_name("transition-tricks.json"));
        path.map(Self::at).unwrap_or_default()
    }
    fn at(path: PathBuf) -> Self {
        use std::io::Read;
        let mut history = Self {
            path: Some(path.clone()),
            ..Default::default()
        };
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
                return Err("Trick history exceeds its size limit".into());
            }
            serde_json::from_slice::<VecDeque<Record>>(&bytes).map_err(|e| e.to_string())
        })();
        match result {
            Ok(mut records) => {
                while records.len() > 500 {
                    records.pop_front();
                }
                history.records = records;
            }
            Err(e) => history.error = Some(e),
        }
        history
    }
    pub fn record(
        &mut self,
        out: &amp_core::Track,
        next: &amp_core::Track,
        decision: Decision,
    ) -> Result<(), String> {
        self.records.push_back(Record {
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
        });
        while self.records.len() > 500 {
            self.records.pop_front();
        }
        if let Some(error) = &self.error {
            return Err(format!(
                "Trick history was retained without replacement: {error}"
            ));
        }
        if let Some(path) = &self.path {
            amp_core::coordination::atomic_write(path, &self.records)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decisions_survive_restart_and_keep_only_the_last_500() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tricks.json");
        let track = amp_core::Track {
            path: "song.wav".into(),
            title: "Song".into(),
            preparation: Default::default(),
        };
        let mut history = History::default();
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
        history.path = Some(path.clone());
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
        let reloaded = History::at(path);
        assert_eq!(reloaded.records.len(), 500);
        assert_eq!(reloaded.records.front().unwrap().decision.reason, "3");
        assert_eq!(reloaded.records.back().unwrap().decision.reason, "last");
    }
    #[test]
    fn damaged_history_is_reported_and_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tricks.json");
        std::fs::write(&path, b"damaged").unwrap();
        let mut history = History::at(path.clone());
        let track = amp_core::Track {
            path: "song.wav".into(),
            title: "Song".into(),
            preparation: Default::default(),
        };
        assert!(history.record(&track, &track, Decision::default()).is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"damaged");
    }
}
