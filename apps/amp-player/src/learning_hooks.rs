//! Wires playlist learning (wish list 3) into Auto Mix: what the owner does
//! while a smart playlist plays becomes learning events for that playlist.
use super::*;
use amp_core::playlist_learning::{Event, Learning, StyleNudge};
use amp_core::show::{self, Style};
use std::time::Instant;

/// Owner intent captured before a load may stop the current automation.
pub(super) struct ManualLearning {
    playlist: String,
    event: Event,
    base: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DecoderToken {
    engine: u64,
    generation: u64,
}
pub(super) struct PendingManualLearning {
    token: DecoderToken,
    pub(super) captured: ManualLearning,
}

impl Player {
    /// (Re)loads the playing smart playlist's learning file. The file is the
    /// source of truth, so Reset/Freeze in the editor apply immediately.
    /// Events and song picks are rare, so reading it each time is cheap.
    /// False when no smart playlist is running.
    fn learning_ready(&mut self) -> bool {
        let Some(id) = self.run.profile.as_ref().map(|p| p.id.clone()) else {
            return false;
        };
        if self
            .run
            .learning
            .as_ref()
            .is_none_or(|l| l.playlist_id != id)
        {
            self.run.learning_started = None;
        }
        self.run.learning = Some(Learning::load(&self.root, &id));
        true
    }
    fn learning_minute(&mut self) -> f64 {
        self.run
            .learning_started
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f64()
            / 60.
    }
    /// What the playlist itself asks for right now, before learning.
    fn learning_base(&self) -> Option<f64> {
        self.run
            .progression
            .as_ref()
            .map(|p| p.next())
            .or(self.run.target)
            .or(self.run.profile.as_ref().and_then(|p| p.target_energy))
            .or_else(|| show::style_target(self.run.style, 0.5))
    }
    fn learn(&mut self, event: impl FnOnce(f64) -> Event) {
        if !self.learning_ready() {
            return;
        }
        let minute = self.learning_minute();
        let base = self.learning_base();
        let event = event(minute);
        self.save_learning_event(event, base);
    }
    fn save_learning_event(&mut self, event: Event, base: Option<f64>) {
        let root = self.root.clone();
        if let Some(learning) = &mut self.run.learning
            && learning.record(&event, base)
            && let Err(error) = learning.save(&root)
        {
            self.status = format!("Could not save what this playlist learned: {error}");
        }
    }
    /// Only explicit owner load paths call this; automatic picks, requests and
    /// previews do not teach a hand-picked preference.
    pub(super) fn capture_manual_learning(&mut self, index: usize) -> Option<ManualLearning> {
        if !self.run.auto || self.playback_owner != crate::playback_owner::Owner::Dj {
            return None;
        }
        let playlist = self.run.profile.as_ref()?.id.clone();
        let track = self.library.as_ref()?.tracks.get(index)?;
        let song = show::song_id(track);
        let energy = show::energy(&track.preparation);
        let minute = self
            .run
            .learning_started
            .map_or(0., |start| start.elapsed().as_secs_f64() / 60.);
        Some(ManualLearning {
            playlist,
            event: Event::AddedByHand {
                song,
                energy,
                minute,
            },
            base: self.learning_base(),
        })
    }
    pub(super) fn commit_manual_learning(&mut self, captured: Option<ManualLearning>) {
        let Some(captured) = captured else {
            return;
        };
        if self
            .run
            .profile
            .as_ref()
            .is_none_or(|profile| profile.id != captured.playlist)
            || !self.learning_ready()
        {
            return;
        }
        self.save_learning_event(captured.event, captured.base);
    }
    pub(super) fn queue_manual_learning(&mut self, deck: usize, captured: Option<ManualLearning>) {
        self.run.manual_learning[deck] = captured.and_then(|captured| {
            self.audio.as_ref().map(|audio| PendingManualLearning {
                token: DecoderToken {
                    engine: audio.intent_identity(),
                    generation: audio.load_generation(deck),
                },
                captured,
            })
        });
    }
    fn finish_manual_learning(&mut self, loads: [Option<(DecoderToken, bool)>; 6]) {
        for (deck, state) in loads.into_iter().enumerate() {
            let Some(pending) = self.run.manual_learning[deck].as_ref() else {
                continue;
            };
            if state.is_none_or(|(generation, _)| generation != pending.token) {
                self.run.manual_learning[deck] = None;
            } else if state.is_some_and(|(_, ready)| ready) {
                let pending = self.run.manual_learning[deck].take().unwrap();
                self.commit_manual_learning(Some(pending.captured));
            }
        }
    }
    pub(super) fn poll_manual_learning(&mut self) {
        // Consume readiness from the existing render/UI handshake, with no new
        // timer or file reads while a decoder is still preparing the selection.
        if self.run.manual_learning.iter().all(Option::is_none) {
            return;
        }
        let loads = std::array::from_fn(|deck| {
            self.audio.as_ref().map(|audio| {
                (
                    DecoderToken {
                        engine: audio.intent_identity(),
                        generation: audio.load_generation(deck),
                    },
                    audio.load_current(deck)
                        && audio.controls.ready[deck].load(std::sync::atomic::Ordering::Acquire),
                )
            })
        });
        self.finish_manual_learning(loads);
    }
    fn song_energy_at(&self, deck: usize) -> Option<(String, Option<f64>)> {
        self.loaded_track(deck)
            .map(|t| (show::song_id(t), show::energy(&t.preparation)))
    }
    /// The playing smart playlist's learned target for this point in the
    /// session. Starts the session clock on the first pick.
    pub(crate) fn learned_target(
        &mut self,
        p: &show::SmartPlaylist,
        base: Option<f64>,
    ) -> Option<f64> {
        if self
            .run
            .profile
            .as_ref()
            .is_none_or(|profile| profile.id != p.id)
            || !self.learning_ready()
        {
            return base;
        }
        let minute = self.learning_minute();
        self.run
            .learning
            .as_ref()
            .and_then(|l| l.target(base, minute))
            .or(base)
    }
    pub(crate) fn learn_style(&mut self, style: Style) {
        let style = match style {
            Style::Hype | Style::Festival => StyleNudge::Hype,
            Style::Basic | Style::Mashup | Style::Steady => StyleNudge::Steady,
            Style::Chill => StyleNudge::Chill,
        };
        self.learn(|minute| Event::StyleChanged { style, minute });
    }
    /// Called as a handoff completes: the outgoing song either played
    /// through or was cut short by Mix now / Next.
    pub(crate) fn learn_handoff(&mut self, incoming: usize) {
        let skipped = std::mem::take(&mut self.run.learning_skip);
        let outgoing = self.run.active;
        if outgoing == incoming || !self.run.auto {
            return;
        }
        let out = self.song_energy_at(outgoing);
        let inc = self.song_energy_at(incoming);
        self.run.last_handoff_energy = (
            out.as_ref().and_then(|(_, e)| *e),
            inc.as_ref().and_then(|(_, e)| *e),
        );
        let disliked = self.run.learning_disliked.take();
        if let Some((song, energy)) = out.filter(|(song, _)| disliked.as_ref() != Some(song)) {
            self.learn(|minute| {
                if skipped {
                    Event::Skipped {
                        song,
                        energy,
                        minute,
                    }
                } else {
                    Event::PlayedThrough {
                        song,
                        energy,
                        minute,
                    }
                }
            });
        }
    }
    pub(crate) fn learn_dislike(&mut self, deck: usize) {
        if let Some((song, energy)) = self.song_energy_at(deck) {
            self.run.learning_disliked = Some(song.clone());
            self.learn(|minute| Event::Disliked {
                song,
                energy,
                minute,
            });
        }
    }
    pub(crate) fn learn_energy_jump_flag(&mut self) {
        let (from, to) = self.run.last_handoff_energy;
        self.learn(|minute| Event::EnergyJumpFlagged { from, to, minute });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn learning_player(root: &std::path::Path) -> Player {
        let mut player = Player {
            root: root.into(),
            ..Default::default()
        };
        player.run.profile = Some(player.run.settings.playlists[0].clone());
        player.run.auto = true;
        player.playback_owner = crate::playback_owner::Owner::Dj;
        let mut library = amp_core::scan(root).unwrap();
        let mut preparation = amp_core::Preparation::default();
        preparation
            .extensions
            .insert("energy".into(), serde_json::json!(0.9));
        library.tracks.push(amp_core::Track {
            path: "fixture.wav".into(),
            title: "Fixture".into(),
            preparation,
        });
        player.library = Some(library);
        player
    }
    #[test]
    fn restarting_same_playlist_uses_first_learning_slot_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut player = learning_player(dir.path());
        let profile = player.run.profile.clone().unwrap();
        let mut learning = Learning::new(&profile.id);
        learning.slots[0].offset = 2.;
        learning.slots[0].confidence = 1.;
        learning.slots[4].offset = -2.;
        learning.slots[4].confidence = 1.;
        learning.save(dir.path()).unwrap();
        player.run.learning = Some(learning);
        player.run.learning_started = Some(Instant::now() - std::time::Duration::from_secs(3601));
        assert_eq!(player.learned_target(&profile, Some(5.)), Some(3.));
        player.run.cancel_automation();
        player.run.prepare_learning_session();
        player.run.auto = true;
        assert_eq!(player.learned_target(&profile, Some(5.)), Some(7.));
        assert_eq!(player.run.profile.as_ref().unwrap().id, profile.id);
    }
    #[test]
    fn committed_manual_choice_uses_the_session_captured_before_loading() {
        let dir = tempfile::tempdir().unwrap();
        let mut player = learning_player(dir.path());
        let id = player.run.profile.as_ref().unwrap().id.clone();
        let mut learning = Learning::new(&id);
        learning.save(dir.path()).unwrap();
        player.run.learning = Some(learning);
        player.run.learning_started = Some(Instant::now() - std::time::Duration::from_secs(3601));
        let captured = player.capture_manual_learning(0);
        assert!(captured.is_some());
        player.run.cancel_automation();
        player.commit_manual_learning(captured);
        let saved = Learning::load(dir.path(), &id);
        assert_eq!(saved.events, 1);
        assert!(saved.slots[4].confidence > 0.);
        assert_eq!(saved.slots[0].confidence, 0.);
        let song = show::song_id(&player.library.as_ref().unwrap().tracks[0]);
        assert_eq!(saved.songs[&song].played, 1);
    }
    #[test]
    fn pause_continuation_preserves_the_learning_slot() {
        let dir = tempfile::tempdir().unwrap();
        let mut player = learning_player(dir.path());
        let profile = player.run.profile.clone().unwrap();
        player.run.learning = Some(Learning::new(&profile.id));
        let start = Instant::now() - std::time::Duration::from_secs(3601);
        player.run.learning_started = Some(start);
        // Global Pause uses cancel_automation, then marks this as a continuation.
        player.run.cancel_automation();
        player.run.paused = true;
        player.run.prepare_learning_session();
        assert_eq!(player.run.learning_started, Some(start));
        player.run.paused = false;
        player.run.auto = true;
        assert!(player.learning_minute() >= 60.);
    }
    #[test]
    fn only_current_ready_generation_commits_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut player = learning_player(dir.path());
        let id = player.run.profile.as_ref().unwrap().id.clone();
        let captured = player.capture_manual_learning(0).unwrap();
        player.run.manual_learning[1] = Some(PendingManualLearning {
            token: DecoderToken {
                engine: 42,
                generation: 7,
            },
            captured,
        });
        let mut states = [None; 6];
        states[1] = Some((
            DecoderToken {
                engine: 42,
                generation: 7,
            },
            false,
        ));
        player.finish_manual_learning(states);
        assert!(!Learning::path(dir.path(), &id).exists());
        states[1] = Some((
            DecoderToken {
                engine: 42,
                generation: 7,
            },
            true,
        ));
        player.finish_manual_learning(states);
        assert_eq!(Learning::load(dir.path(), &id).events, 1);
        player.finish_manual_learning(states);
        assert_eq!(Learning::load(dir.path(), &id).events, 1);
        let captured = player.capture_manual_learning(0).unwrap();
        player.run.manual_learning[1] = Some(PendingManualLearning {
            token: DecoderToken {
                engine: 42,
                generation: 7,
            },
            captured,
        });
        states[1] = Some((
            DecoderToken {
                engine: 42,
                generation: 8,
            },
            true,
        ));
        player.finish_manual_learning(states);
        assert!(player.run.manual_learning[1].is_none());
        assert_eq!(Learning::load(dir.path(), &id).events, 1);
        let captured = player.capture_manual_learning(0).unwrap();
        player.run.manual_learning[1] = Some(PendingManualLearning {
            token: DecoderToken {
                engine: 1,
                generation: 8,
            },
            captured,
        });
        player.finish_manual_learning(states);
        assert!(player.run.manual_learning[1].is_none());
        assert_eq!(Learning::load(dir.path(), &id).events, 1);
        let captured = player.capture_manual_learning(0).unwrap();
        player.run.manual_learning[1] = Some(PendingManualLearning {
            token: DecoderToken {
                engine: 42,
                generation: 8,
            },
            captured,
        });
        player.run.cancel_automation();
        player.finish_manual_learning(states);
        assert_eq!(Learning::load(dir.path(), &id).events, 1);
    }
    #[test]
    fn uncommitted_choice_or_changed_playlist_never_saves_learning() {
        let dir = tempfile::tempdir().unwrap();
        let mut player = learning_player(dir.path());
        let id = player.run.profile.as_ref().unwrap().id.clone();
        let mut learning = Learning::new(&id);
        learning.save(dir.path()).unwrap();
        let before = std::fs::read(Learning::path(dir.path(), &id)).unwrap();
        let captured = player.capture_manual_learning(0);
        // An unsuccessful load drops its capture, without publishing an event.
        drop(captured);
        assert_eq!(
            std::fs::read(Learning::path(dir.path(), &id)).unwrap(),
            before
        );
        let captured = player.capture_manual_learning(0);
        player.run.profile.as_mut().unwrap().id = "another-list".into();
        player.commit_manual_learning(captured);
        assert_eq!(
            std::fs::read(Learning::path(dir.path(), &id)).unwrap(),
            before
        );
        assert!(!Learning::path(dir.path(), "another-list").exists());
        player.run.auto = false;
        assert!(player.capture_manual_learning(0).is_none());
        player.run.auto = true;
        player.playback_owner = crate::playback_owner::Owner::Player;
        assert!(player.capture_manual_learning(0).is_none());
    }
    #[test]
    fn style_presses_are_learned_and_saved_for_the_playing_playlist() {
        let folder = tempfile::tempdir().unwrap();
        let mut player = Player {
            root: folder.path().into(),
            ..Default::default()
        };
        let profile = player.run.settings.playlists[0].clone();
        let id = profile.id.clone();
        player.run.profile = Some(profile.clone());
        player.run.auto = true;
        for _ in 0..3 {
            player.learn_style(Style::Hype);
        }
        let saved = Learning::load(folder.path(), &id);
        assert!(saved.has_learned());
        let base = Some(5.);
        let learned = player.learned_target(&profile, base).unwrap();
        assert!(
            learned > 5.,
            "Hype presses raise this playlist's target: {learned}"
        );
        // No smart playlist running: nothing is learned or changed.
        player.run.profile = None;
        player.learn_style(Style::Chill);
        assert_eq!(Learning::load(folder.path(), &id), saved);
    }
}
