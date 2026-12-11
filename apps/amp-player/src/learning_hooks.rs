//! Wires playlist learning (wish list 3) into Auto Mix: what the owner does
//! while a smart playlist plays becomes learning events for that playlist.
use super::*;
use amp_core::playlist_learning::{Event, Learning, StyleNudge};
use amp_core::show::{self, Style};
use std::time::Instant;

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
        let root = self.root.clone();
        if let Some(learning) = &mut self.run.learning
            && learning.record(&event, base)
            && let Err(error) = learning.save(&root)
        {
            self.status = format!("Could not save what this playlist learned: {error}");
        }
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
            Style::Hype => StyleNudge::Hype,
            Style::Steady => StyleNudge::Steady,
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
