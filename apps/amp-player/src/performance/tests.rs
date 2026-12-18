#[test]
fn automatic_repeat_guard_checks_each_of_the_six_loaded_snapshots() {
    let candidate = amp_core::Track {
        path: "song.mp3".into(),
        title: "Song".into(),
        preparation: Default::default(),
    };
    for deck in 0..6 {
        let mut player = Player::default();
        player.loaded_snapshot[deck] = Some(candidate.clone());
        assert!(
            player.auto_loaded_conflict_except(&candidate, None),
            "deck {deck} must be excluded even outside the live pair"
        );
        assert_eq!(
            player.auto_loaded_conflict(&candidate),
            deck == player.active_deck() || deck != player.requested_deck(Deck::Auto, true),
            "only the reusable destination may retain this song for a later occurrence"
        );
        player.loaded_snapshot[deck] = None;
        assert!(!player.auto_loaded_conflict_except(&candidate, None));
    }
}
fn takeover_effect(style: crate::transition_styles::Style) -> EffectBridge {
    EffectBridge {
        deck: 2,
        style,
        seconds: 1.,
        grain: 0.1,
        engaged: true,
        original: 1234.,
        start_progress: 0.,
        halves: 0,
    }
}
#[test]
fn live_takeover_cleanup_maps_owned_stutter_loop_brake_and_filter_only() {
    use crate::transition_styles::Style;
    for style in [
        Style::Stutter,
        Style::LoopBuild,
        Style::Brake,
        Style::Filter,
    ] {
        let run = Run {
            effect_bridge: Some(takeover_effect(style)),
            scratch_bridge: Some((1, Instant::now())),
            auto: true,
            ..Default::default()
        };
        let cleanup = run.live_takeover_cleanup();
        assert_eq!(
            cleanup.auto_loop_deck,
            matches!(style, Style::Stutter | Style::LoopBuild).then_some(2)
        );
        assert_eq!(
            cleanup.restore_cutoff,
            (style == Style::Filter).then_some((2, 1234.))
        );
        assert_eq!(
            cleanup.scratch_decks,
            (1 << 1) | if style == Style::Brake { 1 << 2 } else { 0 }
        );
        assert!(run.effect_bridge.is_some() && run.scratch_bridge.is_some() && run.auto);
    }
    let mut run = Run {
        effect_bridge: Some(takeover_effect(Style::Stutter)),
        ..Default::default()
    };
    run.effect_bridge.as_mut().unwrap().engaged = false;
    assert_eq!(
        run.live_takeover_cleanup(),
        crate::mixer::LiveTakeoverCleanup::default()
    );
    assert_eq!(
        Run::default().live_takeover_cleanup(),
        crate::mixer::LiveTakeoverCleanup::default(),
        "Unowned manual effects must not be requested for cleanup"
    );
}
#[test]
fn live_takeover_queue_failure_retains_bridges_until_accepted_for_retry() {
    use crate::transition_styles::Style;
    let mut run = Run {
        effect_bridge: Some(takeover_effect(Style::Stutter)),
        scratch_bridge: Some((1, Instant::now())),
        auto: true,
        preloaded: Some((2, 3)),
        ..Default::default()
    };
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    sender
        .try_send(crate::mixer::LiveTakeoverCleanup::default())
        .unwrap();
    let cleanup = run.live_takeover_cleanup();
    let result = sender.try_send(cleanup);
    assert!(matches!(
        result,
        Err(std::sync::mpsc::TrySendError::Full(_))
    ));
    // Preparation consumes nothing; the UI must call finish only after
    // Engine's single try_send succeeds, so the same ownership can retry.
    assert!(run.effect_bridge.is_some() && run.scratch_bridge.is_some() && run.auto);
    assert_eq!(run.preloaded, Some((2, 3)));
    receiver.recv().unwrap();
    sender.try_send(run.live_takeover_cleanup()).unwrap();
    run.finish_live_takeover();
    assert_eq!(receiver.recv().unwrap(), cleanup);
    assert!(run.effect_bridge.is_none() && run.scratch_bridge.is_none());
    assert!(!run.auto && run.preloaded.is_none());
}
#[test]
fn automatic_energy_entry_and_feature_snap_stay_early_without_restricting_manual_cues() {
    use amp_core::energy_profile::{FIELD, Profile, Section};
    use amp_core::preparation::Cue;
    let profile = Profile {
        version: 2,
        duration: 150.,
        step: 1.,
        curve: vec![0.2; 150],
        sections: vec![
            Section {
                id: "intro".into(),
                name: "Intro".into(),
                start: 0.,
                end: 30.,
                energy: 0.2,
                ..Default::default()
            },
            Section {
                id: "early".into(),
                name: "Early".into(),
                start: 30.,
                end: 80.,
                energy: 0.6,
                ..Default::default()
            },
            Section {
                id: "outro".into(),
                name: "Late".into(),
                start: 132.,
                end: 150.,
                energy: 0.9,
                ..Default::default()
            },
        ],
    };
    let mut p = amp_core::Preparation {
        cue_out: Some(150.),
        ..Default::default()
    };
    p.extensions
        .insert(FIELD.into(), serde_json::to_value(profile).unwrap());
    p.cues.push(Cue {
        id: "late".into(),
        kind: "drop".into(),
        seconds: 132.,
        ..Default::default()
    });
    assert_eq!(automatic_energy_entry(&p, 0.9, 8.), Some(30.));
    p.cues.push(Cue {
        id: "early-drop".into(),
        kind: "drop".into(),
        seconds: 42.,
        ..Default::default()
    });
    assert_eq!(automatic_energy_entry(&p, 0.9, 8.), Some(42.));
    p.manual_override = true;
    p.cue_in = 132.;
    assert_eq!(automatic_energy_entry(&p, 0.9, 8.), None);
    assert_eq!(p.cue_in, 132.);
    assert_eq!(p.cues[0].seconds, 132.);
    p.manual_override = false;
    p.manual_cues.push(p.cues[0].clone());
    assert_eq!(automatic_energy_entry(&p, 0.9, 8.), None);
}
#[test]
fn auto_mix_off_replaces_stale_start_instructions_without_an_audio_device() {
    let root = tempfile::tempdir().unwrap();
    let mut player = normal_test_player(root.path());
    player.run.auto = true;
    player.run.playlist = Some("edm".into());
    player.status = "edm selected for Auto Mix (497 matching tracks). Turn Auto Mix ON to load and play its songs.".into();
    player
        .execute_control(Action::AutoDj { enabled: false })
        .unwrap();
    assert!(!player.run.auto);
    assert!(
        player.status.starts_with("Auto Mix OFF"),
        "stale status: {}",
        player.status
    );
    assert!(!player.status.contains("Turn Auto Mix ON"));
}
fn normal_test_player(root: &std::path::Path) -> Player {
    Player {
        root: root.into(),
        playback_owner: crate::playback_owner::Owner::Dj,
        library: Some(amp_core::Library {
            tracks: (0..3)
                .map(|i| amp_core::Track {
                    path: format!("source-{i}/song.wav").into(),
                    title: format!("Song {i}"),
                    preparation: Default::default(),
                })
                .collect(),
            tree: amp_core::Folder {
                name: "Music".into(),
                folders: vec![],
                tracks: vec![],
            },
        }),
        ..Default::default()
    }
}
#[test]
#[ignore = "muted generated native audio; requires a paced null sink"]
fn smart_cycle_only_consumes_audible_loads_not_cancelled_preloads() {
    fn ready(player: &mut Player, deck: usize) {
        let end = Instant::now() + Duration::from_secs(8);
        loop {
            player.performance_tick();
            if player.audio.as_ref().is_some_and(|a| {
                a.load_current(deck)
                    && a.controls.ready[deck].load(Relaxed)
                    && (!a.playing(deck) || a.controls.position[deck].load(Relaxed) > 0)
            }) {
                break;
            }
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let root = tempfile::tempdir().unwrap();
    let fixture = root.path().join("fixture.wav");
    assert!(
        amp_core::command("ffmpeg")
            .args([
                "-v",
                "fatal",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=8"
            ])
            .arg(&fixture)
            .status()
            .unwrap()
            .success()
    );
    for i in 0..3 {
        let folder = root.path().join(format!("source-{i}"));
        std::fs::create_dir(&folder).unwrap();
        std::fs::copy(&fixture, folder.join("song.wav")).unwrap();
    }
    let mut player = normal_test_player(root.path());
    player.channel_gain = [0.; 6];
    player.run.profile = Some(show::Settings::default().playlists.remove(0));
    player.run.profile.as_mut().unwrap().recent_repeat = 1;
    player.run.playlist = Some("demo".into());
    player.run.transitions.enabled = false;
    player.preload_smart().unwrap();
    let (deck, first) = player.run.preloaded.unwrap();
    ready(&mut player, deck);
    player.commit_smart_audible();
    let profile = player.run.profile.clone().unwrap();
    assert_eq!(
        player
            .run
            .smart_cycle
            .ranked(
                &root.path().to_string_lossy(),
                &profile,
                &player.library.as_ref().unwrap().tracks,
                None,
                None,
                None
            )
            .len(),
        3,
        "prefetch is not playback"
    );
    player.run.preloaded = None;
    // set_fader enqueues a mixer command. Confirm the rendered crossfader
    // acknowledged closure before starting a headphone-only transport.
    let pair = player.pair();
    let side = pair.iter().position(|d| *d == deck).unwrap();
    let closed = if side == 0 { 1. } else { 0. };
    player.audio.as_ref().unwrap().set_fader(closed);
    let end = Instant::now() + Duration::from_secs(5);
    while (player.audio.as_ref().unwrap().fader() - closed).abs() > 1e-6 {
        assert!(
            Instant::now() < end,
            "crossfader command was not acknowledged"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(player.pair(), pair);
    assert_eq!(player.audio.as_ref().unwrap().fader(), closed);
    player.audio.as_ref().unwrap().controls.cue[deck].store(true, Relaxed);
    player.audio.as_ref().unwrap().play(deck).unwrap();
    while player.audio.as_ref().unwrap().controls.position[deck].load(Relaxed) == 0 {
        assert!(Instant::now() < end, "cue transport did not render");
        std::thread::sleep(Duration::from_millis(5));
    }
    player.commit_smart_audible();
    assert_eq!(
        player
            .run
            .smart_cycle
            .ranked(
                &root.path().to_string_lossy(),
                &profile,
                &player.library.as_ref().unwrap().tracks,
                None,
                None,
                None
            )
            .len(),
        3,
        "rendered headphone cue must not consume a Smart cycle member"
    );
    // Phones-only routing remains private even with the crossfader open.
    player.audio.as_ref().unwrap().controls.phones_only[deck].store(true, Relaxed);
    player.audio.as_ref().unwrap().set_fader(1. - closed);
    while (player.audio.as_ref().unwrap().fader() - (1. - closed)).abs() > 1e-6 {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    player.commit_smart_audible();
    assert_eq!(
        player
            .run
            .smart_cycle
            .ranked(
                &root.path().to_string_lossy(),
                &profile,
                &player.library.as_ref().unwrap().tracks,
                None,
                None,
                None
            )
            .len(),
        3,
        "phones-only routing must not consume a Smart cycle member"
    );
    player.audio.as_ref().unwrap().controls.phones_only[deck].store(false, Relaxed);
    player.audio.as_ref().unwrap().controls.cue[deck].store(false, Relaxed);
    player.audio.as_mut().unwrap().stop(deck);
    let mut heard = std::collections::HashSet::new();
    let mut active_side = side;
    for _ in 0..3 {
        let active = pair[active_side];
        let current = player.loaded[player.active_deck()];
        let index = player.run.smart_cycle.ranked(
            &root.path().to_string_lossy(),
            &profile,
            &player.library.as_ref().unwrap().tracks,
            current,
            None,
            None,
        )[0];
        assert!(heard.insert(index));
        player
            .call_track(index, None, Deck::PHYSICAL[active], Execution::PlayNow)
            .unwrap();
        ready(&mut player, active);
        player.commit_smart_audible();
        active_side = 1 - active_side;
    }
    assert_eq!(heard.len(), 3);
    assert!(heard.contains(&first));
    let last = player.loaded[player.active_deck()].unwrap();
    player.preload_smart().unwrap();
    let (_, next) = player.run.preloaded.unwrap();
    assert_ne!(next, last);
    player.run.preloaded = None;
    for _ in 0..5 {
        player.commit_smart_audible();
    }
    player
        .call_track(
            next,
            None,
            Deck::PHYSICAL[pair[active_side]],
            Execution::PlayNow,
        )
        .unwrap();
    ready(&mut player, pair[active_side]);
    player.commit_smart_audible();
    let remaining = player.run.smart_cycle.ranked(
        &root.path().to_string_lossy(),
        &profile,
        &player.library.as_ref().unwrap().tracks,
        Some(next),
        None,
        None,
    );
    assert!(
        remaining.contains(&last),
        "old boundary playback must not be consumed a second time by UI ticks"
    );
    if let Some(audio) = &mut player.audio {
        for d in 0..6 {
            audio.stop(d);
        }
    }
}
#[test]
fn regular_playlist_failed_preload_keeps_order_duplicates_and_saved_sources() {
    let root = tempfile::tempdir().unwrap();
    let mut player = normal_test_player(root.path());
    let path = root.path().join("ordered.json");
    let list = amp_core::Playlist {
        song_references: Vec::new(),
        version: 1,
        name: "Ordered".into(),
        tracks: vec![
            "source-1/song.wav".into(),
            "source-1/song.wav".into(),
            "source-0/song.wav".into(),
        ],
        sync: None,
        companion_available: false,
    };
    let original = serde_json::to_value(&list).unwrap();
    player.dj_browser.playlists.push((path.clone(), list));
    let error = player
        .execute_control(Action::LoadPlaylist {
            playlist: regular_playlist_id(&path),
        })
        .unwrap_err();
    assert!(error.contains("No playable songs"), "{error}");
    assert!(!error.contains("Smart"));
    assert!(player.run.has_regular_playlist());
    assert_eq!(player.queue, [1, 1, 0]);
    assert_eq!(player.run.failed_songs.len(), 2);
    assert_eq!(
        serde_json::to_value(&player.playlist_snapshot.as_ref().unwrap().1).unwrap(),
        original
    );
    assert!(player.run.preloaded.is_none());
    assert!(
        player
            .execute_control(Action::AutoDj { enabled: true })
            .is_err()
    );
    assert!(!player.run.auto);
    player
        .execute_control(Action::ManualLock { enabled: true })
        .unwrap();
    assert_eq!(player.queue, [1, 1, 0]);
}
#[test]
fn regular_playlist_queue_commits_one_reserved_occurrence_only_after_handoff() {
    let root = tempfile::tempdir().unwrap();
    let mut player = normal_test_player(root.path());
    player.run.load_regular_playlist("Duplicates".into());
    player.queue = vec![0, 1, 0];
    player.loaded[1] = Some(0);
    player.reserve_regular(1, 2, 0);
    player.run.preloaded = Some((1, 0));
    assert_eq!(player.queue, [0, 1, 0]);
    player.complete_change(1);
    assert_eq!(
        player.queue,
        [0, 1],
        "remove the reserved duplicate, not the first matching song"
    );
    player.complete_change(1);
    assert_eq!(player.queue, [0, 1], "handoff commitment is idempotent");
    player.loaded[0] = Some(1);
    player.reserve_regular(0, 1, 1);
    player.run.preloaded = Some((0, 1));
    player
        .execute_control(Action::ManualLock { enabled: true })
        .unwrap();
    player.complete_change(0);
    assert_eq!(
        player.queue,
        [0, 1],
        "a cancelled preload never drains the queue"
    );
    player.reserve_regular(0, 1, 1);
    player.run.preloaded = Some((0, 1));
    player.recover_failed_song(0, "injected decode failure");
    assert_eq!(player.queue, [0, 1]);
    assert!(player.run.regular.as_ref().unwrap().reservation.is_none());
    player.reserve_regular(0, 1, 1);
    player.run.preloaded = Some((0, 1));
    player.run.auto = true;
    player.queue.push(2);
    assert!(
        player
            .execute_control(Action::MixNext { immediate: true })
            .unwrap_err()
            .contains("queue changed")
    );
    assert!(!player.run.auto && player.run.preloaded.is_none() && player.run.pending.is_none());
    player.complete_change(0);
    assert_eq!(
        player.queue,
        [0, 1, 2],
        "queue edits invalidate an older position reservation"
    );
}
#[test]
fn regular_manual_replacement_releases_same_song_occurrence_without_consuming_it() {
    let root = tempfile::tempdir().unwrap();
    let mut player = normal_test_player(root.path());
    player
        .run
        .load_regular_playlist("Reserved duplicates".into());
    player.queue = vec![0, 1, 0];
    player.loaded[1] = Some(0);
    player.reserve_regular(1, 2, 0);
    player.run.preloaded = Some((1, 0));
    player.run.regular_deck_replaced(0);
    assert!(player.run.regular.as_ref().unwrap().reservation.is_some());
    player.run.regular_deck_replaced(1);
    assert!(!player.run.regular.as_ref().unwrap().unstarted);
    player.complete_change(1);
    assert_eq!(player.queue, [0, 1, 0]);
}
#[test]
fn regular_shuffle_selects_remaining_members_without_consuming_failed_attempts() {
    let root = tempfile::tempdir().unwrap();
    let mut player = normal_test_player(root.path());
    player.run.load_regular_playlist("Shuffle".into());
    player.queue = vec![0, 1, 2, 0];
    player.loaded[0] = Some(0);
    player.reserve_regular(1, 1, 1);
    player.run.preloaded = Some((1, 1));
    let error = player.execute_control(Action::SmartShuffle).unwrap_err();
    assert!(error.contains("No playable songs"), "{error}");
    assert_eq!(player.queue, [0, 1, 2, 0]);
    let tracks = &player.library.as_ref().unwrap().tracks;
    assert_eq!(
        player.run.failed_songs,
        [show::song_id(&tracks[2])],
        "shuffle tries another remaining member, not sounding/currently preloaded songs"
    );
    assert!(player.run.preloaded.is_none());
}
#[test]
#[ignore = "muted native audio and FFmpeg; generated dislike fixtures only"]
fn dislike_regular_skips_immediately_and_persists_membership() {
    let root = tempfile::tempdir().unwrap();
    let fixture = root.path().join("fixture.wav");
    assert!(
        amp_core::command("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=44100",
                "-t",
                "12"
            ])
            .arg(&fixture)
            .status()
            .unwrap()
            .success()
    );
    for i in 0..3 {
        std::fs::create_dir(root.path().join(format!("source-{i}"))).unwrap();
        std::fs::copy(&fixture, root.path().join(format!("source-{i}/song.wav"))).unwrap();
    }
    let mut player = normal_test_player(root.path());
    for track in &mut player.library.as_mut().unwrap().tracks {
        track.preparation.bpm = Some(120.);
        track.preparation.harmonic_key = Some("8A".into());
        track.preparation.analysis = Some(amp_core::preparation::AnalysisInfo {
            engine: "dislike-fixture".into(),
            duration: 12.,
            tempo_confidence: 1.,
            key_confidence: 1.,
            reviewed: false,
        });
    }
    player.channel_gain = [0.; 6];
    player.fade_seconds = 0.5;
    player.run.transitions.enabled = false;
    player.run.shuffle_opening = false; // This test checks the ordered queue after a dislike.
    let path = root.path().join("dislike.json");
    let list = amp_core::Playlist {
        song_references: Vec::new(),
        version: 1,
        name: "Dislike integration".into(),
        tracks: (0..3)
            .map(|i| format!("source-{i}/song.wav").into())
            .collect(),
        sync: None,
        companion_available: false,
    };
    list.save_in_library(&path, root.path()).unwrap();
    player.dj_browser.playlists.push((
        path.clone(),
        amp_core::Playlist::load(&path, root.path()).unwrap(),
    ));
    player
        .execute_control(Action::LoadPlaylist {
            playlist: regular_playlist_id(&path),
        })
        .unwrap();
    wait(&mut player, |p| {
        p.run
            .preloaded
            .is_some_and(|(d, _)| p.audio.as_ref().unwrap().controls.ready[d].load(Relaxed))
    });
    player
        .execute_control(Action::AutoDj { enabled: true })
        .unwrap();
    wait(&mut player, |p| {
        p.loaded[p.active_deck()] == Some(0) && p.queue.len() == 2 && p.run.preloaded.is_some()
    });
    for expected in [1, 2] {
        let deck = player.active_deck();
        player.dislike_deck(deck);
        assert!(
            player.run.pending_at.is_none(),
            "Dislike must not schedule an outro wait"
        );
        wait(&mut player, |p| {
            p.loaded[p.active_deck()] == Some(expected)
                && p.run.transition.is_none()
                && p.run.pending.is_none()
        });
        let saved = amp_core::Playlist::load(&path, root.path()).unwrap();
        assert!(
            !saved
                .tracks
                .contains(&format!("source-{}/song.wav", expected - 1).into())
        );
    }
    let deck = player.active_deck();
    player.dislike_deck(deck);
    assert!(
        amp_core::Playlist::load(&path, root.path())
            .unwrap()
            .tracks
            .is_empty()
    );
    wait(&mut player, |p| !p.audio.as_ref().unwrap().playing(deck));
    assert!(!player.audio.as_ref().unwrap().playing(deck));
    assert!(!player.run.auto);
    for i in 0..3 {
        assert!(root.path().join(format!("source-{i}/song.wav")).is_file());
    }
}
#[test]
#[ignore = "muted native audio and FFmpeg; generated playlist fixtures only"]
fn regular_playlist_automatic_preload_shuffle_cancel_and_handoff() {
    let root = tempfile::tempdir().unwrap();
    let fixture = root.path().join("fixture.wav");
    let generated = amp_core::command("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=8",
        ])
        .arg(&fixture)
        .output()
        .unwrap();
    assert!(generated.status.success());
    for i in 0..3 {
        std::fs::create_dir(root.path().join(format!("source-{i}"))).unwrap();
        std::fs::copy(&fixture, root.path().join(format!("source-{i}/song.wav"))).unwrap();
    }
    // Both Player instances need the same explicit supported fade. A fresh
    // instance otherwise inherits the eight-second device preference,
    // which correctly exceeds this fixture's five-second handoff wait.
    const FIXTURE_FADE_SECONDS: f32 = 0.5;
    let mut player = normal_test_player(root.path());
    player.channel_gain = [0.; 6];
    player.run.shuffle_opening = false; // Explicit ordered playback.
    player.fade_seconds = FIXTURE_FADE_SECONDS;
    player.run.transitions.enabled = false;
    let path = root.path().join("playlist.json");
    let list = amp_core::Playlist {
        song_references: Vec::new(),
        version: 1,
        name: "Ordered normal".into(),
        tracks: vec![
            "source-1/song.wav".into(),
            "source-0/song.wav".into(),
            "source-2/song.wav".into(),
            "source-1/song.wav".into(),
        ],
        sync: None,
        companion_available: false,
    };
    let saved = serde_json::to_value(&list).unwrap();
    player.dj_browser.playlists.push((path.clone(), list));
    player
        .execute_control(Action::LoadPlaylist {
            playlist: regular_playlist_id(&path),
        })
        .unwrap();
    assert_eq!(player.queue, [1, 0, 2, 1]);
    assert_eq!(player.run.preloaded.map(|(_, i)| i), Some(1));
    wait(&mut player, |p| {
        p.run
            .preloaded
            .is_some_and(|(deck, _)| p.audio.as_ref().unwrap().controls.ready[deck].load(Relaxed))
    });
    player
        .execute_control(Action::AutoDj { enabled: true })
        .unwrap();
    wait(&mut player, |p| {
        p.queue.len() == 3 && p.run.preloaded.is_some()
    });
    assert!(
        player.status.starts_with("Auto Mix ON"),
        "{}",
        player.status
    );
    assert_eq!(player.loaded[player.active_deck()], Some(1));
    assert_eq!(player.queue, [0, 2, 1]);
    assert_eq!(
        player.run.preloaded.map(|(_, i)| i),
        Some(0),
        "normal automatic next follows saved order without Smart rules"
    );
    player
        .execute_control(Action::AutoDjPause { paused: true })
        .unwrap();
    assert!(player.status.starts_with("Auto Mix paused"));
    assert_eq!(player.queue, [0, 2, 1]);
    player
        .execute_control(Action::AutoDjPause { paused: false })
        .unwrap();
    assert!(player.status.starts_with("Auto Mix ON"));
    player.execute_control(Action::SmartShuffle).unwrap();
    let selected = player.run.preloaded.unwrap().1;
    assert_eq!(
        selected, 2,
        "shuffle must not repeat current or already-preloaded member when another remains"
    );
    assert_eq!(player.queue, [0, 2, 1]);
    player
        .execute_control(Action::ManualLock { enabled: true })
        .unwrap();
    assert_eq!(player.queue, [0, 2, 1]);
    player
        .execute_control(Action::AutoDj { enabled: true })
        .unwrap();
    wait(&mut player, |p| p.run.preloaded.is_some());
    assert_eq!(player.run.preloaded.unwrap().1, 0);
    player
        .execute_control(Action::MixNext { immediate: true })
        .unwrap();
    wait(&mut player, |p| {
        p.loaded[p.active_deck()] == Some(0) && p.run.transition.is_none() && p.queue.len() == 2
    });
    assert_eq!(player.queue, [2, 1]);
    assert_eq!(player.fade_seconds, FIXTURE_FADE_SECONDS);
    assert_eq!(
        serde_json::to_value(&player.playlist_snapshot.as_ref().unwrap().1).unwrap(),
        saved
    );
    player
        .execute_control(Action::AutoDj { enabled: false })
        .unwrap();
    if let Some(audio) = &mut player.audio {
        for deck in 0..6 {
            audio.stop(deck);
        }
    }
    let mut transferred = normal_test_player(root.path());
    transferred.channel_gain = [0.; 6];
    transferred.fade_seconds = FIXTURE_FADE_SECONDS;
    transferred.run.transitions.enabled = false;
    transferred.playback_owner = crate::playback_owner::Owner::Player;
    transferred.shuffle = true;
    let list = player.playlist_snapshot.as_ref().unwrap().1.clone();
    transferred.dj_browser.playlists.push((path.clone(), list));
    transferred
        .execute_control(Action::LoadPlaylist {
            playlist: regular_playlist_id(&path),
        })
        .unwrap();
    let (deck, selected) = transferred.run.preloaded.unwrap();
    assert_eq!(deck, 0);
    let slot = transferred
        .run
        .regular
        .as_ref()
        .unwrap()
        .reservation
        .as_ref()
        .unwrap()
        .slot;
    let mut remaining = transferred.queue.clone();
    remaining.remove(slot);
    transferred
        .transport_play(crate::playback_owner::Owner::Player, 0)
        .unwrap();
    wait(&mut transferred, |p| p.queue.len() == 3);
    assert_eq!(
        transferred.queue, remaining,
        "shuffled Player start consumes exactly its selected occurrence"
    );
    transferred
        .execute_control(Action::AutoDj { enabled: true })
        .unwrap();
    assert_eq!(
        transferred.loaded[transferred.active_deck()],
        Some(selected),
        "owner transfer must not replay or skip the sounding song"
    );
    assert_eq!(transferred.queue, remaining);
    assert_eq!(
        transferred.fade_seconds, FIXTURE_FADE_SECONDS,
        "Owner transfer preserves the explicit device fade"
    );
    transferred.preload_smart().unwrap();
    let (manual_deck, manual_index) = transferred.run.preloaded.unwrap();
    let manual_id = show::song_id(&transferred.library.as_ref().unwrap().tracks[manual_index]);
    assert!(
        transferred
            .execute_control(Action::CallSong {
                song: manual_id.clone(),
                cue: Some("missing-explicit-cue".into()),
                deck: Deck::PHYSICAL[manual_deck],
                execution: Execution::LoadOnly,
            })
            .is_err()
    );
    assert!(
        transferred
            .run
            .regular
            .as_ref()
            .unwrap()
            .reservation
            .is_some(),
        "failed replacement keeps the original valid preload"
    );
    transferred
        .execute_control(Action::CallSong {
            song: manual_id,
            cue: None,
            deck: Deck::PHYSICAL[manual_deck],
            execution: Execution::LoadOnly,
        })
        .unwrap();
    assert!(
        transferred
            .run
            .regular
            .as_ref()
            .unwrap()
            .reservation
            .is_none(),
        "same-song manual replacement is not the old queue transaction"
    );
    transferred
        .execute_control(Action::MixNext { immediate: true })
        .unwrap();
    wait(&mut transferred, |p| {
        p.active_deck() == manual_deck && p.run.pending.is_none() && p.run.transition.is_none()
    });
    assert_eq!(
        transferred.queue, remaining,
        "an explicit replacement must not consume an old reserved occurrence"
    );
    assert_eq!(transferred.fade_seconds, FIXTURE_FADE_SECONDS);
    transferred
        .execute_control(Action::ManualLock { enabled: true })
        .unwrap();
    assert_eq!(transferred.queue, remaining);
    if let Some(audio) = &mut transferred.audio {
        for deck in 0..6 {
            audio.stop(deck);
        }
    }
}
#[test]
#[ignore = "muted native audio; requires AMP_WAVEFORM_FIXTURE"]
fn automatic_match_uses_sounding_deck_not_unrelated_master_or_toggle() {
    let fixture = std::path::PathBuf::from(std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap());
    let root = fixture.parent().unwrap();
    let mut player = Player::default();
    player.ensure_audio().unwrap();
    player.audio.as_ref().unwrap().set_master(0.);
    for (deck, bpm) in [120., 125.].into_iter().enumerate() {
        let track = amp_core::Track {
            path: fixture.file_name().unwrap().into(),
            title: "Timing fixture".into(),
            preparation: amp_core::Preparation {
                bpm: Some(bpm),
                beat_offset: Some(0.),
                ..Default::default()
            },
        };
        player
            .audio
            .as_mut()
            .unwrap()
            .load(deck, root, &track, deck == 0)
            .unwrap();
        player.loaded_snapshot[deck] = Some(track);
    }
    wait(&mut player, |p| {
        p.audio.as_ref().unwrap().controls.ready[1].load(Relaxed)
    });
    let audio = player.audio.as_ref().unwrap();
    audio.set_rate(0, 1.05);
    audio.controls.master_bpm.store(95f32.to_bits(), Relaxed);
    audio.controls.synced[1].store(true, Relaxed);
    player.match_auto_pair(0, 1);
    let audio = player.audio.as_ref().unwrap();
    assert!((audio.controls.effective_rate(1) - 126. / 125.).abs() < 1e-6);
    assert!(!audio.controls.synced[1].load(Relaxed));
    assert_eq!(f32::from_bits(audio.controls.master_bpm.load(Relaxed)), 95.);
    // Repeated automatic matching is idempotent, never a Sync button toggle.
    player.match_auto_pair(0, 1);
    assert!((player.audio.as_ref().unwrap().controls.effective_rate(1) - 126. / 125.).abs() < 1e-6);
}
#[test]
#[ignore = "native audio, muted; simulated playhead; requires AMP_WAVEFORM_FIXTURE"]
fn auto_dj_hands_off_early_while_the_audio_tail_is_still_long() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap();
    for name in ["a.wav", "b.wav"] {
        std::fs::copy(&fixture, dir.path().join(name)).unwrap();
        amp_core::preparation::save(
            dir.path(),
            std::path::Path::new(name),
            &amp_core::Preparation {
                bpm: Some(120.),
                beat_offset: Some(0.),
                cue_out: Some(300.),
                analysis: Some(amp_core::preparation::AnalysisInfo {
                    engine: "fixture".into(),
                    duration: 300.,
                    tempo_confidence: 0.9,
                    key_confidence: 0.9,
                    reviewed: false,
                }),
                ..Default::default()
            },
        )
        .unwrap();
    }
    let mut player = Player {
        root: dir.path().into(),
        library: Some(amp_core::scan(dir.path()).unwrap()),
        channel_gain: [0.; 6],
        fade_seconds: 0.2,
        ..Default::default()
    };
    player.run.transitions.enabled = false;
    player.run.scratch_assist = false;
    player.run.transitions.timing = crate::mix_schedule::Timing::Immediate;
    player
        .execute_control(Action::LoadSmartPlaylist {
            playlist: "demo".into(),
            execution: Execution::PlayNow,
            style: None,
            energy: None,
        })
        .unwrap();
    wait(&mut player, |p| {
        p.run.preloaded.is_some()
            && p.audio.as_ref().is_some_and(|a| {
                a.playing(p.active_deck()) && a.source_position(p.active_deck()) > 0.1
            })
    });
    let active = player.active_deck();
    let audio = player.audio.as_ref().unwrap();
    assert!(audio.remaining(active).unwrap() > 10.);
    // Simulate reaching the planned song section without a two-minute test wait.
    audio.simulate_source_origin(active, 130.);
    wait(&mut player, |p| p.run.completed_handoffs == 1);
    assert!(player.run.auto);
    assert_ne!(player.active_deck(), active);
    player
        .execute_control(Action::AutoDj { enabled: false })
        .unwrap();
}
#[test]
#[ignore = "native audio, muted; requires AMP_WAVEFORM_FIXTURE"]
fn native_drop_preroll_preserves_saved_cues_and_three_second_fade() {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.wav", "b.wav"] {
        std::fs::copy(
            std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap(),
            root.path().join(name),
        )
        .unwrap();
        let mut prep = amp_core::Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.),
            cue_out: Some(16.),
            ..Default::default()
        };
        prep.cues.push(amp_core::preparation::Cue {
            id: "auto-in".into(),
            seconds: 0.,
            ..Default::default()
        });
        prep.extensions.insert(
            "energy_profile".into(),
            serde_json::json!({
                "version":2,"duration":16.,"step":1.,"curve":[0.2,0.8],
                "sections":[{"id":"drop","name":"High energy","start":8.,"end":16.,"energy":0.8}]
            }),
        );
        amp_core::preparation::save(root.path(), std::path::Path::new(name), &prep).unwrap();
    }
    let library = amp_core::scan(root.path()).unwrap();
    let saved: Vec<_> = library
        .tracks
        .iter()
        .map(|t| amp_core::preparation::load(&root.path().join(&t.path)).unwrap())
        .collect();
    let mut player = Player {
        root: root.path().into(),
        library: Some(library),
        channel_gain: [0.; 6],
        fade_seconds: 3.,
        ..Default::default()
    };
    player.run.profile = Some(player.run.settings.playlists[0].clone());
    player.run.target = Some(8.2);
    player.run.transitions.enabled = false;
    player.run.transitions.timing = crate::mix_schedule::Timing::Immediate;
    let songs: Vec<_> = player
        .library
        .as_ref()
        .unwrap()
        .tracks
        .iter()
        .map(show::song_id)
        .collect();
    player
        .execute_control(Action::CallSong {
            song: songs[0].clone(),
            cue: None,
            deck: Deck::A,
            execution: Execution::PlayNow,
        })
        .unwrap();
    wait(&mut player, |p| {
        p.audio.as_ref().is_some_and(|a| a.position(0) > 0.1)
    });
    player.playback_owner = crate::playback_owner::Owner::Dj;
    player.run.auto = true;
    player
        .execute_control(Action::CallSong {
            song: songs[1].clone(),
            cue: None,
            deck: Deck::B,
            execution: Execution::AutoFade,
        })
        .unwrap();
    let prepared = &player.loaded_track(1).unwrap().preparation;
    assert_eq!(prepared.cue_in, 5.);
    assert_eq!(prepared.extensions["runtime_mix_landing"], 8.);
    wait(&mut player, |p| p.run.completed_handoffs == 1);
    assert!(player.run.auto);
    assert_eq!(player.fade_seconds, 3.);
    for (track, expected) in player.library.as_ref().unwrap().tracks.iter().zip(saved) {
        assert_eq!(
            amp_core::preparation::load(&root.path().join(&track.path)).unwrap(),
            expected
        );
    }
    player
        .execute_control(Action::AutoDj { enabled: false })
        .unwrap();
}
#[test]
#[ignore = "uses AMP_ENERGY_FIXTURE_ROOT and native audio; both channels muted"]
fn real_energy_profile_two_deck_handoff_preserves_preparation_and_keeps_auto_running() {
    let root = std::path::PathBuf::from(std::env::var_os("AMP_ENERGY_FIXTURE_ROOT").unwrap());
    let mut library = amp_core::scan(&root).unwrap();
    library.tracks.retain(|t| t.preparation.bpm.is_some());
    assert!(library.tracks.len() >= 2);
    let before: Vec<_> = library
        .tracks
        .iter()
        .map(|t| amp_core::preparation::revision(&root.join(&t.path)))
        .collect();
    let mut player = Player {
        root: root.clone(),
        library: Some(library),
        channel_gain: [0.; 6],
        fade_seconds: 0.75,
        ..Default::default()
    };
    player.run.profile = Some(player.run.settings.playlists[0].clone());
    player.run.target = Some(7.);
    let first = show::song_id(&player.library.as_ref().unwrap().tracks[0]);
    let second = show::song_id(&player.library.as_ref().unwrap().tracks[1]);
    player
        .execute_control(Action::CallSong {
            song: first,
            cue: None,
            deck: Deck::A,
            execution: Execution::PlayNow,
        })
        .unwrap();
    wait(&mut player, |p| {
        p.audio.as_ref().is_some_and(|a| a.position(0) > 0.1)
    });
    player.playback_owner = crate::playback_owner::Owner::Dj;
    player.run.auto = true;
    player
        .execute_control(Action::CallSong {
            song: second,
            cue: None,
            deck: Deck::B,
            execution: Execution::AutoFade,
        })
        .unwrap();
    let t = &player.library.as_ref().unwrap().tracks[1];
    let profile = amp_core::energy_profile::read(&t.preparation)
        .expect("analyze fixture with engine v4 first");
    let expected = profile
        .entry(
            (7. - 1.) / 9.,
            amp_core::energy_profile::entry_bound(&t.preparation),
            t.preparation.cue_out.unwrap_or(profile.duration),
            8.,
        )
        .unwrap()
        .start;
    let loaded = &player.loaded_track(1).unwrap().preparation;
    let rate = 1. + player.pitch[1] as f64 / 100.;
    let entry = amp_core::transition_plan::landing(&t.preparation, expected, rate, 0.75)
        .map_or(expected, |plan| plan.entry);
    assert!((loaded.cue_in - entry).abs() < 0.001);
    let outgoing = player.loaded_track(0).unwrap().preparation.bpm.unwrap();
    let incoming = player.loaded_track(1).unwrap().preparation.bpm.unwrap();
    assert!((incoming * (1. + player.pitch[1] as f64 / 100.) - outgoing).abs() < 0.01);
    wait(&mut player, |p| p.run.completed_handoffs == 1);
    assert!(player.run.auto);
    assert!(player.audio.as_ref().unwrap().playing(1));
    assert_eq!(player.fade_seconds, 0.75);
    for (i, t) in player.library.as_ref().unwrap().tracks.iter().enumerate() {
        assert_eq!(
            amp_core::preparation::revision(&root.join(&t.path)),
            before[i]
        );
    }
    println!(
        "Energy section handoff completed on two decks; entry {expected:.2}s, Auto DJ retained, metadata unchanged"
    );
}
#[test]
fn stem_handoff_preserves_muted_parts_and_brings_in_vocals_before_backing() {
    let original = [[0., 0.7, 1.], [0.8, 0., 0.6]];
    assert_eq!(super::blend_stems(0., original)[0], original[0]);
    assert_eq!(super::blend_stems(0., original)[1], [0.; 3]);
    let middle = super::blend_stems(0.35, original);
    assert_eq!(
        middle[1],
        [0., 0., 0.],
        "Both vocals must be silent in the guard gap"
    );
    let arrived = super::blend_stems(0.70, original);
    assert_eq!(arrived[1], [0.8, 0., 0.6]);
    assert_eq!(super::blend_stems(1., original), [[0.; 3], original[1]]);
    assert_eq!(super::buildup_halves(1.9, 2., 3.), 0);
    assert_eq!(super::buildup_halves(2., 2., 3.), 1);
    assert_eq!(super::buildup_halves(2.5, 2., 3.), 3);
    assert_eq!(super::buildup_halves(3., 2., 3.), 4);
}
#[test]
fn eq_blend_swaps_bass_and_stages_the_other_bands_relative_to_user_eq() {
    let original = [[-2., 1., 3.], [2., -1., -3.]];
    let begin = super::blend_eq(0., original);
    assert_eq!(begin[0], original[0]);
    assert_eq!(begin[1][0], -22.);
    let middle = super::blend_eq(0.5, original);
    assert!((middle[0][0] + 14.).abs() < 0.0001);
    assert!((middle[1][0] + 10.).abs() < 0.0001);
    assert_eq!(middle[1][2], original[1][2]);
    assert!(middle[1][1] < original[1][1]);
    let end = super::blend_eq(1., original);
    assert_eq!(end[1], original[1]);
    assert_eq!(end[0][0], -24.);
    assert_eq!(super::blend_eq(-1., original), begin);
    assert_eq!(super::blend_eq(2., original), end);
}
#[test]
fn requests_reserve_a_bounded_live_window_without_rewriting_saved_rules() {
    let mut player = Player {
        library: Some(amp_core::Library {
            tracks: (0..6)
                .map(|i| amp_core::Track {
                    path: format!("{i}.wav").into(),
                    title: format!("Song {i}"),
                    preparation: Default::default(),
                })
                .collect(),
            tree: amp_core::Folder {
                name: "music".into(),
                folders: vec![],
                tracks: vec![],
            },
        }),
        ..Default::default()
    };
    player.run.profile = Some(player.run.settings.playlists[0].clone());
    player.run.profile.as_mut().unwrap().genres = vec!["Rock".into()];
    assert!(
        player
            .execute_control(Action::RequestSong {
                song: "Song 0".into(),
                within: 5
            })
            .unwrap_err()
            .contains("genre")
    );
    assert!(player.run.requests.is_empty());
    player.run.profile.as_mut().unwrap().genres.clear();
    player.run.profile.as_mut().unwrap().filters = vec![amp_core::smart_filters::Filter::Number {
        field: amp_core::smart_filters::Field::Bpm,
        min: 90.,
        max: 110.,
    }];
    assert!(
        player
            .execute_control(Action::RequestSong {
                song: "Song 0".into(),
                within: 5
            })
            .is_err()
    );
    assert!(player.run.requests.is_empty());
    player.run.profile.as_mut().unwrap().filters.clear();

    let saved = serde_json::to_value(&player.run.settings).unwrap();
    assert!(
        player
            .execute_control(Action::RequestSong {
                song: "Song 0".into(),
                within: 0
            })
            .is_err()
    );
    for i in 0..5 {
        player
            .execute_control(Action::RequestSong {
                song: format!("Song {i}"),
                within: 5,
            })
            .unwrap();
    }
    assert!(
        player
            .execute_control(Action::RequestSong {
                song: "Song 5".into(),
                within: 5
            })
            .is_err()
    );
    assert_eq!(player.run.requests.len(), 5);
    assert_eq!(serde_json::to_value(&player.run.settings).unwrap(), saved);
    player.record_song(0);
    assert_eq!(player.run.requests.len(), 4);
    player.run.requests.clear();
    player.run.profile = None;
    player.run.regular = Some(RegularRun {
        unstarted: false,
        reservation: None,
    });
    player
        .execute_control(Action::RequestSong {
            song: "Song 0".into(),
            within: 5,
        })
        .unwrap();
    assert_eq!(player.run.requests.len(), 1);
    assert_eq!(serde_json::to_value(&player.run.settings).unwrap(), saved);
    player.run.requests.clear();
    player.run.regular = None;
    let owner = player.playback_owner;
    player
        .execute_control(Action::RequestSong {
            song: "Song 1".into(),
            within: 5,
        })
        .unwrap();
    assert_eq!(player.run.requests.len(), 1);
    assert!(!player.run.auto);
    assert!(player.run.profile.is_none());
    assert_eq!(player.playback_owner, owner);
    assert_eq!(serde_json::to_value(&player.run.settings).unwrap(), saved);
}
#[test]
#[ignore = "native audio and AMP_WAVEFORM_FIXTURE; output muted"]
fn stutter_and_brake_complete_and_release_all_temporary_controls() {
    use crate::transition_styles::Style as Fx;
    let dir = tempfile::tempdir().unwrap();
    let fixture = std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap();
    for i in 0..2 {
        let path = std::path::PathBuf::from(format!("song{i}.wav"));
        std::fs::copy(&fixture, dir.path().join(&path)).unwrap();
        amp_core::preparation::save(
            dir.path(),
            &path,
            &amp_core::Preparation {
                cue_in: 0.25,
                cue_out: Some(8.),
                bpm: Some(120.),
                ..Default::default()
            },
        )
        .unwrap();
    }
    for style in [
        Fx::Stutter,
        Fx::Brake,
        Fx::Filter,
        Fx::BassSwap,
        Fx::LoopBuild,
    ] {
        let fade_seconds = if style == Fx::LoopBuild { 3.5 } else { 0.8 };
        let mut player = Player {
            root: dir.path().into(),
            library: Some(amp_core::scan(dir.path()).unwrap()),
            channel_gain: [0.; 6],
            fade_seconds,
            ..Default::default()
        };
        player
            .execute_control(Action::LoadSmartPlaylist {
                playlist: "demo".into(),
                execution: Execution::PlayNow,
                style: Some(Style::Steady),
                energy: None,
            })
            .unwrap();
        wait(&mut player, |p| {
            p.audio
                .as_ref()
                .is_some_and(|a| a.position(p.active_deck()) > 0.3)
        });
        player.run.transitions.style = style;
        player.run.transitions.loop_build = true;
        player.run.transitions.every = 2;
        player.run.completed_handoffs = 1;
        let original_eq = [[-2., 1., 3.], [2., -1., -3.]];
        for (deck, bands) in original_eq.iter().enumerate() {
            for (band, value) in bands.iter().enumerate() {
                player.audio.as_ref().unwrap().set_eq(deck, band, *value);
            }
        }
        player
            .execute_control(Action::MixNext { immediate: true })
            .unwrap();
        wait(&mut player, |p| {
            p.run.effect_bridge.as_ref().is_some_and(|fx| fx.engaged)
        });
        wait(&mut player, |p| p.run.completed_handoffs == 2);
        assert!(player.run.auto);
        assert_eq!(player.fade_seconds, fade_seconds);
        assert!(player.run.effect_bridge.is_none());
        let audio = player.audio.as_ref().unwrap();
        for (deck, bands) in original_eq.iter().enumerate() {
            for (band, value) in bands.iter().enumerate() {
                assert_eq!(
                    f32::from_bits(audio.controls.eq[deck][band].load(Relaxed)),
                    *value
                );
            }
        }
        assert!(audio.controls.scratching.iter().all(|v| !v.load(Relaxed)));
        // Loop stop is an audio-thread command; allow its acknowledgement.
        wait(&mut player, |p| {
            p.audio
                .as_ref()
                .unwrap()
                .controls
                .looping
                .iter()
                .all(|v| !v.load(Relaxed))
        });
    }
}
#[test]
#[ignore = "requires native audio and AMP_WAVEFORM_FIXTURE; output muted"]
fn unprepared_scratch_pair_falls_back_and_keeps_auto_dj_running() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap();
    for i in 0..2 {
        let path = std::path::PathBuf::from(format!("song{i}.wav"));
        std::fs::copy(&fixture, dir.path().join(&path)).unwrap();
        amp_core::preparation::save(
            dir.path(),
            &path,
            &amp_core::Preparation {
                cue_in: 0.25,
                cue_out: Some(4.),
                bpm: Some(120.),
                ..Default::default()
            },
        )
        .unwrap();
    }
    let mut player = Player {
        root: dir.path().into(),
        library: Some(amp_core::scan(dir.path()).unwrap()),
        channel_gain: [0.; 6],
        fade_seconds: 0.5,
        ..Default::default()
    };
    player
        .execute_control(Action::LoadSmartPlaylist {
            playlist: "demo".into(),
            execution: Execution::PlayNow,
            style: Some(Style::Steady),
            energy: None,
        })
        .unwrap();
    wait(&mut player, |p| {
        p.audio
            .as_ref()
            .is_some_and(|a| a.position(p.active_deck()) > 0.3)
    });
    player.run.completed_handoffs = 3;
    player
        .execute_control(Action::MixNext { immediate: true })
        .unwrap();
    wait(&mut player, |p| p.run.completed_handoffs == 4);
    assert!(player.run.auto);
    assert_eq!(player.fade_seconds, 0.5);
    assert!(player.run.scratch_bridge.is_none());
    assert!(
        player
            .audio
            .as_ref()
            .unwrap()
            .controls
            .scratching
            .iter()
            .all(|v| !v.load(Relaxed))
    );
}
#[test]
#[ignore = "requires ffmpeg and a clocked silent audio output"]
fn ten_ungridded_auto_handoffs_apply_time_effects_and_record_grid_skips() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = dir.path().join("fixture.wav");
    assert!(
        amp_core::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=220:duration=12",
                "-y"
            ])
            .arg(&fixture)
            .status()
            .unwrap()
            .success()
    );
    let music = dir.path().join("music");
    std::fs::create_dir(&music).unwrap();
    for i in 0..6 {
        let path = std::path::PathBuf::from(format!("song{i}.wav"));
        std::fs::copy(&fixture, music.join(&path)).unwrap();
        amp_core::preparation::save(
            &music,
            &path,
            &amp_core::Preparation {
                cue_in: 0.1,
                cue_out: Some(10.),
                extensions: [
                    ("energy".into(), serde_json::json!(0.7)),
                    ("artist".into(), serde_json::json!("Fixture artist")),
                ]
                .into(),
                ..Default::default()
            },
        )
        .unwrap();
    }
    let mut player = Player {
        root: music.clone(),
        library: Some(amp_core::scan(&music).unwrap()),
        volume: 0,
        channel_gain: [1.; 6],
        reports: crate::transition_reports::Reports::at(dir.path().join("reports.json")),
        fade_seconds: 1.,
        ..Default::default()
    };
    player.run.transitions.every = 1;
    player
        .execute_control(Action::LoadSmartPlaylist {
            playlist: "demo".into(),
            execution: Execution::PlayNow,
            style: Some(Style::Steady),
            energy: None,
        })
        .unwrap();
    let mut grid_skips = 0;
    for completed in 0..10 {
        wait(&mut player, |p| {
            p.audio
                .as_ref()
                .is_some_and(|a| a.position(p.active_deck()) > 0.35)
        });
        player
            .execute_control(Action::MixNext { immediate: true })
            .unwrap();
        wait(&mut player, |p| {
            p.run.effect_bridge.as_ref().is_some_and(|e| e.engaged)
        });
        // Publish on the next transport tick, then flag the currently heard mix.
        player.performance_tick();
        player.reports.flush_for_test();
        assert_eq!(player.reports.snapshot()["count"], completed + 1);
        if completed == 2 || completed == 7 {
            player
                .execute_control(Action::FlagLastTransition {
                    reason: Some(amp_core::transition_report::Reason::BadTiming),
                })
                .unwrap();
        }
        assert!(matches!(
            player.run.trick_decision.chosen,
            Some(crate::transition_styles::Style::Brake | crate::transition_styles::Style::Filter)
        ));
        grid_skips += player
            .run
            .trick_decision
            .skipped
            .iter()
            .filter(|a| a.reason.contains("grid"))
            .count();
        wait(&mut player, |p| p.run.completed_handoffs > completed);
        assert!(player.run.auto);
    }
    assert!(grid_skips > 0);
    use amp_core::transition_report::{ExportFormat, Journal, Phase, Transition};
    player
        .reports
        .export(dir.path().join("flagged.json"), ExportFormat::Json)
        .unwrap();
    player
        .reports
        .export(dir.path().join("flagged.csv"), ExportFormat::Csv)
        .unwrap();
    player.reports.flush_for_test();
    let journal: Journal =
        serde_json::from_slice(&std::fs::read(dir.path().join("reports.json")).unwrap()).unwrap();
    assert_eq!(journal.records.len(), 10);
    for report in &journal.records {
        assert_eq!(report.phase, Phase::Completed);
        assert_ne!(report.outgoing.id, report.incoming.id);
        assert_eq!(report.outgoing.artist.as_deref(), Some("Fixture artist"));
        assert!(report.outgoing.path.starts_with(music.to_str().unwrap()));
        assert!(report.exit_seconds.unwrap() > report.entry_seconds);
        assert_eq!(report.outgoing_energy, Some(7.3));
        assert_eq!(report.incoming_energy, Some(7.3));
        // The generated sine measures about -22 LUFS. Unprepared playback
        // now probes it and logs the applied +8 dB, rather than pretending
        // that an unknown recording received a neutral gain.
        for gain in [report.outgoing_gain_db, report.incoming_gain_db] {
            assert!((gain.expect("measured deck gain") - 8.).abs() < 0.15);
        }
        assert!(!report.selection_reason.is_empty());
    }
    let flags: Vec<Transition> =
        serde_json::from_slice(&std::fs::read(dir.path().join("flagged.json")).unwrap()).unwrap();
    assert_eq!(flags.len(), 2);
    assert_eq!(flags[0].id, journal.records[2].id);
    assert_eq!(flags[1].id, journal.records[7].id);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("flagged.csv"))
            .unwrap()
            .lines()
            .count(),
        3
    );
    for index in 0..6 {
        let saved = amp_core::preparation::load(&music.join(format!("song{index}.wav"))).unwrap();
        assert!(!saved.extensions.contains_key("loudness"));
        assert!(!saved.extensions.contains_key("mix_loudness"));
        assert_eq!(
            std::fs::read(&fixture).unwrap(),
            std::fs::read(music.join(format!("song{index}.wav"))).unwrap()
        );
        assert_eq!(
            amp_core::preparation::load(&music.join(format!("song{index}.wav")))
                .unwrap()
                .cue_out,
            Some(10.)
        );
    }
}
#[test]
fn smart_playlist_id_wins_over_another_playlists_name() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("song.mp3"), b"fixture").unwrap();
    let mut player = Player {
        root: root.path().into(),
        library: Some(amp_core::scan(root.path()).unwrap()),
        ..Default::default()
    };
    let mut target = player.run.settings.playlists[0].clone();
    target.id = "target-id".into();
    target.name = "Intended playlist".into();
    target.allowed.clear();
    target.restrict_allowed = false;
    target.folders.clear();
    target.restrict_folders = false;
    let mut collision = target.clone();
    collision.id = "wrong-id".into();
    collision.name = target.id.clone();
    player.run.settings.playlists = vec![collision, target];
    player.run.completed_handoffs = 42;
    player.run.arc_handoffs = 17;
    player
        .execute_control(Action::LoadSmartPlaylist {
            playlist: "target-id".into(),
            execution: Execution::LoadOnly,
            style: None,
            energy: None,
        })
        .unwrap();
    assert_eq!(player.run.playlist.as_deref(), Some("target-id"));
    assert_eq!(player.run.arc_handoffs, 0);
    assert_eq!(player.run.completed_handoffs, 42);
    assert_eq!(
        player.run.profile.as_ref().unwrap().name,
        "Intended playlist"
    );
    player.run.settings.playlists[1].name = "Renamed saved playlist".into();
    assert_eq!(
        player.run.profile.as_ref().unwrap().name,
        "Intended playlist"
    );
    assert!(!player.run.auto);
    assert!(player.audio.is_none());
    assert_eq!(
        player.status,
        "Intended playlist selected for Auto Mix (1 matching track). Turn Auto Mix ON to load and play its songs."
    );
}
#[test]
fn loading_empty_smart_source_preserves_the_current_session() {
    let mut player = Player {
        library: Some(amp_core::Library {
            tracks: Vec::new(),
            tree: amp_core::Folder {
                name: String::new(),
                folders: Vec::new(),
                tracks: Vec::new(),
            },
        }),
        ..Default::default()
    };
    player.run.profile = Some(player.run.settings.playlists[0].clone());
    player.run.playlist = Some("walk-in".into());
    player.playback_owner = crate::playback_owner::Owner::Dj;
    player.run.auto = true;
    let result = player.execute_control(Action::LoadSmartPlaylist {
        playlist: "demo".into(),
        execution: Execution::PlayNow,
        style: None,
        energy: None,
    });
    assert!(result.err().unwrap().contains("no matching songs"));
    assert_eq!(player.run.playlist.as_deref(), Some("walk-in"));
    assert!(player.run.auto);
    assert!(player.audio.is_none());
}
#[test]
fn smart_load_reports_scan_in_progress_without_changing_the_session() {
    let (_sender, receiver) = std::sync::mpsc::channel();
    let mut player = Player {
        scan: Some(receiver),
        ..Default::default()
    };
    let result = player.execute_control(Action::LoadSmartPlaylist {
        playlist: "demo".into(),
        execution: Execution::PlayNow,
        style: None,
        energy: None,
    });
    assert!(result.unwrap_err().contains("still scanning"));
    assert!(!player.run.auto);
    assert!(player.run.profile.is_none());
    // A saved catalog remains usable while the background receiver is pending.
    player.library = Some(amp_core::Library {
        tracks: vec![],
        tree: amp_core::Folder {
            name: "cached".into(),
            folders: vec![],
            tracks: vec![],
        },
    });
    let error = player
        .execute_control(Action::LoadSmartPlaylist {
            playlist: "demo".into(),
            execution: Execution::PlayNow,
            style: None,
            energy: None,
        })
        .unwrap_err();
    assert!(!error.contains("still scanning"), "{error}");
    assert!(error.contains("no matching songs"), "{error}");
}
#[test]
fn auto_mix_failed_start_stays_off_and_locked_stop_remains_available() {
    let mut player = Player::default();
    player.run.playlist = Some("test".into());
    player.run.profile = Some(show::Settings::default().playlists.remove(0));
    assert!(
        player
            .execute_control(Action::AutoDj { enabled: true })
            .is_err()
    );
    assert!(
        !player.run.auto,
        "A failed start must not display Auto Mix ON"
    );
    assert!(
        player
            .execute_control(Action::AutoDj { enabled: true })
            .is_err()
    );
    assert!(!player.run.auto);
    player.playback_owner = crate::playback_owner::Owner::Dj;
    player.run.auto = true;
    player
        .execute_control(Action::AutoDj { enabled: false })
        .unwrap();
    assert!(
        !player.run.auto,
        "Stopping automation remains available under manual lock"
    );
}
use super::*;
#[test]
#[ignore = "requires native audio and AMP_WAVEFORM_FIXTURE; output muted"]
fn large_tempo_gap_uses_clean_transition_and_can_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap();
    for (i, bpm) in [120., 174.].into_iter().enumerate() {
        let path = std::path::PathBuf::from(format!("song{i}.wav"));
        std::fs::copy(&fixture, dir.path().join(&path)).unwrap();
        amp_core::preparation::save(
            dir.path(),
            &path,
            &amp_core::Preparation {
                cue_in: 0.25,
                cue_out: Some(4.),
                bpm: Some(bpm),
                ..Default::default()
            },
        )
        .unwrap();
    }
    let mut player = Player {
        root: dir.path().into(),
        library: Some(amp_core::scan(dir.path()).unwrap()),
        channel_gain: [0.; 6],
        fade_seconds: 0.25,
        ..Default::default()
    };
    player
        .execute_control(Action::LoadSmartPlaylist {
            playlist: "demo".into(),
            execution: Execution::PlayNow,
            style: Some(Style::Steady),
            energy: None,
        })
        .unwrap();
    wait(&mut player, |p| p.run.transition.is_some());
    assert!(!player.audio.as_ref().unwrap().controls.scratching[0].load(Relaxed));
    player
        .execute_control(Action::AutoDj { enabled: false })
        .unwrap();
    player.performance_tick();
    assert!(!player.audio.as_ref().unwrap().controls.scratching[0].load(Relaxed));
    player
        .execute_control(Action::AutoDj { enabled: true })
        .unwrap();
    wait(&mut player, |p| {
        p.loaded[p.active_deck()] == Some(1) && p.run.transition.is_none()
    });
    assert!(player.run.auto);
    assert!(player.run.scratch_bridge.is_none());
    assert!(!player.audio.as_ref().unwrap().controls.scratching[0].load(Relaxed));
    assert!(player.audio.as_ref().unwrap().take_error().is_none());
}
#[test]
#[ignore = "requires native audio and AMP_WAVEFORM_FIXTURE; output muted"]
fn auto_mix_skips_broken_song_and_survives_late_handoff() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap();
    for i in 0..4 {
        let path = dir.path().join(format!("song{i}.wav"));
        if i == 1 {
            std::fs::write(&path, b"broken audio").unwrap();
        } else {
            std::fs::copy(&fixture, &path).unwrap();
        }
        amp_core::preparation::save(
            dir.path(),
            std::path::Path::new(&format!("song{i}.wav")),
            &amp_core::Preparation {
                cue_in: 0.25,
                cue_out: Some(2.),
                bpm: Some(120.),
                manual_override: true,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let mut player = Player {
        root: dir.path().into(),
        library: Some(amp_core::scan(dir.path()).unwrap()),
        channel_gain: [0.; 6],
        fade_seconds: 0.2,
        ..Default::default()
    };
    let before: Vec<_> = player
        .library
        .as_ref()
        .unwrap()
        .tracks
        .iter()
        .map(|t| amp_core::preparation::revision(&dir.path().join(&t.path)))
        .collect();
    player.run.crossfade = false;
    player
        .execute_control(Action::LoadSmartPlaylist {
            playlist: "demo".into(),
            execution: Execution::PlayNow,
            style: Some(Style::Steady),
            energy: None,
        })
        .unwrap();
    wait(&mut player, |p| {
        p.run.preloaded.is_some_and(|(d, i)| {
            i == 2 && p.audio.as_ref().unwrap().controls.ready[d].load(Relaxed)
        })
    });
    assert!(
        player.run.auto,
        "Bad incoming audio must not stop Auto Mix: {}",
        player.status
    );
    assert_eq!(player.run.failed_songs.len(), 1);
    // Let the UI request arrive too late for the old 100ms fade safety check.
    let active = player.active_deck();
    let until = Instant::now() + Duration::from_secs(5);
    while player.audio.as_ref().unwrap().remaining(active).unwrap() > 0.07 {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
    player.auto_crossfade();
    // A phrase boundary beyond EOF must never strand a prepared next deck.
    assert!(player.run.pending.is_some());
    player.run.pending_at = Some(1000.);
    wait(&mut player, |p| {
        p.loaded[p.active_deck()] == Some(2)
            && p.run.pending.is_none()
            && p.run.transition.is_none()
    });
    assert!(
        player.run.auto,
        "Late handoff must not turn Auto Mix off: {}",
        player.status
    );
    player.run.crossfade = true;
    for _ in 0..5 {
        let previous = player.loaded[player.active_deck()];
        wait(&mut player, |p| {
            p.loaded[p.active_deck()] != previous && p.run.transition.is_none()
        });
        assert_ne!(player.loaded[player.active_deck()], Some(1));
        assert!(
            player.run.auto,
            "Stopped during continuous playback: {}",
            player.status
        );
    }
    for (i, t) in player.library.as_ref().unwrap().tracks.iter().enumerate() {
        assert_eq!(
            amp_core::preparation::revision(&dir.path().join(&t.path)),
            before[i]
        );
    }
}
#[test]
#[ignore = "requires native audio and AMP_WAVEFORM_FIXTURE; output muted"]
fn smart_auto_mix_advances_reorders_and_refills_without_commands() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap();
    for (i, energy) in [8., 8.1, 8.2, 3.].into_iter().enumerate() {
        let path = dir.path().join(format!("song{i}.wav"));
        std::fs::copy(&fixture, &path).unwrap();
        let mut prep = amp_core::Preparation {
            cue_in: 0.25,
            cue_out: Some(2.25),
            bpm: Some(120. + i as f64),
            harmonic_key: Some("8A".into()),
            manual_override: true,
            ..Default::default()
        };
        prep.extensions
            .insert("energy".into(), json!((energy - 1.) / 9.));
        amp_core::preparation::save(
            dir.path(),
            std::path::Path::new(&format!("song{i}.wav")),
            &prep,
        )
        .unwrap();
    }
    let library = amp_core::scan(dir.path()).unwrap();
    let before: Vec<_> = library
        .tracks
        .iter()
        .map(|t| amp_core::preparation::revision(&dir.path().join(&t.path)))
        .collect();
    let mut player = Player {
        root: dir.path().into(),
        library: Some(library),
        channel_gain: [0.; 6],
        fade_seconds: 0.2,
        ..Default::default()
    };
    player
        .execute_control(Action::LoadSmartPlaylist {
            playlist: "demo".into(),
            execution: Execution::PlayNow,
            style: Some(Style::Steady),
            energy: None,
        })
        .unwrap();
    assert!(
        player.run.preloaded.is_none(),
        "The starting voice is not the next voice"
    );
    wait(&mut player, |p| p.run.preloaded.is_some());
    assert_eq!(player.loaded[player.active_deck()], Some(0));
    let (incoming, next) = player.run.preloaded.unwrap();
    assert_ne!(incoming, player.active_deck());
    assert_eq!(
        next, 1,
        "Choose the nearest energy rather than playlist order"
    );
    assert!((player.pitch[incoming] - ((120. / 121. - 1.) * 100.) as f32).abs() < 0.01);
    wait(&mut player, |p| {
        p.loaded[p.active_deck()] == Some(1) && p.run.transition.is_none()
    });
    wait(&mut player, |p| p.run.preloaded.is_some());
    assert!(player.run.auto);
    assert_eq!(player.run.preloaded.unwrap().1, 2);
    // Changing the requested energy invalidates the old next choice, without stopping music.
    player
        .execute_control(Action::SetEnergy { target: 3. })
        .unwrap();
    wait(&mut player, |p| p.run.preloaded.is_some());
    assert_eq!(player.run.preloaded.unwrap().1, 3);
    wait(&mut player, |p| {
        p.loaded[p.active_deck()] == Some(3) && p.run.transition.is_none()
    });
    wait(&mut player, |p| p.run.preloaded.is_some());
    assert_eq!(
        player.run.preloaded.unwrap().1,
        2,
        "Refill the freed deck after another automatic transition"
    );
    assert!(player.run.auto);
    // The centre button uses the Smart Playlist handoff too, then keeps running.
    let next_deck = player.run.preloaded.unwrap().0;
    assert_eq!(
        player.loaded_track(next_deck).unwrap().preparation.cue_in,
        0.25
    );
    player.auto_crossfade();
    wait(&mut player, |p| p.run.transition.is_some());
    // Pressing the centre button again during the fade used to cancel Auto Mix.
    player.auto_crossfade();
    assert!(player.run.auto);
    assert!(player.run.transition.is_some());
    player
        .execute_control(Action::MixNext { immediate: true })
        .unwrap();
    assert!(
        player.run.pending.is_none(),
        "Do not schedule the same incoming voice twice"
    );
    wait(&mut player, |p| {
        p.loaded[p.active_deck()] == Some(2) && p.run.transition.is_none()
    });
    wait(&mut player, |p| p.run.preloaded.is_some());
    assert_eq!(player.run.preloaded.unwrap().0, 1 - player.active_deck());
    assert_ne!(player.run.preloaded.unwrap().1, 2);
    assert!(
        player.run.auto,
        "Mix Now must not disable continuous Auto Mix"
    );
    player
        .execute_control(Action::AutoDj { enabled: false })
        .unwrap();
    for (i, track) in player.library.as_ref().unwrap().tracks.iter().enumerate() {
        assert_eq!(
            amp_core::preparation::revision(&dir.path().join(&track.path)),
            before[i]
        );
    }
}
#[test]
#[ignore = "requires native audio and AMP_WAVEFORM_FIXTURE; muted"]
fn playing_deck_keeps_snapshot_until_explicit_reload() {
    let dir = tempfile::tempdir().unwrap();
    let audio = dir.path().join("song.wav");
    std::fs::copy(std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap(), &audio).unwrap();
    let prep = amp_core::Preparation {
        cue_in: 1.,
        cue_out: Some(9.),
        bpm: Some(120.),
        manual_override: true,
        ..Default::default()
    };
    amp_core::preparation::save(dir.path(), std::path::Path::new("song.wav"), &prep).unwrap();
    let mut player = Player {
        root: dir.path().into(),
        library: Some(amp_core::scan(dir.path()).unwrap()),
        channel_gain: [0.; 6],
        ..Default::default()
    };
    player
        .execute_control(Action::CallSong {
            song: "song".into(),
            cue: None,
            deck: Deck::A,
            execution: Execution::PlayNow,
        })
        .unwrap();
    wait(&mut player, |p| {
        p.audio.as_ref().unwrap().load_current(0)
            && p.audio.as_ref().unwrap().controls.ready[0].load(Relaxed)
    });
    let mut correction = amp_core::preparation::load(&audio).unwrap();
    correction.cue_in = 3.;
    correction.bpm = Some(126.);
    amp_core::preparation::save(dir.path(), std::path::Path::new("song.wav"), &correction).unwrap();
    player.accept_library_scan(amp_core::scan(dir.path()).unwrap());
    player.performance_tick();
    assert_eq!(player.loaded_track(0).unwrap().preparation.bpm, Some(120.));
    let a = player.audio.as_ref().unwrap();
    assert!(a.playing(0));
    assert!((a.source_position(0) - a.position(0) - 1.).abs() < 0.001);
    player.load_deck(0, 0, false);
    wait(&mut player, |p| {
        p.audio.as_ref().unwrap().load_current(0)
            && p.audio.as_ref().unwrap().controls.ready[0].load(Relaxed)
    });
    assert_eq!(player.loaded_track(0).unwrap().preparation.bpm, Some(126.));
    let a = player.audio.as_ref().unwrap();
    assert!((a.source_position(0) - a.position(0) - 3.).abs() < 0.001);
}
fn wait(player: &mut Player, check: impl Fn(&Player) -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        player.poll();
        player.performance_tick();
        if check(player) {
            break;
        }
        assert!(
            Instant::now() < until,
            "Timed out: {} {}",
            player.status,
            player.control_snapshot()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
#[test]
#[ignore = "requires native audio and AMP_WAVEFORM_FIXTURE; muted by channel gains"]
fn native_show_control_preserves_music_and_approved_metadata() {
    let fixture = std::env::var_os("AMP_WAVEFORM_FIXTURE").expect("fixture");
    let dir = tempfile::tempdir().unwrap();
    for n in 0..4 {
        std::fs::copy(&fixture, dir.path().join(format!("song{n}.wav"))).unwrap();
    }
    let mut lib = amp_core::scan(dir.path()).unwrap();
    for (i, t) in lib.tracks.iter_mut().enumerate() {
        t.preparation.cue_in = 1.;
        t.preparation.cue_out = Some(9.);
        t.preparation.bpm = Some(120.);
        t.preparation.harmonic_key = Some("8B".into());
        t.preparation.manual_override = true;
        t.preparation
            .extensions
            .insert("energy".into(), json!(([9., 7., 5., 3.][i] - 1.) / 9.));
        t.preparation.manual_cues.push(amp_core::preparation::Cue {
            id: "drop".into(),
            label: "Drop".into(),
            seconds: 2.5,
            kind: "hotcue".into(),
            ..Default::default()
        });
        amp_core::preparation::save(dir.path(), &t.path, &t.preparation).unwrap();
    }
    let before: Vec<_> = lib
        .tracks
        .iter()
        .map(|t| amp_core::preparation::revision(&dir.path().join(&t.path)))
        .collect();
    let mut player = Player {
        root: dir.path().into(),
        library: Some(lib),
        volume: 75,
        last_master: 75,
        channel_gain: [0.; 6],
        fade_seconds: 0.15,
        ..Default::default()
    };
    player
        .execute_control(Action::CallSong {
            song: "song0".into(),
            cue: None,
            deck: Deck::A,
            execution: Execution::PlayNow,
        })
        .unwrap();
    wait(&mut player, |p| {
        p.audio.as_ref().unwrap().load_current(0)
            && p.audio.as_ref().unwrap().controls.ready[0].load(Relaxed)
    });
    player
        .execute_control(Action::CallSong {
            song: "song1".into(),
            cue: Some("drop".into()),
            deck: Deck::B,
            execution: Execution::LoadOnly,
        })
        .unwrap();
    wait(&mut player, |p| {
        p.audio.as_ref().unwrap().load_current(1)
            && p.audio.as_ref().unwrap().controls.ready[1].load(Relaxed)
    });
    let a = player.audio.as_ref().unwrap();
    assert!(a.playing(0));
    assert!(!a.playing(1));
    assert!((a.source_position(1) - a.position(1) - 2.5).abs() < 0.001);
    player
        .execute_control(Action::CallSong {
            song: "song1".into(),
            cue: Some("drop".into()),
            deck: Deck::B,
            execution: Execution::AutoFade,
        })
        .unwrap();
    wait(&mut player, |p| {
        p.run.pending.is_none() && p.run.transition.is_none() && p.active_deck() == 1
    });
    assert!(player.audio.as_ref().unwrap().source_position(1) >= 2.5);
    player
        .execute_control(Action::CallSong {
            song: "song0".into(),
            cue: None,
            deck: Deck::A,
            execution: Execution::PlayNow,
        })
        .unwrap();
    wait(&mut player, |p| {
        p.audio.as_ref().unwrap().load_current(0)
            && p.audio.as_ref().unwrap().controls.ready[0].load(Relaxed)
    });
    player
        .execute_control(Action::ManualLock { enabled: true })
        .unwrap();
    assert!(!player.run.auto);
    assert!(player.audio.as_ref().unwrap().playing(0));
    player
        .execute_control(Action::ManualLock { enabled: false })
        .unwrap();
    player
        .execute_control(Action::Duck {
            level: 0.2,
            seconds: 0.05,
        })
        .unwrap();
    wait(&mut player, |p| {
        (p.audio.as_ref().unwrap().master_level() - 0.2).abs() < 0.001
    });
    player
        .execute_control(Action::Restore { seconds: 0.05 })
        .unwrap();
    wait(&mut player, |p| {
        (p.audio.as_ref().unwrap().master_level() - 0.75).abs() < 0.001
    });
    player
        .run
        .settings
        .playlists
        .iter_mut()
        .find(|p| p.id == "demo")
        .unwrap()
        .recent_repeat = 0;
    player
        .execute_control(Action::LoadSmartPlaylist {
            playlist: "demo".into(),
            execution: Execution::LoadOnly,
            style: Some(Style::Steady),
            energy: None,
        })
        .unwrap();
    player
        .execute_control(Action::Progression {
            target: 3.,
            transitions: 3,
            hold: true,
        })
        .unwrap();
    assert!(player.audio.as_ref().unwrap().playing(0));
    for expected in [7., 5., 3.] {
        player
            .execute_control(Action::MixNext { immediate: true })
            .unwrap();
        wait(&mut player, |p| {
            p.run.pending.is_none()
                && p.run.transition.is_none()
                && p.current_energy()
                    .is_some_and(|e| (e - expected).abs() < 0.001)
        });
    }
    assert!(player.run.progression.is_none());
    assert_eq!(player.run.target, Some(3.));
    for (i, t) in player.library.as_ref().unwrap().tracks.iter().enumerate() {
        assert_eq!(
            amp_core::preparation::revision(&dir.path().join(&t.path)),
            before[i]
        );
    }
    let active = player.active_deck();
    assert!(player.audio.as_ref().unwrap().playing(active));
    let c = crate::control::Control::start(&eframe::egui::Context::default(), "127.0.0.1:0", None)
        .unwrap();
    drop(c);
    assert!(player.audio.as_ref().unwrap().playing(active));
    assert!(player.audio.as_ref().unwrap().take_error().is_none());
}

#[test]
fn recognition_by_playlist_display_name_uses_resolved_eligibility_without_audio() {
    let mut player = Player::default();
    let tracks: Vec<_> = ["assigned.mp3", "other.mp3"]
        .into_iter()
        .map(|path| amp_core::Track {
            path: path.into(),
            title: path.into(),
            preparation: Default::default(),
        })
        .collect();
    let assigned = show::song_id(&tracks[0]);
    let before = serde_json::to_value(&tracks).unwrap();
    player.library = Some(amp_core::Library {
        tracks,
        tree: amp_core::Folder {
            name: String::new(),
            folders: vec![],
            tracks: vec![0, 1],
        },
    });
    let mut profile = player.run.settings.playlists[0].clone();
    profile.id = "recognition-id".into();
    profile.name = "Recognition Display Name".into();
    profile.genres.clear();
    profile.filters.clear();
    profile.folders.clear();
    profile.allowed.clear();
    profile.restrict_allowed = false;
    profile.restrict_folders = false;
    profile.source_unavailable = false;
    profile.playlist_sources.clear();
    profile.excluded = vec![assigned.clone()];
    player.run.settings.playlists = vec![profile];
    let error = player
        .execute_control(Action::Recognition {
            song: Some(assigned),
            playlist: Some("recognition display name".into()),
            recipient: None,
            team: None,
            milestone: None,
            cue: None,
            execution: Execution::LoadOnly,
        })
        .unwrap_err();
    assert_eq!(
        error,
        "Assigned recognition song is excluded by Library rules"
    );
    assert_eq!(player.run.playlist.as_deref(), Some("recognition-id"));
    assert!(player.audio.is_none());
    assert!(!player.run.auto);
    assert_eq!(
        serde_json::to_value(&player.library.as_ref().unwrap().tracks).unwrap(),
        before
    );
}

#[test]
fn opening_shuffle_defaults_on_without_changing_player_shuffle() {
    let root = tempfile::tempdir().unwrap();
    let player = normal_test_player(root.path());
    assert!(player.run.shuffle_opening);
    assert!(!player.shuffle);
    assert_eq!(opening_slot(1), 0);
    for count in 2..128 {
        assert!(opening_slot(count) < count);
    }
}
