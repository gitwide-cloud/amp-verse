use super::*;
#[test]
fn grid_review_click_is_sample_clocked_and_silent_when_paused_or_disabled() {
    let run = |enabled: bool, playing: bool, block: usize| {
        let controls = Arc::new(Controls::default());
        controls.grid_click.store(enabled, Relaxed);
        controls.grid_click_bpm.store(120f64.to_bits(), Relaxed);
        let (tx, rx) = mpsc::sync_channel(32);
        let mut mixer = Mixer::new(8000, rx, controls);
        tx.send(Command::Load(0, source(0., 16000), playing, 1))
            .unwrap();
        let mut result = Vec::new();
        for _ in 0..8000 / block {
            mixer.render(block, |_, f| result.push(f));
        }
        result
    };
    let one = run(true, true, 1);
    assert!(one.iter().any(|f| f[0].abs() > 0.01));
    assert_eq!(one, run(true, true, 100));
    for frames in [run(false, true, 100), run(true, false, 100)] {
        assert!(frames.iter().all(|f| *f == [0.; 2]));
    }
}
#[test]
fn suggestion_metronome_uses_source_events_at_any_render_block_size() {
    let preview = Arc::new(amp_core::beat_worker_protocol::Preview::from_proposal(
            &serde_json::json!({"duration":2.,"beats":[0.125,0.43,0.96,1.49],"downbeats":[0.125,0.96]})
        ).unwrap());
    let run = |grid: Option<Arc<amp_core::beat_worker_protocol::Preview>>,
               enabled,
               playing,
               block,
               clear| {
        let controls = Arc::new(Controls::default());
        controls.grid_click.store(enabled, Relaxed);
        controls.grid_click_bpm.store(120f64.to_bits(), Relaxed);
        controls
            .grid_click_anchor
            .store(0.125f64.to_bits(), Relaxed);
        let (tx, rx) = mpsc::sync_channel(32);
        let mut mixer = Mixer::new(8000, rx, controls);
        tx.send(Command::GridClickPreview(grid)).unwrap();
        tx.send(Command::Load(0, source(0., 32000), playing, 1))
            .unwrap();
        let mut result = Vec::new();
        for frame in (0..16000).step_by(block) {
            if clear && frame == 2400 {
                tx.send(Command::GridClickPreview(None)).unwrap();
            }
            mixer.render(block, |_, value| result.push(value));
        }
        result
    };
    let onsets = |frames: &[Frame]| {
        let mut result = Vec::new();
        let mut previous = None;
        for (index, _) in frames
            .iter()
            .enumerate()
            .filter(|(_, frame)| frame[0].abs() > 1e-6)
        {
            if previous.is_none_or(|last| index - last > 32) {
                result.push(index);
            }
            previous = Some(index);
        }
        result
    };
    let legacy = onsets(&run(None, true, true, 100, false));
    let delay = legacy[0] as i64 - 1000;
    let one = run(Some(preview.clone()), true, true, 1, false);
    assert_eq!(one, run(Some(preview.clone()), true, true, 100, false));
    let heard = onsets(&one);
    assert_eq!(
        heard.len(),
        4,
        "No periodic continuation after the observed grid"
    );
    for (actual, time) in heard.into_iter().zip([0.125, 0.43, 0.96, 1.49]) {
        assert!((actual as i64 - delay - (time * 8000.) as i64).abs() <= 1);
    }
    for (enabled, playing) in [(false, true), (true, false)] {
        assert!(
            run(Some(preview.clone()), enabled, playing, 100, false)
                .iter()
                .all(|frame| *frame == [0.; 2])
        );
    }
    assert_eq!(
        onsets(&run(Some(preview.clone()), true, true, 100, true)),
        legacy,
        "Explicitly clearing comparison restores the current grid"
    );
}
#[test]
fn buildup_handoff_reaches_the_new_drop_on_the_audio_clock() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut mixer = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 16000), true, 1))
        .unwrap();
    tx.send(Command::Load(1, source(0.4, 16000), false, 1))
        .unwrap();
    mixer.render(1000, |_, _| {});
    // Old drop at source second 10. New entry is second 12, new drop 20:
    // begin at old second 2 and hand over after sixteen 120-BPM beats.
    tx.send(Command::ScheduledFade {
        at: None,
        to: 1.,
        seconds: 8.,
        grid: Some(crate::mix_schedule::Grid {
            period: 8.,
            anchor: 2.,
        }),
    })
    .unwrap();
    mixer.render(999, |_, _| {});
    assert!(c.fading.load(Relaxed));
    assert!(!c.fade_started.load(Relaxed));
    mixer.render(8000, |_, _| {});
    assert!(c.fade_started.load(Relaxed));
    assert!(c.fading.load(Relaxed));
    assert!(c.play[0].load(Relaxed));
    mixer.render(3, |_, _| {});
    assert!(!c.fading.load(Relaxed));
    assert!(!c.play[0].load(Relaxed));
    assert!(c.play[1].load(Relaxed));
    assert!((12. + mixer.voices[1].source.as_ref().unwrap().position / 1000. - 20.).abs() < 0.004);
    assert_eq!(c.underruns[1].load(Relaxed), 0);
}
#[test]
fn scratch_in_is_block_invariant_drum_only_and_returns_to_exact_entry() {
    let run = |block: usize| {
        let c = Arc::new(Controls::default());
        let (tx, rx) = mpsc::sync_channel(32);
        let mut mixer = Mixer::new(1000, rx, c.clone());
        tx.send(Command::Load(0, source(0.01, 12000), true, 1))
            .unwrap();
        tx.send(Command::Load(
            1,
            layered_source([0.7, 0.3, 0.1], 12000),
            false,
            1,
        ))
        .unwrap();
        mixer.render(1000, |_, _| {});
        tx.send(Command::ScratchFade {
            to: 1.,
            seconds: 0.5,
            beat: 0.5,
            grid: crate::mix_schedule::Grid {
                period: 1.,
                anchor: 0.,
            },
        })
        .unwrap();
        let mut samples = Vec::new();
        let mut left = 5000;
        while left > 0 {
            let count = left.min(block);
            mixer.render(count, |_, f| samples.push(f[0]));
            left -= count;
        }
        assert!(!c.play[0].load(Relaxed));
        assert!(c.play[1].load(Relaxed));
        assert!(!c.fading.load(Relaxed));
        // Preview rewinds instead of stealing beats from the incoming song.
        assert!((mixer.voices[1].source.as_ref().unwrap().position - 2000.).abs() <= 2.);
        assert_eq!(c.underruns[1].load(Relaxed), 0);
        // During the preview, loud incoming vocals/instruments cannot leak into the mix.
        assert!(samples[1050..1400].iter().all(|v| v.abs() < 0.04));
        samples
    };
    let sample = run(1);
    for block in [64, 257, 1024] {
        let other = run(block);
        assert!(sample.iter().zip(other).all(|(a, b)| (a - b).abs() < 1e-6));
    }
}
include!("../../../../tests/sag65/audio_helpers.rs");
include!("real_music_tests.rs");
#[test]
#[ignore = "requires generated SAG65 fixtures and ffmpeg true-peak meter"]
fn f10_actual_mixer_hot_crossfade_true_peak() {
    let a = fixture("f10_hot_outgoing.wav");
    let b = fixture("f10_hot_incoming.wav");
    let frames = a.len().min(b.len());
    let make = |data: Vec<[f32; 2]>| {
        let mut s = source(0., data.len());
        let (mut producer, consumer) = RingBuffer::new(data.len() + 1);
        for f in data {
            producer.push([f[0], f[1], 0., 0., 0., 0., 0., 0.]).unwrap();
        }
        s.ring = consumer;
        s
    };
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::channel();
    let mut m = Mixer::new(44100, rx, c.clone());
    set(&c.trim_db[0], 3.);
    set(&c.trim_db[1], 3.);
    tx.send(Command::Load(0, make(a), true, 1)).unwrap();
    tx.send(Command::Load(1, make(b), false, 1)).unwrap();
    tx.send(Command::Fade {
        to: 1.,
        seconds: frames as f32 / 44100.,
    })
    .unwrap();
    let mut audio = Vec::with_capacity(frames + 221);
    for _ in 0..(frames + 221).div_ceil(256) {
        m.render(256, |_, f| audio.push(f));
    }
    verify_peak("desktop F10", &audio);
    assert_eq!(
        c.underruns[0].load(Relaxed) + c.underruns[1].load(Relaxed),
        0
    );
}
#[test]
fn f09_recovery_is_bounded_and_manual_rate_cancellation_is_respected() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::channel();
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.01, 40000), true, 1))
        .unwrap();
    m.process_commands();
    set(&c.rate[0], 118. / 126.);
    c.key_lock[0].store(true, Relaxed);
    c.key_lock_available[0].store(true, Relaxed);
    c.tempo_recovery[0].store(true, Relaxed);
    for _ in 0..20 {
        let before = get(&c.rate[0]);
        m.render(1000, |_, _| {});
        let after = get(&c.rate[0]);
        assert!(after >= before && after - before <= 0.002501);
    }
    c.tempo_recovery[0].store(false, Relaxed);
    set(&c.rate[0], 0.97);
    m.render(1000, |_, _| {});
    assert_eq!(get(&c.rate[0]), 0.97);
}
#[test]
fn sixty_second_multi_handoff_soak_has_no_underruns() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::channel();
    let mut m = Mixer::new(44100, rx, c.clone());
    tx.send(Command::Load(0, source(0.1, 44100 * 12), true, 1))
        .unwrap();
    for turn in 0..6 {
        let incoming = (turn + 1) % 2;
        tx.send(Command::Load(
            incoming,
            source(0.1, 44100 * 12),
            false,
            turn as u64 + 2,
        ))
        .unwrap();
        tx.send(Command::Fade {
            to: incoming as f32,
            seconds: 3.,
        })
        .unwrap();
        for _ in 0..(44100 * 10) / 100 {
            m.render(100, |_, f| {
                assert!(f.iter().all(|v| v.is_finite() && v.abs() < 1.))
            });
        }
    }
    assert_eq!(
        c.underruns[0].load(Relaxed) + c.underruns[1].load(Relaxed),
        0
    );
}
#[test]
fn pending_loudness_does_not_consume_audio_and_old_workers_cannot_change_replacement_gain() {
    let mut old = source(0.25, 8);
    let controls = Arc::new(Controls::default());
    old.normalization_controls = Some((0, controls.clone()));
    old.normalization_gain = Arc::new(atom(f32::NAN));
    let worker = old.normalization_gain.clone();
    assert!(!old.buffered(48000));
    assert!(old.next(1.).is_none());
    assert_eq!(old.position, 0.);
    worker.store(2.0f32.to_bits(), std::sync::atomic::Ordering::Release);
    assert!(old.buffered(48000));
    assert!(
        (get(&controls.auto_gain_db[0]) - 6.0206).abs() < 0.001,
        "Ready decks must report their actual gain before their first audible frame"
    );
    assert_eq!(old.next(1.).unwrap()[0], 0.5);
    drop(old);
    let mut replacement = source(0.25, 8);
    replacement.normalization_controls = Some((0, controls.clone()));
    assert!(replacement.buffered(48000));
    worker.store(4.0f32.to_bits(), std::sync::atomic::Ordering::Release);
    assert_eq!(get(&controls.auto_gain_db[0]), 0.);
    assert_eq!(replacement.next(1.).unwrap()[0], 0.25);
}
#[test]
fn clearing_a_source_cancels_its_pending_loudness_measurement() {
    let mut pending = source(0.25, 8);
    let (sender, mut receiver) = tokio::sync::oneshot::channel();
    pending._probe_cancel = Some(sender);
    drop(pending);
    assert!(matches!(
        receiver.try_recv(),
        Err(tokio::sync::oneshot::error::TryRecvError::Closed)
    ));
}
fn source(value: f32, frames: usize) -> Source {
    let (mut p, c) = RingBuffer::new(frames + 1);
    for _ in 0..frames {
        p.push([value, value, 0., 0., 0., 0., 0., 0.]).unwrap();
    }
    Source {
        normalization_gain: Arc::new(atom(1.)),
        normalization: None,
        normalization_controls: None,
        _probe_cancel: None,
        key_lock: None,
        ring: c,
        duration: Arc::new(AtomicU64::new(frames as u64)),
        done: Arc::new(AtomicBool::new(true)),
        failed: Arc::new(AtomicBool::new(false)),
        history: VecDeque::with_capacity(frames.max(2)),
        history_start: 0,
        position: 0.,
        primed: false,
        separated: false,
        stem_degraded: Arc::new(AtomicBool::new(false)),
        stem_knobs: [0.; 3],
    }
}

fn layered_source(values: [f32; 3], frames: usize) -> Source {
    let (mut producer, consumer) = RingBuffer::new(frames + 1);
    for _ in 0..frames {
        producer
            .push([
                values[0], values[0], values[1], values[1], values[2], values[2], 0., 0.,
            ])
            .unwrap();
    }
    Source {
        normalization_gain: Arc::new(atom(1.)),
        normalization: None,
        normalization_controls: None,
        _probe_cancel: None,
        key_lock: None,
        ring: consumer,
        duration: Arc::new(AtomicU64::new(frames as u64)),
        done: Arc::new(AtomicBool::new(true)),
        failed: Arc::new(AtomicBool::new(false)),
        history: VecDeque::with_capacity(frames + 1),
        history_start: 0,
        position: 0.,
        primed: false,
        separated: true,
        stem_degraded: Arc::new(AtomicBool::new(false)),
        stem_knobs: [0.; 3],
    }
}

