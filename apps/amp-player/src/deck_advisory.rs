//! Explicit user advisory edits complete off the UI/audio threads.
use super::*;
use amp_core::{
    Preparation, Track,
    content_advisory::{self, Classification},
};
use std::sync::{Arc, Mutex};
struct Completion {
    root: PathBuf,
    path: PathBuf,
    library_generation: u64,
    intents: [library_remote_player::RemoteIntent; 6],
    result: Result<Preparation, String>,
}
#[derive(Default)]
enum ReviewState {
    #[default]
    Idle,
    Saving,
    Completed(Box<Completion>),
    Batch(BatchProgress),
}
struct BatchProgress {
    indices: std::collections::HashMap<PathBuf, usize>,
    receiver: std::sync::mpsc::Receiver<Completion>,
    total: usize,
    processed: usize,
    failures: usize,
    first_error: Option<String>,
    transition_warning: Option<String>,
}
type Shared = Arc<Mutex<ReviewState>>;
fn state(ctx: &egui::Context) -> Shared {
    let id = egui::Id::unique("deck-advisory-review");
    ctx.data_mut(|data| {
        data.get_temp::<Shared>(id).unwrap_or_else(|| {
            let shared = Arc::new(Mutex::new(ReviewState::Idle));
            data.insert_temp(id, shared.clone());
            shared
        })
    })
}
fn patch(target: &mut Preparation, reviewed: &Preparation) {
    if let Some(value) = reviewed.extensions.get("content_advisory") {
        target
            .extensions
            .insert("content_advisory".into(), value.clone());
    }
}
// Only these fields participate in advisory compare-and-save. Keep bulk captures
// and completions small instead of cloning waveforms, grids and analysis.
fn advisory_baseline(preparation: &Preparation) -> Preparation {
    let mut baseline = Preparation {
        source_sha256: preparation.source_sha256.clone(),
        ..Default::default()
    };
    patch(&mut baseline, preparation);
    baseline
}
impl Player {
    pub(super) fn mark_library_content(
        &mut self,
        ctx: &egui::Context,
        indices: Vec<usize>,
        value: Classification,
    ) {
        let tracks = self.library.as_ref().map_or_else(Vec::new, |lib| {
            indices
                .into_iter()
                .filter_map(|i| lib.tracks.get(i))
                .map(|t| Track {
                    path: t.path.clone(),
                    title: String::new(),
                    preparation: advisory_baseline(&t.preparation),
                })
                .collect()
        });
        let root = self.root.clone();
        if let Err(error) = self.start_advisory_batch(ctx, root, tracks, value, state(ctx)) {
            self.status = error;
        }
    }
    pub(super) fn advisory_token(&self, deck: usize) -> Option<String> {
        use sha2::{Digest, Sha256};
        if deck >= 6 {
            return None;
        }
        let track = self.loaded_track(deck)?;
        // Remote taps can arrive after an external file replacement.
        // A path alone cannot identify an unanalysed source safely.
        track.preparation.source_sha256.as_ref()?;
        let session = self.control.as_ref()?.session();
        let identity = serde_json::json!([
            session,
            deck,
            self.library_generation,
            self.remote_intent_token(deck),
            self.loaded_origin[deck].as_ref().unwrap_or(&self.root),
            track.path,
            track.preparation.source_sha256,
            track.preparation.extensions.get("content_advisory")
        ]);
        Some(format!(
            "{:x}",
            Sha256::digest(identity.to_string().as_bytes())
        ))
    }
    pub(super) fn mark_remote_content(
        &mut self,
        deck: usize,
        expected: &str,
        value: Classification,
    ) -> Result<(), String> {
        if expected.len() != 64 || self.advisory_token(deck).as_deref() != Some(expected) {
            return Err("This deck changed. Choose the song again before marking it".into());
        }
        let track = self.loaded_track(deck).cloned().ok_or("No song loaded")?;
        let ctx = self
            .control
            .as_ref()
            .ok_or("Remote control is unavailable")?
            .context();
        let root = self.loaded_origin[deck]
            .clone()
            .unwrap_or_else(|| self.root.clone());
        self.start_advisory_review(&ctx, root, track, value, state(&ctx))
    }

