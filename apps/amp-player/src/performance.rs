//! Performance-only orchestration. Never writes preparation or saved show rules.
use crate::{
    Player,
    control::{Action, Deck, Execution},
};
use amp_core::show::{self, Style};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::atomic::Ordering::Relaxed,
    time::{Duration, Instant},
};
pub(super) fn regular_playlist_id(path: &std::path::Path) -> String {
    use sha2::Digest;
    format!(
        "regular_{:x}",
        sha2::Sha256::digest(path.to_string_lossy().as_bytes())
    )
}
fn opening_slot(count: usize) -> usize {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    (seed % count.max(1) as u128) as usize
}

/// Automatic target matching may choose an early section, never an outro.
/// Explicit cue/manual selection is handled separately by call_track.
fn automatic_energy_entry(p: &amp_core::Preparation, target: f64, minimum: f64) -> Option<f64> {
    amp_core::energy_profile::automatic_entry(p, target, minimum).map(|entry| entry.seconds)
}
fn scratch_phrase(seconds: f32, flourish: bool) -> f32 {
    if !flourish {
        return if seconds < 0.09 { -0.65 } else { 0.8 };
    }
    // Two short back/forward strokes, ending forward before the handoff.
    match (seconds / 0.09) as usize {
        0 => -0.75,
        1 => 1.1,
        2 => -0.6,
        _ => 1.,
    }
}
// Relative cuts preserve the user's saved EQ rather than resetting it to noon.
// Bass crosses once at the midpoint; highs enter first, then the mids.
#[cfg(test)]
fn blend_eq(progress: f32, original: [[f32; 3]; 2]) -> [[f32; 3]; 2] {
    let p = progress.clamp(0., 1.);
    let ramp = |start: f32, end: f32| ((p - start) / (end - start)).clamp(0., 1.);
    let bass = ramp(0.4, 0.6);
    let highs = ramp(0., 0.4);
    let mids = ramp(0.4, 0.9);
    let cuts = [
        [24. * bass, 12. * mids, 9. * highs],
        [24. * (1. - bass), 9. * (1. - mids), 6. * (1. - highs)],
    ];
    std::array::from_fn(|d| std::array::from_fn(|b| (original[d][b] - cuts[d][b]).max(-24.)))
}
#[cfg(test)]
fn blend_stems(progress: f32, original: [[f32; 3]; 2]) -> [[f32; 3]; 2] {
    let masks = amp_core::transition_plan::stem_handoff(
        (progress.clamp(0., 1.) * 10000.) as u64,
        10000,
        400,
    );
    std::array::from_fn(|d| std::array::from_fn(|stem| original[d][stem] * masks[d][stem]))
}