#[test]
#[ignore = "Requires FFmpeg and native audio; generated HTTP fixture, master muted"]
fn podcast_http_stream_uses_existing_decoder() {
    use std::io::{Read, Write};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("episode.wav");
    assert!(
        amp_core::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=220:duration=3"
            ])
            .arg(&file)
            .status()
            .unwrap()
            .success()
    );
    let data = std::fs::read(file).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/episode.wav", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 4096];
        let _ = stream.read(&mut request);
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            data.len()
        );
        let _ = stream.write_all(&data);
    });
    let mut engine = Engine::new().unwrap();
    engine.set_master(0.);
    let mut prep = amp_core::Preparation::default();
    prep.extensions
        .insert("podcast_stream_url".into(), serde_json::json!(url));
    let track = amp_core::Track {
        path: "episode.wav".into(),
        title: "Podcast fixture".into(),
        preparation: prep,
    };
    engine.load(0, dir.path(), &track, true).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while engine.source_position(0) < 0.25 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        engine.source_position(0) > 0.2,
        "stream did not decode: {:?}",
        engine.take_decode_errors()
    );
    engine.stop(0);
    worker.join().unwrap();
}
#[test]
#[ignore = "requires FFmpeg and native output; generated stem fixtures, master muted"]
fn native_phrase_mashup_launches_two_stem_decoders_and_completes() {
    let dir = tempfile::tempdir().unwrap();
    let mut sets = Vec::new();
    for deck in 0..2 {
        let paths =
            std::array::from_fn::<_, 3, _>(|stem| dir.path().join(format!("d{deck}-s{stem}.wav")));
        for (stem, path) in paths.iter().enumerate() {
            assert!(
                amp_core::command("ffmpeg")
                    .args(["-v", "error", "-f", "lavfi", "-i"])
                    .arg(format!(
                        "sine=frequency={}:duration=12",
                        220 + deck * 110 + stem * 55
                    ))
                    .args(["-ac", "2", "-ar", "48000"])
                    .arg(path)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        sets.push(paths);
    }
    let mut engine = Engine::new().unwrap();
    engine.set_master(0.);
    let p = amp_core::Preparation {
        bpm: Some(240.),
        beat_offset: Some(0.),
        cue_out: Some(12.),
        harmonic_key: Some("8A".into()),
        ..Default::default()
    };
    for (deck, paths) in sets.iter().enumerate() {
        let t = amp_core::Track {
            path: paths[0].file_name().unwrap().into(),
            title: format!("Fixture {deck}"),
            preparation: p.clone(),
        };
        engine
            .load_with_stems(deck, dir.path(), &t, false, Some(paths.clone()))
            .unwrap();
    }
    let wait = |e: &Engine, f: &dyn Fn(&Engine) -> bool| {
        let end = std::time::Instant::now() + Duration::from_secs(10);
        while !f(e) {
            assert!(
                std::time::Instant::now() < end,
                "{:?}",
                e.take_decode_errors()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    wait(&engine, &|e| {
        e.controls
            .pair_indices()
            .iter()
            .all(|d| e.controls.ready[*d].load(Relaxed))
    });
    set(&engine.controls.stem_level[0][1], 0.4);
    let saved: [[u32; 3]; 2] = std::array::from_fn(|d| {
        std::array::from_fn(|s| engine.controls.stem_level[d][s].load(Relaxed))
    });
    engine.controls.play[0].store(true, Relaxed);
    let grid =
        crate::mix_schedule::grid(&p, &p, 0., 0., crate::mix_schedule::Timing::Phrase8).unwrap();
    engine.mashup(0.1, 2., grid).unwrap();
    wait(&engine, &|e| {
        e.controls.mashup_active.load(Relaxed) && e.playing(1)
    });
    wait(&engine, &|e| !e.fading() && !e.playing(0) && e.playing(1));
    assert_eq!(engine.fader(), 1.);
    assert!(engine.take_decode_errors().is_empty());
    assert_eq!(
        saved,
        std::array::from_fn(|d| std::array::from_fn(
            |s| engine.controls.stem_level[d][s].load(Relaxed)
        ))
    );
    engine.stop(0);
    engine.stop(1);
    for (deck, paths) in sets.iter().enumerate() {
        let t = amp_core::Track {
            path: paths[0].file_name().unwrap().into(),
            title: "Scratch fixture".into(),
            preparation: p.clone(),
        };
        engine
            .load_with_stems(deck, dir.path(), &t, false, Some(paths.clone()))
            .unwrap();
    }
    wait(&engine, &|e| {
        e.controls
            .pair_indices()
            .iter()
            .all(|d| e.controls.ready[*d].load(Relaxed))
    });
    engine.set_fader(0.);
    wait(&engine, &|e| e.fader() == 0.);
    engine.controls.play[0].store(true, Relaxed);
    engine.scratch_crossfade(0.2, grid, 0.25).unwrap();
    wait(&engine, &|e| e.fading());
    wait(&engine, &|e| !e.fading() && !e.playing(0) && e.playing(1));
    assert!(engine.take_decode_errors().is_empty());
    assert_eq!(engine.controls.underruns[1].load(Relaxed), 0);
    engine.stop(0);
    engine.stop(1);
}
#[test]
fn failed_mashup_incoming_returns_to_outgoing_bus() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(
        0,
        layered_source([0.1, 0.1, 0.1], 12000),
        true,
        1,
    ))
    .unwrap();
    tx.send(Command::Load(
        1,
        layered_source([0.1, 0.1, 0.1], 600),
        false,
        1,
    ))
    .unwrap();
    tx.send(Command::Mashup {
        to: 1.,
        fade: 0.1,
        hold: 2.,
        grid: crate::mix_schedule::Grid {
            period: 0.5,
            anchor: 0.,
        },
    })
    .unwrap();
    m.render(2500, |_, _| {});
    assert!(c.play[0].load(Relaxed));
    assert!(!c.play[1].load(Relaxed));
    assert_eq!(get(&c.crossfader), 0.);
    assert!(!c.fading.load(Relaxed));
    assert!(!c.mashup_active.load(Relaxed));
}
#[test]
fn mashup_hold_is_one_vocal_with_other_backing_and_does_not_write_live_stem_defaults() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut m = Mixer::new(1000, rx, c.clone());
    // A: 0.10 vocal, 0.20 music, 0.30 drums; B: 0.40 vocal, 0.05 music, 0.02 drums.
    tx.send(Command::Load(
        0,
        layered_source([0.10, 0.20, 0.30], 12000),
        true,
        1,
    ))
    .unwrap();
    tx.send(Command::Load(
        1,
        layered_source([0.40, 0.05, 0.02], 12000),
        false,
        1,
    ))
    .unwrap();
    m.render(1000, |_, _| {});
    let saved: [[u32; 3]; 2] =
        std::array::from_fn(|d| std::array::from_fn(|s| c.stem_level[d][s].load(Relaxed)));
    tx.send(Command::Mashup {
        to: 1.,
        fade: 0.1,
        hold: 2.,
        grid: crate::mix_schedule::Grid {
            period: 0.5,
            anchor: 0.,
        },
    })
    .unwrap();
    m.render(2050, |_, _| {});
    let mut sum = 0.;
    m.render(100, |_, f| sum += f[0]);
    let expected = (0.40 + 0.20 + 0.30) * 0.75;
    assert!(
        (sum / 100. - expected).abs() < 0.002,
        "hold {} expected {}",
        sum / 100.,
        expected
    );
    assert!(c.mashup_active.load(Relaxed));
    assert_eq!(
        saved,
        std::array::from_fn(|d| std::array::from_fn(|s| c.stem_level[d][s].load(Relaxed)))
    );
    m.render(2200, |_, _| {});
    assert!(!c.mashup_active.load(Relaxed));
    assert!(!c.play[0].load(Relaxed));
    assert!(c.play[1].load(Relaxed));
    assert_eq!(get(&c.crossfader), 1.);
    assert_eq!(
        saved,
        std::array::from_fn(|d| std::array::from_fn(|s| c.stem_level[d][s].load(Relaxed)))
    );
}
#[test]
fn canceling_mashup_restores_masks_and_preserves_manual_stem_cuts() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(
        0,
        layered_source([0.1, 0.1, 0.1], 8000),
        true,
        1,
    ))
    .unwrap();
    tx.send(Command::Load(
        1,
        layered_source([0.1, 0.1, 0.1], 8000),
        false,
        1,
    ))
    .unwrap();
    m.render(500, |_, _| {});
    set(&c.stem_level[1][0], 0.);
    tx.send(Command::Mashup {
        to: 1.,
        fade: 0.1,
        hold: 2.,
        grid: crate::mix_schedule::Grid {
            period: 0.5,
            anchor: 0.,
        },
    })
    .unwrap();
    m.render(1000, |_, _| {});
    tx.send(Command::Fader(1.)).unwrap();
    m.render(2000, |_, _| {});
    assert!(!c.mashup_active.load(Relaxed));
    assert_eq!(get(&c.stem_level[1][0]), 0.);
    assert!(m.voices[1].stem_mix[0] < 0.001);
    assert!((m.voices[1].stem_mix[1] - 1.).abs() < 0.001);
}
#[test]
#[ignore = "requires real supplied songs, FFmpeg and an audio output device; muted"]
fn real_sections_and_vinyl_follow_keep_other_deck_and_metadata_intact() {
    let root = std::path::PathBuf::from(std::env::var_os("AMP_ENERGY_FIXTURE_ROOT").unwrap());
    let lib = amp_core::scan(&root).unwrap();
    let mut track = lib
        .tracks
        .iter()
        .find(|t| t.preparation.bpm.is_some() && t.preparation.beat_offset.is_some())
        .unwrap()
        .clone();
    let before = amp_core::preparation::revision(&root.join(&track.path));
    let original = track.preparation.clone();
    track.preparation.cue_in = 0.;
    let mut engine = Engine::new().unwrap();
    engine.set_master(0.);
    engine.set_gain(0, 0.);
    engine.set_gain(1, 0.);
    engine.load(0, &root, &track, true).unwrap();
    engine.load(1, &root, &track, false).unwrap();
    let wait = |engine: &mut Engine, predicate: &dyn Fn(&Engine) -> bool| {
        let end = std::time::Instant::now() + Duration::from_secs(12);
        while !predicate(engine) {
            assert!(std::time::Instant::now() < end, "audio operation timed out");
            engine.sample_maintenance();
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    wait(&mut engine, &|e| {
        e.controls.ready[0].load(Relaxed)
            && e.controls.ready[1].load(Relaxed)
            && e.position(0) > 0.5
    });
    let other = engine.controls.deck_generation[1].load(Relaxed);
    let mut section_track = track.clone();
    section_track.preparation.cue_in = 10.;
    let grid = crate::mix_schedule::grid(
        &original,
        &original,
        10.,
        0.,
        crate::mix_schedule::Timing::Beat,
    );
    engine
        .schedule_section(0, &root, &section_track, grid, 0.1)
        .unwrap();
    wait(&mut engine, &|e| {
        e.controls.section_epoch[0].load(Relaxed) > 0
            && e.controls.section_state[0].load(Relaxed) == 0
    });
    assert!(engine.source_position(0) >= 10.);
    assert_eq!(engine.controls.deck_generation[1].load(Relaxed), other);
    assert!(!engine.playing(1));
    assert_eq!(engine.position(1), 0.);
    wait(&mut engine, &|e| e.position(0) > 0.4);
    let target = engine.position(0) - 0.1;
    engine.vinyl_target(0, target);
    std::thread::sleep(Duration::from_millis(180));
    assert!((engine.position(0) - target).abs() < 0.01);
    let held = engine.position(0);
    std::thread::sleep(Duration::from_millis(80));
    assert!((engine.position(0) - held).abs() < 0.002);
    engine.scratch(0, false, 1.);
    std::thread::sleep(Duration::from_millis(100));
    assert!(engine.position(0) > held + 0.05);
    engine.cancel_section(0);
    std::thread::sleep(Duration::from_millis(100));
    assert!(engine.playing(0));
    assert_eq!(
        before,
        amp_core::preparation::revision(&root.join(&track.path))
    );
    engine.stop(0);
    engine.stop(1);
}
#[test]
fn source_event_conversion_uses_stable_origin_while_playback_advances_during_planning() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    controls.source_origin[0].store(30f64.to_bits(), Relaxed);
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    tx.send(Command::Load(1, source(0.3, 6000), false, 1))
        .unwrap();
    mixer.render(500, |_, _| {});
    let source_event = 31.109;
    // Simulate render progress during event parsing/control work.
    mixer.render(400, |_, _| {});
    tx.send(source_fade_command(&controls, 1000, 0.1, source_event).unwrap())
        .unwrap();
    mixer.render(209, |_, _| {});
    assert!(!controls.play[1].load(Relaxed));
    mixer.render(1, |_, _| {});
    assert!(controls.play[1].load(Relaxed));
    assert_eq!(controls.position[1].load(Relaxed), 1);
}
#[test]
fn reviewed_variable_events_drive_the_render_deadline_without_median_bpm() {
    let prep = |beats: &[f64]| {
        let mut p = amp_core::Preparation {
            source_sha256: Some("a".repeat(64)),
            ..Default::default()
        };
        p.extensions.insert(
            amp_core::beat_timeline::FIELD.into(),
            serde_json::json!({
                "version":1,"reviewed":true,"source_sha256":"a".repeat(64),
                "grid":{"duration":4.,"beats":beats,"downbeats":[]}
            }),
        );
        p
    };
    let out = prep(&[0., 0.513, 1.109, 1.705, 2.301]);
    let incoming = prep(&[0., 0.596, 1.192, 1.788]);
    assert!(!amp_core::mix_schedule::timing_reliable(&out));
    let at = amp_core::mix_schedule::aligned_before(
        &out,
        &incoming,
        0.,
        1.3,
        crate::mix_schedule::Timing::Beat,
        [1., 1.],
    )
    .unwrap()
    .unwrap();
    assert!((at - 1.109).abs() < 1e-9);
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    tx.send(Command::Load(1, source(0.3, 6000), false, 1))
        .unwrap();
    tx.send(Command::ScheduledFade {
        at: Some(at),
        to: 1.,
        seconds: 0.1,
        grid: None,
    })
    .unwrap();
    mixer.render(1109, |_, _| {});
    assert!(!controls.play[1].load(Relaxed));
    mixer.render(1, |_, _| {});
    assert!(controls.play[1].load(Relaxed));
    assert_eq!(controls.position[1].load(Relaxed), 1);
}
#[test]
fn source_boundary_fade_needs_no_periodic_grid_and_uses_each_physical_pair_clock() {
    for (pair, speed) in [([0, 1], 1.), ([2, 5], 1.25), ([4, 3], 1.)] {
        let controls = Arc::new(Controls::default());
        let (tx, rx) = mpsc::sync_channel(32);
        let mut mixer = Mixer::new(1000, rx, controls.clone());
        tx.send(Command::Pair(pair)).unwrap();
        tx.send(Command::Load(pair[0], source(0.2, 6000), true, 1))
            .unwrap();
        tx.send(Command::Load(pair[1], source(0.3, 6000), false, 1))
            .unwrap();
        set(&controls.rate[pair[0]], speed);
        tx.send(Command::ScheduledFade {
            at: Some(0.513),
            to: 1.,
            seconds: 0.1,
            grid: None,
        })
        .unwrap();
        let frames = (513. / f64::from(speed)).ceil() as usize;
        mixer.render(frames, |_, sample| {
            assert!(sample.iter().all(|v| v.is_finite()))
        });
        assert!(!controls.play[pair[1]].load(Relaxed));
        mixer.render(1, |_, _| {});
        assert!(controls.play[pair[1]].load(Relaxed));
        assert_eq!(controls.position[pair[1]].load(Relaxed), 1);
        mixer.render(101, |_, _| {});
        assert!(!controls.fading.load(Relaxed));
        assert_eq!(get(&controls.crossfader), 1.);
        assert!(!controls.play[pair[0]].load(Relaxed));
    }
}
#[test]
fn late_source_boundary_fade_starts_next_frame_without_rolling_a_grid() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    tx.send(Command::Load(1, source(0.3, 6000), false, 1))
        .unwrap();
    mixer.render(600, |_, _| {});
    tx.send(Command::ScheduledFade {
        at: Some(0.513),
        to: 1.,
        seconds: 0.1,
        grid: None,
    })
    .unwrap();
    mixer.render(1, |_, _| {});
    assert!(controls.play[1].load(Relaxed));
    assert_eq!(controls.position[1].load(Relaxed), 1);
    mixer.render(101, |_, _| {});
    assert!(!controls.fading.load(Relaxed));
    assert!(!controls.play[0].load(Relaxed));
}
#[test]
fn scheduled_fade_starts_on_exact_audio_grid_and_retains_seconds() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    tx.send(Command::Load(1, source(0.3, 6000), false, 1))
        .unwrap();
    tx.send(Command::ScheduledFade {
        at: None,
        to: 1.,
        seconds: 0.3,
        grid: Some(crate::mix_schedule::Grid {
            period: 0.5,
            anchor: 0.,
        }),
    })
    .unwrap();
    mixer.render(500, |_, _| {});
    assert!(!controls.play[1].load(Relaxed));
    assert_eq!(get(&controls.crossfader), 0.);
    mixer.render(1, |_, _| {});
    assert!(controls.play[1].load(Relaxed));
    assert_eq!(controls.position[1].load(Relaxed), 1);
    mixer.render(300, |_, _| {});
    assert!(!controls.fading.load(Relaxed));
    assert_eq!(get(&controls.crossfader), 1.);
    assert!(!controls.play[0].load(Relaxed));
}
#[test]
fn committed_deadline_does_not_roll_a_full_phrase_when_received_near_boundary() {
    for at in [0.49, 0.5] {
        let controls = Arc::new(Controls::default());
        let (tx, rx) = mpsc::sync_channel(32);
        let mut mixer = Mixer::new(1000, rx, controls.clone());
        tx.send(Command::Load(0, source(0.2, 6000), true, 1))
            .unwrap();
        tx.send(Command::Load(1, source(0.3, 6000), false, 1))
            .unwrap();
        mixer.render(490, |_, _| {});
        tx.send(Command::ScheduledFade {
            at: Some(at),
            to: 1.,
            seconds: 0.3,
            grid: Some(crate::mix_schedule::Grid {
                period: 8.,
                anchor: 0.5,
            }),
        })
        .unwrap();
        mixer.render(11, |_, _| {});
        assert!(controls.play[1].load(Relaxed));
        mixer.render(301, |_, _| {});
        assert!(!controls.fading.load(Relaxed));
        assert!(!controls.play[0].load(Relaxed));
        assert_eq!(get(&controls.crossfader), 1.);
    }
}
#[test]
fn rendered_preroll_drop_lands_after_exact_three_second_phrase_blend() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    let mut incoming = source(0.02, 10000);
    let (mut producer, consumer) = RingBuffer::new(10001);
    for frame in 0..10000 {
        let value = if frame < 3000 { 0.02 } else { 0.2 };
        let value = value * (frame as f32 * std::f32::consts::TAU / 10.).sin();
        producer
            .push([value, value, 0., 0., 0., 0., 0., 0.])
            .unwrap();
    }
    incoming.ring = consumer;
    let mut outgoing = source(0.2, 12000);
    let (mut producer, consumer) = RingBuffer::new(12001);
    for frame in 0..12000 {
        let value = 0.2 * (frame as f32 * std::f32::consts::TAU / 10.).sin();
        producer
            .push([value, value, 0., 0., 0., 0., 0., 0.])
            .unwrap();
    }
    outgoing.ring = consumer;
    tx.send(Command::Load(0, outgoing, true, 1)).unwrap();
    tx.send(Command::Load(1, incoming, false, 1)).unwrap();
    // The selected section at source second 20 is prepared from second 17.
    // Launch at outgoing second 5; its drop lands on the phrase at second 8.
    tx.send(Command::ScheduledFade {
        at: None,
        to: 1.,
        seconds: 3.,
        grid: Some(crate::mix_schedule::Grid {
            period: 8.,
            anchor: 5.,
        }),
    })
    .unwrap();
    let mut rendered = Vec::new();
    mixer.render(5000, |_, frame| rendered.push(frame[0]));
    assert!(!controls.play[1].load(Relaxed));
    mixer.render(3000, |_, frame| rendered.push(frame[0]));
    assert!(controls.position[1].load(Relaxed) >= 2999);
    mixer.render(200, |_, frame| rendered.push(frame[0]));
    assert!(!controls.fading.load(Relaxed));
    assert_eq!(get(&controls.crossfader), 1.);
    assert!(!controls.play[0].load(Relaxed));
    assert!(rendered.iter().all(|sample| sample.is_finite()));
    let rms = |samples: &[f32]| {
        (samples.iter().map(|v| v * v).sum::<f32>() / samples.len() as f32).sqrt()
    };
    assert!(
        rendered
            .as_chunks::<100>()
            .0
            .iter()
            .all(|chunk| rms(chunk) > 0.001)
    );
    assert!(rms(&rendered[8100..8200]) > rms(&rendered[7800..7900]) * 2.);
}
fn section(source: Source, expected: u64) -> Box<SectionChange> {
    Box::new(SectionChange {
        request: 0,
        previous_step: None,
        fixed: None,
        source: Some(source),
        origin: 10.,
        previous_origin: 0.,
        grid: Some(crate::mix_schedule::Grid {
            period: 0.5,
            anchor: 0.,
        }),
        at: None,
        expected,
        total: 100,
        elapsed: 0,
        old: None,
    })
}
#[test]
fn section_change_is_buffered_sample_scheduled_and_does_not_touch_other_deck() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    tx.send(Command::Load(1, source(0.3, 6000), true, 1))
        .unwrap();
    tx.send(Command::Section(0, section(source(0.4, 6000), 1)))
        .unwrap();
    m.render(500, |_, _| {});
    assert_eq!(c.position[0].load(Relaxed), 500);
    assert_eq!(c.section_epoch[0].load(Relaxed), 0);
    let mut output = Vec::new();
    m.render(101, |_, f| output.push(f));
    assert_eq!(c.section_epoch[0].load(Relaxed), 1);
    assert_eq!(c.position[0].load(Relaxed), 101);
    assert_eq!(c.position[1].load(Relaxed), 601);
    assert_eq!(f64::from_bits(c.source_origin[0].load(Relaxed)), 10.);
    assert_eq!(c.section_state[0].load(Relaxed), 0);
    assert!(output.windows(2).all(|w| (w[1][0] - w[0][0]).abs() < 0.01));
}
#[test]
fn fixed_section_jump_fires_once_at_the_chosen_source_boundary() {
    use amp_core::section_navigation::{Passage, QueuedJump};
    for bpm in [90., 128., 174.] {
        let controls = Arc::new(Controls::default());
        let (tx, rx) = mpsc::sync_channel(32);
        let mut mixer = Mixer::new(1000, rx, controls.clone());
        tx.send(Command::Load(0, source(0.2, 6000), true, 1))
            .unwrap();
        let boundary = 4. * 60. / bpm;
        let mut change = section(source(0.4, 6000), 1);
        change.fixed =
            Some(QueuedJump::new(Passage::new(0., boundary).unwrap(), 0., 10., 1).unwrap());
        tx.send(Command::Section(0, change)).unwrap();
        let mut fired = None;
        mixer.render((boundary * 1000.).ceil() as usize + 200, |i, _| {
            if fired.is_none() && controls.section_epoch[0].load(Relaxed) == 1 {
                fired = Some(i);
            }
        });
        assert_eq!(
            fired,
            Some((boundary * 1000.).ceil() as usize),
            "fixed boundary at {bpm}BPM"
        );
        assert_eq!(controls.section_epoch[0].load(Relaxed), 1);
        assert_eq!(f64::from_bits(controls.source_origin[0].load(Relaxed)), 10.);
    }
}
#[test]
fn fixed_jump_tracks_nonzero_origins_and_subsequent_section_changes() {
    use amp_core::section_navigation::{Passage, QueuedJump};
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    controls.source_origin[0].store(20f64.to_bits(), Relaxed);
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    let mut first = section(source(0.4, 6000), 1);
    first.fixed = Some(QueuedJump::new(Passage::new(20., 20.5).unwrap(), 20., 10., 1).unwrap());
    tx.send(Command::Section(0, first)).unwrap();
    mixer.render(700, |_, _| {});
    assert_eq!(controls.section_epoch[0].load(Relaxed), 1);
    assert_eq!(f64::from_bits(controls.source_origin[0].load(Relaxed)), 10.);
    let position = controls.position[0].load(Relaxed);
    let mut next = section(source(0.5, 6000), 1);
    next.origin = 30.;
    next.fixed = Some(
        QueuedJump::new(
            Passage::new(10., 10.8).unwrap(),
            10. + position as f64 / 1000.,
            30.,
            1,
        )
        .unwrap(),
    );
    tx.send(Command::Section(0, next)).unwrap();
    let mut fired = None;
    mixer.render(1000, |i, _| {
        if fired.is_none() && controls.section_epoch[0].load(Relaxed) == 2 {
            fired = Some(i);
        }
    });
    let absolute = 10. + (position + fired.unwrap() as u64) as f64 / 1000.;
    assert!((absolute - 10.8).abs() < 0.001 + 1e-10);
    assert_eq!(f64::from_bits(controls.source_origin[0].load(Relaxed)), 30.);
}
#[test]
fn fixed_jump_uses_the_same_rate_snapshot_as_source_advancement() {
    use amp_core::section_navigation::{Passage, QueuedJump};
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    let mut change = section(source(0.4, 6000), 1);
    change.fixed = Some(QueuedJump::new(Passage::new(0., 0.5001).unwrap(), 0., 10., 1).unwrap());
    tx.send(Command::Section(0, change)).unwrap();
    let mut fired = None;
    mixer.render(700, |i, _| {
        if i == 200 {
            set(&controls.rate[0], 0.84);
        }
        if fired.is_none() && controls.section_epoch[0].load(Relaxed) == 1 {
            fired = Some(i);
        }
    });
    assert_eq!(fired, Some(501));
}
#[test]
fn fixed_jump_uses_the_preceding_advancement_across_callback_rate_changes() {
    use amp_core::section_navigation::{Passage, QueuedJump};
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    let mut change = section(source(0.4, 6000), 1);
    change.fixed = Some(QueuedJump::new(Passage::new(0., 0.5001).unwrap(), 0., 10., 1).unwrap());
    tx.send(Command::Section(0, change)).unwrap();
    mixer.render(501, |_, _| {});
    assert_eq!(controls.section_epoch[0].load(Relaxed), 0);
    set(&controls.rate[0], 0.84);
    mixer.render(1, |_, _| {});
    assert_eq!(controls.section_epoch[0].load(Relaxed), 1);
}
#[test]
fn unready_fixed_jump_expires_without_moving_current_audio() {
    use amp_core::section_navigation::{Passage, QueuedJump};
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    let waiting = source(0.4, 0);
    waiting.done.store(false, Relaxed);
    let mut change = section(waiting, 1);
    change.fixed = Some(QueuedJump::new(Passage::new(0., 0.5).unwrap(), 0., 10., 1).unwrap());
    tx.send(Command::Section(0, change)).unwrap();
    mixer.render(800, |_, _| {});
    assert_eq!(controls.section_state[0].load(Relaxed), 3);
    assert_eq!(controls.section_epoch[0].load(Relaxed), 0);
    assert_eq!(controls.position[0].load(Relaxed), 800);
    assert!(controls.play[0].load(Relaxed));
}
#[test]
fn canceled_replaced_stale_and_failed_section_requests_keep_current_audio() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    tx.send(Command::Section(0, section(source(0.4, 6000), 1)))
        .unwrap();
    tx.send(Command::CancelSection(0)).unwrap();
    m.render(600, |_, _| {});
    assert_eq!(c.section_epoch[0].load(Relaxed), 0);
    assert_eq!(c.position[0].load(Relaxed), 600);
    tx.send(Command::Section(0, section(source(0.4, 6000), 0)))
        .unwrap();
    m.render(10, |_, _| {});
    assert_eq!(c.section_epoch[0].load(Relaxed), 0);
    tx.send(Command::Section(0, section(source(0.4, 0), 1)))
        .unwrap();
    m.render(10, |_, _| {});
    assert_eq!(c.section_state[0].load(Relaxed), 3);
    assert!(c.play[0].load(Relaxed));
    tx.send(Command::Section(0, section(source(0.4, 6000), 1)))
        .unwrap();
    tx.send(Command::Section(0, section(source(0.5, 6000), 1)))
        .unwrap();
    m.render(500, |_, _| {});
    assert_eq!(c.section_epoch[0].load(Relaxed), 1);
}
#[test]
fn section_buffer_exhaustion_rolls_back_without_stopping_current_deck() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    let mut change = section(source(0.4, 60), 1);
    change.total = 300;
    tx.send(Command::Section(0, change)).unwrap();
    m.render(650, |_, _| {});
    assert!(c.play[0].load(Relaxed));
    assert_eq!(c.section_state[0].load(Relaxed), 3);
    assert_eq!(c.section_epoch[0].load(Relaxed), 0);
    assert_eq!(f64::from_bits(c.source_origin[0].load(Relaxed)), 0.);
    assert!(c.position[0].load(Relaxed) >= 649);
}
#[test]
fn vinyl_position_follows_hand_holds_and_releases_forward() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 6000), true, 1))
        .unwrap();
    m.render(1000, |_, _| {});
    c.vinyl_target[0].store(800f64.to_bits(), Relaxed);
    c.vinyl_follow[0].store(true, Relaxed);
    c.scratching[0].store(true, Relaxed);
    m.render(1000, |_, _| {});
    assert!((c.position[0].load(Relaxed) as i64 - 800).abs() <= 1);
    m.render(300, |_, _| {});
    assert!((c.position[0].load(Relaxed) as i64 - 800).abs() <= 1);
    c.vinyl_target[0].store(1100f64.to_bits(), Relaxed);
    m.render(1000, |_, _| {});
    assert!((c.position[0].load(Relaxed) as i64 - 1100).abs() <= 1);
    c.scratching[0].store(false, Relaxed);
    m.render(100, |_, _| {});
    assert!((c.position[0].load(Relaxed) as i64 - 1200).abs() <= 1);
}
#[test]
fn looping_pad_survives_end_and_stops_without_interrupting_main() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    tx.send(Command::Load(0, source(0.2, 4000), true, 1))
        .unwrap();
    tx.send(Command::SampleLoad(
        0,
        1,
        Some(Arc::from(vec![[0.1, 0.1]; 10])),
    ))
    .unwrap();
    controls.sample_looping[0].store(true, Relaxed);
    tx.send(Command::SampleTrigger(0)).unwrap();
    mixer.render(100, |_, _| {});
    assert!(controls.sample_playing[0].load(Relaxed));
    tx.send(Command::SampleStop(Some(0))).unwrap();
    mixer.render(10, |_, _| {});
    assert!(!controls.sample_playing[0].load(Relaxed));
    assert!(controls.play[0].load(Relaxed));
}
#[test]
fn scratch_reads_audio_in_both_directions_without_growing_history() {
    let (mut producer, consumer) = RingBuffer::new(65);
    for frame in 0..64 {
        producer
            .push([frame as f32, -(frame as f32), 0., 0., 0., 0., 0., 0.])
            .unwrap();
    }
    let mut source = Source {
        normalization_gain: Arc::new(atom(1.)),
        normalization: None,
        normalization_controls: None,
        _probe_cancel: None,
        key_lock: None,
        ring: consumer,
        duration: Arc::new(AtomicU64::new(64)),
        done: Arc::new(AtomicBool::new(true)),
        failed: Arc::new(AtomicBool::new(false)),
        history: VecDeque::with_capacity(16),
        history_start: 0,
        position: 0.,
        primed: true,
        separated: false,
        stem_degraded: Arc::new(AtomicBool::new(false)),
        stem_knobs: [0.; 3],
    };
    for expected in 0..12 {
        assert_eq!(source.next(1.).unwrap()[0], expected as f32);
    }
    assert_eq!(
        source.next(-1.).unwrap(),
        [12., -12., 0., 0., 0., 0., 0., 0.]
    );
    assert_eq!(
        source.next(-1.).unwrap(),
        [11., -11., 0., 0., 0., 0., 0., 0.]
    );
    assert_eq!(
        source.next(-1.).unwrap(),
        [10., -10., 0., 0., 0., 0., 0., 0.]
    );
    assert_eq!(source.next(0.), Some([0.; 8]));
    assert_eq!(source.position, 9.);
    assert_eq!(source.next(0.5).unwrap()[0], 9.);
    assert_eq!(source.next(0.5).unwrap()[0], 9.5);
    for _ in 0..25 {
        source.next(1.).unwrap();
    }
    let capacity = source.history.capacity();
    assert_eq!(capacity, 16);
    for _ in 0..100 {
        source.next(-4.).unwrap();
    }
    assert_eq!(source.position, source.history_start as f64);
    assert_eq!(source.history.capacity(), capacity);
}
#[test]
fn scratching_reverses_one_deck_and_restores_forward_playback() {
    let controls = Arc::new(Controls::default());
    let (sender, receiver) = mpsc::sync_channel(16);
    let mut mixer = Mixer::new(1000, receiver, controls.clone());
    sender
        .send(Command::Load(0, source(0.2, 4000), true, 1))
        .unwrap();
    sender
        .send(Command::Load(1, source(0.3, 4000), true, 1))
        .unwrap();
    mixer.render(1000, |_, _| {});
    controls.scratching[0].store(true, Relaxed);
    set(&controls.scratch_rate[0], -1.);
    mixer.render(100, |_, frame| {
        assert!(frame.iter().all(|sample| sample.is_finite()))
    });
    assert_eq!(controls.position[0].load(Relaxed), 900);
    assert_eq!(controls.position[1].load(Relaxed), 1100);
    set(&controls.scratch_rate[0], 0.);
    mixer.render(100, |_, _| {});
    assert_eq!(controls.position[0].load(Relaxed), 900);
    controls.scratching[0].store(false, Relaxed);
    mixer.render(100, |_, _| {});
    assert_eq!(controls.position[0].load(Relaxed), 1000);
    assert_eq!(controls.position[1].load(Relaxed), 1300);
}
#[test]
fn level_fades_are_smooth_stop_separately_and_can_restore() {
    let controls = Arc::new(Controls::default());
    set(&controls.master, 0.75);
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, controls.clone());
    tx.send(Command::Load(0, source(0.2, 4000), true, 1))
        .unwrap();
    m.render(1000, |_, _| {});
    tx.send(Command::Level(MASTER, 0.2, 0.1, false)).unwrap();
    let mut values = Vec::new();
    m.render(100, |_, f| values.push(f[0]));
    assert!(values.windows(2).all(|w| w[1] <= w[0] + 0.0001));
    assert!((get(&controls.master) - 0.2).abs() < 0.001);
    assert!(controls.play[0].load(Relaxed));
    tx.send(Command::Level(MASTER, 0.75, 0.1, false)).unwrap();
    m.render(100, |_, _| {});
    assert!((get(&controls.master) - 0.75).abs() < 0.001);
    tx.send(Command::Level(MASTER, 0., 0.1, true)).unwrap();
    m.render(100, |_, _| {});
    assert!(!controls.play[0].load(Relaxed));
    assert!(!controls.loaded[0].load(Relaxed));
    assert_eq!(get(&controls.master), 0.);
}
#[test]
fn nine_sampler_voices_mix_retrigger_stop_and_follow_master() {
    let controls = Arc::new(Controls::default());
    set(&controls.master, 1.);
    let (tx, rx) = mpsc::sync_channel(64);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    let sample: Arc<[Frame]> = Arc::from(vec![[0.1, 0.1]; 100]);
    for pad in 0..9 {
        tx.send(Command::SampleLoad(
            pad,
            pad as u64 + 1,
            Some(sample.clone()),
        ))
        .unwrap();
        tx.send(Command::SampleTrigger(pad)).unwrap();
    }
    let mut output = Vec::new();
    mixer.render(20, |_, f| output.push(f));
    assert!(controls.sample_playing.iter().all(|p| p.load(Relaxed)));
    assert!((output[19][0] - 9. * 0.1 * 0.7 * std::f32::consts::FRAC_1_SQRT_2).abs() < 0.001);
    tx.send(Command::Fader(1.)).unwrap();
    let mut after = 0.;
    mixer.render(1, |_, f| after = f[0]);
    assert!((after - output[19][0]).abs() < 0.001);
    tx.send(Command::SampleStop(Some(8))).unwrap();
    mixer.render(1, |_, _| {});
    assert!(!controls.sample_playing[8].load(Relaxed));
    assert!(controls.sample_playing[0].load(Relaxed));
    tx.send(Command::SampleStop(None)).unwrap();
    tx.send(Command::SampleTrigger(0)).unwrap();
    // Drain exactly the documented lookahead before checking the retrigger.
    mixer.render(mixer.master_limiter.latency(), |_, _| {});
    let mut restarted = Vec::new();
    mixer.render(2, |_, f| restarted.push(f));
    assert_eq!(restarted[0], [0., 0.]);
    assert!(restarted[1][0] > 0.);
    set(&controls.master, 0.);
    mixer.render(mixer.master_limiter.latency(), |_, _| {});
    mixer.render(10, |_, f| assert_eq!(f, [0., 0.]));
    set(&controls.master, 1.);
    mixer.render(120, |_, _| {});
    assert!(controls.sample_playing.iter().all(|p| !p.load(Relaxed)));
    mixer.render(10, |_, f| assert_eq!(f, [0., 0.]));
}
#[test]
fn sampler_layers_over_both_decks_without_stopping_them() {
    let controls = Arc::new(Controls::default());
    set(&controls.master, 1.);
    set(&controls.sample_master, 1.);
    let (tx, rx) = mpsc::sync_channel(64);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    for d in 0..2 {
        tx.send(Command::Load(d, source(0.1, 1000), true, 0))
            .unwrap();
    }
    tx.send(Command::Fader(0.5)).unwrap();
    let frames: Arc<[Frame]> = Arc::from(vec![[0.01, 0.01]; 1000]);
    for pad in 0..9 {
        tx.send(Command::SampleLoad(
            pad,
            pad as u64 + 1,
            Some(frames.clone()),
        ))
        .unwrap();
        tx.send(Command::SampleTrigger(pad)).unwrap();
    }
    let mut with = 0.;
    mixer.render(200, |_, f| with = f[0]);
    assert!(controls.play.iter().take(2).all(|p| p.load(Relaxed)));
    assert!(controls.sample_playing.iter().all(|p| p.load(Relaxed)));
    tx.send(Command::SampleStop(None)).unwrap();
    let mut without = 0.;
    mixer.render(mixer.master_limiter.latency() + 1, |_, f| without = f[0]);
    assert!(without > 0.);
    assert!(with - without > 0.06);
    assert!(controls.play.iter().take(2).all(|p| p.load(Relaxed)));
}
#[test]
fn replacement_acknowledges_after_callback_releases_old_buffer() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(8);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    let old: Arc<[Frame]> = Arc::from(vec![[0.1, 0.1]; 10]);
    let weak = Arc::downgrade(&old);
    tx.send(Command::SampleLoad(0, 1, Some(old.clone())))
        .unwrap();
    mixer.render(1, |_, _| {});
    assert_eq!(Arc::strong_count(&old), 2);
    tx.send(Command::SampleLoad(0, 2, None)).unwrap();
    mixer.render(1, |_, _| {});
    assert_eq!(
        controls.sample_generation[0].load(std::sync::atomic::Ordering::Acquire),
        2
    );
    assert_eq!(Arc::strong_count(&old), 1);
    drop(old);
    assert!(weak.upgrade().is_none());
}
#[test]
#[ignore = "requires a native output device and ffmpeg on PATH; output muted"]
fn native_device_crossfade_with_real_decoders() {
    let dir = tempfile::tempdir().unwrap();
    for (name, hz) in [("a.wav", 330), ("b.wav", 660)] {
        assert!(
            amp_core::command("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("sine=frequency={hz}:duration=6")
                ])
                .arg(dir.path().join(name))
                .status()
                .unwrap()
                .success()
        );
    }
    let track = |name: &str| amp_core::Track {
        path: name.into(),
        title: name.into(),
        preparation: amp_core::Preparation {
            cue_in: 0.25,
            cue_out: Some(5.5),
            ..Default::default()
        },
    };
    let mut engine = Engine::new().unwrap();
    engine.set_master(0.);
    engine.load(0, dir.path(), &track("a.wav"), true).unwrap();
    engine.load(1, dir.path(), &track("b.wav"), false).unwrap();
    let wait = |predicate: &dyn Fn() -> bool| {
        let start = std::time::Instant::now();
        while !predicate() {
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "native audio timeout"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    wait(&|| engine.controls.ready[1].load(Relaxed) && engine.position(0) > 0.3);
    engine.crossfade(0.5).unwrap();
    wait(&|| engine.fader() > 0.999 && !engine.fading());
    assert!(!engine.playing(0));
    assert!(engine.playing(1));
    assert!(engine.position(1) > 0.4);
    engine.crossfade(0.5).unwrap();
    wait(&|| engine.fader() < 0.001 && !engine.fading());
    assert!(engine.playing(0));
    assert!(!engine.playing(1));
    engine.toggle(0);
    std::thread::sleep(Duration::from_millis(60));
    let before = engine.position(0);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(engine.position(0), before);
    assert!(engine.controls.rendered.load(Relaxed) > engine.sample_rate as u64);
    assert_eq!(
        engine
            .controls
            .underruns
            .iter()
            .map(|x| x.load(Relaxed))
            .sum::<u64>(),
        0
    );
    assert!(engine.take_error().is_none());
}
#[test]
fn original_runtime_mix_ignores_saved_gains_without_mutating_metadata() {
    let mut prep = amp_core::Preparation::default();
    prep.extensions
        .insert("default_stem_mix".into(), serde_json::json!([1., -1., 0.]));
    let before = serde_json::to_value(&prep).unwrap();
    assert_eq!(runtime_stem_knobs(&prep, true).unwrap(), [0.; 3]);
    assert_eq!(runtime_stem_knobs(&prep, false).unwrap(), [1., -1., 0.]);
    assert_eq!(serde_json::to_value(&prep).unwrap(), before);
}
#[test]
fn degraded_live_source_plays_original_even_with_saved_vocal_removal() {
    let controls = Arc::new(Controls::default());
    set(&controls.master, 1.);
    let (tx, rx) = mpsc::sync_channel(8);
    let mut original = source(0.2, 4000);
    original.separated = true;
    original.stem_knobs = [-1., 0., 0.];
    original.stem_degraded.store(true, Relaxed);
    tx.send(Command::Load(0, original, true, 1)).unwrap();
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    let mut frame = [0.; 2];
    mixer.render(1500, |_, value| frame = value);
    assert!((frame[0] - 0.2).abs() < 0.001);
    assert!(!controls.stems_loaded[0].load(Relaxed));
    assert_eq!(
        get(&controls.stem_knobs[0][0]),
        -1.,
        "saved/runtime edit is not destructively reset on fallback"
    );
}
#[test]
fn automix_retains_each_decks_latest_stem_filters_across_track_loads() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(8);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    for deck in 0..6 {
        let mut next = source(0.2, 4000);
        next.separated = true;
        next.stem_knobs = [1., 0., 0.]; // Incoming song disagrees with deck.
        tx.send(Command::LoadHoldingStemFilters(deck, next, false, 1))
            .unwrap();
        // Simulate a knob edit after the replacement was queued.
        let knobs = [-1., deck as f32 / 10., 0.];
        for (i, knob) in knobs.into_iter().enumerate() {
            set(&controls.stem_knobs[deck][i], knob);
        }
        mixer.process_commands();
        assert_eq!(
            std::array::from_fn::<_, 3, _>(|i| get(&controls.stem_knobs[deck][i])),
            knobs
        );
        assert_eq!(
            std::array::from_fn::<_, 3, _>(|i| get(&controls.stem_level[deck][i])),
            amp_core::stem_mix::gains(knobs)
        );
        assert!(!controls.play[deck].load(Relaxed));
        assert_eq!(
            get(&controls.stem_knobs[0][0]),
            -1.,
            "Other decks keep their cuts"
        );
    }
    // Manual loads retain their existing song-default behavior.
    tx.send(Command::Load(0, source(0.2, 4000), false, 2))
        .unwrap();
    mixer.process_commands();
    assert_eq!(get(&controls.stem_knobs[0][0]), 0.);
    assert_eq!(get(&controls.stem_knobs[1][0]), -1.);
}
#[test]
fn song_stem_defaults_apply_at_load_and_reset_for_the_next_song() {
    let controls = Arc::new(Controls::default());
    set(&controls.master, 1.);
    let (tx, rx) = mpsc::sync_channel(8);
    let (mut producer, consumer) = RingBuffer::new(3000);
    for _ in 0..2500 {
        producer
            .push([0.2, 0.2, 0.1, 0.1, 0.05, 0.05, 0., 0.])
            .unwrap();
    }
    let mut separated = source(0., 2);
    separated.ring = consumer;
    separated.separated = true;
    separated.stem_knobs = [-1., 0., 0.];
    tx.send(Command::Load(0, separated, true, 1)).unwrap();
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    mixer.render(1500, |_, _| {});
    let mut frame = [0.; 2];
    mixer.render(1, |_, f| frame = f);
    assert!((frame[0] - 0.15).abs() < 0.001);
    assert_eq!(get(&controls.stem_level[0][0]), 0.);
    assert_eq!(get(&controls.stem_knobs[0][0]), -1.);
    tx.send(Command::Load(0, source(0.2, 2), true, 2)).unwrap();
    mixer.render(1, |_, _| {});
    assert_eq!(get(&controls.stem_level[0][0]), 1.);
    assert_eq!(get(&controls.stem_knobs[0][0]), 0.);
}
#[test]
fn stem_levels_share_transport_and_sum_without_touching_original_mode() {
    let c = Arc::new(Controls::default());
    set(&c.master, 1.);
    let (tx, rx) = mpsc::sync_channel(8);
    let (mut producer, consumer) = RingBuffer::new(12000);
    for _ in 0..11000 {
        producer
            .push([0.2, 0.1, -0.05, 0.1, 0.03, -0.02, 0., 0.])
            .unwrap();
    }
    let mut voice = source(0., 2);
    voice.ring = consumer;
    voice.separated = true;
    tx.send(Command::Load(0, voice, true, 1)).unwrap();
    let mut mixer = Mixer::new(1000, rx, c.clone());
    mixer.render(2000, |_, _| {});
    let mut sum = [0.; 2];
    mixer.render(1, |_, f| sum = f);
    assert!((sum[0] - 0.18).abs() < 0.001);
    assert!((sum[1] - 0.18).abs() < 0.001);
    set(&c.stem_level[0][0], 0.);
    mixer.render(2000, |_, _| {});
    let mut instrumental = [0.; 2];
    mixer.render(1, |_, f| instrumental = f);
    assert!((instrumental[0] + 0.02).abs() < 0.001);
    set(&c.stem_level[0][0], 1.);
    set(&c.stem_level[0][1], 0.);
    set(&c.stem_level[0][2], 0.);
    mixer.render(2000, |_, _| {});
    let mut vocals = [0.; 2];
    mixer.render(1, |_, f| vocals = f);
    assert!((vocals[0] - 0.2).abs() < 0.001);
    set(&c.stem_level[0][0], 0.);
    set(&c.stem_level[0][2], 1.);
    mixer.render(2000, |_, _| {});
    let mut drums = [0.; 2];
    mixer.render(1, |_, f| drums = f);
    assert!((drums[0] - 0.03).abs() < 0.001);
    assert!(c.play[0].load(Relaxed));
    assert!(c.stems_loaded[0].load(Relaxed));
    assert_eq!(c.position[0].load(Relaxed), 8004);
}
#[test]
#[ignore = "requires FFmpeg and native audio; output muted"]
fn native_prepared_stems_decode_in_lockstep_at_saved_cue() {
    let dir = tempfile::tempdir().unwrap();
    let paths = [
        dir.path().join("vocals.wav"),
        dir.path().join("instrumental.wav"),
        dir.path().join("drums.wav"),
    ];
    for (index, path) in paths.iter().enumerate() {
        assert!(
            amp_core::command("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    if index == 0 {
                        "sine=frequency=440:duration=3"
                    } else {
                        "sine=frequency=220:duration=3"
                    },
                    "-ac",
                    "2",
                    "-c:a",
                    "pcm_f32le"
                ])
                .arg(path)
                .status()
                .unwrap()
                .success()
        );
    }
    let track = amp_core::Track {
        title: "Prepared test".into(),
        path: "vocals.wav".into(),
        preparation: amp_core::Preparation {
            cue_in: 0.5,
            cue_out: Some(2.5),
            ..Default::default()
        },
    };
    let mut engine = Engine::new().unwrap();
    engine.set_master(0.);
    engine
        .load_with_stems(0, dir.path(), &track, false, Some(paths))
        .unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while !engine.controls.ready[0].load(Relaxed) {
        assert!(
            std::time::Instant::now() < until,
            "{:?}",
            engine.take_decode_errors()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // Drawing the knobs must not undo an automated stem level.
    let mut panel = crate::stems::Panel::default();
    set(&engine.controls.stem_level[0][0], 0.25);
    let ctx = eframe::egui::Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        panel.show(ui, 0, None, Some(&engine), false);
    });
    output.textures_delta.clear();
    assert_eq!(get(&engine.controls.stem_level[0][0]), 0.25);
    assert!(panel.manual_change.is_none());
    assert!(engine.controls.stems_loaded[0].load(Relaxed));
    assert!((engine.source_position(0) - 0.5).abs() < 0.001);
    engine.controls.play[0].store(true, Relaxed);
    std::thread::sleep(Duration::from_millis(150));
    assert!(engine.position(0) > 0.05);
    assert!(engine.take_decode_errors().is_empty());
    engine.stop(0);
}
#[test]
fn headphones_only_excludes_speakers_and_broadcast_but_keeps_monitor() {
    let controls = Arc::new(Controls::default());
    set(&controls.master, 1.);
    set(&controls.gain[0], 1.);
    set(&controls.crossfader, 0.);
    set(&controls.cue_volume, 1.);
    controls.phones_only[0].store(true, Relaxed);
    let (tx, rx) = mpsc::sync_channel(8);
    let (producer, mut monitor) = RingBuffer::new(10000);
    let (tap, mut broadcast) = RingBuffer::new(10000);
    tx.send(Command::Monitor(Some(producer))).unwrap();
    tx.send(Command::Broadcast(Some(tap))).unwrap();
    tx.send(Command::Load(0, source(0.2, 20000), true, 0))
        .unwrap();
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    mixer.render(2000, |_, frame| assert_eq!(frame, [0.; 2]));
    assert!(std::iter::from_fn(|| monitor.pop().ok()).any(|f| f[0].abs() > 0.1));
    assert!(std::iter::from_fn(|| broadcast.pop().ok()).all(|f| f == [0.; 2]));
    controls.phones_only[0].store(false, Relaxed);
    let mut peak = 0_f32;
    mixer.render(1000, |_, frame| peak = peak.max(frame[0].abs()));
    assert!(peak > 0.1);
}
#[test]
fn join_and_server_cast_keep_reading_when_the_other_output_is_busy_or_stopped() {
    let controls = Arc::new(Controls::default());
    set(&controls.master, 1.);
    set(&controls.gain[0], 1.);
    set(&controls.crossfader, 0.);
    let (tx, rx) = mpsc::sync_channel(8);
    let (relay_tap, mut relay) = RingBuffer::new(8);
    let (join_tap, mut join) = RingBuffer::new(2000);
    tx.send(Command::Broadcast(Some(relay_tap))).unwrap();
    tx.send(Command::JoinBroadcast(Some(join_tap))).unwrap();
    tx.send(Command::Load(0, source(0.2, 20000), true, 0))
        .unwrap();
    let mut mixer = Mixer::new(1000, rx, controls);
    mixer.render(1000, |_, _| {});
    let joined: Vec<_> = std::iter::from_fn(|| join.pop().ok()).collect();
    let cast: Vec<_> = std::iter::from_fn(|| relay.pop().ok()).collect();
    assert_eq!(cast, joined[..8]);
    assert_eq!(joined.len(), 1000);
    assert!(joined.iter().any(|frame| frame[0].abs() > 0.1));

    tx.send(Command::Broadcast(None)).unwrap();
    mixer.render(1000, |_, _| {});
    assert_eq!(join.slots(), 1000);
    assert!(relay.pop().is_err());

    let (relay_tap, mut relay) = RingBuffer::new(1000);
    tx.send(Command::Broadcast(Some(relay_tap))).unwrap();
    tx.send(Command::JoinBroadcast(None)).unwrap();
    mixer.render(1000, |_, _| {});
    assert_eq!(relay.slots(), 1000);
    assert_eq!(join.slots(), 1000);
}