    pub(super) fn deck_advisory_button(&mut self, ui: &mut egui::Ui, deck: usize) {
        self.deck_advisory_menu(ui, deck, None);
    }
    /// `sized`: draw a full-width "Mark explicit" button (deck card side
    /// column) instead of the small E/C/? badge.
    pub(super) fn deck_advisory_menu(
        &mut self,
        ui: &mut egui::Ui,
        deck: usize,
        sized: Option<egui::Vec2>,
    ) {
        let Some(advisory) = self
            .loaded_track(deck)
            .map(|track| content_advisory::classification(&track.preparation))
        else {
            return;
        };
        let shared = state(ui.ctx());
        let available = shared
            .lock()
            .is_ok_and(|state| matches!(*state, ReviewState::Idle));
        ui.add_enabled_ui(available, |ui| {
            let label = advisory.label();
            let badge = match advisory {
                Classification::Explicit => egui::RichText::new("E")
                    .small()
                    .color(egui::Color32::LIGHT_RED),
                Classification::Clean => egui::RichText::new("C")
                    .small()
                    .color(egui::Color32::LIGHT_GREEN),
                Classification::Unknown => egui::RichText::new("?").small(),
            };
            let badge = match sized {
                Some(size) => egui::RichText::new(match advisory {
                    Classification::Explicit => "Explicit · E",
                    Classification::Clean => "Clean · C",
                    Classification::Unknown if size.x < 90. => "Explicit?",
                    Classification::Unknown => "Mark explicit",
                })
                .size(11.),
                None => badge,
            };
            let menu = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
                if let Some(size) = sized {
                    egui::containers::menu::MenuButton::from_button(
                        egui::Button::new(badge.clone()).min_size(size),
                    )
                    .ui(ui, |ui| add(ui))
                    .0
                } else {
                    ui.menu_button(badge.clone(), |ui| add(ui)).response
                }
            };
            menu(ui, &mut |ui: &mut egui::Ui| {
                for value in [
                    Classification::Explicit,
                    Classification::Clean,
                    Classification::Unknown,
                ] {
                    if ui.button(format!("Mark {}", value.label())).clicked()
                        && let Some(track) = self.loaded_track(deck).cloned()
                    {
                        let root = self.loaded_origin[deck]
                            .clone()
                            .unwrap_or_else(|| self.root.clone());
                        if let Err(error) =
                            self.start_advisory_review(ui.ctx(), root, track, value, shared.clone())
                        {
                            self.status = error;
                        }
                        ui.close();
                    }
                }
                ui.weak("Saves this content marking in AMP. The music file stays unchanged.");
            })
            .on_hover_text(format!(
                "{label} content · C = Clean, E = Explicit, ? = Unknown. Click to change the marking in AMP; the music file stays unchanged."
            ))
            .on_disabled_hover_text("Content marking is being saved. C = Clean, E = Explicit, ? = Unknown; wait for the current save to finish.");
        });
    }
    fn start_advisory_review(
        &mut self,
        ctx: &egui::Context,
        root: PathBuf,
        track: Track,
        value: Classification,
        shared: Shared,
    ) -> Result<(), String> {
        self.start_advisory_batch(ctx, root, vec![track], value, shared)
    }
    fn start_advisory_batch(
        &mut self,
        ctx: &egui::Context,
        root: PathBuf,
        tracks: Vec<Track>,
        value: Classification,
        shared: Shared,
    ) -> Result<(), String> {
        if tracks.is_empty() {
            return Err("Choose songs before marking them".into());
        }
        let mut state = shared
            .lock()
            .map_err(|_| "Content marking is unavailable")?;
        if !matches!(*state, ReviewState::Idle) {
            return Err("A content marking is already being saved".into());
        }
        let (sender, receiver) = std::sync::mpsc::sync_channel(16);
        let multiple = tracks.len() > 1;
        *state = if multiple {
            ReviewState::Batch(BatchProgress {
                indices: self.library.as_ref().map_or_else(
                    std::collections::HashMap::new,
                    |library| {
                        library
                            .tracks
                            .iter()
                            .enumerate()
                            .map(|(i, track)| (track.path.clone(), i))
                            .collect()
                    },
                ),
                receiver,
                total: tracks.len(),
                processed: 0,
                failures: 0,
                first_error: None,
                transition_warning: None,
            })
        } else {
            ReviewState::Saving
        };
        drop(state);
        let library_generation = self.library_generation;
        let intents = std::array::from_fn(|deck| self.remote_intent_token(deck));
        let completion = shared.clone();
        let live_path = self
            .loaded_track(self.active_deck())
            .map(|track| track.path.clone());
        let repaint = ctx.clone();
        let started = std::thread::Builder::new()
            .name("advisory-review".into())
            .spawn(move || {
                let mut tracks = tracks;
                tracks.sort_by_key(|track| live_path.as_ref() != Some(&track.path));
                for track in tracks {
                    let result = if track.preparation.source_sha256.is_none() {
                        Err("Analyse this song before marking it, so its audio identity can be verified".into())
                    } else {
                        content_advisory::review(&root, &root.join(&track.path), &track.preparation, value).map(|saved| advisory_baseline(&saved))
                    };
                    let item = Completion { root: root.clone(), path: track.path, library_generation, intents: intents.clone(), result };
                    if multiple {
                        if sender.send(item).is_err() { return; }
                    } else if let Ok(mut state) = completion.lock() {
                        *state = ReviewState::Completed(Box::new(item));
                    }
                    repaint.request_repaint();
                }
                drop(sender);
                repaint.request_repaint();
            });
        match started {
            Ok(_) => self.status = "Saving content marking...".into(),
            Err(error) => {
                if let Ok(mut state) = shared.lock() {
                    *state = ReviewState::Idle;
                }
                return Err(error.to_string());
            }
        }
        Ok(())
    }
    pub(super) fn admit_staged_content(&mut self, deck: usize) -> bool {
        let allowed = self.run.profile.as_ref().is_none_or(|profile| {
            if !profile.requires_advisory() {
                return true;
            }
            self.loaded_track(deck).is_some_and(|snapshot| {
                profile.allows_content(snapshot)
                    && (self.loaded_origin[deck].as_deref() != Some(self.root.as_path())
                        || self
                            .library
                            .as_ref()
                            .and_then(|library| {
                                self.loaded[deck].and_then(|index| library.tracks.get(index))
                            })
                            .is_some_and(|current| {
                                current.path == snapshot.path && profile.allows_content(current)
                            }))
            })
        });
        if allowed {
            return true;
        }
        let automatic = self.run.auto;
        let survivor = self.other_deck(deck);
        if let Some(audio) = &mut self.audio {
            self.run.cancel_effects(audio);
            if audio.playing(survivor) {
                audio.set_fader((survivor % 2) as f32);
            }
            audio.stop(deck);
        }
        self.playing[deck] = false;
        self.run.cancel_automation();
        self.run.auto = automatic;
        self.run.active = survivor;
        self.status = "Staged song no longer meets the playlist's content setting; choosing another eligible song".into();
        false
    }
    pub(super) fn apply_advisory_review(&mut self, ctx: &egui::Context) {
        let shared = state(ctx);
        let completed = {
            let Ok(mut state) = shared.lock() else {
                return;
            };
            if !matches!(*state, ReviewState::Completed(_) | ReviewState::Batch(_)) {
                return;
            }
            std::mem::take(&mut *state)
        };
        match completed {
            ReviewState::Completed(completed) => self.apply_advisory_completion(*completed, true),
            ReviewState::Batch(mut progress) => {
                let mut completed = Vec::with_capacity(16);
                let mut disconnected = false;
                for _ in 0..16 {
                    match progress.receiver.try_recv() {
                        Ok(item) => completed.push(item),
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            disconnected = true;
                            break;
                        }
                    }
                }
                let drained_budget = completed.len() == 16;
                progress.processed += completed.len();
                for item in &completed {
                    if let Err(error) = &item.result {
                        progress.failures += 1;
                        progress.first_error.get_or_insert_with(|| error.clone());
                    }
                }
                // The lookup is captured once for this library generation. Never
                // traverse the whole catalogue on ordinary playback repaints.
                if let Some(library) = &mut self.library {
                    for item in &completed {
                        if item.root == self.root
                            && item.library_generation == self.library_generation
                            && let Some(index) = progress.indices.get(&item.path)
                            && let Some(track) = library.tracks.get_mut(*index)
                            && track.path == item.path
                            && let Ok(saved) = &item.result
                            && track.preparation.source_sha256 == saved.source_sha256
                        {
                            patch(&mut track.preparation, saved);
                        }
                    }
                }
                for item in completed {
                    if self
                        .loaded_snapshot
                        .iter()
                        .flatten()
                        .any(|track| track.path == item.path)
                    {
                        self.apply_advisory_completion(item, false);
                        if self.status.contains("next mix needs attention") {
                            progress.transition_warning = Some(self.status.clone());
                        }
                    }
                }
                let done = progress.processed == progress.total || disconnected;
                self.status = format!(
                    "Content markings: {} saved, {} not saved · {} of {} processed{}",
                    progress.processed - progress.failures,
                    progress.failures,
                    progress.processed,
                    progress.total,
                    progress
                        .first_error
                        .as_ref()
                        .map_or(String::new(), |e| format!(" · {e}"))
                );
                if disconnected && progress.processed != progress.total {
                    self.status.push_str(
                        " · Worker stopped before finishing; remaining songs were not marked",
                    );
                }
                if let Some(warning) = &progress.transition_warning {
                    self.status.push_str(&format!(" · {warning}"));
                }
                if !done {
                    // An event wakes the next frame; no timer or recurring status request.
                    if drained_budget {
                        ctx.request_repaint();
                    }
                    if let Ok(mut state) = shared.lock() {
                        *state = ReviewState::Batch(progress);
                    }
                }
            }
            _ => {}
        }
    }
    fn apply_advisory_completion(&mut self, completed: Completion, update_catalog: bool) {
        let Completion {
            root,
            path,
            library_generation,
            intents,
            result,
        } = completed;
        let saved = match result {
            Ok(saved) => saved,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        let current_intents: [_; 6] = std::array::from_fn(|deck| self.remote_intent_token(deck));
        let unchanged_loaded_source =
            self.loaded_snapshot
                .iter()
                .enumerate()
                .any(|(deck, track)| {
                    intents[deck] == current_intents[deck]
                        && self.loaded_origin[deck].as_ref().unwrap_or(&self.root) == &root
                        && track.as_ref().is_some_and(|track| {
                            track.path == path
                                && track.preparation.source_sha256 == saved.source_sha256
                        })
                });
        if update_catalog
            && root == self.root
            && library_generation == self.library_generation
            && (saved.source_sha256.is_some() || unchanged_loaded_source)
            && let Some(library) = &mut self.library
        {
            for track in &mut library.tracks {
                if track.path == path && track.preparation.source_sha256 == saved.source_sha256 {
                    patch(&mut track.preparation, &saved);
                }
            }
        }
        let mut disallowed_live = false;
        let active = self.active_deck();
        let active_playing = self
            .audio
            .as_ref()
            .is_some_and(|audio| audio.playing(active));
        for deck in 0..self.loaded_snapshot.len() {
            if intents[deck] != current_intents[deck]
                || self.loaded_origin[deck].as_ref().unwrap_or(&self.root) != &root
            {
                continue;
            }
            if let Some(track) = &mut self.loaded_snapshot[deck]
                && track.path == path
                && track.preparation.source_sha256 == saved.source_sha256
            {
                patch(&mut track.preparation, &saved);
                if deck == active
                    && active_playing
                    && self.run.auto
                    && let Some(profile) = &self.run.profile
                {
                    disallowed_live = !profile.allows_content(track);
                }
            }
        }
        self.status = format!(
            "Marked {}",
            content_advisory::classification(&saved).label()
        );
        if disallowed_live
            && let Err(error) = self.execute_control(control::Action::MixNext { immediate: true })
        {
            self.status = format!("Content marking saved; next mix needs attention: {error}");
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn batch_progress_is_event_driven_and_keeps_the_job_busy_until_done() {
        let mut player = Player::default();
        let ctx = egui::Context::default();
        let (sender, receiver) = std::sync::mpsc::sync_channel(16);
        let completion = |path: &str| Completion {
            root: PathBuf::new(),
            path: path.into(),
            library_generation: 0,
            intents: std::array::from_fn(|deck| player.remote_intent_token(deck)),
            result: Err("Source changed".into()),
        };
        sender.send(completion("one.mp3")).unwrap();
        let second = completion("two.mp3");
        *state(&ctx).lock().unwrap() = ReviewState::Batch(BatchProgress {
            indices: std::collections::HashMap::new(),
            receiver,
            total: 2,
            processed: 0,
            failures: 0,
            first_error: None,
            transition_warning: Some("next mix needs attention: no eligible song".into()),
        });
        player.apply_advisory_review(&ctx);
        assert!(matches!(
            *state(&ctx).lock().unwrap(),
            ReviewState::Batch(_)
        ));
        assert!(player.status.contains("1 of 2 processed"));
        assert!(player.status.contains("next mix needs attention"));
        sender.send(second).unwrap();
        drop(sender);
        player.apply_advisory_review(&ctx);
        assert!(matches!(*state(&ctx).lock().unwrap(), ReviewState::Idle));
        assert!(player.status.contains("0 saved, 2 not saved"));
        assert!(player.status.contains("next mix needs attention"));
        assert!(player.audio.is_none());
    }

    #[test]
    fn library_batch_updates_only_verified_songs_and_preserves_audio_and_cues() {
        let root = tempfile::tempdir().unwrap();
        for name in ["one.mp3", "two.mp3", "unanalysed.mp3"] {
            std::fs::write(root.path().join(name), name.as_bytes()).unwrap();
            if name != "unanalysed.mp3" {
                let preparation = Preparation {
                    source_sha256: Some(
                        amp_core::preparation::fingerprint(&root.path().join(name)).unwrap(),
                    ),
                    cue_in: 3.,
                    manual_override: true,
                    ..Default::default()
                };
                amp_core::preparation::save(root.path(), Path::new(name), &preparation).unwrap();
            }
        }
        let library = amp_core::scan(root.path()).unwrap();
        let mut player = Player {
            root: root.path().into(),
            library: Some(library),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        player.mark_library_content(&ctx, vec![0, 1, 2], Classification::Explicit);
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !matches!(*state(&ctx).lock().unwrap(), ReviewState::Idle) {
            player.apply_advisory_review(&ctx);
            assert!(
                std::time::Instant::now() < deadline,
                "review worker did not complete"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        player.apply_advisory_review(&ctx);
        assert!(
            player.status.contains("2 saved, 1 not saved"),
            "{}",
            player.status
        );
        for track in &player.library.as_ref().unwrap().tracks {
            let saved = amp_core::preparation::load(&root.path().join(&track.path)).unwrap();
            assert_eq!(
                std::fs::read(root.path().join(&track.path)).unwrap(),
                track.path.file_name().unwrap().to_str().unwrap().as_bytes()
            );
            if track.path == Path::new("unanalysed.mp3") {
                assert_eq!(
                    content_advisory::classification(&saved),
                    Classification::Unknown
                );
            } else {
                assert_eq!(
                    content_advisory::classification(&saved),
                    Classification::Explicit
                );
                assert_eq!(
                    content_advisory::classification(&track.preparation),
                    Classification::Explicit
                );
                assert_eq!(saved.cue_in, 3.);
                assert!(saved.manual_override);
            }
        }
        assert!(player.audio.is_none());
    }

    #[test]
    fn remote_marking_requires_the_same_song_session_and_review() {
        let mut player = Player::default();
        let ctx = egui::Context::default();
        player.control = Some(control::Control::start(&ctx, "127.0.0.1:0", None).unwrap());
        player.loaded_snapshot[0] = Some(Track {
            path: "song.mp3".into(),
            title: "Song".into(),
            preparation: Default::default(),
        });
        assert!(player.advisory_token(0).is_none());
        player.loaded_snapshot[0]
            .as_mut()
            .unwrap()
            .preparation
            .source_sha256 = Some("a".repeat(64));
        let initial = player.advisory_token(0).unwrap();
        player.loaded_snapshot[1] = player.loaded_snapshot[0].clone();
        assert_ne!(player.advisory_token(1).unwrap(), initial);
        player.loaded_snapshot[1] = None;
        player.remote_intent[0] += 1;
        assert_ne!(player.advisory_token(0).unwrap(), initial);
        player.remote_intent[0] -= 1;
        player.loaded_origin[0] = Some("other-library".into());
        assert_ne!(player.advisory_token(0).unwrap(), initial);
        player.loaded_origin[0] = None;
        assert_eq!(player.advisory_token(0).unwrap(), initial);
        assert_eq!(initial.len(), 64);
        assert!(
            player
                .mark_remote_content(0, "stale", Classification::Explicit)
                .is_err()
        );
        assert!(matches!(*state(&ctx).lock().unwrap(), ReviewState::Idle));
        assert!(player.advisory_token(1).is_none());
        player.library_generation += 1;
        assert_ne!(player.advisory_token(0).unwrap(), initial);
        player.library_generation -= 1;
        assert_eq!(player.advisory_token(0).unwrap(), initial);
        content_advisory::set_manual(
            &mut player.loaded_snapshot[0].as_mut().unwrap().preparation,
            Classification::Clean,
        );
        assert_ne!(player.advisory_token(0).unwrap(), initial);
        player.loaded_snapshot[0]
            .as_mut()
            .unwrap()
            .preparation
            .extensions
            .remove("content_advisory");
        player.control = Some(control::Control::start(&ctx, "127.0.0.1:0", None).unwrap());
        assert_ne!(player.advisory_token(0).unwrap(), initial);
    }
    #[test]
    fn remote_marking_commands_are_strict_and_require_a_source_token() {
        let valid = serde_json::json!({"action":"mark_content","deck":"a1","value":"Clean","expected":"a".repeat(64)});
        assert!(serde_json::from_value::<control::Action>(valid.clone()).is_ok());
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove("expected");
        assert!(serde_json::from_value::<control::Action>(missing).is_err());
        let mut unknown = valid;
        unknown["overwrite"] = serde_json::json!(true);
        assert!(serde_json::from_value::<control::Action>(unknown).is_err());
    }

    use super::*;
    #[test]
    fn applying_review_does_not_replace_loaded_cues_or_loudness() {
        let mut loaded = Preparation {
            bpm: Some(128.),
            cue_in: 12.,
            manual_override: true,
            ..Default::default()
        };
        loaded.extensions.insert(
            "loudness".into(),
            serde_json::json!({"integrated_lufs":-18.}),
        );
        let original = loaded.clone();
        let mut saved = Preparation {
            bpm: Some(100.),
            cue_in: 1.,
            ..Default::default()
        };
        content_advisory::set_manual(&mut saved, Classification::Explicit);
        patch(&mut loaded, &saved);
        assert_eq!(
            content_advisory::classification(&loaded),
            Classification::Explicit
        );
        loaded.extensions.remove("content_advisory");
        assert_eq!(loaded, original);
    }
    #[test]
    fn marking_a_paused_clean_only_deck_does_not_start_audio_or_mix() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("song.mp3"), b"fixture audio").unwrap();
        let library = amp_core::scan(root.path()).unwrap();
        let track = library.tracks[0].clone();
        let mut player = Player {
            root: root.path().into(),
            library: Some(library),
            ..Default::default()
        };
        player.loaded[0] = Some(0);
        player.loaded_snapshot[0] = Some(track.clone());
        player.loaded_origin[0] = Some(root.path().into());
        player.run.auto = true;
        let mut profile = amp_core::show::Settings::default().playlists.remove(0);
        profile.filters.push(amp_core::smart_filters::Filter::new(
            amp_core::smart_filters::Field::Clean,
        ));
        player.run.profile = Some(profile);
        let mut marked = track.preparation;
        content_advisory::set_manual(&mut marked, Classification::Explicit);
        let ctx = egui::Context::default();
        *state(&ctx).lock().unwrap() = ReviewState::Completed(Box::new(Completion {
            root: root.path().into(),
            path: track.path,
            library_generation: player.library_generation,
            intents: std::array::from_fn(|deck| player.remote_intent_token(deck)),
            result: Ok(marked),
        }));
        player.apply_advisory_review(&ctx);
        assert!(player.audio.is_none());
        assert!(player.run.pending.is_none());
        assert!(player.queue.is_empty());
        assert_eq!(
            content_advisory::classification(&player.loaded_track(0).unwrap().preparation),
            Classification::Explicit
        );
        assert_eq!(
            std::fs::read(root.path().join("song.mp3")).unwrap(),
            b"fixture audio"
        );
    }
    #[test]
    fn completion_never_marks_a_reloaded_same_path_without_a_fingerprint() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("song.mp3"), b"fixture audio").unwrap();
        let library = amp_core::scan(root.path()).unwrap();
        let track = library.tracks[0].clone();
        let mut player = Player {
            root: root.path().into(),
            library: Some(library),
            ..Default::default()
        };
        player.loaded[0] = Some(0);
        player.loaded_snapshot[0] = Some(track.clone());
        player.loaded_origin[0] = Some(root.path().into());
        assert!(track.preparation.source_sha256.is_none());
        let intents = std::array::from_fn(|deck| player.remote_intent_token(deck));
        let mut marked = track.preparation;
        content_advisory::set_manual(&mut marked, Classification::Explicit);
        let ctx = egui::Context::default();
        *state(&ctx).lock().unwrap() = ReviewState::Completed(Box::new(Completion {
            root: root.path().into(),
            path: track.path,
            library_generation: player.library_generation,
            intents,
            result: Ok(marked),
        }));
        player.note_remote_intent(0); // The same-path replacement owns a new load intent.
        player.apply_advisory_review(&ctx);
        assert_eq!(
            content_advisory::classification(&player.loaded_track(0).unwrap().preparation),
            Classification::Unknown
        );
        assert_eq!(
            content_advisory::classification(
                &player.library.as_ref().unwrap().tracks[0].preparation
            ),
            Classification::Unknown
        );
        assert!(player.audio.is_none());
        assert!(player.run.pending.is_none());
    }
    #[test]
    fn a_new_explicit_mark_revokes_a_preload_and_pending_handoff_without_disliking_it() {
        let root = tempfile::tempdir().unwrap();
        for name in ["one.mp3", "two.mp3"] {
            std::fs::write(root.path().join(name), b"fixture audio").unwrap();
        }
        let mut library = amp_core::scan(root.path()).unwrap();
        for track in &mut library.tracks {
            content_advisory::set_manual(&mut track.preparation, Classification::Clean);
        }
        let outgoing = library.tracks[0].clone();
        let incoming = library.tracks[1].clone();
        let mut player = Player {
            root: root.path().into(),
            library: Some(library),
            ..Default::default()
        };
        player.loaded = [Some(0), Some(1), None, None, None, None];
        player.loaded_snapshot[0] = Some(outgoing.clone());
        player.loaded_snapshot[1] = Some(incoming);
        player.loaded_origin[0] = Some(root.path().into());
        player.loaded_origin[1] = Some(root.path().into());
        let mut profile = amp_core::show::Settings::default().playlists.remove(0);
        profile.filters.push(amp_core::smart_filters::Filter::new(
            amp_core::smart_filters::Field::Clean,
        ));
        player.run.profile = Some(profile);
        player.run.auto = true;
        player.run.preloaded = Some((1, 1));
        player.run.pending = Some((1, std::time::Instant::now()));
        player.queue = vec![0, 1];
        // A fresh catalog update must revoke an older Clean preload snapshot too.
        content_advisory::set_manual(
            &mut player.library.as_mut().unwrap().tracks[1].preparation,
            Classification::Explicit,
        );
        assert!(!player.admit_staged_content(1));
        assert!(player.run.auto);
        assert!(player.run.preloaded.is_none());
        assert!(player.run.pending.is_none());
        assert_eq!(player.queue, [0, 1]);
        assert!(player.run.profile.as_ref().unwrap().excluded.is_empty());
        assert_eq!(
            player.loaded_track(0).unwrap().preparation,
            outgoing.preparation
        );
        assert!(player.audio.is_none());
    }
}
