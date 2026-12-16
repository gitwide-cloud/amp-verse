use super::*;
#[test]
#[ignore = "requires a real local audio output and ffmpeg; no stem model"]
fn audio_mode_reload_preserves_paused_absolute_position_end_and_other_deck() {
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::{Duration, Instant};
    fn wait(mut condition: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(8);
        while !condition() {
            assert!(Instant::now() < deadline, "audio callback did not settle");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mode-reload.wav");
    assert!(
        amp_core::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=220:duration=5"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let track = amp_core::Track {
        path: "mode-reload.wav".into(),
        title: "Mode reload fixture".into(),
        preparation: amp_core::Preparation {
            cue_in: 1.,
            cue_out: Some(4.),
            ..Default::default()
        },
    };
    let mut engine = mixer::Engine::new().unwrap();
    engine.set_master(0.);
    engine.load_original(0, dir.path(), &track, true).unwrap();
    engine.load_original(1, dir.path(), &track, true).unwrap();
    wait(|| engine.source_position(0) > 1.15);
    engine.pause(0);
    wait(|| !engine.playing(0));
    let before = engine.source_position(0);
    let other_generation = engine.controls.deck_generation[1].load(Relaxed);
    let mut player = Player::default();
    player.loaded_snapshot[0] = Some(track.clone());
    player.loaded_origin[0] = Some(dir.path().to_path_buf());
    player.audio = Some(engine);
    player.reload_deck_audio_mode(0).unwrap();
    wait(|| player.audio.as_ref().unwrap().load_current(0));
    let audio = player.audio.as_ref().unwrap();
    assert!((audio.source_position(0) - before).abs() < 0.025);
    assert!((audio.source_position(0) + audio.remaining(0).unwrap() as f64 - 4.).abs() < 0.025);
    assert!(!audio.playing(0));
    assert!(audio.playing(1));
    assert_eq!(
        audio.controls.deck_generation[1].load(Relaxed),
        other_generation
    );
    assert_eq!(
        player.loaded_snapshot[0].as_ref().unwrap().preparation,
        track.preparation
    );
    // A rejected mode request must restore intent without replacing either source.
    let generation = audio.controls.deck_generation[0].load(Relaxed);
    audio.controls.on_demand_stems[0].store(true, Relaxed);
    player.run.auto = true;
    assert!(player.reload_deck_audio_mode(0).is_err());
    let audio = player.audio.as_ref().unwrap();
    assert!(!audio.controls.on_demand_stems[0].load(Relaxed));
    assert_eq!(audio.controls.deck_generation[0].load(Relaxed), generation);
    assert_eq!(
        audio.controls.deck_generation[1].load(Relaxed),
        other_generation
    );
    player.run.auto = false;
    // A manual new-song load retains its independent full-track policy.
    player.safe_load_path(0, path, None).unwrap();
    wait(|| player.audio.as_ref().unwrap().load_current(0));
    assert!(player.audio.as_ref().unwrap().source_position(0) < 0.025);
}

#[test]
fn remote_start_prepares_catalog_before_serving_and_can_be_cancelled() {
    let ctx = egui::Context::default();
    let directory = tempfile::tempdir().unwrap();
    let mut library = amp_core::scan(directory.path()).unwrap();
    library.tracks.push(amp_core::Track {
        path: "song.mp3".into(),
        title: "Fixture song".into(),
        preparation: Default::default(),
    });
    let mut player = Player {
        root: directory.path().into(),
        library: Some(library),
        control_bind: "127.0.0.1:0".into(),
        ..Default::default()
    };
    player.start_control(&ctx);
    assert!(
        player.control.is_none(),
        "Do not advertise an empty remote catalog during preparation"
    );
    assert!(player.control_start.is_some());
    player.volume = 42;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while player.control.is_none() {
        player.poll_control_start(&ctx);
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    let address = &player.control.as_ref().unwrap().address;
    let value: serde_json::Value = ureq::get(format!("http://{address}/api/v1/catalog"))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(value["songs"][0]["title"], "Fixture song");
    assert_eq!(player.volume, 42);
    assert!(player.audio.is_none());
    let key = player.control_catalog_key();
    player.volume = 56;
    assert_eq!(
        key,
        player.control_catalog_key(),
        "Transport changes must not rebuild the catalog"
    );
    player.preparer.revision += 1;
    assert_ne!(
        key,
        player.control_catalog_key(),
        "Saved metadata must invalidate the catalog"
    );
    player.control = None;
    player.start_control(&ctx);
    player.control_start = None;
    player.poll_control_start(&ctx);
    assert!(
        player.control.is_none(),
        "Stopping pending setup must not start a server later"
    );
}
#[test]
fn idle_player_and_remote_status_do_not_load_unused_modules() {
    let mut player = Player {
        root: PathBuf::new(),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    for _ in 0..3 {
        player.poll();
        player.update_live_broadcast(&ctx);
        let snapshot = player.control_snapshot();
        assert_eq!(snapshot["google_cast"]["discovering"], false);
        assert!(!player.podcasts.is_active());
        assert!(!player.podcasts.next_episode());
    }
    assert!(
        player.cast.get().is_none(),
        "Status must not start Cast workers"
    );
    assert!(player.lab.get().is_none(), "Polling must not open Lab");
    assert!(
        player.podcasts.get().is_none(),
        "Music playback must not load Podcasts"
    );
    assert!(
        player.audio.is_none(),
        "Idle Player must not open an audio device"
    );
    assert!(player.right_sample_audio.is_none());
    assert!(player.control.is_none());
    assert!(player.lookup.get().is_none());
    assert!(player.transcription.get().is_none());
    assert!(player.controllers.get().is_none());
    assert!(player.outputs.get().is_none());
}
#[test]
fn analysis_job_inputs_publish_added_subfolders_while_preserving_existing_metadata() {
    for requested in [true, false] {
        let main = tempfile::tempdir().unwrap();
        let extra = tempfile::tempdir().unwrap();
        std::fs::write(main.path().join("old.mp3"), b"fixture").unwrap();
        let mut old = amp_core::scan(main.path()).unwrap();
        old.tracks[0].preparation.bpm = Some(123.);
        old.tracks[0].preparation.manual_override = true;
        std::fs::create_dir_all(extra.path().join("Artist/Album")).unwrap();
        std::fs::write(extra.path().join("Artist/Album/new.mp3"), b"fixture").unwrap();
        amp_core::music_sources::add(main.path(), extra.path()).unwrap();
        let mut player = Player {
            root: main.path().into(),
            library: Some(old),
            analyze_after_scan: true,
            ..Default::default()
        };
        player.preparer.queue_enabled = requested;
        let (tx, rx) = mpsc::channel();
        player.analysis_scan = Some(rx);
        let jobs = amp_core::scan_job_inputs(main.path()).unwrap();
        assert_eq!(jobs.tracks.len(), 2);
        let new = jobs.tracks.iter().find(|t| t.title == "new").unwrap();
        let (owner, relative) = amp_core::music_sources::owner(main.path(), &new.path).unwrap();
        assert_eq!(owner, extra.path().canonicalize().unwrap());
        assert_eq!(relative, PathBuf::from("Artist/Album/new.mp3"));
        tx.send(Ok(jobs)).unwrap();
        player.poll_analysis_scan();
        assert!(!player.analyze_after_scan);
        assert_eq!(player.preparer.progress().1, if requested { 2 } else { 0 });
        assert_eq!(player.preparer.queue_enabled, requested);
        assert_eq!(player.library.as_ref().unwrap().tracks.len(), 2);
        let old = player
            .library
            .as_ref()
            .unwrap()
            .tracks
            .iter()
            .find(|t| t.path == Path::new("old.mp3"))
            .unwrap();
        assert_eq!(old.preparation.bpm, Some(123.));
        assert!(old.preparation.manual_override);
    }
}
#[test]
fn complete_analysis_discovery_waits_for_the_saved_queue_to_open() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("old.mp3"), b"fixture").unwrap();
    let mut cached = amp_core::scan(root.path()).unwrap();
    cached.tracks[0].preparation.bpm = Some(123.);
    cached.tracks[0].preparation.manual_override = true;
    std::fs::create_dir_all(root.path().join("new")).unwrap();
    std::fs::write(root.path().join("new/song.mp3"), b"fixture").unwrap();
    let mut player = Player {
        root: root.path().into(),
        library: Some(cached),
        analyze_after_scan: true,
        ..Default::default()
    };
    player.preparer.resume_cached(
        player.root.clone(),
        &player.library.as_ref().unwrap().tracks,
    );
    let (tx, rx) = mpsc::channel();
    player.analysis_scan = Some(rx);
    tx.send(Ok(amp_core::scan_job_inputs(root.path()).unwrap()))
        .unwrap();
    player.poll_analysis_scan();
    assert!(
        player.analysis_scan.is_some(),
        "A complete scan must not be dropped while saved queue initialization is pending"
    );
    assert_eq!(player.library.as_ref().unwrap().tracks.len(), 1);
    // This exercises real queue storage and background threads alongside the full
    // workspace suite. The limit is a hang guard, not a five-second performance
    // requirement; slow shared Windows storage must not change the verdict.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while std::time::Instant::now() < deadline
        && (player.analysis_scan.is_some() || player.preparer.progress().1 != 2)
    {
        player.preparer.poll(&player.root, player.library.as_mut());
        player.poll_analysis_scan();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    player.preparer.stop_queue();
    assert!(
        player.analysis_scan.is_none(),
        "Complete discovery was not accepted: {} (progress {:?})",
        player.preparer.status,
        player.preparer.progress()
    );
    assert_eq!(player.preparer.progress().1, 2);
    let old = player
        .library
        .as_ref()
        .unwrap()
        .tracks
        .iter()
        .find(|t| t.path == Path::new("old.mp3"))
        .unwrap();
    assert_eq!(old.preparation.bpm, Some(123.));
    assert!(old.preparation.manual_override);
}
#[test]
fn completed_discovery_retires_explicit_spoken_jobs_without_a_folder_hint() {
    let root = tempfile::tempdir().unwrap();
    let path = Path::new("lecture.mp3");
    std::fs::write(root.path().join(path), b"protected spoken fixture").unwrap();
    let mut spoken = amp_core::Preparation::default();
    spoken
        .extensions
        .insert("media_kind".into(), serde_json::json!("speech"));
    spoken
        .extensions
        .insert("keep".into(), serde_json::json!("speaker notes"));
    amp_core::preparation::save(root.path(), path, &spoken).unwrap();
    let legacy =
        amp_core::analysis_queue::Queue::for_library(root.path(), "speech-fixture").unwrap();
    legacy.enqueue([(path.into(), false)]).unwrap();
    assert_eq!(legacy.stats().unwrap().total, 1);
    drop(legacy);
    let mut player = Player {
        root: root.path().into(),
        library: Some(amp_core::scan(root.path()).unwrap()),
        analyze_after_scan: true,
        ..Default::default()
    };
    player.preparer.queue_enabled = true;
    let (tx, rx) = mpsc::channel();
    player.analysis_scan = Some(rx);
    tx.send(Ok(amp_core::scan_job_inputs(root.path()).unwrap()))
        .unwrap();
    player.poll_analysis_scan();
    player.preparer.stop_queue();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !player.preparer.accepts_discovery() && std::time::Instant::now() < deadline {
        player.preparer.poll(&player.root, player.library.as_mut());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(player.preparer.accepts_discovery());
    assert_eq!(player.preparer.progress().1, 0);
    let check = amp_core::analysis_queue::Queue::for_library(root.path(), "speech-check").unwrap();
    assert_eq!(check.stats().unwrap().total, 0);
    assert_eq!(
        std::fs::read(root.path().join(path)).unwrap(),
        b"protected spoken fixture"
    );
    assert_eq!(
        amp_core::preparation::load(&root.path().join(path))
            .unwrap()
            .extensions["keep"],
        "speaker notes"
    );
}
#[test]
fn unavailable_root_does_not_clear_existing_library_or_live_session() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("song.mp3"), b"fixture").unwrap();
    let mut player = Player {
        root: root.path().into(),
        library: Some(amp_core::scan(root.path()).unwrap()),
        queue: vec![0],
        loaded: [Some(0), None, None, None, None, None],
        ..Default::default()
    };
    player.run.auto = true;
    player.connect_music_root(root.path().join("not-connected"));
    assert_eq!(player.root, root.path());
    assert_eq!(player.queue, vec![0]);
    assert_eq!(player.loaded[0], Some(0));
    assert!(player.run.auto);
    assert!(
        player
            .status
            .contains("Existing library and playback were kept")
    );
}
#[test]
fn failed_refresh_does_not_analyze_an_outdated_song_list() {
    let root = tempfile::tempdir().unwrap();
    let (tx, rx) = mpsc::channel();
    let mut player = Player {
        root: root.path().into(),
        analysis_scan: Some(rx),
        analyze_after_scan: true,
        ..Default::default()
    };
    tx.send(Err("Music folder unavailable".into())).unwrap();
    player.poll_analysis_scan();
    assert!(!player.analyze_after_scan);
    assert_eq!(player.preparer.progress(), (0, 0));
    assert!(player.preparer.status.contains("Analysis was not started"));
}
#[test]
fn auto_mix_switch_never_claims_on_when_no_source_can_start() {
    let ctx = egui::Context::default();
    let mut player = Player::default();
    let mut frame = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| player.performance_controls(ui),
        );
        output.textures_delta.clear();
        ctx.data(|data| {
            (
                data.get_temp::<egui::Rect>(egui::Id::unique("auto-dj-switch"))
                    .unwrap(),
                data.get_temp::<bool>(egui::Id::unique("auto-dj-menu-visible"))
                    .unwrap(),
            )
        })
    };
    let (rect, visible) = frame(vec![]);
    assert!(!visible);
    for expected in [false, false] {
        let pos = rect.center();
        frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]);
        let (_, visible) = frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        assert_eq!(visible, expected);
    }
    assert!(!player.run.auto);
}
#[test]
fn expanding_library_keeps_a_manually_resized_player() {
    for size in [
        egui::vec2(500., 350.),
        egui::vec2(1400., 950.),
        egui::vec2(2000., 1200.),
    ] {
        assert_eq!(player_window_size(Some(size), true), size);
    }
    assert_eq!(
        player_window_size(Some(egui::vec2(1250., 170.)), true),
        egui::vec2(1250., 900.)
    );
    assert_eq!(
        player_window_size(Some(egui::vec2(1250., 900.)), false),
        egui::vec2(1250., 170.)
    );
}
#[test]
fn appearance_choices_are_visible_and_clickable_inside_module_menu() {
    for selected in theme::Theme::ALL {
        let ctx = egui::Context::default();
        let mut player = Player {
            rack: deck_rack::Rack {
                six: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut draw = |position: egui::Pos2, pressed: Option<bool>| {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100., 900.),
                )),
                ..Default::default()
            };
            raw.events.push(egui::Event::PointerMoved(position));
            if let Some(pressed) = pressed {
                raw.events.push(egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 0));
            output.textures_delta.clear();
        };
        for press in [None, Some(true), Some(false), None] {
            draw(egui::pos2(100., 25.), press);
        }
        let (rect, clip, layer) = ctx
            .data(|d| {
                d.get_temp::<(egui::Rect, egui::Rect, egui::LayerId)>(egui::Id::unique((
                    "theme-choice",
                    selected.id(),
                )))
            })
            .expect("Theme must be directly visible");
        let target =
            ctx.layer_transform_to_global(layer).unwrap_or_default() * rect.intersect(clip);
        assert!(target.height() > 10.);
        for press in [None, Some(true), Some(false), None] {
            draw(target.center(), press);
        }
        assert_eq!(theme::current(&ctx), selected);
    }
}
#[test]
fn short_player_module_menu_is_visible_and_clickable() {
    let ctx = egui::Context::default();
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        library_open: false,
        dj_open: false,
        ..Default::default()
    };
    let mut draw = |position: egui::Pos2, pressed: Option<bool>| {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 170.),
            )),
            ..Default::default()
        };
        raw.events.push(egui::Event::PointerMoved(position));
        if let Some(pressed) = pressed {
            raw.events.push(egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
        let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 0));
        output.textures_delta.clear();
    };
    for press in [None, Some(true), Some(false), None] {
        draw(egui::pos2(100., 25.), press);
    }
    let (rect, clip, layer) = ctx
        .data(|data| {
            data.get_temp::<(egui::Rect, egui::Rect, egui::LayerId)>(egui::Id::unique((
                "module-menu-item",
                "AMP DJ",
            )))
        })
        .expect("Module menu must open");
    let transform = ctx.layer_transform_to_global(layer).unwrap_or_default();
    let target = transform * rect.intersect(clip);
    assert!(
        target.height() > 5. && target.top() >= 0. && target.bottom() <= 170.,
        "Menu item must remain visible in the short player: {target:?}"
    );
    for press in [None, Some(true), Some(false)] {
        draw(target.center(), press);
    }
    assert!(
        player.dj_open,
        "Clicking the visible menu item must open DJ"
    );
}