#[test]
fn headphone_cue_is_pre_fader_and_trim_and_kills_affect_both_buses() {
    let controls = Arc::new(Controls::default());
    set(&controls.master, 0.);
    set(&controls.gain[0], 0.);
    set(&controls.crossfader, 1.);
    controls.cue[0].store(true, Relaxed);
    set(&controls.cue_volume, 1.);
    let (tx, rx) = mpsc::sync_channel(8);
    let (producer, mut consumer) = RingBuffer::new(20000);
    let (tap, mut broadcast) = RingBuffer::new(20000);
    tx.send(Command::Broadcast(Some(tap))).unwrap();
    tx.send(Command::Monitor(Some(producer))).unwrap();
    tx.send(Command::Load(0, source(0.2, 20000), true, 0))
        .unwrap();
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    let mut speaker_peak = 0_f32;
    mixer.render(2000, |_, frame| {
        speaker_peak = speaker_peak.max(frame[0].abs())
    });
    let mut baseline = 0.;
    while let Ok(frame) = consumer.pop() {
        baseline = frame[0];
    }
    assert!(
        baseline > 0.13,
        "Cue must work with master and channel faders down"
    );
    assert_eq!(speaker_peak, 0., "Headphones must not leak into the master");
    assert!(
        std::iter::from_fn(|| broadcast.pop().ok()).all(|frame| frame == [0.; 2]),
        "Private headphone cue must not leak into live broadcast"
    );
    set(&controls.trim_db[0], 6.);
    mixer.render(2000, |_, _| {});
    let mut boosted = 0.;
    while let Ok(frame) = consumer.pop() {
        boosted = frame[0];
    }
    assert!((boosted / baseline - 10_f32.powf(6. / 20.)).abs() < 0.01);
    for kill in &controls.eq_kill[0] {
        kill.store(true, Relaxed);
    }
    mixer.render(1000, |_, _| {});
    for _ in 0..mixer.cue_limiter.latency() {
        consumer.pop().unwrap();
    }
    while let Ok(frame) = consumer.pop() {
        assert_eq!(frame, [0.; 2]);
    }
    for kill in &controls.eq_kill[0] {
        kill.store(false, Relaxed);
    }
    controls.cue[0].store(false, Relaxed);
    mixer.render(1000, |_, _| {});
    for _ in 0..mixer.cue_limiter.latency() {
        consumer.pop().unwrap();
    }
    while let Ok(frame) = consumer.pop() {
        assert_eq!(frame, [0.; 2]);
    }
    // Cue/master blend follows the actual post-master mix when fully right.
    set(&controls.cue_blend, 1.);
    set(&controls.master, 1.);
    set(&controls.gain[0], 1.);
    set(&controls.crossfader, 0.);
    let mut speaker = Vec::new();
    mixer.render(1000, |_, frame| speaker.push(frame));
    for frame in speaker {
        assert_eq!(consumer.pop().unwrap(), frame);
    }
}
#[test]
fn filter_sweep_attenuates_the_correct_side_of_the_spectrum() {
    let measure = |frequency: f32, sweep: f32| {
        let controls = Arc::new(Controls::default());
        set(&controls.master, 1.);
        set(&controls.sweep[0], sweep);
        let (tx, rx) = mpsc::sync_channel(8);
        let (mut producer, consumer) = RingBuffer::new(10000);
        for i in 0..8000 {
            let value = (std::f32::consts::TAU * frequency * i as f32 / 48000.).sin() * 0.2;
            producer
                .push([value, value, 0., 0., 0., 0., 0., 0.])
                .unwrap();
        }
        let mut voice = source(0., 2);
        voice.ring = consumer;
        tx.send(Command::Load(0, voice, true, 0)).unwrap();
        let mut mixer = Mixer::new(48000, rx, controls);
        mixer.render(2000, |_, _| {});
        let mut sum = 0.;
        mixer.render(2000, |_, frame| sum += frame[0] * frame[0]);
        sum
    };
    assert!(measure(8000., -1.) < measure(8000., 0.) * 0.01);
    assert!(measure(80., 1.) < measure(80., 0.) * 0.01);
    assert!(measure(80., -0.2) > measure(80., 0.) * 0.9);
}
#[test]
fn eq_flat_gain_and_filter_process_pcm() {
    let measure = |db: f32, cutoff: f32| {
        let c = Arc::new(Controls::default());
        set(&c.master, 1.);
        for band in &c.eq[0] {
            set(band, db);
        }
        set(&c.cutoff[0], cutoff);
        let (tx, rx) = mpsc::sync_channel(8);
        let (mut producer, consumer) = RingBuffer::new(10000);
        for i in 0..8000 {
            let value = (std::f32::consts::TAU * 8000. * i as f32 / 48000.).sin() * 0.2;
            producer
                .push([value, value, 0., 0., 0., 0., 0., 0.])
                .unwrap();
        }
        let mut voice = source(0., 2);
        voice.ring = consumer;
        tx.send(Command::Load(0, voice, true, 0)).unwrap();
        let mut m = Mixer::new(48000, rx, c);
        m.render(2000, |_, _| {});
        let mut energy = 0.;
        m.render(4000, |_, frame| energy += frame[0] * frame[0]);
        (energy / 4000.).sqrt()
    };
    let flat = measure(0., 22000.);
    // A unity-routed 0.2-amplitude sine has RMS 0.2 / sqrt(2).
    assert!((flat - 0.2 * std::f32::consts::FRAC_1_SQRT_2).abs() < 0.005);
    let boosted = measure(6., 22000.);
    assert!((boosted / flat - 10f32.powf(6. / 20.)).abs() < 0.02);
    assert!(measure(0., 200.) < flat * 0.05);
}
#[test]
fn automatic_fade_is_continuous_and_stops_outgoing() {
    let controls = Arc::new(Controls::default());
    set(&controls.master, 1.);
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, controls.clone());
    tx.send(Command::Load(0, source(0.2, 4000), true, 0))
        .unwrap();
    tx.send(Command::Load(1, source(0.3, 4000), false, 0))
        .unwrap();
    controls.play[0].store(true, Relaxed);
    m.render(500, |_, _| {});
    tx.send(Command::Fade {
        to: 1.,
        seconds: 1.,
    })
    .unwrap();
    let mut out = Vec::new();
    m.render(1200, |_, f| out.push(f[0]));
    assert!(out.iter().all(|s| *s > 0.1 && *s < 0.4));
    assert!(out.windows(2).all(|w| (w[1] - w[0]).abs() < 0.003));
    assert!(!controls.play[0].load(Relaxed));
    assert!(controls.play[1].load(Relaxed));
    assert_eq!(get(&controls.crossfader), 1.);
    assert_eq!(
        controls.underruns[0].load(Relaxed) + controls.underruns[1].load(Relaxed),
        0
    );
}
#[test]
fn pause_loop_pitch_and_manual_cancel() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 5000), true, 0))
        .unwrap();
    c.play[0].store(true, Relaxed);
    set(&c.rate[0], 2.);
    m.render(100, |_, _| {});
    assert_eq!(c.position[0].load(Relaxed), 200);
    c.play[0].store(false, Relaxed);
    m.render(100, |_, _| {});
    assert_eq!(c.position[0].load(Relaxed), 200);
    c.play[0].store(true, Relaxed);
    tx.send(Command::Loop(0, Some(Vec::with_capacity(100))))
        .unwrap();
    m.render(400, |_, _| {});
    assert!(c.position[0].load(Relaxed) <= 400);
    tx.send(Command::Fader(0.4)).unwrap();
    m.render(10, |_, _| {});
    assert_eq!(get(&c.crossfader), 0.4);
    assert!(!c.fading.load(Relaxed));
}
#[test]
fn held_section_finishes_on_release_blends_and_leaves_other_decks_running() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    for deck in [0, 1] {
        tx.send(Command::Load(deck, source(0.2, 5000), true, 0))
            .unwrap();
        c.play[deck].store(true, Relaxed);
    }
    m.render(200, |_, _| {});
    tx.send(Command::HeldLoopStart(0, Vec::with_capacity(1000)))
        .unwrap();
    m.render(300, |_, _| {});
    assert!(m.voices[0].looped.as_ref().unwrap().capturing);
    assert_eq!(m.voices[0].looped.as_ref().unwrap().frames.len(), 300);
    tx.send(Command::HeldLoopFinish(0)).unwrap();
    m.render(600, |_, _| {});
    let looped = m.voices[0].looped.as_ref().unwrap();
    assert!(!looped.capturing);
    assert_eq!(looped.edge_blend, 25);
    assert_eq!(looped.frames.capacity(), 1000);
    assert!(c.position[0].load(Relaxed) < 500);
    assert_eq!(c.position[1].load(Relaxed), 1100);
    let before = c.position[0].load(Relaxed);
    tx.send(Command::Loop(0, None)).unwrap();
    m.render(1, |_, _| {});
    assert!(!c.looping[0].load(Relaxed));
    assert!(c.position[0].load(Relaxed).abs_diff(before) <= 2);
}
#[test]
fn loop_display_reports_completed_source_bounds_and_clears_on_release() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 5000), true, 0))
        .unwrap();
    c.play[0].store(true, Relaxed);
    m.render(100, |_, _| {});
    c.source_origin[0].store(12f64.to_bits(), Relaxed);
    set(&c.rate[0], 1.25);
    tx.send(Command::HeldLoopStart(0, Vec::with_capacity(1000)))
        .unwrap();
    m.render(400, |_, _| {});
    assert_eq!(
        c.loop_region[0].load(Relaxed),
        0,
        "An unfinished held loop has no invented endpoint"
    );
    tx.send(Command::HeldLoopFinish(0)).unwrap();
    m.render(1, |_, _| {});
    let region = c.loop_region[0].load(Relaxed);
    assert!((f32::from_bits((region >> 32) as u32) - 12.1).abs() < 0.0001);
    assert!((f32::from_bits(region as u32) - 12.6).abs() < 0.0001);
    tx.send(Command::LoopHalve(0)).unwrap();
    m.render(1, |_, _| {});
    assert!((f32::from_bits(c.loop_region[0].load(Relaxed) as u32) - 12.35).abs() < 0.0001);
    tx.send(Command::Loop(0, None)).unwrap();
    m.render(1, |_, _| {});
    assert_eq!(c.loop_region[0].load(Relaxed), 0);
    assert!(c.play[0].load(Relaxed));
}
#[test]
fn loop_display_updates_commands_when_receiver_owns_output() {
    let c = Arc::new(Controls::default());
    let gate = c.output_gate.clone();
    gate.register(&c);
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 5000), true, 0))
        .unwrap();
    c.play[0].store(true, Relaxed);
    tx.send(Command::HeldLoopStart(0, Vec::with_capacity(1000)))
        .unwrap();
    m.render(400, |_, _| {});
    tx.send(Command::HeldLoopFinish(0)).unwrap();
    m.render(1, |_, _| {});
    assert_ne!(c.loop_region[0].load(Relaxed), 0);
    let position = c.position[0].load(Relaxed);
    let lease = gate.acquire(&AtomicBool::new(false)).unwrap();
    tx.send(Command::LoopHalve(0)).unwrap();
    m.render(16, |_, frame| assert_eq!(frame, [0., 0.]));
    assert!((f32::from_bits(c.loop_region[0].load(Relaxed) as u32) - 0.2).abs() < 0.0001);
    tx.send(Command::HeldLoopStart(0, Vec::with_capacity(1000)))
        .unwrap();
    m.render(16, |_, frame| assert_eq!(frame, [0., 0.]));
    assert_eq!(
        c.loop_region[0].load(Relaxed),
        0,
        "Replacement capture cannot retain the old completed endpoint"
    );
    assert_eq!(c.position[0].load(Relaxed), position);
    drop(lease);
}
#[test]
fn held_loop_short_tap_or_cancel_keeps_source_cursor_and_allocations_bounded() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 5000), true, 0))
        .unwrap();
    c.play[0].store(true, Relaxed);
    tx.send(Command::HeldLoopStart(0, Vec::with_capacity(1000)))
        .unwrap();
    m.render(10, |_, _| {});
    tx.send(Command::HeldLoopFinish(0)).unwrap();
    m.render(1, |_, _| {});
    assert!(!c.looping[0].load(Relaxed));
    assert_eq!(c.position[0].load(Relaxed), 11);
    tx.send(Command::HeldLoopStart(0, Vec::with_capacity(1000)))
        .unwrap();
    m.render(200, |_, _| {});
    tx.send(Command::HeldLoopAbort(0)).unwrap();
    m.render(1, |_, _| {});
    assert!(!c.looping[0].load(Relaxed));
    assert_eq!(c.position[0].load(Relaxed), 212);
}
#[test]
fn buildup_halves_captured_audio_without_new_allocations_or_empty_loops() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 5000), true, 0))
        .unwrap();
    tx.send(Command::Loop(0, Some(Vec::with_capacity(400))))
        .unwrap();
    m.render(600, |_, _| {});
    let capacity = m.voices[0].looped.as_ref().unwrap().frames.capacity();
    for expected in [200, 100, 50, 25] {
        tx.send(Command::LoopHalve(0)).unwrap();
        m.render(80, |_, _| {});
        let l = m.voices[0].looped.as_ref().unwrap();
        assert_eq!(l.frames.len(), expected);
        assert_eq!(l.frames.capacity(), capacity);
        assert!(l.phase < expected as f64);
    }
    tx.send(Command::Loop(0, None)).unwrap();
    m.render(20, |_, _| {});
    assert!(!c.looping[0].load(Relaxed));
    assert!(c.play[0].load(Relaxed));
}
#[test]
fn fade_waits_for_incoming_pcm() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.2, 5000), true, 0))
        .unwrap();
    let (_p, r) = RingBuffer::new(1000);
    tx.send(Command::Load(
        1,
        Source {
            normalization_gain: Arc::new(atom(1.)),
            normalization: None,
            normalization_controls: None,
            _probe_cancel: None,
            key_lock: crate::key_lock::Processor::new(48000).map(Box::new),
            ring: r,
            duration: Arc::new(AtomicU64::new(0)),
            done: Arc::new(AtomicBool::new(false)),
            failed: Arc::new(AtomicBool::new(false)),
            history: VecDeque::with_capacity(8000),
            history_start: 0,
            position: 0.,
            primed: false,
            separated: false,
            stem_degraded: Arc::new(AtomicBool::new(false)),
            stem_knobs: [0.; 3],
        },
        false,
        0,
    ))
    .unwrap();
    c.play[0].store(true, Relaxed);
    tx.send(Command::Fade {
        to: 1.,
        seconds: 1.,
    })
    .unwrap();
    m.render(500, |_, _| {});
    assert_eq!(get(&c.crossfader), 0.);
    assert!(c.play[0].load(Relaxed));
    assert!(!c.play[1].load(Relaxed));
}
#[test]
fn six_voices_crossfade_pair_and_background_fade_are_isolated() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(32);
    let mut m = Mixer::new(1000, rx, c.clone());
    for d in 0..6 {
        tx.send(Command::Load(d, source(0.03, 20000), true, 1))
            .unwrap();
    }
    m.render(1000, |_, _| {});
    assert!(c.play.iter().all(|p| p.load(Relaxed)));
    assert!(c.position.iter().all(|p| p.load(Relaxed) == 1000));
    tx.send(Command::Loop(4, Some(vec![[0.03; 8]; 100])))
        .unwrap();
    tx.send(Command::Fade {
        to: 1.,
        seconds: 1.,
    })
    .unwrap();
    m.render(100, |_, _| {});
    assert!(c.fading.load(Relaxed));
    tx.send(Command::Load(2, source(0.02, 20000), true, 2))
        .unwrap();
    tx.send(Command::Level(3, 0., 0.2, true)).unwrap();
    m.render(100, |_, _| {});
    assert!(
        c.fading.load(Relaxed),
        "Background load/fade canceled the pair handoff"
    );
    m.render(1000, |_, _| {});
    assert!(!c.play[0].load(Relaxed));
    assert!(c.play[1].load(Relaxed));
    assert!(c.play[2].load(Relaxed));
    assert!(!c.play[3].load(Relaxed));
    assert!(c.play[4].load(Relaxed) && c.looping[4].load(Relaxed));
    assert!(c.play[5].load(Relaxed));
    assert_eq!(get(&c.gain[2]), 1.);
    assert_eq!(c.pair_indices(), [0, 1]);
}
#[test]
fn pair_reassignment_requires_both_pairs_paused() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.03, 10000), true, 1))
        .unwrap();
    tx.send(Command::Pair([2, 5])).unwrap();
    m.render(10, |_, _| {});
    assert_eq!(c.pair_indices(), [0, 1]);
    c.play[0].store(false, Relaxed);
    tx.send(Command::Pair([2, 5])).unwrap();
    m.render(10, |_, _| {});
    assert_eq!(c.pair_indices(), [2, 5]);
    tx.send(Command::Load(2, source(0.03, 10000), true, 1))
        .unwrap();
    tx.send(Command::Load(5, source(0.03, 10000), false, 1))
        .unwrap();
    tx.send(Command::Fade {
        to: 1.,
        seconds: 0.1,
    })
    .unwrap();
    m.render(500, |_, _| {});
    assert!(!c.play[2].load(Relaxed));
    assert!(c.play[5].load(Relaxed));
}
#[test]
fn direct_live_reassignment_preserves_playing_sources_and_ramps_only_routing() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    for deck in 0..DECKS {
        tx.send(Command::Load(deck, source(0.02, 10000), true, 7))
            .unwrap();
    }
    tx.send(Command::Fader(0.75)).unwrap();
    m.render(100, |_, _| {});
    let before = m.route_weights;
    let generations: Vec<_> = c.deck_generation.iter().map(|g| g.load(Relaxed)).collect();
    tx.send(Command::SelectLive(2, Default::default())).unwrap();
    m.render(1, |_, _| {});
    assert_eq!(c.pair_indices(), [2, 1]);
    assert_eq!(get(&c.crossfader), 0.75);
    assert!(m.route_weights[0] > before[0] && m.route_weights[0] < 1.);
    assert!(m.route_weights[2] < 1. && m.route_weights[2] > before[0]);
    for deck in [1, 3, 4, 5] {
        assert_eq!(
            m.route_weights[deck], before[deck],
            "unrelated routing changed"
        );
    }
    m.render(9, |_, _| {});
    assert!((m.route_weights[0] - 1.).abs() < 1e-6);
    assert!((m.route_weights[2] - before[0]).abs() < 1e-6);
    assert!(c.play.iter().all(|p| p.load(Relaxed)));
    assert!(c.position.iter().all(|p| p.load(Relaxed) == 110));
    assert_eq!(
        generations,
        c.deck_generation
            .iter()
            .map(|g| g.load(Relaxed))
            .collect::<Vec<_>>()
    );
    assert!(c.gain.iter().all(|g| get(g) == 1.));
    // B-side selection is independent; no pause or reload after A's takeover.
    tx.send(Command::SelectLive(5, Default::default())).unwrap();
    m.render(10, |_, _| {});
    assert_eq!(c.pair_indices(), [2, 5]);
    assert!(c.play.iter().all(|p| p.load(Relaxed)));
    assert!(c.position.iter().all(|p| p.load(Relaxed) == 120));
}
#[test]
fn direct_live_takeover_cancels_handoff_without_stopping_its_sources() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    for deck in 0..3 {
        tx.send(Command::Load(deck, source(0.02, 10000), true, 1))
            .unwrap();
    }
    tx.send(Command::Fade {
        to: 1.,
        seconds: 1.,
    })
    .unwrap();
    m.render(200, |_, _| {});
    let fader = get(&c.crossfader);
    assert!(c.fading.load(Relaxed));
    tx.send(Command::SelectLive(2, Default::default())).unwrap();
    m.render(1500, |_, _| {});
    assert!(!c.fading.load(Relaxed));
    assert!(!c.mashup_active.load(Relaxed));
    assert_eq!(get(&c.crossfader), fader);
    assert_eq!(c.pair_indices(), [2, 1]);
    for deck in 0..3 {
        assert!(
            c.play[deck].load(Relaxed),
            "manual takeover stopped a source"
        );
        assert_eq!(c.position[deck].load(Relaxed), 1700);
    }
}
#[test]
fn direct_live_routing_changes_rendered_audio_gradually() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.1, 10000), true, 1))
        .unwrap();
    tx.send(Command::Load(2, source(0.02, 10000), true, 1))
        .unwrap();
    tx.send(Command::Fader(0.75)).unwrap();
    let mut previous = 0.;
    m.render(2000, |_, frame| previous = frame[0]);
    let before = previous;
    tx.send(Command::SelectLive(2, Default::default())).unwrap();
    let mut maximum_step = 0_f32;
    m.render(100, |_, frame| {
        maximum_step = maximum_step.max((frame[0] - previous).abs());
        previous = frame[0];
    });
    assert!(
        previous - before > 0.02,
        "retiring deck must return to the independent unity bus"
    );
    assert!(
        maximum_step < 0.01,
        "routing jumped instead of ramping: {maximum_step}"
    );
    assert_eq!(
        c.underruns[0].load(Relaxed) + c.underruns[2].load(Relaxed),
        0
    );
    assert!(c.play[0].load(Relaxed) && c.play[2].load(Relaxed));
}
#[test]
fn direct_live_same_pair_smooths_mashup_bus_takeover() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    for deck in 0..2 {
        tx.send(Command::Load(deck, source(0.02, 10000), true, 1))
            .unwrap();
    }
    tx.send(Command::Mashup {
        to: 1.,
        fade: 0.1,
        hold: 2.,
        grid: crate::mix_schedule::Grid {
            period: 0.5,
            anchor: 0.,
        },
    })
    .unwrap();
    m.render(700, |_, _| {});
    assert!(c.mashup_active.load(Relaxed));
    assert_eq!(
        m.route_weights[1], 1.,
        "mashup must override the manual bus"
    );
    let fader = get(&c.crossfader);
    let target = amp_core::show::crossfade_weights(fader)[1];
    assert!(target < 0.5);
    tx.send(Command::SelectLive(1, Default::default())).unwrap();
    m.render(1, |_, _| {});
    assert_eq!(c.pair_indices(), [0, 1]);
    assert_eq!(get(&c.crossfader), fader);
    assert!(!c.fading.load(Relaxed));
    assert!(m.route_weights[1] < 1. && m.route_weights[1] > target);
    m.render(9, |_, _| {});
    assert!((m.route_weights[1] - target).abs() < 1e-6);
    assert!(c.play[0].load(Relaxed) && c.play[1].load(Relaxed));
    assert_eq!(c.position[0].load(Relaxed), 710);
    assert_eq!(c.position[1].load(Relaxed), 710);
}
#[test]
fn direct_live_cleanup_is_one_command_and_preserves_owned_loop_cursor_and_manual_effects() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    for deck in 0..4 {
        tx.send(Command::Load(deck, source(0.02, 10000), true, 1))
            .unwrap();
    }
    m.render(100, |_, _| {});
    tx.send(Command::Loop(0, Some(Vec::with_capacity(40))))
        .unwrap();
    tx.send(Command::Loop(1, Some(Vec::with_capacity(30))))
        .unwrap();
    m.render(45, |_, _| {});
    let cursor = m.voices[0].source.as_ref().unwrap().position;
    let old = m.voices[0].looped.as_ref().unwrap();
    assert!(!old.capturing);
    assert!(
        cursor < old.origin + old.frames.len() as f64 * old.rate as f64,
        "Fixture must be inside its loop, where ordinary loop_stop would seek"
    );
    m.voices[0].pending_loop = Some((u64::MAX, Vec::with_capacity(20)));
    m.voices[2].pending_loop = Some((u64::MAX, Vec::with_capacity(20)));
    c.looping[2].store(true, Relaxed);
    for deck in [2, 3] {
        c.scratching[deck].store(true, Relaxed);
        set(&c.scratch_rate[deck], 0.2);
    }
    set(&c.cutoff[0], 180.);
    set(&c.cutoff[1], 321.);
    let cleanup = LiveTakeoverCleanup {
        auto_loop_deck: Some(0),
        scratch_decks: 1 << 2,
        restore_cutoff: Some((0, 10000.)),
    };
    cleanup.validate().unwrap();
    tx.send(Command::SelectLive(2, cleanup)).unwrap();
    m.process_commands();
    assert_eq!(c.pair_indices(), [2, 1]);
    assert_eq!(
        m.voices[0].source.as_ref().unwrap().position,
        cursor,
        "Owned loop removal must not perform ordinary loop-end seek"
    );
    assert!(m.voices[0].looped.is_none() && m.voices[0].pending_loop.is_none());
    assert!(!c.looping[0].load(Relaxed));
    assert!(m.voices[1].looped.is_some(), "Manual loop was removed");
    assert!(
        m.voices[2].pending_loop.is_some(),
        "Unowned pending loop was removed"
    );
    assert!(!c.scratching[2].load(Relaxed));
    assert_eq!(get(&c.scratch_rate[2]), 1.);
    assert!(c.scratching[3].load(Relaxed), "Manual scratch was cleared");
    assert_eq!(get(&c.scratch_rate[3]), 0.2);
    assert_eq!(get(&c.cutoff[0]), 10000.);
    assert_eq!(get(&c.cutoff[1]), 321., "Manual filter was reset");
    assert!(c.play[..4].iter().all(|play| play.load(Relaxed)));
    m.render(1, |_, _| {});
    assert_eq!(m.voices[0].source.as_ref().unwrap().position, cursor + 1.);
}
#[test]
fn direct_live_cleanup_rejects_unbounded_or_invalid_effect_targets() {
    for cleanup in [
        LiveTakeoverCleanup {
            auto_loop_deck: Some(DECKS),
            ..Default::default()
        },
        LiveTakeoverCleanup {
            scratch_decks: 1 << DECKS,
            ..Default::default()
        },
        LiveTakeoverCleanup {
            restore_cutoff: Some((DECKS, 1000.)),
            ..Default::default()
        },
        LiveTakeoverCleanup {
            restore_cutoff: Some((0, f32::NAN)),
            ..Default::default()
        },
    ] {
        assert!(cleanup.validate().is_err());
    }
}
#[test]
fn quantized_background_launch_uses_audio_clock_not_ui_ticks() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(4, source(0.03, 10000), false, 1))
        .unwrap();
    tx.send(Command::Launch(4)).unwrap();
    m.render(1999, |_, _| {});
    assert!(!c.play[4].load(Relaxed));
    m.render(1, |_, _| {});
    assert!(!c.play[4].load(Relaxed));
    m.render(1, |_, _| {});
    assert!(c.play[4].load(Relaxed));
    assert_eq!(c.position[4].load(Relaxed), 1);
}
#[test]
fn ownership_pause_cancels_future_launch_and_retains_loaded_position() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(4, source(0.03, 10000), false, 1))
        .unwrap();
    tx.send(Command::Launch(4)).unwrap();
    tx.send(Command::Pause(4)).unwrap();
    m.render(3000, |_, _| {});
    assert!(!c.play[4].load(Relaxed));
    assert!(c.loaded[4].load(Relaxed));
    assert_eq!(c.position[4].load(Relaxed), 0);
    c.play[4].store(true, Relaxed);
    m.render(100, |_, _| {});
    let before = c.position[4].load(Relaxed);
    tx.send(Command::Pause(4)).unwrap();
    m.render(3000, |_, _| {});
    assert_eq!(c.position[4].load(Relaxed), before);
    assert!(before > 0);
    tx.send(Command::Play(4)).unwrap();
    m.render(100, |_, _| {});
    assert!(c.play[4].load(Relaxed));
    assert!(c.position[4].load(Relaxed) > before);
}
#[test]
fn player_envelope_attenuates_audio_without_rewriting_mixer_gain() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(0, source(0.1, 10000), true, 1))
        .unwrap();
    let gain = get(&c.gain[0]);
    set(&c.player_envelope, 0.);
    let mut quiet = 1.;
    m.render(300, |_, frame| quiet = frame[0].abs());
    assert!(quiet < 0.00001);
    set(&c.player_envelope, 1.);
    let mut loud = 0.;
    m.render(300, |_, frame| loud = frame[0].abs());
    assert!(loud > 0.001);
    assert_eq!(get(&c.gain[0]), gain);
}
#[test]
fn synced_loop_capture_waits_for_master_grid_without_stopping_other_voice() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(1000, rx, c.clone());
    tx.send(Command::Load(2, source(0.03, 10000), true, 1))
        .unwrap();
    tx.send(Command::Load(5, source(0.04, 10000), true, 1))
        .unwrap();
    m.render(100, |_, _| {});
    set(&c.bpm[2], 120.);
    c.synced[2].store(true, Relaxed);
    tx.send(Command::Loop(2, Some(Vec::with_capacity(500))))
        .unwrap();
    m.render(1900, |_, _| {});
    assert!(m.voices[2].looped.is_none());
    assert!(m.voices[2].pending_loop.is_some());
    m.render(1, |_, _| {});
    assert!(m.voices[2].looped.is_some());
    assert!(c.play[5].load(Relaxed));
    tx.send(Command::Loop(2, None)).unwrap();
    m.render(1, |_, _| {});
    assert!(m.voices[2].pending_loop.is_none());
    assert!(!c.looping[2].load(Relaxed));
}
#[test]
fn current_cast_owner_ignores_classic_window_and_switches_actual_pcm_on_one_tap() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut mixer = Mixer::new(48000, rx, controls.clone());
    let (producer, mut consumer) = RingBuffer::new(2048);
    tx.send(Command::Broadcast(Some(producer))).unwrap();
    tx.send(Command::Load(0, source(0.01, 4000), true, 1))
        .unwrap();
    tx.send(Command::Load(1, source(0.03, 4000), true, 1))
        .unwrap();
    set(&controls.crossfader, 1.);
    let mut player = crate::Player {
        playback_owner: crate::playback_owner::Owner::Dj,
        ..Default::default()
    };
    player.workspace.enabled = false; // The classic Player window can remain open while DJ owns playback.
    let mode = AtomicBool::new(true);
    let mut render = |player: &crate::Player| {
        crate::live_mix::set_source_mode(&controls, &mode, player.current_cast_player_only());
        let mut local = 0.;
        mixer.render(1000, |_, frame| local = frame[0]);
        let mut broadcast = 0.;
        while let Ok(frame) = consumer.pop() {
            broadcast = frame[0];
        }
        (local, broadcast)
    };
    let (local, dj) = render(&player);
    assert!(!mode.load(Relaxed));
    assert!(
        dj > 0.004 && (local - dj).abs() < 1e-7,
        "classic window must cast the actual DJ program"
    );
    player.playback_owner = crate::playback_owner::Owner::Player;
    let (local, player_audio) = render(&player);
    assert!(mode.load(Relaxed));
    assert!((local / player_audio - 3.).abs() < 0.01);
    player.playback_owner = crate::playback_owner::Owner::Dj;
    let (local, switched_dj) = render(&player);
    assert!(!mode.load(Relaxed));
    assert!(
        (local - switched_dj).abs() < 1e-7,
        "an active Player tap must follow a switch to the DJ program"
    );
    assert!(switched_dj > player_audio * 2.9);
    assert!(controls.play[0].load(Relaxed) && controls.play[1].load(Relaxed));
    // No Broadcast replacement command or encoder/session restart occurred.
}
#[test]
fn player_broadcast_tap_excludes_other_decks_and_preserves_local_mix() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut mixer = Mixer::new(48000, rx, c.clone());
    let (producer, mut consumer) = RingBuffer::new(2048);
    tx.send(Command::Broadcast(Some(producer))).unwrap();
    tx.send(Command::Load(0, source(0.01, 4000), true, 1))
        .unwrap();
    tx.send(Command::Load(1, source(0.03, 4000), true, 1))
        .unwrap();
    c.broadcast_player_only.store(true, Relaxed);
    set(&c.crossfader, 1.);
    let mut local = 0.;
    mixer.render(1000, |_, f| local = f[0]);
    let mut broadcast = 0.;
    while let Ok(f) = consumer.pop() {
        broadcast = f[0];
    }
    assert!((local / broadcast - 3.).abs() < 0.01);
    assert!(broadcast > 0.004);
    assert!(c.play[0].load(Relaxed) && c.play[1].load(Relaxed));
}
#[test]
fn section_handoff_preserves_pitch_history_without_a_silent_gap() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(8);
    let mut mixer = Mixer::new(48000, rx, controls.clone());
    let mut prepared = source(0.03, 48000);
    prepared.key_lock = crate::key_lock::Processor::new(48000).map(Box::new);
    tx.send(Command::Load(0, prepared, true, 1)).unwrap();
    mixer.render(6000, |_, _| {});
    let mut jump = section(source(0.03, 48000), 1);
    jump.grid = None;
    tx.send(Command::Section(0, jump)).unwrap();
    mixer.render(6000, |_, frame| {
        assert!(frame[0] > 0.01, "A section handoff inserted silence")
    });
    assert!(mixer.voices[0].source.as_ref().unwrap().key_lock.is_some());
}
#[test]
fn restored_sync_uses_the_queued_clock_and_loaded_paused_deck() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(8);
    let mut mixer = Mixer::new(48000, rx, c.clone());
    set(&c.bpm[4], 40.);
    // The previous 120 BPM clock would reject this ratio before restoration.
    tx.send(Command::Load(4, source(0.03, 48000), false, 1))
        .unwrap();
    tx.send(Command::Clock(40., 4)).unwrap();
    tx.send(Command::RestoreSync(4, true)).unwrap();
    mixer.render(1, |_, _| {});
    assert!(c.synced[4].load(Relaxed));
    assert!(!c.play[4].load(Relaxed));
    assert_eq!(c.effective_rate(4), 1.);
}
#[test]
fn pitch_backend_drains_the_delayed_tail_before_finishing() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(4);
    let mut mixer = Mixer::new(48000, rx, controls.clone());
    let mut prepared = source(0.03, 10000);
    prepared.key_lock = crate::key_lock::Processor::new(48000).map(Box::new);
    let latency = prepared.key_lock.as_ref().unwrap().latency;
    tx.send(Command::Load(0, prepared, true, 1)).unwrap();
    let mut first = None;
    let mut last = 0;
    mixer.render(15000, |i, frame| {
        if frame[0] > 0.0001 {
            first.get_or_insert(i);
            last = i;
        }
    });
    assert_eq!(first, Some(latency + mixer.master_limiter.latency()));
    assert!(last > 10000 + latency + mixer.master_limiter.latency() - 5);
    assert!(controls.finished[0].load(Relaxed));
}
#[test]
#[ignore = "Synthetic DSP performance matrix; no hardware output"]
fn benchmark_dsp_matrix() {
    for mode in [
        "two-dry",
        "six-dry",
        "six-sync-keylock",
        "six-stems",
        "six-loops",
        "six-effects",
        "pair-auto-fade-with-four-layers",
    ] {
        let c = Arc::new(Controls::default());
        let (tx, rx) = mpsc::sync_channel(64);
        let mut mixer = Mixer::new(48000, rx, c.clone());
        let decks = if mode == "two-dry" { 2 } else { 6 };
        for d in 0..decks {
            let mut voice = if mode == "six-stems" {
                layered_source([0.005, 0.003, 0.002], 48000 * 3)
            } else {
                source(0.01, 48000 * 3)
            };
            let (mut pcm, ring) = RingBuffer::new(48000 * 3 + 1);
            for frame in 0..48000 * 3 {
                let tone = (frame as f32 * std::f32::consts::TAU * 440. / 48000.).sin();
                pcm.push(if mode == "six-stems" {
                    [
                        tone * 0.005,
                        tone * 0.005,
                        tone * 0.003,
                        tone * 0.003,
                        tone * 0.002,
                        tone * 0.002,
                        0.,
                        0.,
                    ]
                } else {
                    [tone * 0.01, tone * 0.01, 0., 0., 0., 0., 0., 0.]
                })
                .unwrap();
            }
            voice.ring = ring;
            if mode == "six-sync-keylock" {
                voice.key_lock = crate::key_lock::Processor::new(48000).map(Box::new);
                set(&c.bpm[d], 120.);
                c.synced[d].store(true, Relaxed);
                c.key_lock[d].store(true, Relaxed);
            }
            tx.send(Command::Load(d, voice, true, 1)).unwrap();
            if mode == "six-loops" {
                tx.send(Command::Loop(d, Some(Vec::with_capacity(12000))))
                    .unwrap();
            }
            if mode == "six-effects" {
                set(&c.eq[d][0], -6.);
                set(&c.sweep[d], -0.35);
            }
        }
        if mode == "six-sync-keylock" {
            tx.send(Command::Clock(126., 4)).unwrap();
        }
        if mode == "pair-auto-fade-with-four-layers" {
            tx.send(Command::Fade {
                to: 1.,
                seconds: 0.5,
            })
            .unwrap();
        }
        let started = std::time::Instant::now();
        let mut energy = 0.;
        for _ in 0..200 {
            mixer.render(480, |_, f| {
                assert!(f.iter().all(|v| v.is_finite()));
                energy += f[0].abs();
            });
        }
        let elapsed = started.elapsed();
        let underruns: Vec<_> = c.underruns.iter().map(|u| u.load(Relaxed)).collect();
        eprintln!(
            "{mode}: 2 s rendered in {elapsed:?}; underruns {underruns:?}; signal {energy:.1}"
        );
        assert!(elapsed.as_secs_f32() < 2. && energy > 1.);
        assert!(underruns.iter().all(|n| *n == 0));
        if mode == "pair-auto-fade-with-four-layers" {
            assert!(!c.play[0].load(Relaxed));
            assert!((2..6).all(|d| c.play[d].load(Relaxed)));
        }
    }
}
#[test]
#[ignore = "CPU benchmark: generated six-stream PCM, no hardware output"]
fn benchmark_six_keylocked_layers() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(48000, rx, c.clone());
    for d in 0..6 {
        let mut prepared = source(0.03, 48000 * 6);
        prepared.key_lock = crate::key_lock::Processor::new(48000).map(Box::new);
        tx.send(Command::Load(d, prepared, true, 1)).unwrap();
        c.key_lock[d].store(true, Relaxed);
        set(&c.rate[d], 1.08);
    }
    let started = std::time::Instant::now();
    for _ in 0..500 {
        m.render(480, |_, _| {});
    }
    let elapsed = started.elapsed();
    eprintln!(
        "Six streams + Key Lock: 5 seconds rendered in {elapsed:?}; underruns {:?}",
        c.underruns
            .iter()
            .map(|u| u.load(Relaxed))
            .collect::<Vec<_>>()
    );
    assert!(c.underruns.iter().all(|u| u.load(Relaxed) == 0));
    assert!(elapsed.as_secs_f64() < 5.);
}
#[test]
fn receiver_lease_freezes_pcm_positions_and_rejects_stale_resume() {
    let gate = Arc::new(crate::output_admission::Gate::default());
    let scope = crate::output_admission::scope(gate.clone());
    let controls = Arc::new(Controls::default());
    gate.register(&controls);
    drop(scope);
    let (tx, rx) = mpsc::sync_channel(16);
    let mut mixer = Mixer::new(48000, rx, controls.clone());
    tx.send(Command::Load(0, source(0.25, 48000), true, 1))
        .unwrap();
    mixer.render(512, |_, _| {});
    let position = controls.position[0].load(Relaxed);
    assert!(position > 0);
    mixer.sections[0] = Some(SectionChange {
        request: 0,
        previous_step: None,
        fixed: None,
        source: None,
        origin: 0.,
        previous_origin: 0.,
        grid: None,
        at: None,
        expected: 1,
        total: 100,
        elapsed: 0,
        old: None,
    });
    mixer.launches[0] = Some(u64::MAX);
    controls.mashup_active.store(true, Relaxed);
    controls.scratching[0].store(true, Relaxed);
    controls.section_state[0].store(1, Relaxed);
    let old = gate.epoch();
    let mut queued = section(source(0.1, 48000), 1);
    queued.request = 9;
    controls.section_desired[0].store(9, Relaxed);
    tx.send(Command::Admitted(
        old,
        Box::new(Command::Section(0, queued)),
    ))
    .unwrap();
    assert!(controls.section_busy(0, Some(9)));
    let lease = gate.acquire(&AtomicBool::new(false)).unwrap();
    assert!(gate.local_allowed().unwrap_err().contains("Stop listening"));
    tx.send(Command::Admitted(old, Box::new(Command::Play(0))))
        .unwrap();
    controls.play[0].store(true, Relaxed); // Legacy direct-admission paths.
    mixer.render(512, |_, frame| assert_eq!(frame, [0., 0.]));
    assert_eq!(controls.position[0].load(Relaxed), position);
    assert!(
        !controls.section_busy(0, Some(9)),
        "rejected intent must retire its ticket"
    );
    assert!(!controls.play[0].load(Relaxed));
    assert!(!controls.mashup_active.load(Relaxed));
    assert!(!controls.scratching[0].load(Relaxed));
    assert_eq!(controls.section_state[0].load(Relaxed), 0);
    assert!(mixer.sections.iter().all(Option::is_none));
    drop(lease);
    // A pre-lease command arriving late cannot restart a deck after release.
    tx.send(Command::Admitted(old, Box::new(Command::Play(0))))
        .unwrap();
    mixer.render(512, |_, frame| assert_eq!(frame, [0., 0.]));
    assert_eq!(controls.position[0].load(Relaxed), position);
    assert!(!controls.play[0].load(Relaxed));
    assert!(gate.local_allowed().is_ok());
    tx.send(Command::Admitted(gate.epoch(), Box::new(Command::Play(0))))
        .unwrap();
    mixer.render(512, |_, _| {});
    assert!(controls.position[0].load(Relaxed) > position);
    assert!(
        !Controls::default().output_gate.leased(),
        "Independent offline/test mixer is not globally muted"
    );
}

