use crate::song_lookup::{self, Details, Hit, Lyrics, Query};
use eframe::egui;
use std::{collections::BTreeMap, sync::mpsc};
#[derive(Default)]
pub(super) struct Panel {
    query: Option<Query>,
    job: Option<(Query, mpsc::Receiver<Result<Event, String>>)>,
    lyrics: Option<Lyrics>,
    lines: Vec<song_lookup::Line>,
    evidence: Vec<song_lookup::Evidence>,
    hits: Vec<Hit>,
    details: Option<Details>,
    status: String,
    token: String,
    editor: String,
    editing: bool,
}
enum Event {
    Lyrics(Lyrics),
    Hits(Vec<Hit>),
    Details(Details),
}
enum Request {
    Lyrics(bool),
    Search(bool),
    Details(u64),
}
impl Panel {
    fn adopt_lyrics(&mut self, lyrics: Lyrics) -> Result<(), String> {
        let parsed = lyrics
            .synced
            .as_deref()
            .map(song_lookup::checked_lines)
            .transpose();
        match parsed {
            Ok(lines) => {
                self.lines = lines.unwrap_or_default();
                self.evidence = song_lookup::evidence(&lyrics);
                self.lyrics = Some(lyrics);
                Ok(())
            }
            Err(error) => {
                self.lines.clear();
                self.evidence = song_lookup::evidence(&lyrics);
                // Retain existing edits so the owner can repair them or choose provider lyrics.
                self.lyrics = Some(lyrics);
                Err(error)
            }
        }
    }
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        ui.label("Optional Genius API token · protected by this computer account");
        ui.add(
            egui::TextEdit::singleline(&mut self.token)
                .password(true)
                .hint_text("Genius API token"),
        );
        if ui.button("Save Genius token").clicked() {
            self.status = song_lookup::save_token(self.token.trim())
                .map_or_else(|e| e, |_| "Genius token saved.".into());
            self.token.clear();
        }
        ui.hyperlink_to(
            "Create a Genius API client",
            "https://genius.com/api-clients",
        );
        ui.label(&self.status);
    }
    fn start(&mut self, query: &Query, request: Request, ctx: &egui::Context) {
        if self.job.is_some() {
            return;
        }
        let query = query.clone();
        let (tx, rx) = mpsc::channel();
        self.job = Some((query.clone(), rx));
        self.status = "Loading song information…".into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = match request {
                Request::Lyrics(refresh) => song_lookup::lyrics(&query, refresh).map(Event::Lyrics),
                Request::Search(refresh) => song_lookup::search(&query, refresh).map(Event::Hits),
                Request::Details(id) => song_lookup::details(&query, id, false).map(Event::Details),
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        query: &Query,
        position: Option<f64>,
        old: &BTreeMap<String, String>,
    ) {
        if self.query.as_ref() != Some(query) {
            self.query = Some(query.clone());
            self.lyrics = None;
            self.lines.clear();
            self.evidence.clear();
            self.hits.clear();
            self.details = None;
            self.status.clear();
            self.editing = false;
            self.editor.clear();
        }
        if let Some((owner, rx)) = &self.job {
            match rx.try_recv() {
                Ok(result) => {
                    if owner == query {
                        match result {
                            Ok(Event::Lyrics(l)) => {
                                self.status = self.adopt_lyrics(l).map_or_else(|error|error, |_| if query.identity.is_empty(){"Lyrics loaded for this session. Analyze this recording before caching."}else{"Lyrics loaded; cached for offline use."}.into());
                            }
                            Ok(Event::Hits(h)) => {
                                self.hits = h;
                                self.status =
                                    "Choose the correct recording before loading its details."
                                        .into();
                            }
                            Ok(Event::Details(d)) => {
                                self.details = Some(d);
                                self.status =
                                    "Provider proposals only; no tags or preparation changed."
                                        .into();
                            }
                            Err(error) => self.status = error,
                        }
                    }
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.job = None;
                    self.status = "Lookup stopped; existing data kept.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        ui.weak(format!("{} — {}", query.artist, query.title));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.job.is_none() && !self.editing,
                    egui::Button::new("Lyrics · load cache / fetch"),
                )
                .clicked()
            {
                self.start(query, Request::Lyrics(false), ui.ctx());
            }
            if ui
                .add_enabled(
                    self.job.is_none() && !self.editing,
                    egui::Button::new("Refresh lyrics"),
                )
                .clicked()
            {
                self.start(query, Request::Lyrics(true), ui.ctx());
            }
            if ui
                .add_enabled(
                    self.job.is_none() && !self.editing,
                    egui::Button::new("Genius song details"),
                )
                .clicked()
            {
                self.start(query, Request::Search(false), ui.ctx());
            }
        });
        if self.job.is_some() {
            ui.spinner();
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        ui.label(&self.status);
        egui::CollapsingHeader::new("Genius API settings").show(ui, |ui| {
            self.settings(ui);
            if ui
                .add_enabled(
                    self.job.is_none() && !self.editing,
                    egui::Button::new("Refresh Genius search"),
                )
                .clicked()
            {
                self.start(query, Request::Search(true), ui.ctx());
            }
        });
        let mut choose = None;
        for hit in &self.hits {
            if ui
                .button(format!("{} — {} · details", hit.artist, hit.title))
                .clicked()
            {
                choose = Some(hit.id);
            }
        }
        if let Some(id) = choose {
            self.start(query, Request::Details(id), ui.ctx());
        }
        if let Some(details) = &self.details {
            ui.strong("Unreviewed Genius metadata proposals");
            for (field, value) in &details.fields {
                let before = old.get(field).map(String::as_str).unwrap_or("Not recorded");
                ui.label(format!("{field}: {before} → {}", display(value)));
            }
            ui.hyperlink_to("Source: Genius", &details.url);
            if ui.button("Save proposals to review inbox").clicked() {
                self.status = song_lookup::queue_proposals(query, details, old).map_or_else(
                    |e| e,
                    |_| "Proposals saved for review; library data unchanged.".into(),
                );
            }
        }
        let mut clear_edits = false;
        if let Some(lyrics) = &self.lyrics {
            ui.separator();
            ui.hyperlink_to("Lyrics: LRCLIB", "https://lrclib.net");
            if lyrics.instrumental {
                ui.label("Provider marks this recording instrumental; this is not a reviewed content classification.");
            }
            let lines = &self.lines;
            let active = position.and_then(|p| song_lookup::active_line(lines, p));
            if position.is_none() {
                ui.weak("Load this recording on Player or a DJ deck to follow its playback clock.");
            }
            egui::ScrollArea::vertical()
                .id_salt("song-lyrics")
                .max_height(240.)
                .show(ui, |ui| {
                    if lines.is_empty() {
                        ui.label(
                            lyrics
                                .plain
                                .as_deref()
                                .unwrap_or("No lyric text was returned."),
                        );
                    } else {
                        for (i, line) in lines.iter().enumerate() {
                            let response = ui.label(egui::RichText::new(&line.text).color(
                                if active == Some(i) {
                                    egui::Color32::YELLOW
                                } else {
                                    ui.visuals().text_color()
                                },
                            ));
                            if active == Some(i) {
                                response.scroll_to_me(Some(egui::Align::Center));
                            }
                        }
                    }
                });
            let evidence = &self.evidence;
            if evidence.is_empty() {
                ui.weak(
                    "No listed explicit words found. This does not prove Clean or complete lyrics.",
                );
            } else {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    "Explicit-content proposal · manual classification stays unchanged",
                );
                for e in evidence {
                    ui.label(format!(
                        "{} · UTF-8 byte {}{}",
                        e.word,
                        e.byte_start,
                        e.line_seconds
                            .map(|s| format!(" · line at {s:.2}s (not word timing)"))
                            .unwrap_or_default()
                    ));
                }
            }
            if lyrics.edited {
                ui.weak("Showing your edited lyrics; provider refreshes do not replace them.");
                clear_edits = ui
                    .add_enabled(
                        self.job.is_none() && !self.editing,
                        egui::Button::new("Use provider lyrics instead of my edits"),
                    )
                    .clicked();
            }
            if ui
                .add_enabled(
                    self.job.is_none() && !self.editing,
                    egui::Button::new("Edit cached lyrics…"),
                )
                .clicked()
            {
                self.editor = lyrics
                    .synced
                    .clone()
                    .or_else(|| lyrics.plain.clone())
                    .unwrap_or_default();
                self.editing = true;
            }
        }
        if clear_edits {
            match song_lookup::clear_lyrics_edit(query) {
                Ok(()) => self.start(query, Request::Lyrics(false), ui.ctx()),
                Err(error) => self.status = error,
            }
        }
        if self.editing {
            ui.label("Plain text or LRC · saved only in AMP's cache, never into the music file");
            ui.add(egui::TextEdit::multiline(&mut self.editor).desired_rows(8));
            if ui
                .add_enabled(self.job.is_none(), egui::Button::new("Save edited lyrics"))
                .clicked()
                && let Some(existing) = &self.lyrics
            {
                let lines = match song_lookup::checked_lines(&self.editor) {
                    Ok(lines) => lines,
                    Err(error) => {
                        self.status = error;
                        return;
                    }
                };
                let mut edited = existing.clone();
                edited.edited = true;
                if lines.is_empty() {
                    edited.synced = None;
                    edited.plain = Some(self.editor.clone());
                } else {
                    edited.synced = Some(self.editor.clone());
                    edited.plain = Some(
                        lines
                            .iter()
                            .map(|l| l.text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                }
                match song_lookup::save_lyrics(query, &edited) {
                    Ok(()) => {
                        self.status = self.adopt_lyrics(edited).map_or_else(
                            |error| error,
                            |_| "Edited lyrics saved in AMP only.".into(),
                        );
                        self.editing = false;
                    }
                    Err(error) => self.status = error,
                }
            }
            if ui.button("Cancel lyric edits").clicked() {
                self.editing = false;
            }
        }
    }
}
fn display(value: &serde_json::Value) -> String {
    if let Some(s) = value.as_str() {
        s.into()
    } else if let Some(name) = value.get("name").and_then(|v| v.as_str()) {
        name.into()
    } else if let Some(items) = value.as_array() {
        items.iter().map(display).collect::<Vec<_>>().join(", ")
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod budget_tests {
    use super::*;
    #[test]
    fn rejected_timed_rows_keep_plain_text_hints_without_invented_timestamps() {
        let mut panel = Panel::default();
        let lyrics = Lyrics {
            edited: true,
            id: None,
            artist: "Artist".into(),
            title: "Song".into(),
            duration: 10.,
            plain: Some("A shit line".into()),
            synced: Some(format!("{}{}", "[00:01]".repeat(300), "x".repeat(5000))),
            instrumental: false,
        };
        assert!(panel.adopt_lyrics(lyrics).is_err());
        assert!(panel.lines.is_empty());
        assert_eq!(panel.evidence.len(), 1);
        assert_eq!(panel.evidence[0].word, "shit");
        assert_eq!(panel.evidence[0].line_seconds, None);
    }
    #[test]
    fn rejected_cached_edits_remain_available_to_repair_without_partial_lines() {
        let original = format!("{}{}", "[00:01]".repeat(300), "x".repeat(5000));
        let mut panel = Panel::default();
        panel.lines.push(song_lookup::Line {
            seconds: 0.,
            text: "stale".into(),
        });
        let lyrics = Lyrics {
            edited: true,
            id: None,
            artist: "Artist".into(),
            title: "Song".into(),
            duration: 10.,
            plain: None,
            synced: Some(original.clone()),
            instrumental: false,
        };
        assert!(
            panel
                .adopt_lyrics(lyrics)
                .unwrap_err()
                .contains("repeat too much")
        );
        assert!(panel.lines.is_empty());
        assert!(panel.evidence.is_empty());
        assert!(panel.lyrics.as_ref().unwrap().edited);
        assert_eq!(
            panel.lyrics.as_ref().unwrap().synced.as_deref(),
            Some(original.as_str())
        );
        let mut repaired = panel.lyrics.as_ref().unwrap().clone();
        repaired.synced = Some("[00:01]fixed line".into());
        panel.adopt_lyrics(repaired).unwrap();
        assert_eq!(panel.lines.len(), 1);
        assert_eq!(panel.lines[0].text, "fixed line");
    }
}
