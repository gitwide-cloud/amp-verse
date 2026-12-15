use super::*;
fn locked_source(frames: usize) -> Source {
    let (mut producer, consumer) = RingBuffer::new(frames + 1);
    for i in 0..frames {
        let value = 0.1 + (i % 2000) as f32 / 20000.;
        producer
            .push([value, value, 0., 0., 0., 0., 0., 0.])
            .unwrap();
    }
    Source {
        normalization_gain: Arc::new(atom(1.)),
        normalization: None,
        normalization_controls: None,
        _probe_cancel: None,
        key_lock: Some(Box::new(crate::key_lock::Processor::new(48000).unwrap())),
        ring: consumer,
        duration: Arc::new(AtomicU64::new(frames as u64)),
        done: Arc::new(AtomicBool::new(true)),
        failed: Arc::new(AtomicBool::new(false)),
        history: VecDeque::with_capacity(frames),
        history_start: 0,
        position: 0.,
        primed: true,
        separated: false,
        stem_degraded: Arc::new(AtomicBool::new(false)),
        stem_knobs: [0.; 3],
    }
}
fn touch(c: &Controls, deck: usize, anchor: u64) {
    c.vinyl_anchor[deck].store((anchor as f64).to_bits(), Relaxed);
    c.vinyl_target[deck].store((anchor as f64).to_bits(), Relaxed);
    c.vinyl_follow[deck].store(true, Relaxed);
    c.scratching[deck].store(true, Relaxed);
}
#[test]
fn real_delay_touch_holds_without_ghost_rewind_and_release_resumes_once() {
    for enabled in [false, true] {
        let c = Arc::new(Controls::default());
        c.key_lock[0].store(enabled, Relaxed);
        let (tx, rx) = mpsc::channel();
        let mut m = Mixer::new(48000, rx, c.clone());
        tx.send(Command::Load(0, locked_source(100000), true, 1))
            .unwrap();
        tx.send(Command::Load(1, locked_source(100000), true, 1))
            .unwrap();
        m.render(16000, |_, _| {});
        let anchor = c.position[0].load(Relaxed);
        let other = c.position[1].load(Relaxed);
        let latency = m.voices[0]
            .source
            .as_ref()
            .unwrap()
            .key_lock
            .as_ref()
            .unwrap()
            .latency;
        assert!(latency > 512);
        touch(&c, 0, anchor);
        m.render(1, |_, _| {});
        assert_eq!(
            m.voices[0].source.as_ref().unwrap().position,
            anchor as f64,
            "a stationary touch must align silently, never audibly rewind"
        );
        assert_eq!(c.position[0].load(Relaxed), anchor);
        let mut peak = 0f32;
        m.render(latency + 512, |i, frame| {
            if i > 512 {
                peak = peak.max(frame[0].abs());
            }
        });
        assert!(
            peak < 0.00001,
            "queued forward audio leaked into held vinyl: {peak}"
        );
        let target = anchor - 480;
        c.vinyl_target[0].store((target as f64).to_bits(), Relaxed);
        m.render(1000, |_, _| {});
        assert!((c.position[0].load(Relaxed) as i64 - target as i64).abs() <= 1);
        assert_eq!(
            c.position[1].load(Relaxed),
            other + 1 + latency as u64 + 512 + 1000
        );
        let held = m.voices[0].source.as_ref().unwrap().position;
        c.vinyl_follow[0].store(false, Relaxed);
        c.scratching[0].store(false, Relaxed);
        m.render(1, |_, _| {});
        assert!(
            (c.position[0].load(Relaxed) as f64 - (held + 1.)).abs() <= 1.,
            "release must resume the audible cursor, not replay scratch history"
        );
        assert_eq!(m.voices[0].resume_fill, 0);
        let mut resumed = 0f32;
        m.render(512, |i, frame| {
            if i > 400 {
                resumed = resumed.max(frame[0].abs());
            }
        });
        assert!(
            resumed > 0.03,
            "forward release must not wait through an empty delay"
        );
        // A second grab also aligns to the audible cursor after recovery.
        let again = c.position[0].load(Relaxed);
        touch(&c, 0, again);
        m.render(1, |_, _| {});
        assert_eq!(c.position[0].load(Relaxed), again);
    }
}
#[test]
fn paused_vinyl_release_keeps_cursor_and_eof_drains_only_remaining_audio() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::channel();
    let mut m = Mixer::new(48000, rx, c.clone());
    tx.send(Command::Load(0, locked_source(48000), true, 1))
        .unwrap();
    m.render(40000, |_, _| {});
    let anchor = c.position[0].load(Relaxed);
    touch(&c, 0, anchor);
    m.render(512, |_, _| {});
    c.play[0].store(false, Relaxed);
    c.scratching[0].store(false, Relaxed);
    c.vinyl_follow[0].store(false, Relaxed);
    m.render(512, |_, _| {});
    assert_eq!(c.position[0].load(Relaxed), anchor);
    c.play[0].store(true, Relaxed);
    m.render(1, |_, _| {});
    assert!((c.position[0].load(Relaxed) as i64 - anchor as i64 - 1).abs() <= 1);
    let next = c.position[0].load(Relaxed);
    touch(&c, 0, next);
    m.render(1, |_, _| {});
    c.vinyl_target[0].store(47900f64.to_bits(), Relaxed);
    m.render(4000, |_, _| {});
    let end = c.position[0].load(Relaxed);
    assert!((end as i64 - 47900).abs() <= 1);
    c.scratching[0].store(false, Relaxed);
    c.vinyl_follow[0].store(false, Relaxed);
    m.render(1, |_, _| {});
    assert!(
        (c.position[0].load(Relaxed) as i64 - end as i64 - 1).abs() <= 1,
        "EOF zero padding must compensate published position"
    );
    m.render(500, |_, _| {});
    assert!(!c.play[0].load(Relaxed));
    assert!(c.finished[0].load(Relaxed));
}
#[test]
fn release_underrun_freezes_cursor_until_fresh_forward_delay_is_complete() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::channel();
    let mut m = Mixer::new(48000, rx, c.clone());
    let (mut producer, consumer) = RingBuffer::new(14001);
    for _ in 0..14000 {
        producer.push([0.2, 0.2, 0., 0., 0., 0., 0., 0.]).unwrap();
    }
    let done = Arc::new(AtomicBool::new(false));
    let source = Source {
        normalization_gain: Arc::new(atom(1.)),
        normalization: None,
        normalization_controls: None,
        _probe_cancel: None,
        key_lock: Some(Box::new(crate::key_lock::Processor::new(48000).unwrap())),
        ring: consumer,
        duration: Arc::new(AtomicU64::new(24000)),
        done: done.clone(),
        failed: Arc::new(AtomicBool::new(false)),
        history: VecDeque::with_capacity(30000),
        history_start: 0,
        position: 0.,
        primed: true,
        separated: false,
        stem_degraded: Arc::new(AtomicBool::new(false)),
        stem_knobs: [0.; 3],
    };
    tx.send(Command::Load(0, source, true, 1)).unwrap();
    tx.send(Command::Load(1, locked_source(100000), true, 1))
        .unwrap();
    m.render(13000, |_, _| {});
    let anchor = c.position[0].load(Relaxed);
    touch(&c, 0, anchor);
    m.render(1, |_, _| {});
    c.vinyl_target[0].store(13900f64.to_bits(), Relaxed);
    m.render(3000, |_, _| {});
    let cursor = c.position[0].load(Relaxed);
    let other = c.position[1].load(Relaxed);
    c.scratching[0].store(false, Relaxed);
    c.vinyl_follow[0].store(false, Relaxed);
    m.render(128, |_, _| {});
    assert!(m.voices[0].resume_fill > 0);
    assert_eq!(c.position[0].load(Relaxed), cursor);
    assert_eq!(c.position[1].load(Relaxed), other + 128);
    assert!(c.play[0].load(Relaxed));
    for _ in 0..10000 {
        producer.push([0.2, 0.2, 0., 0., 0., 0., 0., 0.]).unwrap();
    }
    done.store(true, Relaxed);
    m.render(1, |_, _| {});
    assert_eq!(m.voices[0].resume_fill, 0);
    assert!((c.position[0].load(Relaxed) as i64 - cursor as i64 - 1).abs() <= 1);
}
#[test]
fn mid_block_release_and_split_flags_never_prefill_at_scratch_rate() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::channel();
    let mut m = Mixer::new(48000, rx, c.clone());
    tx.send(Command::Load(0, locked_source(100000), true, 1))
        .unwrap();
    m.render(16000, |_, _| {});
    let anchor = c.position[0].load(Relaxed);
    touch(&c, 0, anchor);
    m.render(1, |_, _| {});
    m.render(64, |i, _| {
        if i == 2 {
            c.scratching[0].store(false, Relaxed);
            c.vinyl_follow[0].store(false, Relaxed);
        }
    });
    assert_eq!(
        c.position[0].load(Relaxed),
        anchor,
        "gesture phase is stable throughout one callback"
    );
    m.render(1, |_, _| {});
    assert_eq!(c.position[0].load(Relaxed), anchor + 1);
    let again = c.position[0].load(Relaxed);
    touch(&c, 0, again);
    m.render(1, |_, _| {});
    // Even a split-state old caller must not prime using stale negative rate.
    c.vinyl_follow[0].store(false, Relaxed);
    set(&c.scratch_rate[0], -1.);
    m.render(1, |_, _| {});
    assert_eq!(c.position[0].load(Relaxed), again + 1);
    assert_eq!(m.voices[0].resume_fill, 0);
    c.scratching[0].store(false, Relaxed);
}
#[test]
fn manual_vinyl_drops_active_section_old_voice_without_muting_other_deck() {
    let c = Arc::new(Controls::default());
    let (tx, rx) = mpsc::channel();
    let mut m = Mixer::new(48000, rx, c.clone());
    tx.send(Command::Load(0, locked_source(100000), true, 1))
        .unwrap();
    tx.send(Command::Load(1, locked_source(100000), true, 1))
        .unwrap();
    m.render(16000, |_, _| {});
    m.sections[0] = Some(SectionChange {
        request: 0,
        previous_step: None,
        fixed: None,
        source: None,
        origin: 0.,
        previous_origin: 0.,
        grid: None,
        at: None,
        expected: 1,
        total: 48000,
        elapsed: 0,
        old: Some(locked_source(100000)),
    });
    c.section_state[0].store(2, Relaxed);
    let anchor = c.position[0].load(Relaxed);
    let other = c.position[1].load(Relaxed);
    touch(&c, 0, anchor);
    let mut peak = 0f32;
    m.render(1000, |i, f| {
        if i > 512 {
            peak = peak.max(f[0].abs());
        }
    });
    assert!(m.sections[0].is_none());
    assert_eq!(c.section_state[0].load(Relaxed), 0);
    assert!(peak < 0.00001);
    assert_eq!(c.position[1].load(Relaxed), other + 1000);
}