#[test]
fn accepted_section_blocks_automation_before_callback_acknowledgement() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(8);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    // A previous failed request must not make the new, unacknowledged intent idle.
    controls.section_state[0].store(3, Relaxed);
    let mut queued = section(source(0.1, 3000), 1);
    queued.request = 7;
    controls.section_desired[0].store(7, Relaxed);
    tx.send(Command::Section(0, queued)).unwrap();
    assert!(controls.section_busy(0, Some(7)));
    mixer.render(1, |_, _| {});
    assert_eq!(controls.section_ack[0].load(Relaxed), 7);
    // Terminal failure/completion releases the accepted ticket, unlike a newer request.
    controls.section_state[0].store(3, Relaxed);
    assert!(!controls.section_busy(0, Some(7)));
    assert!(controls.section_busy(0, Some(8)));
    controls.section_state[0].store(2, Relaxed);
    assert!(controls.section_busy(0, Some(7)));
    tx.send(Command::CancelSection(0)).unwrap();
    mixer.render(1, |_, _| {});
    assert!(!controls.section_busy(0, None));
}

#[test]
fn section_cancel_and_replacement_do_not_depend_on_command_queue_capacity() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(1);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    let mut queued = section(source(0.1, 3000), 0);
    queued.request = 1;
    controls.section_desired[0].store(1, Relaxed);
    tx.try_send(Command::Section(0, queued)).unwrap();
    // Same synchronous invalidation used by Engine::cancel_section, before try_send.
    controls.section_desired[0].store(0, std::sync::atomic::Ordering::Release);
    assert!(tx.try_send(Command::CancelSection(0)).is_err());
    mixer.render(1, |_, _| {});
    assert!(mixer.sections[0].is_none());
    assert_eq!(controls.section_ack[0].load(Relaxed), 1);
    assert!(!controls.section_busy(0, None));
    // A stale buffered request cannot stand in for its newer accepted replacement.
    let mut old = section(source(0.1, 3000), 0);
    old.request = 2;
    controls.section_desired[0].store(3, std::sync::atomic::Ordering::Release);
    tx.send(Command::Section(0, old)).unwrap();
    assert!(controls.section_busy(0, Some(3)));
    mixer.render(1, |_, _| {});
    assert!(mixer.sections[0].is_none());
    assert!(controls.section_busy(0, Some(3)));
    let mut new = section(source(0.1, 3000), 0);
    new.request = 3;
    tx.send(Command::Section(0, new)).unwrap();
    mixer.render(1, |_, _| {});
    assert_eq!(controls.section_ack[0].load(Relaxed), 3);
}

#[test]
fn active_section_cancel_survives_a_full_command_queue() {
    let controls = Arc::new(Controls::default());
    let (tx, rx) = mpsc::sync_channel(1);
    let mut mixer = Mixer::new(1000, rx, controls.clone());
    let mut pending = *section(source(0.1, 3000), 0);
    pending.request = 4;
    mixer.sections[0] = Some(pending);
    controls.section_desired[0].store(4, Relaxed);
    controls.section_state[0].store(1, Relaxed);
    tx.try_send(Command::CancelSection(1)).unwrap();
    controls.section_desired[0].store(0, std::sync::atomic::Ordering::Release);
    assert!(tx.try_send(Command::CancelSection(0)).is_err());
    mixer.render(1, |_, _| {});
    assert!(mixer.sections[0].is_none());
    assert_eq!(controls.section_state[0].load(Relaxed), 0);
    assert_eq!(controls.source_origin[0].load(Relaxed), 0);
}