fn buildup_halves(elapsed: f32, capture: f32, duration: f32) -> u8 {
    if elapsed < capture || duration <= capture {
        return 0;
    }
    (1 + ((elapsed - capture) / (duration - capture) * 4.) as u8).min(4)
}
struct RegularReservation {
    deck: usize,
    slot: usize,
    index: usize,
    queue: Vec<usize>,
    started: Instant,
}
struct RegularRun {
    unstarted: bool,
    reservation: Option<RegularReservation>,
}
pub struct Run {
    pub failure: Option<String>,
    recognition_context: Option<String>,
    pub requests: VecDeque<String>,
    pub shuffle_opening: bool,
    pub force_mashup: bool,
    pub transitions: crate::transition_styles::Settings,
    effect_bridge: Option<EffectBridge>,
    effect_done: Option<Instant>,
    pub choice: String,
    pub transition_trace: Option<amp_core::transition_plan::TransitionDecision>,
    pub trick_decision: crate::transition_styles::Decision,
    pub profile: Option<show::SmartPlaylist>,
    regular: Option<RegularRun>,
    pub settings: show::Settings,
    pub playlist: Option<String>,
    pub style: Style,
    pub target: Option<f64>,
    pub auto: bool,
    pub paused: bool,
    pub crossfade: bool,
    pub scratch_assist: bool,
    scratch_bridge: Option<(usize, Instant)>,
    completed_handoffs: u32,
    pub(crate) arc_handoffs: u32,
    pub future_candidates: VecDeque<usize>,
    failed_songs: Vec<String>,
    smart_cycle: amp_core::smart_cycle::SmartCycle,
    smart_audible: Option<(usize, usize, u64)>,
    pub progression: Option<show::Progression>,
    planned_progression: Option<show::EnergyPlan>,
    planned_force: bool,
    pub active: usize,
    pub preloaded: Option<(usize, usize)>,
    pub(super) pending: Option<(usize, Instant)>,
    pub(super) pending_at: Option<f64>,
    feedback_handoff: Option<Instant>,
    transition: Option<usize>,
    recent: VecDeque<String>,
    ducked: Option<f32>,
    /// Playlist learning (wish list 3): loaded per smart playlist.
    pub(crate) learning: Option<amp_core::playlist_learning::Learning>,
    pub(crate) learning_started: Option<Instant>,
    pub(super) manual_learning: [Option<crate::learning_hooks::PendingManualLearning>; 6],
    /// Set when the owner cuts a song short (Mix now / Next).
    pub(crate) learning_skip: bool,
    /// Energies of the last handoff, for "Flag last mix · Energy jump".
    pub(crate) last_handoff_energy: (Option<f64>, Option<f64>),
    /// Song just disliked: its own handoff is not counted again as a skip.
    pub(crate) learning_disliked: Option<String>,
}
impl Default for Run {
    fn default() -> Self {
        let transitions = crate::transition_styles::load();
        Self {
            failure: None,
            recognition_context: None,
            requests: VecDeque::new(),
            shuffle_opening: true,
            force_mashup: false,
            transitions,
            effect_bridge: None,
            effect_done: None,
            choice: String::new(),
            transition_trace: None,
            trick_decision: Default::default(),
            profile: None,
            regular: None,
            settings: Default::default(),
            playlist: None,
            style: Style::Steady,
            target: None,
            auto: false,
            paused: false,
            crossfade: true,
            scratch_assist: transitions.enabled,
            scratch_bridge: None,
            completed_handoffs: 0,
            arc_handoffs: 0,
            future_candidates: VecDeque::new(),
            failed_songs: Vec::new(),
            smart_cycle: Default::default(),
            smart_audible: None,
            progression: None,
            planned_progression: None,
            planned_force: false,
            active: 0,
            preloaded: None,
            pending: None,
            pending_at: None,
            feedback_handoff: None,
            transition: None,
            recent: VecDeque::new(),
            ducked: None,
            learning: None,
            learning_started: None,
            manual_learning: std::array::from_fn(|_| None),
            learning_skip: false,
            last_handoff_energy: (None, None),
            learning_disliked: None,
        }
    }
}
impl Run {
    pub(super) fn smart_cycle_scores(&self) -> &[(f64, usize)] {
        self.smart_cycle.last_scored()
    }
    pub(super) fn has_regular_playlist(&self) -> bool {
        self.profile.is_none() && self.regular.is_some()
    }
    pub(super) fn load_regular_playlist(&mut self, name: String) {
        self.cancel_automation();
        self.arc_handoffs = 0;
        self.profile = None;
        self.playlist = Some(name);
        self.requests.clear();
        self.failed_songs.clear();
        self.smart_cycle = Default::default();
        self.smart_audible = None;
        self.progression = None;
        self.planned_progression = None;
        self.regular = Some(RegularRun {
            unstarted: true,
            reservation: None,
        });
    }
    pub(super) fn regular_deck_replaced(&mut self, deck: usize) {
        if let Some(regular) = &mut self.regular
            && regular
                .reservation
                .as_ref()
                .is_some_and(|reservation| reservation.deck == deck)
        {
            regular.reservation = None;
            // An explicit source replacement is not an implicit start of the queued
            // first occurrence, even when it happens to name the same song.
            regular.unstarted = false;
        }
    }
    pub(super) fn recent_songs(&self) -> Vec<String> {
        self.recent.iter().cloned().collect()
    }
    fn tick_effect(&mut self, audio: &crate::mixer::Engine) -> Option<String> {
        let mut effect = self.effect_bridge.take()?;
        if !audio.fading() || !audio.playing(audio.controls.other(effect.deck)) {
            self.effect_bridge = Some(effect);
            return None;
        }
        let progress = f32::from_bits(audio.controls.fade_progress.load(Relaxed)).clamp(0., 1.);
        if effect.style == crate::transition_styles::Style::LoopBuild {
            if !effect.engaged {
                if audio.controls.looping[effect.deck].load(Relaxed)
                    || audio.buildup_start(effect.deck, effect.grain).is_err()
                {
                    return None;
                }
                effect.start_progress = progress;
                effect.engaged = true;
            }
            let elapsed = (progress - effect.start_progress) * effect.seconds;
            let target = buildup_halves(elapsed, effect.grain + 0.05, effect.seconds);
            while effect.halves < target {
                if audio.loop_halve(effect.deck).is_err() {
                    break;
                }
                effect.halves += 1;
            }
            self.effect_bridge = Some(effect);
            return Some("Loop buildup transition".into());
        }
        if matches!(
            effect.style,
            crate::transition_styles::Style::StemSwap | crate::transition_styles::Style::BassSwap
        ) {
            // Session envelopes are evaluated by Mixer from the audio frame clock.
            let label = effect.style.label().to_string();
            self.effect_bridge = Some(effect);
            return Some(label);
        }
        let window = effect.seconds.min(0.8);
        let elapsed = progress * effect.seconds - (effect.seconds - window);
        if elapsed >= 0. {
            if !effect.engaged {
                if audio.controls.looping[effect.deck].load(Relaxed) {
                    return None;
                }
                if effect.style == crate::transition_styles::Style::Stutter
                    && audio.stutter_start(effect.deck, effect.grain).is_err()
                {
                    return None;
                }
                effect.original = match effect.style {
                    crate::transition_styles::Style::Filter => {
                        f32::from_bits(audio.controls.cutoff[effect.deck].load(Relaxed))
                    }
                    _ => 0.,
                };
                effect.engaged = true;
            }
            let amount = (elapsed / window).clamp(0., 1.);
            if effect.style == crate::transition_styles::Style::Filter {
                audio.controls.cutoff[effect.deck].store(
                    (effect.original * (1. - amount) + 180. * amount).to_bits(),
                    Relaxed,
                );
            }
            if effect.style == crate::transition_styles::Style::Brake {
                let rate = f32::from_bits(audio.controls.rate[effect.deck].load(Relaxed));
                audio.scratch(effect.deck, true, rate * (1. - elapsed / window).max(0.04));
            }
        }
        let label = effect
            .engaged
            .then(|| format!("{} transition", effect.style.label()));
        self.effect_bridge = Some(effect);
        label
    }
    pub fn cancel_effects(&mut self, audio: &crate::mixer::Engine) {
        if let Some(effect) = self.effect_bridge.take()
            && effect.engaged
        {
            if matches!(
                effect.style,
                crate::transition_styles::Style::Stutter
                    | crate::transition_styles::Style::LoopBuild
            ) {
                audio.loop_stop(effect.deck);
            } else if effect.style == crate::transition_styles::Style::Filter {
                audio.controls.cutoff[effect.deck].store(effect.original.to_bits(), Relaxed);
            } else {
                audio.scratch(effect.deck, false, 1.);
            }
        }
        if let Some((deck, _)) = self.scratch_bridge.take() {
            audio.scratch(deck, false, 1.);
        }
    }
    /// Prepare without consuming bridges: a full audio queue must leave the
    /// automatic performance recoverable and its owned effects identifiable.
    pub fn live_takeover_cleanup(&self) -> crate::mixer::LiveTakeoverCleanup {
        use crate::transition_styles::Style;
        let mut cleanup = crate::mixer::LiveTakeoverCleanup::default();
        if let Some(effect) = &self.effect_bridge
            && effect.engaged
        {
            match effect.style {
                Style::Stutter | Style::LoopBuild => cleanup.auto_loop_deck = Some(effect.deck),
                Style::Filter => cleanup.restore_cutoff = Some((effect.deck, effect.original)),
                _ => cleanup.scratch_decks |= 1 << effect.deck,
            }
        }
        if let Some((deck, _)) = self.scratch_bridge {
            cleanup.scratch_decks |= 1 << deck;
        }
        cleanup
    }
    /// Called only after the single takeover command was accepted.
    pub fn finish_live_takeover(&mut self) {
        self.effect_bridge = None;
        self.scratch_bridge = None;
        self.cancel_automation();
    }
    pub(super) fn prepare_learning_session(&mut self) {
        if !self.auto && !self.paused {
            self.restart_learning_session();
        }
    }
    pub(super) fn restart_learning_session(&mut self) {
        self.manual_learning = std::array::from_fn(|_| None);
        self.learning_started = None;
        self.learning_skip = false;
        self.learning_disliked = None;
        self.last_handoff_energy = (None, None);
    }
    pub fn cancel_automation(&mut self) {
        self.manual_learning = std::array::from_fn(|_| None);
        self.paused = false;
        self.force_mashup = false;
        self.future_candidates.clear();
        self.auto = false;
        self.pending = None;
        self.pending_at = None;
        self.feedback_handoff = None;
        self.transition = None;
        self.preloaded = None;
        if let Some(regular) = &mut self.regular
            && !regular.unstarted
        {
            regular.reservation = None;
        }
    }
}
struct EffectBridge {
    deck: usize,
    style: crate::transition_styles::Style,
    seconds: f32,
    grain: f32,
    engaged: bool,
    original: f32,
    start_progress: f32,
    halves: u8,
}
impl Player {
    pub(super) fn active_deck(&self) -> usize {
        let pair = self.pair();
        if let Some(a) = &self.audio {
            match [a.playing(pair[0]), a.playing(pair[1])] {
                [true, false] => pair[0],
                [false, true] => pair[1],
                [true, true] => pair[usize::from(a.fader() >= 0.5)],
                _ => {
                    if pair.contains(&self.run.active) {
                        self.run.active
                    } else {
                        pair[0]
                    }
                }
            }
        } else {
            pair[0]
        }
    }
    pub(super) fn requested_deck(&self, deck: Deck, incoming: bool) -> usize {
        match deck {
            Deck::A => self.rack.live[0],
            Deck::B => self.rack.live[1],
            Deck::A1 => 0,
            Deck::B1 => 1,
            Deck::A2 => 2,
            Deck::B2 => 3,
            Deck::A3 => 4,
            Deck::B3 => 5,
            Deck::Auto => {
                if self.playback_owner == crate::playback_owner::Owner::Player {
                    return 0;
                }
                let a = self.active_deck();
                if incoming && self.audio.as_ref().is_some_and(|e| e.playing(a)) {
                    self.other_deck(a)
                } else {
                    a
                }
            }
        }
    }
    pub(super) fn find_song(&self, song: &str) -> Result<usize, String> {
        let lib = self
            .library
            .as_ref()
            .ok_or("Choose and scan music in AMP Library first")?;
        let matches: Vec<_> = lib
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                show::song_id(t) == song
                    || crate::resources::stable_song_id(t) == song
                    || t.title.eq_ignore_ascii_case(song)
            })
            .map(|(i, _)| i)
            .collect();
        match matches.as_slice() {
            [i] => Ok(*i),
            [i, ..] if song.starts_with("audio_") => Ok(*i),
            [] => Err("Song was not found".into()),
            _ => Err("Song title is ambiguous; use its song ID".into()),
        }
    }
    fn cue_seconds(&self, index: usize, cue: &str) -> Result<f64, String> {
        let track = self.fresh_track(index)?;
        let p = &track.preparation;
        if let Some(id) = cue.strip_prefix("energy-section:")
            && let Some(profile) = amp_core::energy_profile::read(p)
            && let Some(section) = profile.sections.iter().find(|s| s.id == id)
        {
            return Ok(section.start);
        }
        let cues: Vec<_> = p.manual_cues.iter().chain(&p.cues).collect();
        if let Ok(number) = cue.parse::<u16>() {
            return p
                .manual_cues
                .iter()
                .chain(&p.cues)
                .find(|c| c.number == Some(number))
                .or_else(|| {
                    p.manual_cues
                        .get(number.saturating_sub(1) as usize)
                        .filter(|c| number > 0 && c.number.is_none())
                })
                .map(|c| c.seconds)
                .ok_or("Saved hot-cue number was not found".into());
        }
        let matches: Vec<_> = cues
            .iter()
            .filter(|c| c.id == cue || c.label.eq_ignore_ascii_case(cue))
            .collect();
        match matches.as_slice() {
            [c] => Ok(c.seconds),
            [] => Err("Cue ID or name was not found".into()),
            _ => Err("Cue name is ambiguous; use its ID".into()),
        }
    }
    fn match_auto_pair(&mut self, outgoing: usize, incoming: usize) {
        let matched = self
            .loaded_track(outgoing)
            .zip(self.loaded_track(incoming))
            .and_then(|(a, b)| {
                use amp_core::transition_plan::*;
                plan_transition(
                    timing_snapshot(&a.preparation, false),
                    timing_snapshot(&b.preparation, false),
                    RequestedTiming::Tempo,
                    Handoff::Fade,
                    self.deck_rate(outgoing),
                    0.16,
                    3.,
                    f64::NAN,
                )
                .tempo
            });
        if let Some(plan) = matched
            && let Some(audio) = &self.audio
            && audio.playing(outgoing)
            && !audio.playing(incoming)
        {
            audio.controls.synced[incoming].store(false, Relaxed);
            audio.set_rate(incoming, plan.rate as f32);
            if audio.controls.synced[outgoing].load(Relaxed) && plan.pulse_factor == 1. {
                let _ = audio.sync(incoming, true);
            }
            if audio.controls.key_lock_available[incoming].load(Relaxed) {
                audio.controls.key_lock[incoming].store(true, Relaxed);
            }
            self.pitch[incoming] = (plan.rate as f32 - 1.) * 100.;
        }
    }
    fn build_drop_pair_plan(
        &self,
        outgoing: usize,
        incoming: usize,
    ) -> Option<(crate::mix_schedule::Grid, f32)> {
        let audio = self.audio.as_ref()?;
        let out = &self.loaded_track(outgoing)?.preparation;
        let next = &self.loaded_track(incoming)?.preparation;
        if next
            .extensions
            .get("runtime_build_swap")
            .and_then(|v| v.as_bool())
            != Some(true)
        {
            return None;
        }
        let rate_out = self.deck_rate(outgoing);
        let rate_in = self.deck_rate(incoming);
        let locked = |deck: usize| {
            audio.controls.key_lock[deck].load(Relaxed)
                && audio.controls.key_lock_available[deck].load(Relaxed)
        };
        if !crate::mashup::compatible_with_keylock_at(
            out,
            next,
            rate_out,
            rate_in,
            [locked(outgoing), locked(incoming)],
            [
                audio.source_position(outgoing),
                audio.source_position(incoming),
            ],
        )
        .unwrap_or_else(|error| {
            eprintln!("Trick key evidence unavailable: {error}");
            false
        }) {
            return None;
        }
        let plan = amp_core::transition_plan::build_swap(
            out,
            next,
            audio.source_position(outgoing),
            audio.source_position(incoming),
            next.extensions.get("runtime_mix_landing")?.as_f64()?,
            [rate_out, rate_in],
        )?;
        let origin = audio.source_position(outgoing) - audio.position(outgoing);
        Some((
            crate::mix_schedule::Grid {
                period: plan.seconds * rate_out,
                anchor: plan.outgoing_start - origin,
            },
            plan.seconds as f32,
        ))
    }
    fn record_trick_decision(
        &mut self,
        outgoing: usize,
        incoming: usize,
        decision: crate::transition_styles::Decision,
    ) {
        self.stage_transition_report(outgoing, incoming, &decision);
        self.run.trick_decision = decision;
    }
    fn mashup_pair_plan(
        &self,
        outgoing: usize,
        incoming: usize,
    ) -> Option<(crate::mix_schedule::Grid, f32)> {
        let audio = self.audio.as_ref()?;
        if !audio
            .controls
            .pair_indices()
            .iter()
            .all(|d| audio.controls.stems_loaded[*d].load(Relaxed))
        {
            return None;
        }
        let out = &self.loaded_track(outgoing)?.preparation;
        let next = &self.loaded_track(incoming)?.preparation;
        let out_rate = self.deck_rate(outgoing);
        let in_rate = self.deck_rate(incoming);
        let locked = |deck: usize| {
            audio.controls.key_lock[deck].load(Relaxed)
                && audio.controls.key_lock_available[deck].load(Relaxed)
        };
        if !crate::mashup::compatible_with_keylock_at(
            out,
            next,
            out_rate,
            in_rate,
            [locked(outgoing), locked(incoming)],
            [
                audio.source_position(outgoing),
                audio.source_position(incoming),
            ],
        )
        .unwrap_or_else(|error| {
            eprintln!("Trick key evidence unavailable: {error}");
            false
        }) {
            return None;
        }
        let timing = if self.run.transitions.timing.phrase_beats().is_some() {
            self.run.transitions.timing
        } else {
            crate::mix_schedule::Timing::Phrase16
        };
        let grid = crate::mix_schedule::safe_grid_at_rates(
            out,
            next,
            audio.source_position(incoming),
            audio.source_position(outgoing) - audio.position(outgoing),
            timing,
            out_rate,
            in_rate,
        )?;
        let hold = next
            .extensions
            .get("runtime_mix_landing")
            .and_then(|v| v.as_f64())
            .map(|landing| {
                (landing - audio.source_position(incoming)) / in_rate
                    - 2. * self.fade_seconds as f64
            })
            .unwrap_or(self.run.transitions.mashup_beats as f64 * 60. / (out.bpm? * out_rate));
        let profile = next
            .extensions
            .get("vocal_profile")
            .and_then(|v| {
                serde_json::from_value::<amp_core::vocal_profile::VocalProfile>(v.clone()).ok()
            })
            .or_else(|| {
                amp_core::resolve(&self.root, &self.loaded_track(incoming)?.path)
                    .ok()
                    .and_then(|path| crate::stems::vocal_profile(&path))
            })?;
        if !profile.active(
            audio.source_position(incoming) + self.fade_seconds as f64 * in_rate,
            hold * in_rate,
            0.25,
        ) {
            return None;
        }
        (hold.is_finite() && (0.1..=120.).contains(&hold)).then_some((grid, hold as f32))
    }
    /// Session-only plan shared by ranking and the decoder load path.
    fn plan_track_start(
        &self,
        track: &mut amp_core::Track,
        cue: Option<f64>,
        d: usize,
        execution: Execution,
    ) -> Result<f32, String> {
        let active = self.active_deck();
        let paired = self.pair().contains(&d);
        let mut automatic_section = false;
        if let Some(cue) = cue {
            track.preparation.cue_in = cue;
        } else if paired
            && matches!(self.run.style, Style::Hype | Style::Festival)
            && let Some(p) = self.run.profile.as_ref()
            && p.use_manual_cues
            && let Some(seconds) = amp_core::hype_sections::marked_entry(&track.preparation)
        {
            track.preparation.cue_in = seconds;
        } else if paired
            && matches!(self.run.style, Style::Hype | Style::Festival)
            && self.run.profile.is_some()
            && let Some(seconds) = amp_core::hype_sections::entry(&track.preparation)
        {
            track.preparation.cue_in = seconds;
            automatic_section = true;
        } else if paired
            && !matches!(self.run.style, Style::Hype | Style::Festival | Style::Basic)
            && self.run.profile.is_some()
            && let Some(target) = self
                .run
                .progression
                .as_ref()
                .map(|p| p.next())
                .or(self.run.target)
                .map(|e| ((e - 1.) / 9.).clamp(0., 1.))
                .or_else(|| self.exit_energy())
            && let Some(seconds) = automatic_energy_entry(
                &track.preparation,
                target,
                (self.fade_seconds as f64 * 2.).max(8.),
            )
        {
            track.preparation.cue_in = seconds;
            automatic_section = true;
        }
        track.preparation.validate()?;
        let saved_rate = track
            .preparation
            .extensions
            .get("playback_rate")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.)
            .clamp(0.84, 1.16);
        // Match only the incoming voice. Never change the sounding deck or saved metadata.
        let matched_rate = if self.run.style != Style::Basic
            && paired
            && (self.run.profile.is_some() || execution == Execution::AutoFade)
            && d != active
            && self.audio.as_ref().is_some_and(|a| a.playing(active))
        {
            self.loaded_track(active)
                .filter(|t| {
                    amp_core::mix_schedule::timing_reliable(&t.preparation)
                        && amp_core::mix_schedule::timing_reliable(&track.preparation)
                })
                .and_then(|t| t.preparation.bpm)
                .zip(track.preparation.bpm)
                .and_then(|(outgoing, incoming)| {
                    amp_core::transition_plan::tempo_match(
                        outgoing,
                        self.deck_rate(active),
                        incoming,
                        0.16,
                    )
                    .map(|m| m.rate)
                })
        } else {
            None
        };
        let rate = matched_rate.unwrap_or(saved_rate) as f32;
        let planned_type = self.loaded_track(active).and_then(|out| {
            self.run.transitions.for_mix(self.run.style).pick_for_pair(
                self.run.completed_handoffs,
                &out.preparation,
                &track.preparation,
            )
        });
        let planned_mashup =
            self.run.force_mashup || planned_type == Some(crate::transition_styles::Style::Mashup);
        let planned_build = planned_type == Some(crate::transition_styles::Style::BassSwap);
        let preroll = if planned_mashup {
            self.loaded_track(active)
                .and_then(|out| out.preparation.bpm)
                .map(|bpm| {
                    2. * self.fade_seconds as f64
                        + self.run.transitions.mashup_beats as f64 * 60.
                            / (bpm * self.deck_rate(active))
                })
                .unwrap_or(self.fade_seconds as f64)
        } else if planned_build {
            self.loaded_track(active)
                .and_then(|out| out.preparation.bpm)
                .map(|bpm| 16. * 60. / (bpm * self.deck_rate(active)))
                .unwrap_or(self.fade_seconds as f64)
        } else {
            self.fade_seconds as f64
        };
        if automatic_section
            && cue.is_none()
            && paired
            && d != active
            && (self.run.auto || execution == Execution::AutoFade)
            && let Some(plan) = amp_core::transition_plan::landing(
                &track.preparation,
                track.preparation.cue_in,
                rate as f64,
                preroll,
            )
        {
            track.preparation.cue_in = plan.entry;
            if planned_build {
                track
                    .preparation
                    .extensions
                    .insert("runtime_build_swap".into(), json!(true));
            }
            track.preparation.extensions.insert(
                "runtime_mix_landing".into(),
                serde_json::json!(plan.landing),
            );
        }
        Ok(rate)
    }
    fn call_track(
        &mut self,
        index: usize,
        cue: Option<&str>,
        deck: Deck,
        execution: Execution,
    ) -> Result<(), String> {
        self.call_track_with_learning(index, cue, deck, execution, None)
    }
    fn call_track_with_learning(
        &mut self,
        index: usize,
        cue: Option<&str>,
        deck: Deck,
        execution: Execution,
        learning: Option<crate::learning_hooks::ManualLearning>,
    ) -> Result<(), String> {
        let d = if deck == Deck::Auto {
            let active = self.active_deck();
            if self.audio.as_ref().is_some_and(|a| a.playing(active)) {
                self.other_deck(active)
            } else {
                active
            }
        } else {
            self.requested_deck(deck, true)
        };
        self.note_remote_intent(d);
        self.remote_loads[d] = None;
        let active = self.active_deck();
        let paired = self.pair().contains(&d);
        if !paired && execution == Execution::AutoFade {
            return Err("Transitions target the assigned crossfade pair; use Play Now for a background layer".into());
        }
        if execution == Execution::LoadOnly && self.audio.as_ref().is_some_and(|a| a.playing(d)) {
            return Err("Load Only cannot replace a playing deck; select the idle deck".into());
        }
        if execution == Execution::AutoFade
            && self.audio.as_ref().is_some_and(|a| a.playing(active))
            && d != self.pair()[1 - usize::from(self.audio.as_ref().unwrap().fader() >= 0.5)]
        {
            return Err("Auto Fade requires the opposite deck".into());
        }
        if !self.remote_asset_ready(index)? {
            return Err(crate::library_remote::BUFFERING.into());
        }
        let admission = self.admit_remote_track(index, d)?;
        let playback_root = self.root_for_track(index);
        let mut track = self.fresh_track(index)?;
        let cue = cue.map(|cue| self.cue_seconds(index, cue)).transpose()?;
        self.ensure_audio()?;
        let rate = self.plan_track_start(&mut track, cue, d, execution)?;
        let engine = self.audio.as_mut().unwrap();
        if self.run.auto || self.auto {
            engine.load_automix(d, &playback_root, &track, execution == Execution::PlayNow)?;
        } else {
            engine.load(d, &playback_root, &track, execution == Execution::PlayNow)?;
        }
        self.commit_remote_track(d, admission)?;
        self.run.regular_deck_replaced(d);
        self.audio.as_ref().unwrap().set_rate(d, rate);
        if execution != Execution::LoadOnly {
            self.claim_playback(
                crate::playback_owner::Owner::Dj,
                d,
                execution == Execution::AutoFade,
            );
        }
        let engine = self.audio.as_mut().unwrap();
        self.pitch[d] = (rate - 1.) * 100.;
        self.loaded_snapshot[d] = Some(track.clone());
        self.loaded_origin[d] = Some(playback_root);
        self.loaded[d] = Some(index);
        if !paired {
            self.queue_manual_learning(d, learning);
            return Ok(());
        }
        self.auto = false;
        match execution {
            Execution::LoadOnly => self.run.preloaded = Some((d, index)),
            Execution::PlayNow => {
                self.run.preloaded = None;
                self.run.pending = None;
                self.run.pending_at = None;
                engine.set_fader((d % 2) as f32);
                if engine.playing(engine.controls.other(d)) {
                    engine.controls.play[engine.controls.other(d)].store(false, Relaxed);
                }
                self.run.active = d;
                self.record_song(index);
            }
            Execution::AutoFade => {
                self.run.preloaded = Some((d, index));
                self.run.pending = Some((d, Instant::now()));
            }
        }
        self.queue_manual_learning(d, learning);
        Ok(())
    }
    fn record_song(&mut self, index: usize) {
        if let Some(t) = self.library.as_ref().and_then(|l| l.tracks.get(index)) {
            let id = show::song_id(t);
            self.run.requests.retain(|s| *s != id);
            self.run.recent.push_back(show::song_id(t));
            while self.run.recent.len() > 1000 {
                self.run.recent.pop_front();
            }
        }
    }
    fn commit_smart_audible(&mut self) {
        let Some(profile) = self.run.profile.as_ref() else {
            return;
        };
        if self.playback_owner != crate::playback_owner::Owner::Dj {
            return;
        }
        let deck = self.active_deck();
        let pair = self.pair();
        if self.audio.as_ref().is_some_and(|a| {
            (deck == pair[0] && a.fader() >= 1. - 1e-4) || (deck == pair[1] && a.fader() <= 1e-4)
        }) {
            return;
        }
        if self.run.preloaded.is_some_and(|(d, _)| d == deck) {
            return;
        }
        if !self.audio.as_ref().is_some_and(|a| {
            a.load_current(deck)
                && a.loaded(deck)
                && a.controls.ready[deck].load(Relaxed)
                && a.playing(deck)
                && a.controls.position[deck].load(Relaxed) > 0
                && !a.controls.phones_only[deck].load(Relaxed)
        }) {
            return;
        }
        if self.loaded_origin[deck].as_deref() != Some(self.root.as_path()) {
            return;
        }
        if let Some(index) = self.loaded[deck] {
            let generation =
                self.audio.as_ref().unwrap().controls.deck_generation[deck].load(Relaxed);
            let event = (deck, index, generation);
            if self.run.smart_audible == Some(event) {
                return;
            }
            if let Some(track) = self.library.as_ref().and_then(|l| l.tracks.get(index)) {
                self.run
                    .smart_cycle
                    .played(&self.root.to_string_lossy(), &profile.id, track);
                self.run.smart_audible = Some(event);
            }
        }
    }
    fn preload_smart(&mut self) -> Result<(), String> {
        self.preload_variant(0, false)
    }
    fn auto_loaded_conflict(&self, candidate: &amp_core::Track) -> bool {
        // Reuse the inactive destination's retained song; never create another
        // copy on top of any other loaded deck, including the four side decks.
        self.loaded_track(self.active_deck())
            .is_some_and(|playing| amp_core::song_identity::same_song(candidate, playing))
            || self
                .auto_loaded_conflict_except(candidate, Some(self.requested_deck(Deck::Auto, true)))
    }
    fn auto_loaded_conflict_except(
        &self,
        candidate: &amp_core::Track,
        except: Option<usize>,
    ) -> bool {
        (0..self.loaded.len())
            .filter(|deck| Some(*deck) != except)
            .filter_map(|deck| self.loaded_track(deck))
            .any(|loaded| amp_core::song_identity::same_song(candidate, loaded))
    }
    fn preload_variant(&mut self, alternate: usize, opening: bool) -> Result<(), String> {
        self.commit_smart_audible();
        if self.cancel_changed_regular_queue() {
            return Err(self.status.clone());
        }
        if let Some((deck, _)) = self.run.preloaded
            && self.admit_staged_content(deck)
        {
            if self
                .loaded_track(deck)
                .is_some_and(|track| self.auto_loaded_conflict_except(track, Some(deck)))
            {
                return Err(
                    "Auto Mix stopped: the staged song is already loaded on another deck".into(),
                );
            }
            return Ok(());
        }
        while let Some(id) = self.run.requests.front().cloned() {
            let index = self
                .library
                .as_ref()
                .and_then(|l| l.tracks.iter().position(|t| show::song_id(t) == id))
                .filter(|index| {
                    !self.auto_loaded_conflict(&self.library.as_ref().unwrap().tracks[*index])
                })
                .filter(|index| {
                    self.run.profile.as_ref().is_none_or(|p| {
                        let track = &self.library.as_ref().unwrap().tracks[*index];
                        !p.excluded.contains(&id)
                            && p.filters.iter().all(|filter| filter.matches(track))
                            && (p.genres.is_empty()
                                || amp_core::genres::matches(&p.genres, &track.preparation))
                    })
                });
            if let Some(index) = index {
                if !self.remote_asset_ready(index)? {
                    return Err(crate::library_remote::BUFFERING.into());
                }
                match self.call_track(index, None, Deck::Auto, Execution::LoadOnly) {
                    Ok(()) => return Ok(()),
                    Err(e) => self.status = format!("Requested song unavailable: {e}"),
                }
            }
            self.run.requests.pop_front();
        }
        if self.run.has_regular_playlist() {
            return self.preload_regular(alternate, opening);
        }
        if self.run.profile.is_none() {
            let incoming = self.requested_deck(Deck::Auto, true);
            if let Some(index) = self.loaded[incoming]
                && self.audio.as_ref().is_some_and(|a| {
                    a.load_current(incoming)
                        && a.loaded(incoming)
                        && !a.playing(incoming)
                        && !a.controls.finished[incoming].load(Relaxed)
                })
            {
                self.run.preloaded = Some((incoming, index));
                return Ok(());
            }
        }
        let mut p = self
            .run
            .profile
            .as_ref()
            .ok_or("Load a Smart Playlist first")?
            .clone();
        p.style = self.run.style;
        p.excluded.extend(self.run.failed_songs.iter().cloned());
        if let Some(library) = &self.library {
            p.excluded.extend(
                library
                    .tracks
                    .iter()
                    .filter(|track| self.auto_loaded_conflict(track))
                    .map(show::song_id),
            );
        }
        if let Some(library) = &self.library {
            p.excluded.extend(
                library
                    .tracks
                    .iter()
                    .filter(|track| self.server_library.owns(&track.path))
                    .map(show::song_id),
            );
        }
        let current = self.loaded[self.active_deck()];
        let tracks = &self.library.as_ref().ok_or("Library unavailable")?.tracks;
        let target = self
            .run
            .progression
            .as_ref()
            .map(|p| p.next())
            .or(self.run.target)
            .or(p.target_energy)
            .or_else(|| {
                let count = tracks
                    .iter()
                    .filter(|t| show::eligible(&p, t))
                    .count()
                    .max(1);
                let progress = (self.run.arc_handoffs as usize % count) as f64
                    / count.saturating_sub(1).max(1) as f64;
                show::style_target(p.style, progress)
            });
        // Learned energy for this point in the session (never overrides an
        // explicit progression the owner is running).
        let target = if self.run.progression.is_some() {
            target
        } else {
            self.learned_target(&p, target)
        };
        let tracks = &self.library.as_ref().ok_or("Library unavailable")?.tracks;
        let cycle_candidates = self.run.smart_cycle.ranked(
            &self.root.to_string_lossy(),
            &p,
            tracks,
            current,
            target,
            None,
        );
        while let Some(index) = self.run.future_candidates.pop_front() {
            if cycle_candidates.contains(&index) {
                self.remember_transition_selection(
                    index,
                    target,
                    "Prepared queue order; musical eligibility checked",
                );
                return self.call_track(index, None, Deck::Auto, Execution::LoadOnly);
            }
        }
        loop {
            let tracks = &self.library.as_ref().ok_or("Library unavailable")?.tracks;
            let mut snapshot = self
                .loaded_track(self.active_deck())
                .map(|t| t.preparation.clone());
            if let (Some(snapshot), Some(audio)) = (&mut snapshot, &self.audio) {
                let active = self.active_deck();
                let available = audio.controls.key_lock_available[active].load(Relaxed);
                snapshot
                    .extensions
                    .insert("runtime_rank_rate".into(), json!(self.deck_rate(active)));
                snapshot.extensions.insert(
                    "runtime_rank_key_lock".into(),
                    json!(available && audio.controls.key_lock[active].load(Relaxed)),
                );
                snapshot
                    .extensions
                    .insert("runtime_rank_next_key_lock".into(), json!(available));
            }
            let outgoing_energy = self.exit_energy();
            let outgoing_position = self.automatic_exit(self.active_deck());
            let learning = self.run.learning.clone();
            let mut cycle = std::mem::take(&mut self.run.smart_cycle);
            let ranked = {
                let entry_plan = |candidate: &amp_core::Track| {
                    let mut planned = candidate.clone();
                    self.plan_track_start(
                        &mut planned,
                        None,
                        self.other_deck(self.active_deck()),
                        Execution::LoadOnly,
                    )?;
                    let at = planned.preparation.cue_in;
                    let energy = amp_core::energy_profile::mixing_profile(&candidate.preparation)
                        .and_then(|profile| profile.at(at));
                    Ok((at, energy))
                };
                cycle.ranked_with_context(
                    &self.root.to_string_lossy(),
                    &p,
                    tracks,
                    current,
                    target,
                    show::RankingContext {
                        preparation: snapshot.as_ref(),
                        outgoing_energy,
                        outgoing_position,
                        entry_plan: Some(&entry_plan),
                        learning: learning.as_ref(),
                    },
                )
            };
            self.run.smart_cycle = cycle;
            let offset = if opening && !ranked.is_empty() {
                opening_slot(ranked.len())
            } else {
                alternate.min(ranked.len().saturating_sub(1))
            };
            let mut index=*ranked.get(offset).ok_or("Auto Mix stopped: no playable next song matches this playlist's source and repeat rules")?;
            let wants_mashup = self.run.force_mashup
                || self
                    .run
                    .transitions
                    .for_mix(self.run.style)
                    .pick(self.run.completed_handoffs)
                    == Some(crate::transition_styles::Style::Mashup);
            if wants_mashup && let Some(out) = self.loaded_track(self.active_deck()) {
                let rate = self.deck_rate(self.active_deck());
                // Prefer a prepared compatible pair among the top energy-ranked candidates;
                // do not change eligibility, requests, or force a distant-energy song.
                if let Some(best) = ranked.iter().take(12).copied().find(|i| {
                    let next = &tracks[*i];
                    let in_rate =
                        out.preparation
                            .bpm
                            .zip(next.preparation.bpm)
                            .map_or(1., |(a, b)| {
                                amp_core::transition_plan::tempo_match(a, rate, b, 0.16)
                                    .map_or(1., |m| m.rate)
                            });
                    crate::mashup::compatible_with_keylock_at(
                        &out.preparation,
                        &next.preparation,
                        rate,
                        in_rate,
                        self.audio.as_ref().map_or([false, false], |audio| {
                            [
                                audio.controls.key_lock[self.active_deck()].load(Relaxed)
                                    && audio.controls.key_lock_available[self.active_deck()]
                                        .load(Relaxed),
                                audio.controls.key_lock[self.other_deck(self.active_deck())]
                                    .load(Relaxed),
                            ]
                        }),
                        [
                            {
                                let end = outgoing_position
                                    .or(out.preparation.cue_out)
                                    .or_else(|| {
                                        out.preparation.analysis.as_ref().map(|a| a.duration)
                                    })
                                    .unwrap_or(out.preparation.cue_in);
                                if end > 0. { end.next_down() } else { end }
                            },
                            {
                                let mut planned = next.clone();
                                if self
                                    .plan_track_start(
                                        &mut planned,
                                        None,
                                        self.other_deck(self.active_deck()),
                                        Execution::LoadOnly,
                                    )
                                    .is_err()
                                {
                                    return false;
                                }
                                planned.preparation.cue_in
                            },
                        ],
                    )
                    .unwrap_or_else(|error| {
                        eprintln!("Mashup key evidence unavailable: {error}");
                        false
                    }) && crate::stems::ready(&amp_core::music_sources::audio_path(
                        &self.root, &next.path,
                    ))
                    .is_some()
                }) {
                    index = best;
                }
            }
            if !self.remote_asset_ready(index)? {
                return Err(crate::library_remote::BUFFERING.into());
            }
            self.remember_transition_selection(
                index,
                target,
                "Ranked by tempo, key and entry-section energy",
            );
            match self.call_track(index, None, Deck::Auto, Execution::LoadOnly) {
                Ok(()) => return Ok(()),
                Err(error) => {
                    let track = &self.library.as_ref().unwrap().tracks[index];
                    let id = show::song_id(track);
                    self.status = format!("Skipping {}: {error}", track.title);
                    p.excluded.push(id.clone());
                    self.run.failed_songs.push(id);
                }
            }
        }
    }
    fn cancel_changed_regular_queue(&mut self) -> bool {
        let stale = self
            .run
            .regular
            .as_ref()
            .and_then(|r| r.reservation.as_ref())
            .is_some_and(|r| r.queue != self.queue);
        if !stale {
            return false;
        }
        if let Some((deck, _)) = self.run.preloaded
            && let Some(audio) = &mut self.audio
        {
            let outgoing = audio.controls.other(deck);
            if audio.playing(outgoing) {
                audio.set_fader((outgoing % 2) as f32);
                audio.stop(deck);
            } else if !audio.playing(deck) {
                audio.stop(deck);
            }
        }
        self.run.cancel_automation();
        if let Some(regular) = &mut self.run.regular {
            regular.reservation = None;
        }
        self.status =
            "Playlist queue changed; Auto Mix stopped. Turn it on again to use the updated order."
                .into();
        self.run.failure = Some(self.status.clone());
        true
    }
    fn start_reserved_regular(&mut self, deck: usize, index: usize) -> Result<(), String> {
        let reservation = self.run.regular.as_mut().and_then(|regular| {
            if regular
                .reservation
                .as_ref()
                .is_some_and(|r| r.deck == deck && r.index == index)
            {
                regular.reservation.take()
            } else {
                None
            }
        });
        let result = self.call_track(index, None, Deck::PHYSICAL[deck], Execution::PlayNow);
        if let Some(mut reservation) = reservation
            && let Some(regular) = &mut self.run.regular
        {
            if result.is_ok() {
                reservation.started = Instant::now();
            }
            regular.reservation = Some(reservation);
        }
        result
    }
    fn reserve_regular(&mut self, deck: usize, slot: usize, index: usize) {
        if let Some(regular) = &mut self.run.regular {
            regular.reservation = Some(RegularReservation {
                deck,
                slot,
                index,
                queue: self.queue.clone(),
                started: Instant::now(),
            });
        }
    }
    fn commit_regular(&mut self, deck: usize) {
        let Some(regular) = &mut self.run.regular else {
            return;
        };
        let Some(reservation) = regular.reservation.take() else {
            return;
        };
        if reservation.deck == deck
            && self.loaded[deck] == Some(reservation.index)
            && self.queue == reservation.queue
            && self.queue.get(reservation.slot) == Some(&reservation.index)
        {
            self.queue.remove(reservation.slot);
            self.queue_selected = None;
            regular.unstarted = false;
        }
    }
    // Initial Play Now is asynchronous: account for it only after its decoder is
    // current, ready and actually playing. A cancelled/failed preload consumes nothing.
    pub(super) fn commit_regular_audible_start(&mut self) {
        if self.cancel_changed_regular_queue() {
            return;
        }
        if !self.run.has_regular_playlist() {
            return;
        }
        let deck = if self.playback_owner == crate::playback_owner::Owner::Player {
            0
        } else {
            self.active_deck()
        };
        let audible = self.audio.as_ref().is_some_and(|a| {
            a.load_current(deck)
                && a.loaded(deck)
                && a.controls.ready[deck].load(Relaxed)
                && a.playing(deck)
        });
        if !audible {
            return;
        }
        let unstarted = self.run.regular.as_ref().is_some_and(|r| r.unstarted);
        if unstarted
            && self.run.regular.as_ref().unwrap().reservation.is_none()
            && self.loaded[deck] == self.queue.first().copied()
            && !self.queue.is_empty()
        {
            self.reserve_regular(deck, 0, self.queue[0]);
        }
        let starts_here = self
            .run
            .regular
            .as_ref()
            .and_then(|r| r.reservation.as_ref())
            .is_some_and(|r| {
                r.deck == deck
                    && (self.run.preloaded.is_none()
                        || self.playback_owner == crate::playback_owner::Owner::Player)
            });
        if starts_here {
            self.commit_regular(deck);
            if self.playback_owner == crate::playback_owner::Owner::Player {
                self.run.preloaded = None;
            }
        }
    }
    fn preload_regular(&mut self, alternate: usize, opening: bool) -> Result<(), String> {
        self.commit_regular_audible_start();
        let previous = self
            .run
            .regular
            .as_ref()
            .and_then(|r| r.reservation.as_ref())
            .map(|r| r.slot);
        if let Some(regular) = &mut self.run.regular {
            regular.reservation = None;
        }
        let tracks = &self.library.as_ref().ok_or("Library unavailable")?.tracks;
        let mut candidates: Vec<_> = self
            .queue
            .iter()
            .enumerate()
            .filter_map(|(slot, &index)| {
                tracks
                    .get(index)
                    .filter(|t| {
                        !self.run.failed_songs.contains(&show::song_id(t))
                            && !self.auto_loaded_conflict(t)
                    })
                    .map(|_| (slot, index))
            })
            .collect();
        if alternate > 0 && candidates.len() > 1 {
            candidates.retain(|(slot, _)| Some(*slot) != previous);
        }
        if opening || self.shuffle || alternate > 0 {
            let current = self.loaded[self.active_deck()];
            if candidates.iter().any(|(_, index)| Some(*index) != current) {
                candidates.retain(|(_, index)| Some(*index) != current);
            }
            if !candidates.is_empty() {
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .subsec_nanos() as usize;
                let len = candidates.len();
                candidates.rotate_left(seed % len);
            }
        }
        for (slot, index) in candidates {
            if self.run.failed_songs.contains(&show::song_id(
                &self.library.as_ref().unwrap().tracks[index],
            )) {
                continue;
            }
            if !self.remote_asset_ready(index)? {
                return Err(crate::library_remote::BUFFERING.into());
            }
            match self.call_track(index, None, Deck::Auto, Execution::LoadOnly) {
                Ok(()) => {
                    let deck = self
                        .run
                        .preloaded
                        .ok_or("Incoming playlist deck is unavailable")?
                        .0;
                    self.reserve_regular(deck, slot, index);
                    return Ok(());
                }
                Err(error) => {
                    let track = &self.library.as_ref().unwrap().tracks[index];
                    let id = show::song_id(track);
                    if !self.run.failed_songs.contains(&id) {
                        self.run.failed_songs.push(id);
                    }
                    self.status = format!("Skipping {}: {error}", track.title);
                }
            }
        }
        Err(if self.queue.is_empty() {"Playlist finished"} else {"No playable songs remain in this playlist; retry Auto Mix after restoring the unavailable files"}.into())
    }
    pub(super) fn recover_failed_song(&mut self, deck: usize, error: &str) {
        if self.playback_owner == crate::playback_owner::Owner::Player && deck == 0 {
            if let Some(track) = self.loaded_track(0) {
                self.player_sequence.failed.push(show::song_id(track));
            }
            if let Some(audio) = &mut self.audio {
                audio.stop(0);
            }
            self.player_sequence.advance = true;
            self.status = format!("Skipping unavailable Player song: {error}");
            return;
        }
        if !self.pair().contains(&deck) {
            if let Some(a) = &mut self.audio {
                a.stop(deck);
            }
            self.status = format!("Background deck {}: {error}", crate::deck_rack::NAMES[deck]);
            return;
        }
        if let Some(track) = self.loaded_track(deck) {
            let id = show::song_id(track);
            self.status = format!("Skipping {}: {error}", track.title);
            if !self.run.failed_songs.contains(&id) {
                self.run.failed_songs.push(id);
            }
        } else {
            self.status = error.into();
        }
        if let Some(audio) = &mut self.audio {
            audio.stop(deck);
        }
        if let Some(regular) = &mut self.run.regular
            && regular.reservation.as_ref().is_some_and(|r| r.deck == deck)
        {
            regular.reservation = None;
        }
        if self.run.preloaded.is_some_and(|(d, _)| d == deck) {
            self.run.preloaded = None;
            self.run.pending = None;
            self.run.pending_at = None;
            self.run.transition = None;
            if let Some(regular) = &mut self.run.regular {
                regular.reservation = None;
            }
        } else if self.run.transition.is_some() {
            // An outgoing decoder failed: the prepared incoming deck can take over.
            self.run.pending = self.run.preloaded.map(|(d, _)| (d, Instant::now()));
            self.run.transition = None;
        }
    }
    pub(super) fn execute_control(&mut self, action: Action) -> Result<(), String> {
        if self.output_admission.leased()
            && matches!(
                &action,
                Action::Play { .. }
                    | Action::QuantizedLaunch { .. }
                    | Action::Sampler { .. }
                    | Action::SideSampler { .. }
                    | Action::AutoDj { enabled: true }
                    | Action::AutoDjPause { paused: false }
                    | Action::StartLiveBroadcast { .. }
                    | Action::LoadPlaylist { .. }
                    | Action::LoadSmartPlaylist { .. }
                    | Action::RecallMusicScene { .. }
                    | Action::CallSong { .. }
                    | Action::Recognition { .. }
                    | Action::NextSong { .. }
                    | Action::PlayerNext
                    | Action::Previous
                    | Action::MixNext { .. }
                    | Action::AutoFade
                    | Action::RestartCue { .. }
                    | Action::CueDeck {
                        operation: crate::side_deck::Operation::Play,
                        ..
                    }
            )
        {
            return self.output_admission.local_allowed();
        }
        match action {
            Action::MarkContent {
                deck,
                value,
                expected,
            } => {
                let deck = self.requested_deck(deck, false);
                self.mark_remote_content(deck, &expected, value)?;
            }
            Action::FlagLastTransition { reason } => self.reports.flag_last(reason)?,
            Action::SaveMusicScene { name } => self.save_music_scene(&name)?,
            Action::RecallMusicScene { scene, execution } => {
                self.recall_music_scene(&scene, execution)?
            }
            Action::HotCue { deck, slot } => {
                let d = self.requested_deck(deck, false);
                if !(1..=8).contains(&slot) {
                    return Err("Hot cue slot must be 1–8".into());
                }
                let cue = self
                    .loaded_track(d)
                    .and_then(|t| crate::hot_cues::slot(&t.preparation, slot))
                    .ok_or("Hot cue is not saved on this deck")?
                    .seconds;
                let position = self.audio.as_ref().map_or(0., |a| a.source_position(d));
                self.seek_deck_relative(d, cue - position);
            }
            Action::DeckFilter { deck, value } => {
                if !value.is_finite() || !(-1. ..=1.).contains(&value) {
                    return Err("Filter must be -1 to 1".into());
                }
                let d = self.requested_deck(deck, false);
                self.mixer_panel.set_filter(d, value);
                let audio = self.audio.as_ref().ok_or("Load a deck first")?;
                self.mixer_panel.apply(audio);
            }
            Action::StopSampler { side, pad } => {
                if side > 1 || !(1..=9).contains(&pad) {
                    return Err("Choose sampler side 0/1 and pad 1–9".into());
                }
                let audio = if side == 0 {
                    self.audio.as_ref()
                } else {
                    self.right_sample_audio.as_ref()
                }
                .ok_or("Sampler bank is not loaded")?;
                audio.sample_stop(Some(pad - 1))?;
            }
            Action::GoogleCast { operation } => self.cast.google.remote(operation)?,
            Action::DeckKeyLock { deck, enabled } => {
                let d = self.requested_deck(deck, false);
                let a = self.audio.as_ref().ok_or("Load a deck first")?;
                if enabled && !a.controls.key_lock_available[d].load(Relaxed) {
                    return Err(
                        "Key Lock backend unavailable; install the matching amp-keylock library"
                            .into(),
                    );
                }
                a.controls.key_lock[d].store(enabled, Relaxed);
            }
            Action::BroadcastLevel { level, muted } => self
                .live_mix
                .as_ref()
                .ok_or("Start Live Broadcast first")?
                .set_level(level, muted)?,

            Action::SelectLive { deck } => {
                let d = self.requested_deck(deck, false);
                self.rack.live[d % 2] = d;
            }
            Action::AssignCrossfadePair { a, b } => {
                if self.run.auto {
                    return Err("Stop Auto DJ before reassigning its pair".into());
                }
                let pair = [self.requested_deck(a, false), self.requested_deck(b, false)];
                self.ensure_audio()?;
                self.audio.as_ref().unwrap().assign_pair(pair)?;
            }
            Action::MasterClock { bpm, quantization } => {
                self.ensure_audio()?;
                self.audio.as_ref().unwrap().set_clock(bpm, quantization)?;
            }
            Action::DeckSync { deck, enabled } => {
                let d = self.requested_deck(deck, false);
                self.audio
                    .as_ref()
                    .ok_or("Load a deck first")?
                    .sync(d, enabled)?;
            }
            Action::QuantizedLaunch { deck } => {
                let d = self.requested_deck(deck, false);
                self.audio.as_ref().ok_or("Load a deck first")?.launch(d)?;
                self.claim_playback(self.remote_owner(deck), d, false);
            }
            Action::DeckLoop {
                deck,
                enabled,
                beats,
            } => {
                if !(1..=64).contains(&beats) {
                    return Err("Loop length must be 1–64 beats".into());
                }
                let d = self.requested_deck(deck, false);
                let a = self.audio.as_ref().ok_or("Load a deck first")?;
                if enabled {
                    if !a.controls.looping[d].load(Relaxed) {
                        let bpm = self
                            .loaded_track(d)
                            .and_then(|t| t.preparation.bpm)
                            .ok_or("Prepare BPM before a beat loop")?;
                        a.loop_toggle(d, (beats as f64 * 60. / bpm) as f32)?;
                    }
                } else {
                    a.loop_stop(d);
                }
            }
            Action::DeckGain { deck, value } => {
                if !value.is_finite() || !(0. ..=1.).contains(&value) {
                    return Err("Deck volume must be 0–1".into());
                }
                let d = self.requested_deck(deck, false);
                self.channel_gain[d] = value;
                self.audio
                    .as_ref()
                    .ok_or("Load a deck first")?
                    .set_gain(d, value);
            }
            Action::DeckStems { deck, levels } => {
                if !levels
                    .iter()
                    .all(|n| n.is_finite() && (0. ..=1.).contains(n))
                {
                    return Err("Stem levels must be 0–1".into());
                }
                let d = self.requested_deck(deck, false);
                let a = self.audio.as_ref().ok_or("Load prepared stems first")?;
                if !a.controls.stem_controls_available(d) {
                    return Err("Stem controls unavailable on this deck".into());
                }
                if a.controls.pair_indices().contains(&d) {
                    self.run.cancel_effects(a);
                }
                for (stem, level) in levels.into_iter().enumerate() {
                    a.controls.stem_level[d][stem].store(level.to_bits(), Relaxed);
                    a.controls.stem_knobs[d][stem].store((level - 1.).to_bits(), Relaxed);
                }
            }
            Action::CrossfadeDuration { seconds } => {
                if !seconds.is_finite() || !(0.5..=30.).contains(&seconds) {
                    return Err("Mix duration must be 0.5–30 seconds".into());
                }
                crate::crossfade_settings::save(seconds).map_err(|e| e.to_string())?;
                self.fade_seconds = seconds;
            }
            Action::StopPlayer => {
                self.stop_player();
            }
            Action::StopAllDecks => {
                self.remote_loads = Default::default();
                self.remote_dj_load = None;
                self.run.auto = false;
                self.auto = false;
                self.run.cancel_automation();
                for d in 0..6 {
                    self.stop(d);
                }
            }
            Action::EmergencyMute => {
                self.volume = 0;
                if let Some(a) = &self.audio {
                    a.set_master(0.);
                }
                if let Some(a) = &self.right_sample_audio {
                    a.set_master(0.);
                }
            }
            Action::StopSamplers { side } => match side {
                Some(0) => {
                    if let Some(a) = &self.audio {
                        let _ = a.sample_stop(None);
                    }
                }
                Some(1) => {
                    if let Some(a) = &self.right_sample_audio {
                        let _ = a.sample_stop(None);
                    }
                }
                None => {
                    if let Some(a) = &self.audio {
                        let _ = a.sample_stop(None);
                    }
                    if let Some(a) = &self.right_sample_audio {
                        let _ = a.sample_stop(None);
                    }
                }
                _ => return Err("Sampler side must be 0 or 1".into()),
            },

            Action::StartLiveBroadcast {
                address,
                password,
                player_only,
            } => {
                let destination: std::net::SocketAddr = address
                    .parse()
                    .map_err(|_| "Use a LAN IP and port for the broadcast server")?;
                let lan = match destination.ip() {
                    std::net::IpAddr::V4(ip) => {
                        ip.is_private() || ip.is_loopback() || ip.is_link_local()
                    }
                    std::net::IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local(),
                };
                if !lan {
                    return Err("Live broadcast target must be on the local network".into());
                }
                self.ensure_audio()?;
                self.ensure_right_samples()?;
                self.live_mix = Some(crate::live_mix::Broadcast::start_source_normalized(
                    self.audio.as_ref().unwrap(),
                    self.right_sample_audio.as_ref().unwrap(),
                    address,
                    crate::live_mix::Destination::Broadcast { password },
                    player_only,
                    self.cast.normalize,
                )?);
            }
            Action::StopLiveBroadcast => {
                self.live_mix = None;
                if let Some(a) = &self.audio {
                    a.stop_broadcast_tap();
                }
                if let Some(a) = &self.right_sample_audio {
                    a.stop_broadcast_tap();
                }
            }
            Action::AdjustVolume { delta } => {
                if !delta.is_finite() || delta.abs() > 1. {
                    return Err("Volume adjustment must be between -1 and 1".into());
                }
                self.volume = (self.volume as f32 + delta * 100.).round().clamp(0., 100.) as u8;
                if let Some(audio) = &self.audio {
                    audio.set_master(self.volume as f32 / 100.);
                }
            }
            Action::SeekRelative { deck, seconds } => {
                if !seconds.is_finite() || seconds.abs() > 86400. {
                    return Err("Invalid seek".into());
                }
                let d = self.requested_deck(deck, false);
                if self.loaded_track(d).is_none() {
                    return Err("Load a song first".into());
                }
                self.seek_deck_relative(d, seconds);
            }
            Action::Previous => {
                if self.podcasts.previous_episode() {
                    return Ok(());
                }
                let index = self.loaded[0].ok_or("No current song")?;
                self.play(0, index.saturating_sub(1));
            }
            Action::PlayerNext => self.next(),
            Action::PlayerOptions { shuffle, repeat } => {
                if let Some(value) = shuffle {
                    self.shuffle = value;
                }
                if let Some(value) = repeat {
                    self.repeat_one = value;
                }
            }
            Action::LoadPlaylist { playlist } => {
                let (path, list) = self
                    .dj_browser
                    .playlists
                    .iter()
                    .find(|(path, _)| regular_playlist_id(path) == playlist)
                    .cloned()
                    .ok_or("Playlist unavailable; refresh the catalog")?;
                let library = self.library.as_ref().ok_or("Library unavailable")?;
                let indices: Vec<_> = list
                    .tracks
                    .iter()
                    .filter_map(|path| library.tracks.iter().position(|t| &t.path == path))
                    .collect();
                let first = *indices.first().ok_or("Playlist has no available songs")?;
                self.run.load_regular_playlist(list.name.clone());
                self.queue = indices;
                self.player_sequence.smart = None;
                self.player_sequence.explicit_regular = true;
                self.queue_selected = None;
                self.playlist_snapshot = Some((path, list));
                debug_assert_eq!(self.queue.first(), Some(&first));
                self.preload_variant(0, self.run.shuffle_opening)?;
            }
            Action::TransitionSettings {
                enabled,
                techniques,
                every,
                loop_build,
                stem_swap,
            } => {
                if !(1..=12).contains(&every) {
                    return Err("Effect frequency must be 1–12 mixes".into());
                }
                let settings = crate::transition_styles::Settings {
                    tempo_recovery: self.run.transitions.tempo_recovery,
                    enabled,
                    pace: self.run.transitions.pace,
                    timing: self.run.transitions.timing,
                    techniques,
                    every,
                    style: crate::transition_styles::Style::Variety,
                    loop_build: loop_build.unwrap_or(self.run.transitions.loop_build),
                    stem_swap: stem_swap.unwrap_or(self.run.transitions.stem_swap),
                    mashup: self.run.transitions.mashup,
                    mashup_beats: self.run.transitions.mashup_beats,
                };
                crate::transition_styles::save(settings)?;
                self.run.transitions = settings;
                self.run.scratch_assist = enabled;
            }
            Action::RequestSong { song, within } => {
                if !(1..=5).contains(&within) {
                    return Err("Request window must be 1–5 songs".into());
                }
                let index = self.find_song(&song)?;
                let track = &self.library.as_ref().unwrap().tracks[index];
                let id = show::song_id(track);
                if let Some(p) = &self.run.profile
                    && ((!p.genres.is_empty()
                        && !amp_core::genres::matches(&p.genres, &track.preparation))
                        || !p.filters.iter().all(|filter| filter.matches(track))
                        || p.excluded.contains(&id))
                {
                    return Err("That song does not match this Smart Playlist’s genre / analysis filters or is excluded".into());
                }
                if self.run.requests.contains(&id) {
                    return Err("That song is already requested".into());
                }
                let slot = self.run.requests.len()
                    + 1
                    + usize::from(
                        self.run.preloaded.is_some()
                            || self.run.pending.is_some()
                            || self.run.transition.is_some(),
                    );
                if slot > within as usize {
                    return Err(
                        "That request window is full; choose a later slot or wait for the queue"
                            .into(),
                    );
                }
                self.run.requests.push_back(id.clone());
                if let Some(p) = &mut self.run.profile
                    && !p.allowed.contains(&id)
                {
                    p.allowed.push(id);
                }
                self.status = format!(
                    "Requested {} · plays within {slot} songs while Auto DJ runs",
                    track.title
                );
            }
            Action::CallSong {
                song,
                cue,
                deck,
                execution,
            } => {
                let i = self.find_song(&song)?;
                let learning = self.capture_manual_learning(i);
                self.call_track_with_learning(i, cue.as_deref(), deck, execution, learning)?;
            }
            Action::PreloadNext => self.preload_smart()?,
            Action::NextSong { immediate } => {
                if self.playback_owner == crate::playback_owner::Owner::Player {
                    self.next();
                    return Ok(());
                }
                if self.run.profile.is_none()
                    && self.run.regular.is_none()
                    && !self.queue.is_empty()
                {
                    self.run.regular = Some(RegularRun {
                        unstarted: false,
                        reservation: None,
                    });
                }
                self.execute_control(Action::MixNext { immediate })?;
            }
            Action::SmartShuffle => {
                self.run.preloaded = None;
                self.preload_variant(1, false)?;
            }
            Action::Play { deck } => {
                if deck == Deck::Auto
                    && self.playback_owner == crate::playback_owner::Owner::Dj
                    && self.run.paused
                {
                    return self.execute_control(Action::AutoDjPause { paused: false });
                }
                let d = self.requested_deck(deck, false);
                self.transport_play(self.remote_owner(deck), d)?;
            }
            Action::Pause { deck } => {
                if deck == Deck::Auto {
                    self.pause_playback();
                    return Ok(());
                }
                let d = self.requested_deck(deck, false);
                if self.remote_owner(deck) != self.playback_owner {
                    return Err("DJ is not the active playback owner".into());
                }
                self.cancel_deck_automation(d);
                if let Some(a) = &mut self.audio {
                    a.pause(d);
                }
            }
            Action::Stop { deck } => {
                if deck == Deck::Auto {
                    self.stop_playback();
                    return Ok(());
                }
                if self.playback_owner != crate::playback_owner::Owner::Dj {
                    return Err("DJ is not the active playback owner".into());
                }
                let d = self.requested_deck(deck, false);
                self.stop(d);
            }
            Action::RestartCue { deck, cue } => {
                let d = self.requested_deck(deck, false);
                let i = self.loaded[d].ok_or("Deck is not loaded")?;
                self.call_track(i, cue.as_deref(), Deck::PHYSICAL[d], Execution::PlayNow)?;
            }
            Action::Fade {
                deck,
                master,
                target,
                seconds,
                stop_after,
            } => {
                let d = self.requested_deck(deck, false);
                let audio = self.audio.as_ref().ok_or("Audio engine is not running")?;
                if master {
                    audio.level_fade(2, target, seconds, stop_after)?;
                } else {
                    audio.fade_deck(d, target, seconds, stop_after)?;
                }
                if stop_after && (master || self.pair().contains(&d)) {
                    self.run.cancel_automation();
                }
            }
            Action::Duck { level, seconds } => {
                let a = self.audio.as_ref().ok_or("Audio engine is not running")?;
                let prior = a.master_level();
                a.level_fade(2, level, seconds, false)?;
                if self.run.ducked.is_none() {
                    self.run.ducked = Some(prior);
                }
            }
            Action::Restore { seconds } => {
                let level = self.run.ducked.ok_or("No ducked level to restore")?;
                self.audio
                    .as_ref()
                    .ok_or("Audio engine is not running")?
                    .level_fade(2, level, seconds, false)?;
                self.run.ducked = None;
            }
            Action::AutoFade => {
                self.execute_control(Action::MixNext { immediate: true })?;
            }
            Action::MixNext { immediate } => {
                if immediate && self.run.auto {
                    self.run.learning_skip = true;
                }
                // Repeated requests must not restart or cancel the in-flight handoff.
                // Keep its incoming track until completion, then refill the freed deck.
                if self.run.transition.is_some() || self.audio.as_ref().is_some_and(|a| a.fading())
                {
                    self.status =
                        "Mix in progress; the next song will load after the handoff".into();
                    return Ok(());
                }
                self.preload_smart()?;
                let d = self.run.preloaded.unwrap().0;
                let active = self.active_deck();
                self.claim_playback(crate::playback_owner::Owner::Dj, d, true);
                self.run.pending_at = if immediate {
                    None
                } else {
                    let a = self.audio.as_ref().ok_or("Audio engine is not running")?;
                    let position = a.source_position(active);
                    let p = &self
                        .loaded_track(active)
                        .ok_or("No active song")?
                        .preparation;
                    let last = p
                        .cue_out
                        .or(p.analysis.as_ref().map(|a| a.duration))
                        .map(|end| (end - self.fade_seconds as f64).max(position));
                    let cue = p
                        .manual_cues
                        .iter()
                        .chain(&p.cues)
                        .filter(|c| {
                            c.seconds > position + 0.5
                                && matches!(c.kind.as_str(), "grid" | "transition" | "mix_out")
                        })
                        .map(|c| c.seconds)
                        .min_by(f64::total_cmp);
                    Some(match (cue, last) {
                        (Some(a), Some(b)) => a.min(b),
                        (Some(a), None) => a,
                        (None, Some(b)) => b,
                        _ => position,
                    })
                };
                self.run.pending = Some((d, Instant::now()));
            }
            Action::AutoCrossfade { enabled } => self.run.crossfade = enabled,
            Action::LoadSmartPlaylist {
                playlist,
                execution,
                style,
                energy,
            } => {
                if self.scan.is_some() && self.library.is_none() {
                    return Err("Your music library is still scanning. Wait for the tracks to appear before starting Auto DJ.".into());
                }

                if energy.is_some_and(|e| !e.is_finite() || !(1. ..=10.).contains(&e)) {
                    return Err("Energy must be 1–10".into());
                }
                let p = self
                    .run
                    .settings
                    .playlists
                    .iter()
                    .find(|p| p.id == playlist)
                    .or_else(|| {
                        self.run
                            .settings
                            .playlists
                            .iter()
                            .find(|p| p.name.eq_ignore_ascii_case(&playlist))
                    })
                    .ok_or("Smart Playlist not found")?
                    .clone();
                if self.show_editor.playlist_unsaved(&p.id) {
                    return Err("This Smart Playlist has unsaved Library changes. Open it in Library and Save Playlist first.".into());
                }
                let matching_tracks = self.library.as_ref().map_or(0, |library| {
                    library
                        .tracks
                        .iter()
                        .filter(|track| show::eligible(&p, track))
                        .count()
                });
                if matching_tracks == 0 {
                    return Err("This saved Smart Playlist has no matching songs. Choose its Music Source in Library, then Save Playlist.".into());
                }
                self.run.failed_songs.clear();
                self.run.smart_cycle = Default::default();
                self.run.smart_audible = None;
                self.run.arc_handoffs = 0;
                self.run.choice = p.id.clone();
                self.run.planned_progression = p.energy_progression.clone();
                self.run.planned_force = false;
                self.run.progression = None;
                self.run.regular = None;
                self.run.profile = Some(p.clone());
                self.run.playlist = Some(p.id);
                self.run.style = style.unwrap_or(p.style);
                self.run.target = energy.or(p.target_energy);
                self.run.preloaded = None;
                self.run.pending = None;
                if execution == Execution::LoadOnly {
                    self.status = if self.run.auto {
                        format!(
                            "{} selected for Auto Mix ({} matching track{}). Upcoming songs use this source; current decks keep their songs.",
                            p.name,
                            matching_tracks,
                            if matching_tracks == 1 { "" } else { "s" }
                        )
                    } else {
                        format!(
                            "{} selected for Auto Mix ({} matching track{}). Turn Auto Mix ON to load and play its songs.",
                            p.name,
                            matching_tracks,
                            if matching_tracks == 1 { "" } else { "s" }
                        )
                    };
                }
                if execution != Execution::LoadOnly {
                    self.run.restart_learning_session();
                    self.run.failure = None;
                    self.run.crossfade = true;
                    self.preload_variant(
                        0,
                        self.run.shuffle_opening && execution == Execution::PlayNow,
                    )?;
                    let (d, i) = self.run.preloaded.unwrap();
                    if execution == Execution::PlayNow {
                        self.call_track(i, None, Deck::PHYSICAL[d], execution)?;
                    } else {
                        self.claim_playback(crate::playback_owner::Owner::Dj, d, true);
                        self.run.pending = Some((d, Instant::now()));
                    }
                    self.run.auto = true;
                    self.auto_dj_controls = true;
                }
            }
            Action::Recognition {
                song,
                playlist,
                recipient,
                team,
                milestone,
                cue,
                execution,
            } => {
                let playlist = playlist
                    .or_else(|| {
                        self.run
                            .settings
                            .playlists
                            .iter()
                            .find(|p| p.id == "recognition")
                            .map(|p| p.id.clone())
                    })
                    .or_else(|| self.run.playlist.clone())
                    .ok_or("Choose a saved playlist for Recognition")?;
                let context: Vec<_> = [recipient, team, milestone]
                    .into_iter()
                    .flatten()
                    .map(|v| v.trim().to_owned())
                    .filter(|v| !v.is_empty())
                    .collect();
                if context
                    .iter()
                    .any(|v| v.len() > 120 || v.chars().any(char::is_control))
                {
                    return Err(
                        "Recognition labels must be 1–120 characters without control characters"
                            .into(),
                    );
                }
                let assigned = song.or_else(|| {
                    self.run
                        .settings
                        .playlists
                        .iter()
                        .find(|p| p.id == playlist)
                        .and_then(|p| p.recognition_song.clone())
                });
                self.execute_control(Action::LoadSmartPlaylist {
                    playlist: playlist.clone(),
                    execution: Execution::LoadOnly,
                    style: None,
                    energy: None,
                })?;
                if let Some(song) = assigned {
                    let i = self.find_song(&song)?;
                    // LoadSmartPlaylist accepts both saved IDs and display names.
                    // Its resolved profile is the authority for this recognition.
                    let p = self
                        .run
                        .profile
                        .as_ref()
                        .ok_or("Recognition playlist unavailable")?;
                    if !show::eligible(p, &self.library.as_ref().unwrap().tracks[i]) {
                        return Err("Assigned recognition song is excluded by Library rules".into());
                    }
                    self.call_track(i, cue.as_deref(), Deck::Auto, execution)?;
                } else {
                    self.preload_smart()?;
                    let (d, i) = self.run.preloaded.unwrap();
                    self.call_track(i, cue.as_deref(), Deck::PHYSICAL[d], execution)?;
                }
                self.run.recognition_context = (!context.is_empty()).then(|| context.join(" · "));
            }
            Action::SetStyle { style } => {
                if self.run.auto && style != self.run.style {
                    self.learn_style(style);
                }
                self.run.style = style;
                self.run.preloaded = None;
            }
            Action::SetEnergy { target } => {
                if !target.is_finite() || !(1. ..=10.).contains(&target) {
                    return Err("Energy must be 1–10".into());
                }
                if let Some(p) = self.run.progression.as_ref() {
                    self.run.progression = Some(show::Progression::new(
                        self.current_energy().ok_or("Current energy unavailable")?,
                        target,
                        p.remaining().max(1),
                        p.hold,
                    )?);
                } else {
                    self.run.target = Some(target);
                }
                self.run.preloaded = None;
                self.run.pending = None;
                self.run.pending_at = None;
            }
            Action::EnergyStep { delta } => {
                if !delta.is_finite() {
                    return Err("Invalid energy increment".into());
                }
                let target = (self.run.target.or(self.current_energy()).unwrap_or(5.) + delta)
                    .clamp(1., 10.);
                self.execute_control(Action::SetEnergy { target })?;
            }
            Action::Progression {
                target,
                transitions,
                hold,
            } => {
                let start = self
                    .current_energy()
                    .ok_or("Current track needs reviewed energy metadata")?;
                let plan = show::Progression::new(start, target, transitions, hold)?;
                self.run.planned_progression = None;
                self.run.planned_force = false;
                if self.run.transition.is_some() {
                    self.run.progression = None;
                    self.run.planned_progression = Some(show::EnergyPlan {
                        arc: show::ArcShape::Linear,
                        target,
                        transitions,
                        hold,
                    });
                    self.run.planned_force = true;
                } else {
                    self.run.progression = Some(plan);
                    self.run.pending = None;
                    self.run.pending_at = None;
                }
                self.run.preloaded = None;
            }
            Action::CancelProgression => {
                self.run.progression = None;
                self.run.planned_progression = None;
                self.run.planned_force = false;
            }
            Action::ReverseProgression => {
                let old = self
                    .run
                    .progression
                    .as_ref()
                    .cloned()
                    .ok_or("No active progression")?;
                self.run.progression = Some(show::Progression::new(
                    self.current_energy().ok_or("Current energy unavailable")?,
                    old.start,
                    old.remaining().max(1),
                    old.hold,
                )?);
                self.run.preloaded = None;
            }
            Action::HoldEnergy => {
                self.run.planned_progression = None;
                self.run.planned_force = false;
                self.run.target = Some(self.current_energy().ok_or("Current energy unavailable")?);
                self.run.progression = None;
                self.run.preloaded = None;
            }
            Action::AutoDjPause { paused } => {
                if (self.run.profile.is_none() && !self.run.has_regular_playlist())
                    || self.run.playlist.is_none()
                {
                    return Err("Load a playlist first".into());
                }
                if self.run.transition.is_some()
                    || self.run.pending.is_some()
                    || self.audio.as_ref().is_some_and(|a| a.fading())
                {
                    return Err(
                        "Finish the current handoff before pausing or resuming Auto DJ".into(),
                    );
                }
                let active = self.active_deck();
                let pair = self.pair();
                let audio = self.audio.as_mut().ok_or("Audio engine is not running")?;
                if !audio.loaded(active) {
                    return Err("The active deck is not loaded".into());
                }
                self.run.cancel_effects(audio);
                for d in pair {
                    if !paused && d == active {
                        audio.play(d)?;
                    } else {
                        audio.pause(d);
                    }
                }
                if !paused {
                    self.run.prepare_learning_session();
                }
                self.run.auto = !paused;
                self.run.paused = paused;
                if !paused {
                    self.claim_playback(crate::playback_owner::Owner::Dj, active, false);
                }
                self.status = if paused {
                    "Auto Mix paused; resume to continue the loaded playlist".into()
                } else {
                    "Auto Mix ON; continuing the loaded playlist".into()
                };
            }
            Action::AutoDj { enabled } => {
                self.commit_regular_audible_start();
                if enabled {
                    self.run.prepare_learning_session();
                }
                if !enabled {
                    self.auto_dj_controls = false;
                }
                self.run.paused = false;
                if enabled && self.run.playlist.is_none() {
                    return Err("Load a playlist first".into());
                }
                // An explicit restart retries songs skipped by the previous run.
                if enabled {
                    self.run.failure = None;
                    self.run.crossfade = true;
                    self.run.failed_songs.clear();
                }
                // Do not claim ON until loading/starting the first song succeeds.
                self.run.auto = false;
                if enabled
                    && !((self.playback_owner == crate::playback_owner::Owner::Dj
                        || (self.run.has_regular_playlist()
                            && self.run.regular.as_ref().is_some_and(|r| !r.unstarted)))
                        && self
                            .audio
                            .as_ref()
                            .is_some_and(|a| a.playing(self.active_deck())))
                {
                    // Explicitly staged songs and requests take priority on either side.
                    self.preload_variant(0, self.run.shuffle_opening)?;
                    let (d, i) = self.run.preloaded.ok_or("No playable song to start")?;
                    if self
                        .run
                        .regular
                        .as_ref()
                        .is_some_and(|r| r.reservation.is_none())
                        && let Some(slot) = self.queue.iter().position(|idx| *idx == i)
                    {
                        self.reserve_regular(d, slot, i);
                    }
                    self.start_reserved_regular(d, i)?;
                }
                self.run.auto = enabled;
                if enabled {
                    self.claim_playback(crate::playback_owner::Owner::Dj, self.active_deck(), true);
                    let active = self.active_deck();
                    let other = self.other_deck(active);
                    if let Some(audio) = &self.audio
                        && audio.playing(active)
                        && audio.playing(other)
                        && !audio.fading()
                    {
                        if (audio.fader() - (active % 2) as f32).abs() < 0.001 {
                            audio.controls.play[other].store(false, Relaxed);
                        } else {
                            audio.settle_pair(active, self.fade_seconds)?;
                            self.run.transition = Some(active);
                        }
                    }
                }
                if !enabled {
                    if let Some(audio) = &self.audio {
                        self.run.cancel_effects(audio);
                        audio.set_fader(audio.fader());
                    }
                    self.run.cancel_automation();
                }
                self.status = if enabled {
                    format!(
                        "Auto Mix ON · {}",
                        self.run.playlist.as_deref().unwrap_or("loaded playlist")
                    )
                } else {
                    "Auto Mix OFF; manual deck playback is retained".into()
                };
            }
            Action::ManualLock { enabled } => {
                if enabled {
                    // Compatibility for older remotes: this now means Auto Mix OFF,
                    // never a second hidden mode that can prevent later handoffs.
                    self.execute_control(Action::AutoDj { enabled: false })?;
                }
            }
            Action::SetCrossfader { value } => {
                if !value.is_finite() || !(0. ..=1.).contains(&value) {
                    return Err("Crossfader must be 0–1".into());
                }
                self.audio
                    .as_ref()
                    .ok_or("Audio engine is not running")?
                    .set_fader(value);
                self.run.transition = None;
            }
            Action::CueDeck { side, operation } => self.cue_command(side, operation)?,
            Action::SideSampler { side, pad } => {
                if side > 1 || !(1..=9).contains(&pad) {
                    return Err("Sampler side is 0/1 and pad is 1–9".into());
                }
                if side == 0 {
                    self.audio
                        .as_ref()
                        .ok_or("Load the left sampler first")?
                        .sample_trigger(pad - 1)?;
                } else {
                    self.right_sample_audio
                        .as_ref()
                        .ok_or("Load the right sampler first")?
                        .sample_trigger(pad - 1)?;
                }
                self.claim_playback(crate::playback_owner::Owner::Dj, usize::MAX, false);
            }
            Action::Sampler { pad } => {
                if !(1..=9).contains(&pad) {
                    return Err("Sampler pad must be 1–9".into());
                }
                self.audio
                    .as_ref()
                    .ok_or("Load sampler effects in DJ first")?
                    .sample_trigger(pad - 1)?;
                self.claim_playback(crate::playback_owner::Owner::Dj, usize::MAX, false);
            }
        }
        Ok(())
    }
    fn automatic_exit(&self, deck: usize) -> Option<f64> {
        if !self.run.auto {
            return None;
        }
        let track = self.loaded_track(deck)?;
        let duration = track
            .preparation
            .analysis
            .as_ref()
            .map(|a| a.duration)
            .or_else(|| {
                let audio = self.audio.as_ref()?;
                Some(
                    audio.source_position(deck)
                        + audio.remaining(deck)? as f64 * self.deck_rate(deck),
                )
            })?;
        // Protect the whole planned transition, including a vocal hold or
        // buildup, rather than reserving only its final crossfade ramp.
        let incoming = self.other_deck(deck);
        let transition = match self
            .run
            .transitions
            .for_mix(self.run.style)
            .pick(self.run.completed_handoffs)
        {
            Some(crate::transition_styles::Style::Mashup) => self
                .mashup_pair_plan(deck, incoming)
                .map_or(self.fade_seconds, |(_, hold)| 2. * self.fade_seconds + hold),
            Some(crate::transition_styles::Style::BassSwap) => self
                .build_drop_pair_plan(deck, incoming)
                .map_or(self.fade_seconds, |(_, seconds)| seconds),
            Some(crate::transition_styles::Style::Scratch) => track
                .preparation
                .bpm
                .map(|b| (60. / (b * self.deck_rate(deck))) as f32)
                .map_or(self.fade_seconds, |beat| {
                    4. * beat + self.fade_seconds.min(beat)
                }),
            _ => self.fade_seconds,
        };
        Some(amp_core::dj_phrasing::exit(
            &track.preparation,
            self.run.style,
            self.run.transitions.pace,
            duration,
            transition as f64 * self.deck_rate(deck),
        ))
    }
    fn exit_energy(&self) -> Option<f64> {
        let active = self.active_deck();
        let t = self.loaded_track(active)?;
        let profile = amp_core::energy_profile::mixing_profile(&t.preparation)?;
        let end = self
            .automatic_exit(active)
            .unwrap_or_else(|| t.preparation.cue_out.unwrap_or(profile.duration));
        profile
            .at((end - self.fade_seconds as f64 * (self.deck_rate(active)))
                .max(t.preparation.cue_in))
    }
    fn current_energy(&self) -> Option<f64> {
        let active = self.active_deck();
        if !self
            .audio
            .as_ref()
            .is_some_and(|a| a.load_current(active) && a.loaded(active))
        {
            return None;
        }
        self.loaded_track(active).and_then(|t| {
            amp_core::energy_profile::mixing_profile(&t.preparation)
                .and_then(|p| {
                    self.audio
                        .as_ref()
                        .and_then(|a| p.at(a.source_position(active)))
                })
                .map(|e| 1. + e * 9.)
                .or_else(|| show::energy(&t.preparation))
        })
    }
    pub(super) fn performance_tick(&mut self) {
        self.enforce_playback_owner();
        if let Some(audio) = &self.audio {
            let festival = self.run.auto
                && self.run.style == Style::Festival
                && self.playback_owner == crate::playback_owner::Owner::Dj;
            let pair = self.pair();
            for (deck, enabled) in audio.controls.festival.iter().enumerate() {
                enabled.store(festival && pair.contains(&deck), Relaxed);
            }
        }
        let reporting_active = self.run.transition.is_some() || self.run.pending.is_some();
        let reporting_audible = self
            .audio
            .as_ref()
            .is_some_and(|a| a.fading() && a.controls.fade_started.load(Relaxed))
            || self.run.effect_bridge.as_ref().is_some_and(|e| e.engaged);
        self.sync_transition_report(reporting_active, reporting_audible);
        if self.cancel_changed_regular_queue() {
            return;
        }
        self.commit_regular_audible_start();
        self.commit_smart_audible();
        if (self.run.auto || self.run.pending.is_some() || self.run.transition.is_some())
            && let Some((deck, _)) = self
                .run
                .preloaded
                .or(self.run.pending.map(|(deck, _)| (deck, 0)))
            && !self.admit_staged_content(deck)
        {
            return;
        }
        if self.run.auto
            && self.run.has_regular_playlist()
            && self.run.preloaded.is_none()
            && let Some((deck, started)) = self
                .run
                .regular
                .as_ref()
                .and_then(|r| r.reservation.as_ref())
                .map(|r| (r.deck, r.started))
            && self
                .audio
                .as_ref()
                .is_some_and(|a| !a.load_current(deck) || !a.controls.ready[deck].load(Relaxed))
        {
            if started.elapsed() > Duration::from_secs(15) {
                self.recover_failed_song(
                    deck,
                    "Initial playlist song did not become ready; trying another song",
                );
            }
            return;
        }
        // Every temporary effect must release its transport when automation stops.
        if ((self.run.pending.is_none() && self.run.transition.is_none())
            || !self.run.scratch_assist)
            && let Some(audio) = &self.audio
        {
            self.run.cancel_effects(audio);
        }

        if let Some(audio) = &self.audio
            && let Some(label) = self.run.tick_effect(audio)
        {
            self.status = label;
        }

        if self.run.auto
            && let Some((deck, _)) = self.run.preloaded
            && self.audio.as_ref().is_some_and(|a| {
                a.load_current(deck) && a.controls.finished[deck].load(Relaxed) && !a.playing(deck)
            })
        {
            self.recover_failed_song(
                deck,
                "No playable audio at the saved cue; trying another song",
            );
        }

        if (self.run.auto || self.run.planned_force)
            && self.run.transition.is_none()
            && self.run.progression.is_none()
            && let Some(start) = self.current_energy()
            && let Some(plan) = self.run.planned_progression.take()
        {
            self.run.progression =
                show::Progression::new(start, plan.target, plan.transitions, plan.hold)
                    .and_then(|p| p.with_arc(plan.arc))
                    .ok();
        }
        self.run.active = self.active_deck();
        if let Some((incoming, started)) = self.run.pending {
            if self
                .loaded_track(incoming)
                .is_some_and(|track| self.auto_loaded_conflict_except(track, Some(incoming)))
            {
                self.run.cancel_automation();
                self.status = "Auto Mix stopped: this song is already loaded on another deck; current audio retained".into();
                return;
            }
            let feedback_skip = self.run.feedback_handoff == Some(started);
            let ready = self.audio.as_ref().is_some_and(|a| {
                a.load_current(incoming)
                    && a.loaded(incoming)
                    && a.controls.ready[incoming].load(Relaxed)
            });
            let due = self.run.pending_at.is_none_or(|due| {
                self.audio.as_ref().is_some_and(|a| {
                    a.controls.finished[self.other_deck(incoming)].load(Relaxed)
                        || a.source_position(self.other_deck(incoming)) >= due
                })
            });
            if !ready && started.elapsed() > Duration::from_secs(15) {
                self.recover_failed_song(
                    incoming,
                    "Incoming deck did not become ready; trying another song",
                );
            } else if ready
                && due
                && !self.audio.as_ref().is_some_and(|audio| {
                    audio
                        .controls
                        .pair_indices()
                        .iter()
                        .any(|deck| audio.section_busy(*deck))
                })
            {
                let outgoing = self.other_deck(incoming);
                if self.run.auto {
                    self.match_auto_pair(outgoing, incoming);
                }
                let unsafe_reason =
                    self.audio
                        .as_ref()
                        .map_or(Some("Audio output is unavailable"), |audio| {
                            if !audio.playing(outgoing) {
                                Some("Outgoing deck is paused")
                            } else if audio.position(outgoing) <= 0.3 {
                                Some("Outgoing deck has just started")
                            } else if audio.controls.looping[outgoing].load(Relaxed) {
                                Some("Outgoing deck is looping")
                            } else if audio.remaining(outgoing).is_some_and(|r| r <= 0.9) {
                                Some("Outgoing song has less than one second left")
                            } else {
                                None
                            }
                        });
                let safe = unsafe_reason.is_none();
                let beat = self
                    .loaded_track(outgoing)
                    .and_then(|t| t.preparation.bpm)
                    .filter(|bpm| bpm.is_finite() && (40. ..=240.).contains(bpm))
                    .map(|bpm| (60. / (bpm * (self.deck_rate(outgoing)))) as f32);
                let mut trick_decision = if feedback_skip {
                    crate::transition_styles::Decision {
                        reason: "Feedback skip: clean handoff".into(),
                        ..Default::default()
                    }
                } else if self.run.force_mashup
                    || (self.run.auto && self.run.effect_done != Some(started))
                {
                    self.loaded_track(outgoing).zip(self.loaded_track(incoming)).map(|(out, next)| {
                        let mut settings = self.run.transitions.for_mix(self.run.style);
                        let completed = if self.run.force_mashup {
                            settings.enabled = true; settings.every = 1; settings.style = crate::transition_styles::Style::Mashup; settings.mashup = true; 0
                        } else { self.run.completed_handoffs };
                        settings.decide_for_pair(completed, &out.preparation, &next.preparation, |style| {
                            use crate::transition_styles::Style;
                            if let Some(reason) = unsafe_reason { return Err(reason.into()); }
                            let audio = self.audio.as_ref().ok_or("Audio output is unavailable")?;
                            match style {
                                Style::Scratch => {
                                    let grid = crate::mix_schedule::safe_grid_at_rates(&out.preparation, &next.preparation,
                                        audio.source_position(incoming), audio.source_position(outgoing)-audio.position(outgoing),
                                        self.run.transitions.timing, self.deck_rate(outgoing), self.deck_rate(incoming))
                                        .ok_or("Matched grids and quantized timing are required")?;
                                    audio.scratch_plan(self.fade_seconds, grid, beat.ok_or("Outgoing BPM is missing")?).map(|_| ())
                                }
                                Style::LoopBuild if !beat.is_some_and(|beat| self.fade_seconds >= beat*6. && audio.remaining(outgoing).is_some_and(|r| r > beat*4.+0.3)) => Err("Not enough beats for a loop buildup".into()),
                                Style::StemSwap if !audio.controls.pair_indices().iter().all(|d| audio.controls.stems_loaded[*d].load(Relaxed)) => Err("Both stem sets must be ready".into()),
                                Style::BassSwap if self.run.style == amp_core::show::Style::Festival && self.build_drop_pair_plan(outgoing, incoming).is_none() => Err("Festival needs matching drops on both songs".into()),
                                Style::StemSwap | Style::BassSwap => {
                                    use amp_core::transition_plan::*;
                                    let requested = if style == Style::StemSwap { Handoff::StemSwap } else { Handoff::BassSwap };
                                    let remaining = audio.remaining(outgoing).map(|tail| if self.run.auto { self.automatic_exit(outgoing).map_or(tail, |end| tail.min(((end-audio.source_position(outgoing))/self.deck_rate(outgoing)).max(0.) as f32)) } else { tail });
                                    let plan = plan_transition(timing_snapshot(&out.preparation, audio.controls.stems_loaded[outgoing].load(Relaxed)), timing_snapshot(&next.preparation, audio.controls.stems_loaded[incoming].load(Relaxed)), requested_timing(self.run.transitions.timing), requested, self.deck_rate(outgoing), 0.16, self.fade_seconds as f64, remaining.map_or(f64::NAN, f64::from));
                                    if plan.handoff == requested { Ok(()) } else { Err("Handoff needs matched beat grids, quantized timing and enough transition time".into()) }
                                }
                                Style::Mashup if self.mashup_pair_plan(outgoing, incoming).is_none() => Err("Mashup needs prepared stems, compatible tempo, tuning and grids".into()),
                                _ => Ok(()),
                            }
                        })
                    }).unwrap_or_else(|| crate::transition_styles::Decision { reason: "A loaded song snapshot is missing".into(), ..Default::default() })
                } else {
                    crate::transition_styles::Decision {
                        reason: "Manual handoff or effect already performed".into(),
                        ..Default::default()
                    }
                };
                let chosen = trick_decision.chosen;
                let flourish =
                    !self.run.auto && chosen == Some(crate::transition_styles::Style::Scratch);
                let effect_plan =
                    if safe && chosen == Some(crate::transition_styles::Style::LoopBuild) {
                        beat.filter(|beat| {
                            self.fade_seconds >= beat * 6.
                                && self.audio.as_ref().is_some_and(|a| {
                                    a.remaining(outgoing).is_some_and(|r| r > beat * 4. + 0.3)
                                })
                        })
                        .map(|beat| (crate::transition_styles::Style::LoopBuild, beat * 4.))
                    } else if safe && chosen == Some(crate::transition_styles::Style::StemSwap) {
                        self.audio.as_ref().map(|a| {
                            let stems = a
                                .controls
                                .pair_indices()
                                .iter()
                                .all(|d| a.controls.stems_loaded[*d].load(Relaxed));
                            (
                                if stems {
                                    crate::transition_styles::Style::StemSwap
                                } else {
                                    crate::transition_styles::Style::BassSwap
                                },
                                0.,
                            )
                        })
                    } else if safe
                        && matches!(
                            chosen,
                            Some(
                                crate::transition_styles::Style::Brake
                                    | crate::transition_styles::Style::Filter
                            )
                        )
                    {
                        // These are time-based envelopes, not beat-loop captures.
                        Some((chosen.unwrap(), 0.125))
                    } else if safe
                        && matches!(
                            chosen,
                            Some(
                                crate::transition_styles::Style::Stutter
                                    | crate::transition_styles::Style::BassSwap
                            )
                        )
                    {
                        beat.map(|beat| (chosen.unwrap(), (beat / 4.).clamp(0.03, 0.25)))
                    } else {
                        None
                    };
                let bridge_needed = !feedback_skip
                    && !self.run.auto
                    && self.run.scratch_assist
                    && !(chosen.is_none()
                        && self
                            .run
                            .transitions
                            .for_mix(self.run.style)
                            .pick(self.run.completed_handoffs)
                            .is_some())
                    && self.run.effect_done != Some(started)
                    && self.audio.as_ref().is_some_and(|a| {
                        a.playing(outgoing)
                            && a.position(outgoing) > 0.25
                            && !a.controls.looping[outgoing].load(Relaxed)
                    })
                    && (flourish
                        || (matches!(
                            self.run.transitions.style,
                            crate::transition_styles::Style::Variety
                                | crate::transition_styles::Style::Scratch
                        ) && self.run.transitions.techniques[0]
                            && chosen.is_none()
                            && self
                                .loaded_track(outgoing)
                                .and_then(|t| t.preparation.bpm)
                                .zip(self.loaded_track(incoming).and_then(|t| t.preparation.bpm))
                                .is_some_and(|(a, b)| {
                                    let ratio = a * (self.deck_rate(outgoing)) / b;
                                    !(0.84..=1.16).contains(&ratio)
                                })));
                if bridge_needed || self.run.scratch_bridge.is_some() {
                    let (_, started) = *self
                        .run
                        .scratch_bridge
                        .get_or_insert((outgoing, Instant::now()));
                    let elapsed = started.elapsed();
                    let audio = self.audio.as_ref().unwrap();
                    let duration = if flourish { 360 } else { 180 };
                    if elapsed < Duration::from_millis(duration) {
                        audio.scratch(
                            outgoing,
                            true,
                            scratch_phrase(elapsed.as_secs_f32(), flourish),
                        );
                        self.status = "Scratch-assisted transition".into();
                        return;
                    }
                    audio.scratch(outgoing, false, 1.);
                    self.run.scratch_bridge = None;
                    self.run.effect_done = Some(started);
                }

                let a = self.audio.as_ref().unwrap();
                if !a.playing(self.other_deck(incoming))
                    || a.remaining(self.other_deck(incoming))
                        .is_some_and(|remaining| remaining < 0.15)
                {
                    // The outgoing song may end between the UI tick and fade request.
                    // A ready next song can take over without disabling continuous mixing.
                    a.controls.play[self.other_deck(incoming)].store(false, Relaxed);
                    a.controls.play[incoming].store(true, Relaxed);
                    a.set_fader((incoming % 2) as f32);
                    trick_decision.chosen = None;
                    trick_decision.reason =
                        "Outgoing song ended; direct handoff without a trick".into();
                    self.record_trick_decision(outgoing, incoming, trick_decision);
                    self.complete_change(incoming);
                } else if incoming != self.pair()[1 - usize::from(a.fader() >= 0.5)] {
                    self.status =
                        "Crossfader changed after preload; request the next song again".into();
                    self.run.cancel_automation();
                } else {
                    let build_plan = if chosen == Some(crate::transition_styles::Style::BassSwap) {
                        self.build_drop_pair_plan(outgoing, incoming)
                    } else {
                        None
                    };
                    let remaining = a.remaining(outgoing).map(|tail| {
                        if !self.run.auto {
                            return tail;
                        }
                        self.automatic_exit(outgoing).map_or(tail, |end| {
                            tail.min(
                                ((end - a.source_position(outgoing)) / self.deck_rate(outgoing))
                                    .max(0.) as f32,
                            )
                        })
                    });
                    let decision = self
                        .loaded_track(outgoing)
                        .zip(self.loaded_track(incoming))
                        .map(|(out, next)| {
                            use amp_core::transition_plan::*;
                            plan_transition(
                                timing_snapshot(
                                    &out.preparation,
                                    a.controls.stems_loaded[outgoing].load(Relaxed),
                                ),
                                timing_snapshot(
                                    &next.preparation,
                                    a.controls.stems_loaded[incoming].load(Relaxed),
                                ),
                                requested_timing(self.run.transitions.timing),
                                match chosen {
                                    Some(crate::transition_styles::Style::StemSwap) => {
                                        Handoff::StemSwap
                                    }
                                    Some(crate::transition_styles::Style::BassSwap) => {
                                        Handoff::BassSwap
                                    }
                                    _ => Handoff::Fade,
                                },
                                self.deck_rate(outgoing),
                                0.16,
                                self.fade_seconds as f64,
                                remaining.map_or(f64::NAN, f64::from),
                            )
                        });
                    let seconds = build_plan.map_or_else(
                        || amp_core::transition_plan::tail_fade(self.fade_seconds, remaining),
                        |(_, seconds)| seconds,
                    );
                    let seconds = self
                        .loaded_track(outgoing)
                        .zip(self.loaded_track(incoming))
                        .map_or(seconds, |(out, next)| {
                            let observed = (
                                amp_core::key_timeline::harmonic_at(
                                    &out.preparation,
                                    a.source_position(outgoing),
                                ),
                                amp_core::key_timeline::harmonic_at(
                                    &next.preparation,
                                    a.source_position(incoming),
                                ),
                            );
                            let clash = match observed {
                                (Ok((ak, ac)), Ok((bk, bc))) => {
                                    amp_core::transition_plan::harmonic_cost(
                                        ak,
                                        bk,
                                        ac,
                                        bc,
                                        self.deck_rate(outgoing),
                                        self.deck_rate(incoming),
                                        a.controls.key_lock[outgoing].load(Relaxed),
                                        a.controls.key_lock[incoming].load(Relaxed),
                                    ) >= 1.8
                                }
                                (Err(error), _) | (_, Err(error)) => {
                                    eprintln!("Transition key evidence unavailable: {error}");
                                    true
                                }
                            };
                            if clash { seconds.min(4.) } else { seconds }
                        });
                    let dual_vocals = self
                        .loaded_track(outgoing)
                        .zip(self.loaded_track(incoming))
                        .is_some_and(|(out, next)| {
                            let active = |p: &amp_core::Preparation, start| {
                                p.extensions
                                    .get("vocal_profile")
                                    .and_then(|v| {
                                        serde_json::from_value::<
                                            amp_core::vocal_profile::VocalProfile,
                                        >(v.clone())
                                        .ok()
                                    })
                                    .is_some_and(|v| v.active(start, seconds as f64, 0.45))
                            };
                            !a.controls.stems_loaded[outgoing].load(Relaxed)
                                && active(&out.preparation, a.source_position(outgoing))
                                && active(&next.preparation, a.source_position(incoming))
                        });
                    let seconds = if dual_vocals {
                        seconds.min(4.)
                    } else {
                        seconds
                    };
                    let variable = self
                        .loaded_track(outgoing)
                        .zip(self.loaded_track(incoming))
                        .is_some_and(|(out, next)| {
                            [out, next]
                                .iter()
                                .any(|track| amp_core::beat_timeline::present(&track.preparation))
                        });
                    let grid = self
                        .loaded_track(outgoing)
                        .zip(self.loaded_track(incoming))
                        .and_then(|(out, next)| {
                            crate::mix_schedule::safe_grid_at_rates(
                                &out.preparation,
                                &next.preparation,
                                a.source_position(incoming),
                                a.source_position(outgoing) - a.position(outgoing),
                                self.run.transitions.timing,
                                self.deck_rate(outgoing),
                                self.deck_rate(incoming),
                            )
                        });
                    let mashup_plan = if chosen == Some(crate::transition_styles::Style::Mashup) {
                        self.mashup_pair_plan(outgoing, incoming)
                    } else {
                        None
                    };
                    a.set_handoff_mode(effect_plan.map_or(0, |(style, _)| match style {
                        crate::transition_styles::Style::StemSwap => 2,
                        crate::transition_styles::Style::BassSwap => 1,
                        _ => 0,
                    }));
                    if let Some(decision) = &decision {
                        use amp_core::transition_plan::Handoff;
                        if matches!(
                            chosen,
                            Some(
                                crate::transition_styles::Style::StemSwap
                                    | crate::transition_styles::Style::BassSwap
                            )
                        ) {
                            a.set_handoff_mode(match decision.handoff {
                                Handoff::StemSwap => 2,
                                Handoff::BassSwap => 1,
                                Handoff::Fade => 0,
                            });
                        }
                    }
                    if dual_vocals {
                        a.set_handoff_mode(3);
                    }
                    let result = if feedback_skip {
                        a.set_handoff_mode(0);
                        a.crossfade(self.fade_seconds)
                    } else if let Some((build_grid, _)) = build_plan {
                        self.status =
                            "16-beat buildup handoff: incoming track owns the drop".into();
                        a.scheduled_crossfade(seconds, build_grid)
                    } else if let Some((mashup_grid, hold)) = mashup_plan {
                        match a.mashup(seconds, hold, mashup_grid) {
                            Ok(()) => {
                                self.status = format!(
                                    "Vocal / instrumental mashup · {}-beat hold",
                                    self.run.transitions.mashup_beats
                                );
                                Ok(())
                            }
                            Err(e) => {
                                trick_decision
                                    .skipped
                                    .push(crate::transition_styles::Attempt {
                                        style: crate::transition_styles::Style::Mashup,
                                        reason: e.clone(),
                                    });
                                trick_decision.chosen = None;
                                trick_decision.reason =
                                    "Mashup command rejected; clean blend selected".into();
                                self.status = format!("Mashup skipped: {e}; using normal blend");
                                a.crossfade(seconds)
                            }
                        }
                    } else if chosen == Some(crate::transition_styles::Style::Scratch)
                        && self.run.auto
                    {
                        match grid
                            .zip(beat)
                            .ok_or_else(|| "Reliable matched grids required".to_string())
                            .and_then(|(grid, beat)| a.scratch_crossfade(seconds, grid, beat))
                        {
                            Ok(()) => {
                                self.status =
                                    "Beat-locked incoming drum scratch, then phrase blend".into();
                                Ok(())
                            }
                            Err(error) => {
                                trick_decision
                                    .skipped
                                    .push(crate::transition_styles::Attempt {
                                        style: crate::transition_styles::Style::Scratch,
                                        reason: error.clone(),
                                    });
                                trick_decision.chosen = None;
                                trick_decision.reason =
                                    "Scratch command rejected; clean blend selected".into();
                                self.status =
                                    format!("Scratch-in skipped: {error}; using clean blend");
                                if let Some(grid) = grid {
                                    a.scheduled_crossfade(seconds, grid)
                                } else {
                                    a.crossfade(seconds)
                                }
                            }
                        }
                    } else if variable && chosen.is_none() {
                        let launch = self
                            .loaded_track(outgoing)
                            .zip(self.loaded_track(incoming))
                            .ok_or_else(|| "A loaded preparation snapshot is missing".to_string())
                            .and_then(|(out, next)| {
                                let position = a.source_position(outgoing);
                                let tail =
                                    remaining.ok_or("The outgoing exit horizon is unknown")?;
                                let desired = position
                                    + (f64::from(tail) - f64::from(seconds))
                                        * self.deck_rate(outgoing);
                                let at = amp_core::mix_schedule::aligned_before(
                                    &out.preparation,
                                    &next.preparation,
                                    a.source_position(incoming),
                                    desired,
                                    self.run.transitions.timing,
                                    [self.deck_rate(outgoing), self.deck_rate(incoming)],
                                )?;
                                if at.is_some_and(|at| at < position) {
                                    return Err(
                                        "The observed source boundary is already behind playback"
                                            .into(),
                                    );
                                }
                                Ok(at)
                            });
                        match launch {
                            Ok(Some(at)) => {
                                trick_decision
                                    .reason
                                    .push_str("; launch uses reviewed source events");
                                a.source_crossfade_at(seconds, at)
                            }
                            Ok(None) => a.crossfade(seconds),
                            Err(reason) => {
                                self.status =
                                    format!("Reviewed timing not scheduled: {reason}; clean blend");
                                trick_decision
                                    .reason
                                    .push_str(&format!("; unquantized: {reason}"));
                                a.crossfade(seconds)
                            }
                        }
                    } else if let Some(grid) = grid {
                        // Select once against the musical exit. A late UI tick must
                        // never roll the handoff into another phrase past that exit.
                        let exit = remaining.map(|tail| {
                            a.position(outgoing) + f64::from(tail) * self.deck_rate(outgoing)
                        });
                        let at = exit.and_then(|end| {
                            crate::mix_schedule::launch_before_exit(
                                grid,
                                a.position(outgoing),
                                end,
                                self.deck_rate(outgoing),
                                f64::from(seconds),
                            )
                        });
                        if self.run.auto {
                            if let Some(at) = at {
                                a.crossfade_at(seconds, grid, at)
                            } else {
                                a.crossfade(seconds)
                            }
                        } else if remaining.is_some_and(|r| {
                            r > seconds
                                + (grid.next(a.position(outgoing) + 0.1) - a.position(outgoing))
                                    as f32
                                    / self.deck_rate(outgoing) as f32
                                + 0.1
                        }) {
                            a.scheduled_crossfade(seconds, grid)
                        } else {
                            a.crossfade(seconds)
                        }
                    } else {
                        a.crossfade(seconds)
                    };
                    match result {
                        Ok(()) => {
                            self.run.transition_trace = decision.clone();
                            self.run.force_mashup = false;
                            if chosen == Some(crate::transition_styles::Style::Mashup)
                                && mashup_plan.is_none()
                            {
                                trick_decision
                                    .skipped
                                    .push(crate::transition_styles::Attempt {
                                        style: crate::transition_styles::Style::Mashup,
                                        reason: "No compatible prepared mashup plan".into(),
                                    });
                                trick_decision.chosen = None;
                                trick_decision.reason =
                                    "Mashup unavailable; clean blend selected".into();
                                self.status="Mashup skipped: prepare both stem sets and use compatible tempo, tuning and grids; using normal blend".into();
                            }
                            self.record_trick_decision(outgoing, incoming, trick_decision);
                            self.run.transition = Some(incoming);
                            if let Some((style, grain)) = effect_plan {
                                self.run.effect_bridge = Some(EffectBridge {
                                    deck: outgoing,
                                    style,
                                    seconds,
                                    grain,
                                    engaged: false,
                                    original: 0.,
                                    start_progress: 0.,
                                    halves: 0,
                                });
                            }
                        }
                        Err(e) => {
                            self.status = format!("Waiting for a safe handoff: {e}");
                            // Keep the incoming track and retry next tick, including
                            // a direct handoff if the outgoing song finishes meanwhile.
                            return;
                        }
                    }
                }
                self.run.pending = None;
                self.run.pending_at = None;
                self.run.feedback_handoff = None;
            }
        }
        if let Some(incoming) = self.run.transition
            && self.audio.as_ref().is_some_and(|a| {
                !a.fading()
                    && !a.playing(incoming)
                    && a.controls.finished[incoming].load(Relaxed)
                    && a.playing(self.other_deck(incoming))
            })
        {
            self.recover_failed_song(
                incoming,
                "Incoming audio ended before the mix completed; current deck retained",
            );
        }
        if let Some(incoming) = self.run.transition
            && let Some(a) = &self.audio
            && !a.fading()
            && !a.playing(self.other_deck(incoming))
            && a.playing(incoming)
            && (a.fader() - (incoming % 2) as f32).abs() < 0.001
        {
            self.complete_change(incoming);
        }

        if self.run.auto
            && !self
                .audio
                .as_ref()
                .is_some_and(|a| a.controls.pair_indices().iter().any(|d| a.section_busy(*d)))
            && self.run.pending.is_none()
            && self.run.transition.is_none()
        {
            let active = self.active_deck();
            let remaining = self
                .audio
                .as_ref()
                .and_then(|a| a.remaining(active))
                .map(|tail| {
                    self.automatic_exit(active)
                        .zip(self.audio.as_ref())
                        .map_or(tail, |(end, a)| {
                            tail.min(
                                ((end - a.source_position(active)) / self.deck_rate(active)).max(0.)
                                    as f32,
                            )
                        })
                });
            let next_mashup = self
                .run
                .transitions
                .for_mix(self.run.style)
                .pick(self.run.completed_handoffs)
                == Some(crate::transition_styles::Style::Mashup);
            let auto_mashup_plan = if next_mashup {
                self.run
                    .preloaded
                    .and_then(|(incoming, _)| self.mashup_pair_plan(active, incoming))
            } else {
                None
            };
            let next_scratch = self
                .run
                .transitions
                .for_mix(self.run.style)
                .pick(self.run.completed_handoffs)
                == Some(crate::transition_styles::Style::Scratch);
            let scratch_length = self
                .loaded_track(active)
                .and_then(|t| t.preparation.bpm)
                .map(|b| (60. / (b * self.deck_rate(active))) as f32)
                .map(|beat| 4. * beat + self.fade_seconds.min(beat));
            let build_length = if self
                .run
                .transitions
                .for_mix(self.run.style)
                .pick(self.run.completed_handoffs)
                == Some(crate::transition_styles::Style::BassSwap)
            {
                self.run
                    .preloaded
                    .and_then(|(incoming, _)| self.build_drop_pair_plan(active, incoming))
                    .map(|(_, seconds)| seconds)
            } else {
                None
            };
            let mix_seconds = if let Some(seconds) = build_length {
                seconds
            } else if next_scratch {
                scratch_length.unwrap_or(self.fade_seconds)
            } else {
                self.fade_seconds
                    + auto_mashup_plan.map_or(0., |(_, hold)| self.fade_seconds + hold)
            };
            let lead_timing = if auto_mashup_plan.is_some()
                && self.run.transitions.timing.phrase_beats().is_none()
            {
                crate::mix_schedule::Timing::Phrase16
            } else {
                self.run.transitions.timing
            };
            let grid_lead = if lead_timing != crate::mix_schedule::Timing::Immediate {
                self.loaded_track(active)
                    .and_then(|t| {
                        t.preparation.bpm.map(|b| {
                            let beats = if let Some(beats) = lead_timing.phrase_beats() {
                                beats
                            } else if self.run.transitions.timing
                                == crate::mix_schedule::Timing::Bar
                                && t.preparation.extensions.contains_key("mix_bar_anchor")
                            {
                                4.
                            } else {
                                1.
                            };
                            (beats * 60. / (b * (self.deck_rate(active)))) as f32 + 0.2
                        })
                    })
                    .unwrap_or(0.)
            } else {
                0.
            };
            if self
                .audio
                .as_ref()
                .is_some_and(|a| a.playing(active) || a.controls.finished[active].load(Relaxed))
                && self.run.preloaded.is_none()
                && let Err(e) = self.preload_smart()
            {
                self.status = e;
                if self.status != crate::library_remote::BUFFERING {
                    self.run.failure = Some(self.status.clone());
                    self.run.auto = false;
                }
            }
            let finished = self
                .audio
                .as_ref()
                .is_some_and(|a| a.controls.finished[active].load(Relaxed));
            if (finished
                || (self.run.crossfade
                    && remaining.is_some_and(|r| {
                        r <= mix_seconds
                            + grid_lead
                            + if self.run.scratch_assist { 0.8 } else { 0. }
                    })))
                && let Some((incoming, _)) = self.run.preloaded
            {
                self.run.pending_at = None;
                self.run.pending = Some((incoming, Instant::now()));
            }
        }
    }
    fn complete_change(&mut self, incoming: usize) {
        self.learn_handoff(incoming);
        self.finish_transition_report(incoming);
        self.commit_regular(incoming);
        if self.run.auto
            && self.run.transitions.tempo_recovery
            && let Some(audio) = &self.audio
        {
            audio.controls.tempo_recovery[incoming].store(true, Relaxed);
        }

        if let Some(audio) = &self.audio {
            self.run.cancel_effects(audio);
        }
        self.run.completed_handoffs = self.run.completed_handoffs.wrapping_add(1);
        self.run.arc_handoffs = self.run.arc_handoffs.wrapping_add(1);
        self.run.active = incoming;
        self.run.transition = None;
        self.run.preloaded = None;
        if let Some(i) = self.loaded[incoming] {
            self.record_song(i);
        }
        if let Some(p) = &mut self.run.progression {
            p.completed += 1;
            if p.remaining() == 0 {
                if p.hold {
                    self.run.target = Some(p.next());
                }
                self.run.progression = None;
            }
        }
    }
    pub(super) fn control_catalog_key(&self) -> Vec<u8> {
        serde_json::to_vec(&(
            &self.root,
            self.library_generation,
            self.preparer.revision,
            crate::music_scenes::revision(),
            &self.run.settings,
            &self.dj_browser.playlists,
        ))
        .unwrap_or_default()
    }
    pub(super) fn control_snapshot(&self) -> Value {
        let active = if self.playback_owner == crate::playback_owner::Owner::Player {
            0
        } else {
            self.active_deck()
        };
        let a = self.audio.as_ref();
        let tracks:Vec<_>=(0..6).map(|d|{
            let engine_loaded=a.is_some_and(|a|a.load_current(d)&&a.loaded(d));let t=self.loaded_track(d);
            let playing=engine_loaded&&a.is_some_and(|a|a.playing(d));
            json!({"transition_decision": self.run.transition_trace.as_ref(),"deck":crate::deck_rack::NAMES[d],"content_advisory":if engine_loaded {t.map(|t|amp_core::content_advisory::classification(&t.preparation))}else{None},"advisory_token":if engine_loaded {self.advisory_token(d)}else{None},"key_lock":a.is_some_and(|a|a.controls.key_lock[d].load(Relaxed)),"key_lock_available":a.is_some_and(|a|a.controls.key_lock_available[d].load(Relaxed)),"stem_levels":std::array::from_fn::<_,3,_>(|i|a.map_or(1.,|a|f32::from_bits(a.controls.stem_level[d][i].load(Relaxed)))),"stems_ready":a.is_some_and(|a|a.controls.stems_loaded[d].load(Relaxed)),"sync":a.is_some_and(|a|a.controls.synced[d].load(Relaxed)),"looping":a.is_some_and(|a|a.controls.looping[d].load(Relaxed)),"gain":a.map_or(0.,|a|a.channel_level(d)),"underruns":a.map_or(0,|a|a.controls.underruns[d].load(Relaxed)),"loaded":engine_loaded,"ready":engine_loaded&&a.is_some_and(|a|a.controls.ready[d].load(Relaxed)),"playing":playing,"state":if playing{"playing"}else if engine_loaded{"paused"}else{"stopped"},"song_id":if engine_loaded{t.map(show::song_id)}else{None},"title":if engine_loaded{t.map(|t|t.title.as_str())}else{None},"artist":if engine_loaded{t.and_then(|t|t.preparation.extensions.get("artist")).cloned()}else{None},"position":if engine_loaded{a.map(|a|a.source_position(d))}else{None},"remaining":if engine_loaded{a.and_then(|a|a.remaining(d)).or_else(||t.and_then(|t|t.preparation.extensions.get("duration_seconds")).and_then(|v|v.as_f64()).map(|duration|(duration-a.map_or(0.,|a|a.source_position(d))).max(0.) as f32))}else{None}})
        }).collect();
        let fading = a.is_some_and(|a| a.fading() || a.controls.level_fading.load(Relaxed));
        json!({"version":1,"amp":{"playback_owner":self.playback_owner,"preparation_paused":crate::preparation_speed::paused(),"preparation_throttled":crate::preparation_speed::throttled(),"preparation_playback_policy":crate::preparation_speed::policy().label(),"preparation_speed":crate::preparation_speed::mode().label(),"connected":true,"status":self.status,"mix_report":self.reports.snapshot(),"playback_state":tracks[active]["state"],"recognition_context":self.run.recognition_context,"current_song":tracks[active]["title"],"current_artist":tracks[active]["artist"],"current_cue":if tracks[active]["loaded"]==true{self.loaded_track(active).and_then(|t|a.and_then(|a|t.preparation.manual_cues.iter().chain(&t.preparation.cues).find(|c|(c.seconds-(a.source_position(active)-a.position(active))).abs()<0.001).map(|c|c.id.clone())))}else{None},"active_deck":if active.is_multiple_of(2){"A"}else{"B"},"next_song":self.run.preloaded.and_then(|(_,i)|self.library.as_ref()?.tracks.get(i)).map(|t|t.title.clone()),"remaining_time":tracks[active]["remaining"],"playlist":self.run.playlist,"mix_style":self.run.style,"target_energy":self.run.progression.as_ref().map(|p|p.target).or(self.run.planned_progression.as_ref().map(|p|p.target)).or(self.run.target),"current_energy":self.current_energy(),"progression_remaining":self.run.progression.as_ref().map_or(0,|p|p.remaining()),"auto_dj_enabled":self.run.auto,"auto_dj_paused":self.run.paused,"auto_crossfade_enabled":self.run.crossfade,"fade_state":if fading{"running"}else{"idle"},"fade_progress":a.map_or(0.,|a|f32::from_bits(a.controls.fade_progress.load(Relaxed))),"position":tracks[active]["position"],"crossfader":a.map_or(0.5,|a|a.fader()),"master_level":a.map_or(self.volume as f32/100.,|a|a.master_level()),"shuffle":self.shuffle,"repeat":self.repeat_one,"manual_dj_locked":false},"samplers":[self.sampler.snapshot(a),self.right_sampler.snapshot(self.right_sample_audio.as_ref())],"google_cast":self.cast.get().map(|c|c.google.snapshot()).unwrap_or_else(||crate::google_cast::Output::default().snapshot()),"live_broadcast":self.live_mix.as_ref().map(|b|json!({"running":b.running(),"source":if b.player_only{"player"}else{"dj"},"levels":b.levels(),"status":b.status.lock().ok().map(|s|s.clone())})),"deck_layers":tracks,"selected_decks":self.rack.live.map(|d|crate::deck_rack::NAMES[d]),"crossfade_pair":self.pair().map(|d|crate::deck_rack::NAMES[d]),"clock":{"bpm":a.map_or(120.,|a|f32::from_bits(a.controls.master_bpm.load(Relaxed))),"quantization":a.map_or(4,|a|a.controls.quantization.load(Relaxed)),"sample_frames":a.map_or(0,|a|a.controls.rendered.load(Relaxed)),"sample_rate":a.map_or(48000,|a|a.sample_rate),"beat":a.map_or(0.,|a|a.controls.beat_at(a.controls.rendered.load(Relaxed),a.sample_rate))},"decks":self.rack.live.map(|d|{let mut v=tracks[d].clone();v["deck"]=json!(if d%2==0{"A"}else{"B"});v}),"cue_decks":self.sides.iter().map(|side|side.snapshot()).collect::<Vec<_>>()})
    }
}