fn frame(ctx: &egui::Context, player: &mut Player, pressed: Option<bool>) {
    frame_neighbor(ctx, player, pressed, 0);
}
fn frame_neighbor(
    ctx: &egui::Context,
    player: &mut Player,
    pressed: Option<bool>,
    neighbor: usize,
) {
    let mut raw = egui::RawInput::default();
    let info = raw.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
    info.inner_rect = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1100., 800.),
    ));
    info.outer_rect = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1100., 170.),
    ));
    raw.viewports.insert(
        window_layout::viewport(1),
        egui::ViewportInfo {
            inner_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0., 170.),
                egui::vec2(1100., 800.),
            )),
            outer_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0., 170.),
                egui::vec2(1100., 800.),
            )),
            ..Default::default()
        },
    );
    if neighbor == 2 {
        raw.viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .outer_rect = Some(egui::Rect::from_min_size(
            egui::pos2(5000., 0.),
            egui::vec2(1100., 170.),
        ));
        raw.viewports.insert(
            window_layout::viewport(2),
            egui::ViewportInfo {
                outer_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0., 970.),
                    egui::vec2(1100., 800.),
                )),
                ..Default::default()
            },
        );
    }
    let pos = ctx
        .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("magnet-button-rect")))
        .map_or(egui::pos2(978., 29.), |r| r.center());
    raw.events.push(egui::Event::PointerMoved(pos));
    if let Some(pressed) = pressed {
        raw.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
    }
    let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 1));
    output.textures_delta.clear();
}
#[test]
fn library_refresh_remaps_indices_and_keeps_session_snapshots() {
    let track = |name: &str, bpm| amp_core::Track {
        path: name.into(),
        title: name.into(),
        preparation: amp_core::Preparation {
            bpm: Some(bpm),
            ..Default::default()
        },
    };
    let tree = || Folder {
        name: "Music".into(),
        folders: vec![],
        tracks: vec![],
    };
    let old = Library {
        tracks: vec![
            track("a.wav", 120.),
            track("b.wav", 120.),
            track("c.wav", 120.),
        ],
        tree: tree(),
    };
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        loaded: [Some(1), None, None, None, None, None],
        loaded_snapshot: [Some(old.tracks[1].clone()), None, None, None, None, None],
        selected: Some(0),
        queue: vec![2, 1, 1, 0],
        queue_selected: Some(2),
        playing: [true, false, false, false, false, false],
        auto: true,
        library: Some(old),
        ..Default::default()
    };
    player.run.auto = true;
    player.run.preloaded = Some((1, 2));
    player.accept_library_scan(Library {
        tracks: vec![
            track("c.wav", 120.),
            track("a.wav", 120.),
            track("b.wav", 126.),
            track("new.wav", 124.),
        ],
        tree: tree(),
    });
    assert_eq!(player.loaded, [Some(2), None, None, None, None, None]);
    assert_eq!(player.queue, vec![0, 2, 2, 1]);
    assert_eq!(player.queue_selected, Some(2));
    assert_eq!(player.selected, Some(1));
    assert_eq!(player.run.preloaded, Some((1, 0)));
    assert!(player.playing[0] && player.auto && player.run.auto);
    assert_eq!(player.loaded_track(0).unwrap().preparation.bpm, Some(120.));
    assert_eq!(
        player.library.as_ref().unwrap().tracks[2].preparation.bpm,
        Some(126.)
    );
}
#[test]
fn small_player_modes_preserve_session_and_magnetic_layout() {
    let ctx = egui::Context::default();
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        loaded: [Some(4), Some(6), None, None, None, None],
        playing: [true, false, false, false, false, false],
        queue: vec![4, 6],
        library_open: true,
        library_page: 0,
        playback_history: Vec::new(),
        ..Default::default()
    };
    let parent = player.layout.parent;
    for mode in [1, 2, 0] {
        player.set_player_mode(&ctx, mode);
        assert_eq!(player.loaded, [Some(4), Some(6), None, None, None, None]);
        assert_eq!(player.playing, [true, false, false, false, false, false]);
        assert_eq!(player.queue, vec![4, 6]);
        assert_eq!(player.layout.parent, parent);
        assert!(player.library_open);
    }
}
#[test]
fn two_deck_cue_pads_stay_below_their_decks_during_resize() {
    let ctx = egui::Context::default();
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        ..Default::default()
    };
    // Select the in-place Cue page before checking its real visible geometry.
    ctx.data_mut(|data| {
        for deck in 0usize..2 {
            data.insert_temp(egui::Id::unique(("card-inline-controls", deck)), 3u8);
        }
    });
    for (size, expanded, _below) in [
        (egui::vec2(1920., 1080.), true, true),
        (egui::vec2(1440., 900.), true, true),
        (egui::vec2(1000., 760.), false, false),
    ] {
        for _ in 0..2 {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .maximized = Some(expanded);
            let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 2));
            output.textures_delta.clear();
        }
        let bounds = |id: egui::Id| {
            let (rect, layer) = ctx
                .data(|d| d.get_temp::<(egui::Rect, egui::LayerId)>(id.with("screen")))
                .unwrap();
            ctx.layer_transform_to_global(layer).unwrap_or_default() * rect
        };
        for side in 0..2 {
            let bank = bounds(egui::Id::unique(("dj-cue-pads", side)));
            let transport = bounds(egui::Id::unique(("dj-transport", side)));
            assert!(
                bank.right() <= size.x + 1. && bank.bottom() <= size.y + 1.,
                "Bank escaped {size:?}: {bank:?}"
            );
            assert!(
                bank.top() > transport.bottom(),
                "Cue pads must stay beneath their deck"
            );
        }
        let browser = bounds(egui::Id::unique("dj-browser-screen"));
        assert!(
            browser.bottom() <= size.y + 1.,
            "Library escaped {size:?}: {browser:?}"
        );
        assert!(!player.run.auto);
    }
}
#[test]
fn resized_mixer_controls_stay_inside_the_viewport() {
    let ctx = egui::Context::default();
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        ..Default::default()
    };
    let controls = [
        egui::Id::unique(("dj-transport", 0usize)),
        egui::Id::unique(("dj-transport", 1usize)),
        egui::Id::unique("dj-auto-fade-bounds"),
        egui::Id::unique(("rack-knobs", 0usize)),
        egui::Id::unique(("rack-knobs", 1usize)),
        egui::Id::unique("dj-browser-screen"),
    ];
    for size in [
        egui::vec2(2560., 1550.),
        egui::vec2(1200., 900.),
        egui::vec2(400., 300.),
        egui::vec2(540., 360.),
        egui::vec2(1000., 760.),
    ] {
        // Each viewport must publish fresh bounds. Retaining an earlier tall
        // layout's controls would incorrectly apply the new layer transform.
        ctx.data_mut(|data| {
            for id in controls {
                data.remove::<(egui::Rect, egui::LayerId)>(id.with("screen"));
            }
        });
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 2));
        output.textures_delta.clear();
        for id in controls {
            let (rect, layer) = ctx
                .data(|d| d.get_temp::<(egui::Rect, egui::LayerId)>(id.with("screen")))
                .unwrap_or_else(|| panic!("{size:?}: control {id:?} did not publish fresh bounds"));
            let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * rect;
            assert!(
                screen.left() >= -1.
                    && screen.top() >= -1.
                    && screen.right() <= size.x + 1.
                    && screen.bottom() <= size.y + 1.,
                "{size:?}: control {id:?} outside window {screen:?}"
            );
        }
    }
}
#[test]
fn dj_long_titles_and_deep_folders_do_not_expand_outside_resized_window() {
    let ctx = egui::Context::default();
    let long = "Very long album artist folder and extended remix title ".repeat(12);
    let track = amp_core::Track {
        path: PathBuf::from("song.wav"),
        title: long.clone(),
        preparation: amp_core::Preparation {
            manual_cues: (1..=8)
                .map(|number| amp_core::preparation::Cue {
                    id: format!("cue-{number}"),
                    label: long.clone(),
                    number: Some(number),
                    seconds: 12.,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
    };
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        library: Some(Library {
            tracks: vec![track.clone()],
            tree: Folder {
                name: long.clone(),
                folders: vec![Folder {
                    name: long,
                    folders: vec![],
                    tracks: vec![0],
                }],
                tracks: vec![],
            },
        }),
        loaded: [Some(0), Some(0), None, None, None, None],
        loaded_snapshot: [Some(track.clone()), Some(track), None, None, None, None],
        ..Default::default()
    };
    player.run.settings.playlists[0].name = "Long Smart Playlist name ".repeat(30);
    player.run.choice = player.run.settings.playlists[0].id.clone();
    for smart in [false, true] {
        player.dj_cues = [smart; 6];
        player.dj_browser = Default::default();
        if smart {
            player.dj_browser.select_smart(&player.run.choice);
        }
        for size in [
            egui::vec2(900., 600.),
            egui::vec2(1000., 760.),
            egui::vec2(400., 300.),
        ] {
            for _ in 0..2 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| player.group_ui(ui, 2),
                );
                output.textures_delta.clear();
                let rect = ctx
                    .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("pane-bounds", 2usize))))
                    .unwrap();
                let layer = ctx
                    .data(|d| d.get_temp::<egui::LayerId>(egui::Id::unique(("pane-layer", 2usize))))
                    .unwrap();
                let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * rect;
                assert!(
                    screen.right() <= size.x + 1. && screen.bottom() <= size.y + 1.,
                    "{size:?}: content escaped {screen:?}"
                );
            }
        }
    }
}
#[test]
fn dj_library_drag_moves_boundary_and_fills_bottom_in_scaled_fullscreen() {
    let ctx = egui::Context::default();
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        ..Default::default()
    };
    let size = egui::vec2(1920., 1080.);
    let bounds = |id: &str| {
        let (rect, layer) = ctx
            .data(|d| {
                d.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique(id).with("bounds"))
            })
            .unwrap();
        ctx.layer_transform_to_global(layer).unwrap_or_default() * rect
    };
    let mut point = egui::Pos2::ZERO;
    let mut initial = 0.;
    let mut final_top = 0.;
    for frame in 0..7 {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        raw.viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .maximized = Some(true);
        if frame >= 2 {
            raw.events.push(egui::Event::PointerMoved(point));
            if frame == 2 || frame == 4 {
                raw.events.push(egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 2,
                    modifiers: Default::default(),
                });
            }
        }
        let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 2));
        output.textures_delta.clear();
        let divider = bounds("dj-library-divider");
        if frame == 1 {
            point = divider.center();
            initial = divider.top();
        }
        if frame == 2 {
            point.y -= 170.;
        }
        if frame == 6 {
            final_top = divider.top();
            let (rect, layer) = ctx
                .data(|d| {
                    d.get_temp::<(egui::Rect, egui::LayerId)>(
                        egui::Id::unique("dj-browser-screen").with("screen"),
                    )
                })
                .unwrap();
            let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * rect;
            assert!(
                screen.bottom() > size.y - 35. && screen.bottom() <= size.y,
                "Song list must fill bottom: {screen:?}"
            );
        }
    }
    assert!(
        final_top < initial - 50.,
        "Library divider did not move upward: {initial} -> {final_top}"
    );
}
#[test]
fn enlarged_waveforms_and_library_remain_inside_the_window() {
    let ctx = egui::Context::default();
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        ..Default::default()
    };
    ctx.data_mut(|d| {
        d.insert_persisted(egui::Id::unique("dj-wave-height"), 140_f32);
        d.insert_persisted(egui::Id::unique("dj-library-height"), 600_f32);
        d.insert_persisted(egui::Id::unique("dj-source-width"), 400_f32);
    });
    for size in [egui::vec2(400., 300.), egui::vec2(1920., 1080.)] {
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ui| player.group_ui(ui, 2),
            );
            output.textures_delta.clear();
            let rect = ctx
                .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("pane-bounds", 2usize))))
                .unwrap();
            let layer = ctx
                .data(|d| d.get_temp::<egui::LayerId>(egui::Id::unique(("pane-layer", 2usize))))
                .unwrap();
            let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * rect;
            assert!(
                screen.right() <= size.x + 1. && screen.bottom() <= size.y + 1.,
                "{size:?}: {screen:?}"
            );
        }
    }
}
#[test]
fn dj_container_fits_a_short_viewport() {
    let ctx = egui::Context::default();
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        ..Default::default()
    };
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900., 600.),
        )),
        ..Default::default()
    };
    let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 2));
    output.textures_delta.clear();
    let dj = ctx
        .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("pane-bounds", 2usize))))
        .unwrap();
    let layer = ctx
        .data(|d| d.get_temp::<egui::LayerId>(egui::Id::unique(("pane-layer", 2usize))))
        .unwrap();
    let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * dj;
    assert!(
        screen.bottom() <= 600. && screen.right() <= 900.,
        "DJ must fit viewport: {screen:?}"
    );
    let (browser, layer) = ctx
        .data(|d| {
            d.get_temp::<(egui::Rect, egui::LayerId)>(
                egui::Id::unique("dj-browser-screen").with("screen"),
            )
        })
        .unwrap();
    let screen = ctx.layer_transform_to_global(layer).unwrap_or_default() * browser;
    assert!(
        screen.height() > 100. && screen.bottom() <= 600.,
        "Song browser must remain visible below decks: {screen:?}"
    );
}
#[test]
fn dj_below_attached_library_has_finite_reachable_bounds() {
    let ctx = egui::Context::default();
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        library_open: true,
        library_page: 0,
        playback_history: Vec::new(),
        dj_open: true,
        ..Default::default()
    };
    assert!(player.layout.join(2, 1));
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1100., 900.),
        )),
        ..Default::default()
    };
    let mut output = ctx.run_ui(raw, |ui| player.group_ui(ui, 0));
    output.textures_delta.clear();
    let library = ctx
        .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("pane-bounds", 1usize))))
        .unwrap();
    let dj = ctx
        .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("pane-bounds", 2usize))))
        .unwrap();
    assert!(
        library.height() < 800.,
        "Library must not consume the scroll area's infinite height: {library:?}"
    );
    assert!(
        dj.top().is_finite() && dj.top() < 1200.,
        "DJ must follow Library within reachable scrolling distance: {dj:?}"
    );
    assert!(dj.top() >= library.bottom());
}
#[test]
fn library_can_merge_into_dj_instead_of_player() {
    let ctx = egui::Context::default();
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        library_open: true,
        library_page: 0,
        playback_history: Vec::new(),
        dj_open: true,
        ..Default::default()
    };
    player.layout.parent[1] = None;
    for press in [None, Some(true), Some(false)] {
        frame_neighbor(&ctx, &mut player, press, 2);
    }
    assert_eq!(player.layout.parent[1], Some(2));
    for press in [None, Some(true), Some(false)] {
        frame_neighbor(&ctx, &mut player, press, 2);
    }
    assert_eq!(player.layout.parent[1], None);
}
#[test]
fn actual_magnet_and_detach_buttons_change_window_ownership() {
    let ctx = egui::Context::default();
    let mut player = Player {
        rack: deck_rack::Rack {
            six: false,
            ..Default::default()
        },
        library_open: true,
        library_page: 0,
        playback_history: Vec::new(),
        ..Default::default()
    };
    player.layout.parent[1] = None;
    for press in [None, Some(true), Some(false)] {
        frame(&ctx, &mut player, press);
    }
    assert_eq!(player.layout.parent[1], Some(0));
    for press in [None, Some(true), Some(false)] {
        frame(&ctx, &mut player, press);
    }
    assert_eq!(player.layout.parent[1], None);
}
#[test]
fn local_ui_and_remote_engine_admission_reports_receiver_owner() {
    let mut player = Player::default();
    let _lease = player
        .output_admission
        .acquire(&std::sync::atomic::AtomicBool::new(false))
        .unwrap();
    assert!(
        player
            .ensure_audio()
            .unwrap_err()
            .contains("Stop listening")
    );
    assert!(
        player
            .execute_control(control::Action::Play {
                deck: control::Deck::default()
            })
            .unwrap_err()
            .contains("Stop listening")
    );
    assert!(
        player.audio.is_none(),
        "Denied playback must not create another device engine"
    );
    assert!(
        player.queue.is_empty(),
        "Admission denial must not rewrite the queue"
    );
}
