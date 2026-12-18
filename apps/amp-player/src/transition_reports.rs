//! Mix evidence and controls live outside the transport/render implementation.
use super::*;
use amp_core::show::{self, Style};
use amp_core::transition_report::{
    Candidate, End, ExportFormat, Phase, Reason, Song, Store, Transition, View,
};
use serde_json::json;

#[derive(Default)]
struct Selection {
    chosen: Option<(PathBuf, u64, String)>,
    candidates: Vec<Candidate>,
    target: Option<f64>,
    reason: String,
}
struct Pending {
    outgoing: usize,
    incoming: usize,
    record: Transition,
    attempted: bool,
    published: bool,
}
enum Terminal {
    Record(Box<Transition>),
    End(String, End),
}
pub struct Reports {
    enabled: bool,
    store: Option<Store>,
    context: Option<egui::Context>,
    pending: Option<Pending>,
    terminal: std::collections::VecDeque<Terminal>,
    selection: Selection,
    open: bool,
    picker: Option<mpsc::Receiver<Option<(PathBuf, ExportFormat)>>>,
    message: String,
    /// Counts "Energy jump" flags so the playing playlist can learn from them.
    pub energy_jump_flags: u32,
}
impl Default for Reports {
    fn default() -> Self {
        Self {
            enabled: !cfg!(test),
            store: None,
            context: None,
            pending: None,
            terminal: Default::default(),
            selection: Default::default(),
            open: false,
            picker: None,
            message: String::new(),
            energy_jump_flags: 0,
        }
    }
}
impl Reports {
    pub fn attach(&mut self, ctx: &egui::Context) {
        if self.context.is_none() {
            self.context = Some(ctx.clone());
            if let Some(store) = &self.store {
                let context = ctx.clone();
                if let Err(e) = store.set_wake(move || context.request_repaint()) {
                    self.message = e;
                }
            }
        }
        self.send_terminal_updates();
        if let Some(result) = self.picker.as_ref().and_then(|r| r.try_recv().ok()) {
            self.picker = None;
            if let Some((path, format)) = result {
                let result = self.export(path, format);
                self.result(result, "");
            }
        }
    }
    fn ensure(&mut self) -> Result<&Store, String> {
        if !self.enabled {
            return Err("Mix reports are disabled in this test".into());
        }
        if self.store.is_none() {
            let path = crate::theme::settings_path()
                .ok_or("A settings folder is needed to save mix reports")?
                .with_file_name("transition-reports.json");
            let store = Store::at(path);
            if let Some(context) = self.context.clone() {
                store.set_wake(move || context.request_repaint())?;
            }
            self.store = Some(store);
        }
        self.store
            .as_ref()
            .ok_or("Mix report storage is unavailable".into())
    }
    fn result(&mut self, result: Result<(), String>, message: &str) {
        self.message = match result {
            Ok(()) => message.into(),
            Err(error) => error,
        };
    }
    // Worker acknowledgements wake the UI. Retain terminal updates across queue
    // backpressure; no timer, disk access, blocking send or transport retry.
    fn send_terminal_updates(&mut self) {
        while let Some(update) = self.terminal.pop_front() {
            let result = self.ensure().and_then(|store| match &update {
                Terminal::Record(record) => store.record((**record).clone()),
                Terminal::End(id, end) => store.end(id.clone(), end.clone()),
            });
            if let Err(error) = result {
                self.terminal.push_front(update);
                self.message = error;
                break;
            }
        }
    }
    fn queue_terminal(&mut self, update: Terminal) {
        self.terminal.push_back(update);
        // One terminal update per mix, with the same retention as the journal.
        while self.terminal.len() > 500 {
            self.terminal.pop_front();
        }
        self.send_terminal_updates();
    }
    pub fn failure(&self) -> Option<String> {
        self.store.as_ref().and_then(|s| match s.view() {
            Ok(view) => view.error,
            Err(error) => Some(error),
        })
    }
    pub fn flag_last(&mut self, reason: Option<Reason>) -> Result<(), String> {
        let now = amp_core::coordination::now()?;
        self.ensure()?.flag_last(reason, now)
    }
    pub fn export(&mut self, path: PathBuf, format: ExportFormat) -> Result<(), String> {
        self.ensure()?.export(path, format)
    }
    #[cfg(test)]
    pub(super) fn at(path: PathBuf) -> Self {
        Self {
            enabled: true,
            store: Some(Store::at(path)),
            ..Self::default()
        }
    }
    #[cfg(test)]
    pub(super) fn flush_for_test(&mut self) {
        self.send_terminal_updates();
        self.store.as_ref().unwrap().flush().unwrap();
    }
    pub fn snapshot(&self) -> serde_json::Value {
        match self.store.as_ref().map(Store::view) {
            Some(Ok(v)) => {
                json!({"ready":v.ready,"count":v.count,"flagged_count":v.flagged_count,"last_id":v.last_id,"outgoing":v.outgoing,"incoming":v.incoming,"flagged":v.flagged,"error":v.error})
            }
            Some(Err(error)) => json!({"ready":false,"error":error}),
            None => json!({"ready":false,"count":0,"flagged_count":0}),
        }
    }
    pub fn button(&mut self, ui: &mut egui::Ui) {
        self.attach(ui.ctx());
        let view = if self.enabled {
            match self.ensure().and_then(Store::view) {
                Ok(v) => v,
                Err(error) => {
                    self.message = error;
                    View::default()
                }
            }
        } else {
            View::default()
        };
        let response = ui.add_enabled(
            view.last_id.is_some(),
            egui::Button::new(if view.flagged {
                "Flagged"
            } else {
                "Flag last mix"
            }),
        );
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique("mix-report-flag-button"), response.rect)
        });
        if response.clicked() {
            let result = self.flag_last(None);
            self.result(result, "");
        }
        response.context_menu(|ui| {
            for (reason, label) in [
                (Reason::RepeatSong, "Repeat song"),
                (Reason::BeatsOff, "Beats off"),
                (Reason::BadTiming, "Bad timing"),
                (Reason::VolumeJump, "Volume jump"),
                (Reason::EnergyJump, "Energy jump"),
                (Reason::VocalClash, "Vocal clash"),
            ] {
                if ui.button(label).clicked() {
                    let result = self.flag_last(Some(reason));
                    if result.is_ok() && reason == Reason::EnergyJump {
                        self.energy_jump_flags = self.energy_jump_flags.wrapping_add(1);
                    }
                    self.result(result, "");
                    ui.close();
                }
            }
        });
    }
    pub fn open(&mut self) {
        self.open = true;
    }
    fn choose_export(&mut self, format: ExportFormat, ctx: &egui::Context) {
        if self.picker.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        let context = ctx.clone();
        let worker = std::thread::Builder::new()
            .name("mix-report-export".into())
            .spawn(move || {
                let extension = match format {
                    ExportFormat::Json => "json",
                    ExportFormat::Csv => "csv",
                };
                let path = rfd::FileDialog::new()
                    .add_filter("Mix report", &[extension])
                    .set_file_name(format!("amp-verse-flagged-mixes.{extension}"))
                    .save_file();
                let _ = sender.send(path.map(|p| (p, format)));
                context.request_repaint();
            });
        match worker {
            Ok(_) => self.picker = Some(receiver),
            Err(error) => self.message = format!("Could not open export chooser: {error}"),
        }
    }
    pub fn window(&mut self, ctx: &egui::Context) {
        self.attach(ctx);
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Mix reports")
            .open(&mut open)
            .default_width(460.)
            .show(ctx, |ui| {
                let view = match self.ensure().and_then(Store::view) {
                    Ok(v) => v,
                    Err(error) => {
                        ui.label(error);
                        return;
                    }
                };
                ui.label(format!(
                    "{} mixes saved · {} flagged",
                    view.count, view.flagged_count
                ));
                if !self.terminal.is_empty() {
                    ui.label(format!(
                        "{} mix completion updates waiting to save",
                        self.terminal.len()
                    ));
                }
                if view.last_id.is_some() {
                    ui.label(format!("Last mix: {} → {}", view.outgoing, view.incoming));
                }
                ui.weak("Flag a rough mix when you hear it. Export the flagged mixes for review.");
                self.button(ui);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            view.flagged_count > 0 && self.picker.is_none(),
                            egui::Button::new("Export JSON…"),
                        )
                        .clicked()
                    {
                        self.choose_export(ExportFormat::Json, ctx);
                    }
                    if ui
                        .add_enabled(
                            view.flagged_count > 0 && self.picker.is_none(),
                            egui::Button::new("Export CSV…"),
                        )
                        .clicked()
                    {
                        self.choose_export(ExportFormat::Csv, ctx);
                    }
                });
                if let Some(path) = view.exported {
                    ui.label(format!(
                        "Saved {}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ));
                }
                if let Some(error) = view.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                    if ui.button("Dismiss report error").clicked() {
                        let result = self.ensure().and_then(Store::dismiss_errors);
                        self.result(result, "");
                    }
                }
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
            });
        self.open = open;
    }
}
fn song(root: &std::path::Path, track: &amp_core::Track) -> Song {
    let p = &track.preparation;
    let artist = p
        .extensions
        .get("artist")
        .or_else(|| p.extensions.get("embedded_tags")?.get("TrackArtist"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned);
    Song {
        id: show::song_id(track),
        title: track.title.clone(),
        artist,
        // Evidence only: never open files while selecting or handing off a mix.
        path: root.join(&track.path).to_string_lossy().into_owned(),
    }
}

impl Player {
    pub(super) fn remember_transition_selection(
        &mut self,
        index: usize,
        target: Option<f64>,
        reason: &str,
    ) {
        let Some(library) = &self.library else {
            return;
        };
        let mut candidates: Vec<_> = self
            .run
            .smart_cycle_scores()
            .iter()
            .take(8)
            .filter_map(|(score, index)| {
                library.tracks.get(*index).map(|track| Candidate {
                    song: song(&self.root, track),
                    score: Some(*score),
                })
            })
            .collect();
        if let Some(track) = library.tracks.get(index)
            && !candidates.iter().any(|c| c.song.id == show::song_id(track))
        {
            candidates.push(Candidate {
                song: song(&self.root, track),
                score: None,
            });
        }
        self.reports.selection = Selection {
            chosen: library.tracks.get(index).map(|track| {
                (
                    self.root.clone(),
                    self.library_generation,
                    show::song_id(track),
                )
            }),
            candidates,
            target,
            reason: reason.into(),
        };
    }
    pub(super) fn stage_transition_report(
        &mut self,
        outgoing: usize,
        incoming: usize,
        decision: &crate::transition_styles::Decision,
    ) {
        if !self.reports.enabled {
            return;
        }
        self.end_transition_report(None, Phase::Cancelled);
        let Some((out, next)) = self
            .loaded_track(outgoing)
            .cloned()
            .zip(self.loaded_track(incoming).cloned())
        else {
            return;
        };
        let Some(audio) = self.audio.as_ref() else {
            return;
        };
        let requested = self.run.requests.contains(&show::song_id(&next));
        let regular = self.run.has_regular_playlist();
        let selection = std::mem::take(&mut self.reports.selection);
        let ranked = selection
            .chosen
            .as_ref()
            .is_some_and(|(root, generation, id)| {
                root == &self.root
                    && *generation == self.library_generation
                    && id == &show::song_id(&next)
            });
        let reason = if requested {
            "Requested song".into()
        } else if regular {
            "Saved playlist order; loaded and current repeats excluded".into()
        } else if ranked {
            selection.reason
        } else {
            "Loaded deck handoff; no ranking trace for this selection".into()
        };
        let target = if requested || regular {
            self.run.target
        } else if ranked {
            selection.target
        } else {
            None
        };
        let entry = audio.source_position(incoming);
        let exit = audio.source_position(outgoing);
        let energy_at = |track: &amp_core::Track, at| {
            amp_core::energy_profile::mixing_profile(&track.preparation)
                .and_then(|p| p.at(at))
                .map(|e| 1. + 9. * e)
                .or_else(|| show::energy(&track.preparation))
        };
        let now = match amp_core::coordination::now() {
            Ok(now) => now,
            Err(error) => {
                self.reports.message = error;
                return;
            }
        };
        let record = Transition {
            id: amp_core::coordination::token(),
            timestamp_ms: now,
            phase: Phase::Active,
            outgoing: song(
                self.loaded_origin[outgoing]
                    .as_deref()
                    .unwrap_or(&self.root),
                &out,
            ),
            incoming: song(
                self.loaded_origin[incoming]
                    .as_deref()
                    .unwrap_or(&self.root),
                &next,
            ),
            style: match self.run.style {
                Style::Basic => "basic",
                Style::Mashup => "mashup",
                Style::Festival => "festival",
                Style::Hype => "hype",
                Style::Steady => "steady",
                Style::Chill => "chill",
            }
            .into(),
            technique: decision.chosen.map(|s| s.label().to_owned()),
            technique_reason: decision.reason.clone(),
            skipped_techniques: decision
                .skipped
                .iter()
                .map(|a| (a.style.label().to_owned(), a.reason.clone()))
                .collect(),
            target_energy: target,
            outgoing_energy: energy_at(&out, exit),
            incoming_energy: energy_at(&next, entry),
            exit_seconds: None,
            entry_seconds: entry,
            outgoing_gain_db: audio.deck_gain_db(outgoing),
            incoming_gain_db: audio.deck_gain_db(incoming),
            candidates: if requested || regular || !ranked {
                vec![]
            } else {
                selection.candidates
            },
            selection_reason: reason,
            flag: None,
        };
        match record.validate() {
            Ok(()) => {
                self.reports.pending = Some(Pending {
                    outgoing,
                    incoming,
                    record,
                    attempted: false,
                    published: false,
                })
            }
            Err(error) => self.reports.message = error,
        }
    }
    pub(super) fn finish_transition_report(&mut self, incoming: usize) {
        self.end_transition_report(Some(incoming), Phase::Completed);
    }
    pub(super) fn sync_transition_report(&mut self, active: bool, audible: bool) {
        if !active {
            self.end_transition_report(None, Phase::Cancelled);
            return;
        }
        let Some(mut pending) = self.reports.pending.take() else {
            return;
        };
        if audible && !pending.attempted {
            pending.attempted = true;
            let result = self
                .reports
                .ensure()
                .and_then(|store| store.record(pending.record.clone()));
            pending.published = result.is_ok();
            self.reports.result(result, "");
        }
        self.reports.pending = Some(pending);
    }
    fn end_transition_report(&mut self, incoming: Option<usize>, mut phase: Phase) {
        let Some(mut pending) = self.reports.pending.take() else {
            return;
        };
        let matches = self
            .loaded_track(pending.incoming)
            .is_some_and(|t| show::song_id(t) == pending.record.incoming.id)
            && self
                .loaded_track(pending.outgoing)
                .is_some_and(|t| show::song_id(t) == pending.record.outgoing.id);
        if incoming.is_some_and(|d| d != pending.incoming) || !matches {
            phase = Phase::Cancelled;
        }
        let exit = matches
            .then(|| {
                self.audio
                    .as_ref()
                    .map(|a| a.source_position(pending.outgoing))
            })
            .flatten();
        let energy = exit.and_then(|at| {
            self.loaded_track(pending.outgoing).and_then(|track| {
                amp_core::energy_profile::mixing_profile(&track.preparation)
                    .and_then(|p| p.at(at))
                    .map(|e| 1. + 9. * e)
                    .or_else(|| show::energy(&track.preparation))
            })
        });
        if phase == Phase::Completed && exit.is_none() {
            self.reports.message = "Completed mix position unavailable.".into();
            return;
        }
        if pending.published {
            self.reports.queue_terminal(Terminal::End(
                pending.record.id,
                End {
                    phase,
                    exit_seconds: exit,
                    outgoing_energy: energy,
                },
            ));
        } else if phase == Phase::Completed {
            pending.record.phase = phase;
            pending.record.exit_seconds = exit;
            pending.record.outgoing_energy = energy;
            self.reports
                .queue_terminal(Terminal::Record(Box::new(pending.record)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flag_button_records_the_active_mix_without_starting_transport() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reports.json");
        let mut reports = Reports::at(path.clone());
        let track = Song {
            id: "a".into(),
            title: "First".into(),
            artist: None,
            path: "a.wav".into(),
        };
        reports
            .ensure()
            .unwrap()
            .record(Transition {
                id: "active-mix".into(),
                timestamp_ms: 1,
                phase: Phase::Active,
                outgoing: track.clone(),
                incoming: Song {
                    id: "b".into(),
                    title: "Second".into(),
                    ..track
                },
                style: "steady".into(),
                technique: None,
                technique_reason: "Clean fade".into(),
                skipped_techniques: vec![],
                target_energy: None,
                outgoing_energy: None,
                incoming_energy: None,
                exit_seconds: None,
                entry_seconds: 0.,
                outgoing_gain_db: None,
                incoming_gain_db: None,
                candidates: vec![],
                selection_reason: "Saved order".into(),
                flag: None,
            })
            .unwrap();
        reports.flush_for_test();
        let ctx = egui::Context::default();
        let frame = |reports: &mut Reports, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| reports.button(ui),
            );
            output.textures_delta.clear();
        };
        frame(&mut reports, vec![]);
        frame(&mut reports, vec![]);
        let rect: egui::Rect = ctx.data(|data| {
            data.get_temp(egui::Id::unique("mix-report-flag-button"))
                .unwrap()
        });
        for pressed in [true, false] {
            frame(
                &mut reports,
                vec![
                    egui::Event::PointerMoved(rect.center()),
                    egui::Event::PointerButton {
                        pos: rect.center(),
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::default(),
                    },
                ],
            );
        }
        reports.flush_for_test();
        let journal: amp_core::transition_report::Journal =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(journal.records.len(), 1);
        assert!(journal.records[0].flag.is_some());
        assert_eq!(journal.records[0].phase, Phase::Active);
        // Reject admission temporarily, then deliver both terminal forms without
        // rebuilding the report or losing the flag applied through the button.
        reports.enabled = false;
        reports.queue_terminal(Terminal::End(
            "active-mix".into(),
            End {
                phase: Phase::Completed,
                exit_seconds: Some(8.),
                outgoing_energy: None,
            },
        ));
        let mut unsent = journal.records[0].clone();
        unsent.id = "initial-admission-failed".into();
        unsent.phase = Phase::Completed;
        unsent.exit_seconds = Some(9.);
        reports.queue_terminal(Terminal::Record(Box::new(unsent)));
        assert_eq!(reports.terminal.len(), 2);
        reports.enabled = true;
        reports.flush_for_test();
        assert!(reports.terminal.is_empty());
        let saved: amp_core::transition_report::Journal =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(saved.records.len(), 2);
        assert!(
            saved
                .records
                .iter()
                .all(|r| r.phase == Phase::Completed && r.flag.is_some())
        );
    }
}