#[cfg(test)]
#[path = "performance/tests.rs"]
mod tests;

include!("deck_dislike.rs");

#[cfg(test)]
mod entry_plan_tests {
    use super::*;
    #[test]
    fn decode_plan_uses_fade_passage_and_preroll_without_saved_cue_changes() {
        let mut player = Player::default();
        player.run.auto = true;
        player.run.style = Style::Steady;
        player.run.target = Some(9.1);
        player.run.profile = Some(show::Settings::default().playlists.remove(0));
        let mut preparation = amp_core::Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.),
            cue_out: Some(30.),
            analysis: Some(amp_core::preparation::AnalysisInfo {
                engine: "amp-prep-heuristic-7".into(),
                duration: 30.,
                tempo_confidence: 1.,
                key_confidence: 1.,
                reviewed: false,
            }),
            ..Default::default()
        };
        preparation.extensions.insert(
            "rhythm_quality".into(),
            json!({"stable":true,"windows":4,"confidence":1.}),
        );
        preparation
            .extensions
            .insert("mix_phrase_anchor".into(), json!(0.));
        preparation.extensions.insert("energy_profile".into(), json!({"version":2,"duration":30.,"step":1.,"curve":vec![0.5;30],"sections":[{"id":"intro","name":"Intro","start":0.,"end":12.,"energy":0.2},{"id":"drop","name":"Drop","start":12.,"end":30.,"energy":0.9}]}));
        preparation.cues.push(amp_core::preparation::Cue {
            id: "auto-in".into(),
            seconds: 0.,
            kind: "boundary".into(),
            ..Default::default()
        });
        let saved = preparation.clone();
        let track = amp_core::Track {
            path: "generated.wav".into(),
            title: "Generated".into(),
            preparation,
        };
        let destination = player.other_deck(player.active_deck());
        player.fade_seconds = 3.;
        let mut short = track.clone();
        player
            .plan_track_start(&mut short, None, destination, Execution::LoadOnly)
            .unwrap();
        assert_eq!(
            short.preparation.cue_in, 9.,
            "three-second pre-roll before the twelve-second landing"
        );
        player.fade_seconds = 10.;
        let mut long = track.clone();
        player
            .plan_track_start(&mut long, None, destination, Execution::LoadOnly)
            .unwrap();
        assert_eq!(
            long.preparation.cue_in, 0.,
            "twenty seconds of passage do not fit after the short drop"
        );
        assert_eq!(track.preparation, saved);
    }
}
