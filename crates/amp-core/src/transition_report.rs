//! Read-only performance evidence. Reports never modify library preparation.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
#[path = "transition_report_store.rs"]
mod store;
pub use store::{ExportFormat, Store, View};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub path: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Candidate {
    pub song: Song,
    /// No numeric musical score exists for a direct request or fixed playlist order.
    pub score: Option<f64>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    RepeatSong,
    BeatsOff,
    BadTiming,
    VolumeJump,
    EnergyJump,
    VocalClash,
}
impl Reason {
    pub fn id(self) -> &'static str {
        match self {
            Self::RepeatSong => "repeat_song",
            Self::BeatsOff => "beats_off",
            Self::BadTiming => "bad_timing",
            Self::VolumeJump => "volume_jump",
            Self::EnergyJump => "energy_jump",
            Self::VocalClash => "vocal_clash",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Flag {
    pub timestamp_ms: u64,
    pub reason: Option<Reason>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Active,
    Completed,
    Cancelled,
}
#[derive(Clone, Debug)]
pub struct End {
    pub phase: Phase,
    pub exit_seconds: Option<f64>,
    pub outgoing_energy: Option<f64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Transition {
    pub id: String,
    pub timestamp_ms: u64,
    pub phase: Phase,
    pub outgoing: Song,
    pub incoming: Song,
    pub style: String,
    pub technique: Option<String>,
    pub technique_reason: String,
    pub skipped_techniques: Vec<(String, String)>,
    /// Public 1–10 scale; unknown measurements remain explicit nulls.
    pub target_energy: Option<f64>,
    pub outgoing_energy: Option<f64>,
    pub incoming_energy: Option<f64>,
    pub exit_seconds: Option<f64>,
    pub entry_seconds: f64,
    pub outgoing_gain_db: Option<f64>,
    pub incoming_gain_db: Option<f64>,
    pub candidates: Vec<Candidate>,
    pub selection_reason: String,
    pub flag: Option<Flag>,
}
impl Transition {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 256
            || self.selection_reason.is_empty()
            || self.selection_reason.len() > 4096
            || self.style.is_empty()
            || self.style.len() > 64
            || self.technique.as_ref().is_some_and(|s| s.len() > 64)
            || self.technique_reason.len() > 4096
            || self.skipped_techniques.len() > 16
            || self
                .skipped_techniques
                .iter()
                .any(|(name, reason)| name.len() > 64 || reason.len() > 1024)
            || self
                .exit_seconds
                .is_some_and(|exit| !exit.is_finite() || exit < 0.)
            || self.phase == Phase::Completed && self.exit_seconds.is_none()
            || !self.entry_seconds.is_finite()
            || self.entry_seconds < 0.
            || [
                self.target_energy,
                self.outgoing_energy,
                self.incoming_energy,
            ]
            .into_iter()
            .flatten()
            .any(|e| !e.is_finite() || !(1. ..=10.).contains(&e))
            || [self.outgoing_gain_db, self.incoming_gain_db]
                .into_iter()
                .flatten()
                .any(|g| !g.is_finite())
            || self.candidates.len() > 20
            || self
                .candidates
                .iter()
                .any(|c| c.score.is_some_and(|score| !score.is_finite()))
        {
            return Err("Transition report contains invalid or unbounded measurements".into());
        }
        for song in std::iter::once(&self.outgoing)
            .chain(std::iter::once(&self.incoming))
            .chain(self.candidates.iter().map(|c| &c.song))
        {
            if song.id.is_empty()
                || song.id.len() > 256
                || song.title.is_empty()
                || song.title.len() > 1024
                || song.path.is_empty()
                || song.path.len() > 4096
                || song.artist.as_ref().is_some_and(|s| s.len() > 1024)
            {
                return Err("Transition song details exceed the report limits".into());
            }
        }
        if serde_json::to_vec(self).map_err(|e| e.to_string())?.len() > 16 * 1024 {
            return Err("Transition report exceeds its per-record size limit".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Journal {
    pub version: u32,
    pub records: VecDeque<Transition>,
}
impl Default for Journal {
    fn default() -> Self {
        Self {
            version: 1,
            records: VecDeque::new(),
        }
    }
}
impl Journal {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 || self.records.len() > 500 {
            return Err("Unsupported or oversized transition report".into());
        }
        let mut ids = std::collections::HashSet::new();
        for record in &self.records {
            record.validate()?;
            if !ids.insert(&record.id) {
                return Err("Duplicate transition report identity".into());
            }
        }
        Ok(())
    }
    pub fn record(&mut self, record: Transition) -> Result<(), String> {
        record.validate()?;
        if self.records.iter().any(|r| r.id == record.id) {
            return Err("This transition was already recorded".into());
        }
        self.records.push_back(record);
        while self.records.len() > 500 {
            self.records.pop_front();
        }
        Ok(())
    }
    pub fn flag(
        &mut self,
        id: &str,
        reason: Option<Reason>,
        timestamp_ms: u64,
    ) -> Result<(), String> {
        let record = self
            .records
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or("That transition is no longer in the report")?;
        let mut proposed = record.clone();
        proposed.flag = Some(Flag {
            timestamp_ms,
            reason,
        });
        proposed.validate()?;
        *record = proposed;
        Ok(())
    }
    pub fn end(&mut self, id: &str, end: End) -> Result<(), String> {
        let record = self
            .records
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or("That transition is no longer in the report")?;
        if record.phase != Phase::Active || end.phase == Phase::Active {
            return Err("Transition completion does not match its current state".into());
        }
        let mut proposed = record.clone();
        proposed.phase = end.phase;
        proposed.exit_seconds = end.exit_seconds;
        proposed.outgoing_energy = end.outgoing_energy;
        proposed.validate()?;
        *record = proposed;
        Ok(())
    }
    pub fn flagged_json(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        serde_json::to_vec_pretty(
            &self
                .records
                .iter()
                .filter(|r| r.flag.is_some())
                .collect::<Vec<_>>(),
        )
        .map_err(|e| e.to_string())
    }
    pub fn flagged_csv(&self) -> Result<String, String> {
        self.validate()?;
        let mut csv = String::from(
            "id,time_ms,phase,outgoing_id,outgoing_title,outgoing_artist,outgoing_path,incoming_id,incoming_title,incoming_artist,incoming_path,style,technique,technique_reason,skipped_techniques,target_energy,outgoing_energy,incoming_energy,exit_seconds,entry_seconds,outgoing_gain_db,incoming_gain_db,candidates,selection_reason,flag_reason,flagged_ms\r\n",
        );
        for record in self.records.iter().filter(|r| r.flag.is_some()) {
            let flag = record.flag.as_ref().ok_or("Missing transition flag")?;
            let number = |value: Option<f64>| value.map(|v| v.to_string()).unwrap_or_default();
            let fields = vec![
                csv_text(record.id.clone()),
                record.timestamp_ms.to_string(),
                match record.phase {
                    Phase::Active => "active",
                    Phase::Completed => "completed",
                    Phase::Cancelled => "cancelled",
                }
                .into(),
                csv_text(record.outgoing.id.clone()),
                csv_text(record.outgoing.title.clone()),
                csv_text(record.outgoing.artist.clone().unwrap_or_default()),
                csv_text(record.outgoing.path.clone()),
                csv_text(record.incoming.id.clone()),
                csv_text(record.incoming.title.clone()),
                csv_text(record.incoming.artist.clone().unwrap_or_default()),
                csv_text(record.incoming.path.clone()),
                csv_text(record.style.clone()),
                csv_text(record.technique.clone().unwrap_or_default()),
                csv_text(record.technique_reason.clone()),
                serde_json::to_string(&record.skipped_techniques).map_err(|e| e.to_string())?,
                number(record.target_energy),
                number(record.outgoing_energy),
                number(record.incoming_energy),
                number(record.exit_seconds),
                record.entry_seconds.to_string(),
                number(record.outgoing_gain_db),
                number(record.incoming_gain_db),
                serde_json::to_string(&record.candidates).map_err(|e| e.to_string())?,
                csv_text(record.selection_reason.clone()),
                flag.reason.map(|r| r.id().to_owned()).unwrap_or_default(),
                flag.timestamp_ms.to_string(),
            ];
            csv.push_str(
                &fields
                    .into_iter()
                    .map(|s| format!("\"{}\"", s.replace('"', "\"\"")))
                    .collect::<Vec<_>>()
                    .join(","),
            );
            csv.push_str("\r\n");
        }
        Ok(csv)
    }
}

// Only text fields use this guard: negative numeric gain must remain numeric.
fn csv_text(value: String) -> String {
    if value.starts_with(['\t', '\r', '\n']) || value.trim_start().starts_with(['=', '+', '-', '@'])
    {
        format!("'{value}")
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn transition(index: usize) -> Transition {
        let song = Song {
            id: format!("song-{index}"),
            title: format!("Song {index}"),
            artist: Some("Artist".into()),
            path: format!("Artist/song-{index}.mp3"),
        };
        Transition {
            id: format!("mix-{index}"),
            timestamp_ms: index as u64,
            phase: Phase::Completed,
            outgoing: song.clone(),
            incoming: Song {
                id: format!("next-{index}"),
                ..song
            },
            style: "hype".into(),
            technique: Some("filter".into()),
            technique_reason: "Time-based filter chosen".into(),
            skipped_techniques: vec![],
            target_energy: Some(8.),
            outgoing_energy: Some(7.),
            incoming_energy: Some(8.),
            exit_seconds: Some(120.),
            entry_seconds: 32.,
            outgoing_gain_db: Some(-2.),
            incoming_gain_db: Some(1.),
            candidates: vec![],
            selection_reason: "Closest prepared entry energy".into(),
            flag: None,
        }
    }
    #[test]
    fn csv_keeps_text_literal_without_changing_history_or_numeric_gain() {
        for title in [
            "=1+1",
            "+title",
            "-12",
            "@title",
            "  =1+1",
            "\u{a0}=1+1",
            "\tTitle",
            "\rTitle",
            "\nTitle",
        ] {
            let mut record = transition(0);
            record.outgoing.title = title.into();
            record.incoming.artist = Some(title.into());
            record.selection_reason = title.into();
            let mut journal = Journal::default();
            journal.record(record).unwrap();
            journal.flag("mix-0", None, 1).unwrap();
            let before = journal.flagged_json().unwrap();
            let csv = journal.flagged_csv().unwrap();
            let literal = format!("\"'{}\"", title.replace('"', "\"\""));
            assert!(csv.matches(&literal).count() >= 3, "{title:?}");
            assert!(csv.contains("\"-2\""));
            assert!(!csv.contains("\"'-2\""));
            assert_eq!(journal.flagged_json().unwrap(), before);
            assert_eq!(journal.records[0].outgoing.title, title);
        }
    }
    #[test]
    fn csv_preserves_ordinary_text_and_escapes_quotes_and_commas() {
        let mut record = transition(0);
        record.outgoing.title = "Song, \"quoted\"\nnext line".into();
        let mut journal = Journal::default();
        journal.record(record).unwrap();
        journal.flag("mix-0", None, 1).unwrap();
        assert!(
            journal
                .flagged_csv()
                .unwrap()
                .contains("\"Song, \"\"quoted\"\"\nnext line\"")
        );
    }
    #[test]
    fn explicit_download_reads_flags_in_event_order_without_an_export_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("history.json"));
        for index in 0..10 {
            store.record(transition(index)).unwrap();
        }
        store
            .flag("mix-2".into(), Some(Reason::BeatsOff), 20)
            .unwrap();
        store.flag("mix-9".into(), None, 30).unwrap();
        let bytes = store.flagged_bytes(ExportFormat::Json).unwrap();
        let exported: Vec<Transition> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(exported.len(), 2);
        assert_eq!(exported[0].id, "mix-2");
        assert_eq!(exported[1].id, "mix-9");
        assert_eq!(
            String::from_utf8(store.flagged_bytes(ExportFormat::Csv).unwrap())
                .unwrap()
                .lines()
                .count(),
            3
        );
        assert!(!dir.path().join("flagged-mixes.json").exists());
    }
    #[test]
    fn damaged_history_download_returns_error_without_replacing_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        std::fs::write(&path, b"damaged history").unwrap();
        let store = Store::at(path.clone());
        assert!(store.flagged_bytes(ExportFormat::Json).is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"damaged history");
    }
    #[test]
    fn flag_during_active_mix_survives_completion_and_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let store = Store::at(path.clone());
        for index in 0..2 {
            let mut report = transition(index);
            report.phase = Phase::Active;
            report.exit_seconds = None;
            store.record(report).unwrap();
            store
                .flag_last(Some(Reason::BadTiming), 50 + index as u64)
                .unwrap();
            store
                .end(
                    format!("mix-{index}"),
                    End {
                        phase: if index == 0 {
                            Phase::Completed
                        } else {
                            Phase::Cancelled
                        },
                        exit_seconds: Some(123.5),
                        outgoing_energy: Some(6.5),
                    },
                )
                .unwrap();
        }
        store.flush().unwrap();
        let restored: Journal = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored.records.len(), 2);
        assert_eq!(restored.records[0].phase, Phase::Completed);
        assert_eq!(restored.records[1].phase, Phase::Cancelled);
        for report in restored.records {
            assert_eq!(report.flag.unwrap().reason, Some(Reason::BadTiming));
            assert_eq!(report.exit_seconds, Some(123.5));
            assert_eq!(report.outgoing_energy, Some(6.5));
        }
    }
    #[test]
    fn ten_transitions_two_flags_survive_restart_and_export_only_the_two() {
        let mut journal = Journal::default();
        for i in 0..10 {
            journal.record(transition(i)).unwrap();
        }
        journal.flag("mix-3", Some(Reason::BadTiming), 20).unwrap();
        journal.flag("mix-8", None, 21).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("transitions.json");
        crate::coordination::atomic_write(&path, &journal).unwrap();
        let restored: Journal = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        restored.validate().unwrap();
        let exported: Vec<Transition> =
            serde_json::from_slice(&restored.flagged_json().unwrap()).unwrap();
        assert_eq!(
            exported.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            vec!["mix-3", "mix-8"]
        );
        assert_eq!(restored.flagged_csv().unwrap().lines().count(), 3);
        assert_eq!(restored.records.len(), 10);
    }
    #[test]
    fn retention_and_flags_do_not_modify_song_data_or_duplicate_records() {
        let mut journal = Journal::default();
        for i in 0..503 {
            journal.record(transition(i)).unwrap();
        }
        assert_eq!(journal.records.len(), 500);
        assert_eq!(journal.records[0].id, "mix-3");
        let before = journal.records.back().unwrap().incoming.clone();
        journal
            .flag("mix-502", Some(Reason::RepeatSong), 1000)
            .unwrap();
        journal
            .flag("mix-502", Some(Reason::VocalClash), 1001)
            .unwrap();
        assert_eq!(journal.records.back().unwrap().incoming, before);
        assert!(journal.record(transition(502)).is_err());
        assert!(journal.flag("mix-0", None, 1002).is_err());
    }
    #[test]
    fn background_store_exports_flags_and_retains_them_on_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let json = dir.path().join("flagged.json");
        let csv = dir.path().join("flagged.csv");
        let store = Store::at(path.clone());
        for i in 0..10 {
            store.record(transition(i)).unwrap();
        }
        store
            .flag("mix-2".into(), Some(Reason::BeatsOff), 20)
            .unwrap();
        store.flag("mix-7".into(), None, 21).unwrap();
        store.export(json.clone(), ExportFormat::Json).unwrap();
        store.export(csv.clone(), ExportFormat::Csv).unwrap();
        store.flush().unwrap();
        assert_eq!(store.view().unwrap().flagged_count, 2);
        let records: Vec<Transition> =
            serde_json::from_slice(&std::fs::read(json).unwrap()).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(std::fs::read_to_string(csv).unwrap().lines().count(), 3);
        drop(store);
        let reopened = Store::at(path);
        reopened.flush().unwrap();
        let state = reopened.view().unwrap();
        assert_eq!(state.count, 10);
        assert_eq!(state.flagged_count, 2);
    }
    #[test]
    fn damaged_history_and_failed_flags_are_never_silently_replaced_or_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        std::fs::write(&path, b"damaged").unwrap();
        {
            let store = Store::at(path.clone());
            store.record(transition(0)).unwrap();
            assert!(store.flush().is_err());
        }
        assert_eq!(std::fs::read(&path).unwrap(), b"damaged");
        let store = Store::at(dir.path().join("valid.json"));
        store.flag("missing".into(), None, 1).unwrap();
        store.record(transition(0)).unwrap();
        assert!(store.flush().is_err());
        assert!(store.view().unwrap().error.is_some());
    }
    #[test]
    fn export_cannot_replace_history_and_registration_delivers_current_state() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let store = Store::at(path.clone());
        store.record(transition(0)).unwrap();
        store.flush().unwrap();
        let notifications = Arc::new(AtomicUsize::new(0));
        let calls = notifications.clone();
        store
            .set_wake(move || {
                calls.fetch_add(1, Ordering::SeqCst);
            })
            .unwrap();
        assert_eq!(notifications.load(Ordering::SeqCst), 1);
        store
            .export(
                dir.path().join(".").join("history.json"),
                ExportFormat::Json,
            )
            .unwrap();
        assert!(store.flush().is_err());
        store.dismiss_errors().unwrap();
        store.flush().unwrap();
        store
            .export(
                std::path::PathBuf::from(format!("{}.lock", path.display())),
                ExportFormat::Json,
            )
            .unwrap();
        assert!(store.flush().is_err());
        let retained: Journal = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        retained.validate().unwrap();
        assert_eq!(retained.records.len(), 1);
    }
    #[test]
    #[cfg(unix)]
    fn journal_symlink_alias_uses_the_same_ownership_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let first = Store::at(path.clone());
        first.record(transition(0)).unwrap();
        first.flush().unwrap();
        let alias = dir.path().join("alias.json");
        std::os::unix::fs::symlink(&path, &alias).unwrap();
        let second = Store::at(alias);
        assert!(second.flush().is_err());
        first.record(transition(1)).unwrap();
        first.flush().unwrap();
        let saved: Journal = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(saved.records.len(), 2);
    }
    #[test]
    fn later_success_cannot_hide_a_failed_record_and_flush_retries_dirty_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let store = Store::at(path.clone());
        store.record(transition(0)).unwrap();
        store.flush().unwrap();
        store.record(transition(0)).unwrap();
        store.flag("mix-0".into(), None, 10).unwrap();
        assert!(store.flush().is_err());
        store.dismiss_errors().unwrap();
        store.flush().unwrap();
        let backup = dir.path().join("before.json");
        std::fs::rename(&path, &backup).unwrap();
        std::fs::create_dir(&path).unwrap();
        store.record(transition(1)).unwrap();
        assert!(store.flush().is_err());
        std::fs::remove_dir(&path).unwrap();
        store.flush().unwrap();
        let saved: Journal = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(saved.records.len(), 2);
        saved.validate().unwrap();
        let old: Journal = serde_json::from_slice(&std::fs::read(backup).unwrap()).unwrap();
        assert_eq!(old.records.len(), 1);
    }
    #[test]
    fn oversized_flag_is_rejected_without_making_the_journal_unreadable() {
        let mut report = transition(0);
        report.outgoing.path = "a".repeat(4096);
        report.incoming.path = "b".repeat(4096);
        report.outgoing.title = "a".repeat(1024);
        report.incoming.title = "b".repeat(1024);
        report.outgoing.artist = Some("a".repeat(1024));
        report.incoming.artist = Some("b".repeat(1024));
        report.selection_reason = "x".repeat(1000);
        report.candidates.push(Candidate {
            song: Song {
                id: "candidate".into(),
                title: "Candidate".into(),
                artist: None,
                path: "x".into(),
            },
            score: Some(0.5),
        });
        let size = serde_json::to_vec(&report).unwrap().len();
        assert!(size < 16380);
        let length = 16380 - size + 1;
        assert!(length <= 4096);
        report.candidates[0].song.path = "x".repeat(length);
        let mut journal = Journal::default();
        journal.record(report).unwrap();
        assert!(
            journal
                .flag("mix-0", Some(Reason::VocalClash), u64::MAX)
                .is_err()
        );
        assert!(journal.records[0].flag.is_none());
        journal.validate().unwrap();
    }
}
