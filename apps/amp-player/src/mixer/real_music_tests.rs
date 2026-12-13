// Explicit private-fixture acceptance. Never opens a device or library store.
#[test]
fn normalized_music_reaches_master_and_player_tap_without_a_second_fixed_pad() {
    for player_only in [false, true] {
        let c = Arc::new(Controls::default());
        set(&c.master, 1.);
        c.broadcast_player_only.store(player_only, Relaxed);
        let (tx, rx) = mpsc::channel();
        let (tap, mut captured) = RingBuffer::new(10000);
        let mut input = source(0.1, 10000);
        input.normalization_gain = Arc::new(atom(2.));
        input.normalization_controls = Some((0, c.clone()));
        tx.send(Command::Broadcast(Some(tap))).unwrap();
        tx.send(Command::Load(0, input, true, 1)).unwrap();
        let mut m = Mixer::new(1000, rx, c.clone());
        let mut last = [0.; 2];
        // Existing per-sample gain/trim ramps must settle before measuring unity.
        m.render(4000, |_, frame| last = frame);
        assert!((last[0] - 0.2).abs() < 0.0001);
        let mut broadcast = [0.; 2];
        while let Ok(frame) = captured.pop() {
            broadcast = frame;
        }
        assert_eq!(broadcast, last);
        assert!((get(&c.auto_gain_db[0]) - 20f32 * 2f32.log10()).abs() < 0.0001);
        set(&c.trim_db[0], -20f32 * 2f32.log10());
        set(&c.gain[0], 0.5);
        set(&c.master, 0.8);
        m.render(4000, |_, frame| last = frame);
        assert!(
            (last[0] - 0.04).abs() < 0.0001,
            "Manual trim/channel/master remain multiplicative"
        );
        while let Ok(frame) = captured.pop() {
            broadcast = frame;
        }
        assert_eq!(broadcast, last);
        assert_eq!(c.underruns[0].load(Relaxed), 0);
    }
}

#[test]
#[ignore = "requires explicitly staged, hash-verified private music copies and ffmpeg"]
fn real_music_ten_handoffs_measure_master_loudness() {
    use std::{
        fs,
        io::Write,
        path::{Component, Path, PathBuf},
        process::Command as Process,
    };
    const RATE: usize = 44100;
    let root =
        PathBuf::from(std::env::var_os("AMP_REAL_MIX_FIXTURE").expect("Set private fixture root"));
    assert_eq!(
        fs::read_to_string(root.join(".amp-real-mix-fixture"))
            .unwrap()
            .trim_end_matches(['\r', '\n']),
        "amp-real-mix-fixture-v1"
    );
    let read_json = |path: &Path| -> serde_json::Value {
        assert!(fs::metadata(path).unwrap().len() <= 4 * 1024 * 1024);
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    };
    let manifest = read_json(&root.join("sources.json"));
    let decoder = PathBuf::from(manifest["decoder"].as_str().unwrap());
    assert_eq!(
        amp_core::preparation::fingerprint(&decoder).unwrap(),
        manifest["decoder_sha256"].as_str().unwrap()
    );
    let relative = |value: &serde_json::Value| {
        let p = Path::new(value.as_str().unwrap());
        assert!(
            !p.as_os_str().is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))
        );
        let path = root.join(p);
        assert!(
            path.canonicalize()
                .unwrap()
                .starts_with(root.canonicalize().unwrap())
        );
        path
    };
    let songs = manifest["songs"].as_array().unwrap();
    assert!((4..=20).contains(&songs.len()));
    let mut prepared = Vec::new();
    let mut identities = Vec::new();
    for song in songs {
        let path = relative(&song["path"]);
        assert!(fs::metadata(&path).unwrap().len() <= 128 * 1024 * 1024);
        let before = amp_core::preparation::fingerprint(&path).unwrap();
        assert_eq!(Some(before.as_str()), song["sha256"].as_str());
        let prep_path = relative(&song["preparation"]);
        let prep_hash = amp_core::preparation::fingerprint(&prep_path).unwrap();
        let prep: amp_core::Preparation = serde_json::from_value(read_json(&prep_path)).unwrap();
        prep.validate().unwrap();
        assert_eq!(prep.source_sha256.as_deref(), Some(before.as_str()));
        let gain_db = amp_core::loudness::gain_db(&prep, -14.)
            .unwrap()
            .expect("Measured gain required");
        let measured: amp_core::loudness::MixLoudness =
            serde_json::from_value(prep.extensions["mix_loudness"].clone()).unwrap();
        assert!(measured.valid());
        let profile =
            amp_core::energy_profile::mixing_profile(&prep).expect("Normalized profile required");
        let start = profile
            .sections
            .iter()
            .flat_map(|section| {
                measured.ranges.iter().filter_map(move |range| {
                    let start = section.start.max(range[0]);
                    let end = section.end.min(range[1]);
                    (end - start >= 32.).then_some((section.energy, start))
                })
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.total_cmp(&a.1)))
            .expect("32-second measured main section required")
            .1;
        let decoded = Process::new(&decoder)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-threads",
                "1",
                "-ss",
                &start.to_string(),
                "-i",
            ])
            .arg(&path)
            .args([
                "-t", "32", "-vn", "-ac", "2", "-ar", "44100", "-f", "f32le", "pipe:1",
            ])
            .output()
            .unwrap();
        assert!(decoded.status.success(), "Explicit decoder failed");
        assert_eq!(decoded.stdout.len(), RATE * 32 * 8);
        let pcm: Vec<[f32; 2]> = decoded
            .stdout
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| {
                let frame = [
                    f32::from_le_bytes(b[..4].try_into().unwrap()),
                    f32::from_le_bytes(b[4..].try_into().unwrap()),
                ];
                assert!(frame.iter().all(|v| v.is_finite()));
                frame
            })
            .collect();
        prepared.push((pcm, gain_db, start));
        identities.push((path, before, prep_path, prep_hash));
    }
    let render_name = manifest["render_directory"]
        .as_str()
        .expect("Choose a fresh render directory");
    assert!(matches!(
        Path::new(render_name)
            .components()
            .collect::<Vec<_>>()
            .as_slice(),
        [Component::Normal(_)]
    ));
    let output = root.join(render_name);
    fs::create_dir(&output)
        .expect("Keep prior render evidence; choose a fresh fixture root for another run");
    let raw = output.join("master.f32");
    let mut file = std::io::BufWriter::new(
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&raw)
            .unwrap(),
    );
    let c = Arc::new(Controls::default());
    set(&c.master, 1.);
    let (tx, rx) = mpsc::channel();
    let mut mixer = Mixer::new(RATE as u32, rx, c.clone());
    let make = |song: usize, deck: usize| {
        let (pcm, db, _) = &prepared[song];
        let mut s = source(0., 1);
        let (mut producer, consumer) = RingBuffer::new(pcm.len() + 1);
        for frame in pcm {
            producer
                .push([frame[0], frame[1], 0., 0., 0., 0., 0., 0.])
                .unwrap();
        }
        s.ring = consumer;
        s.duration = Arc::new(AtomicU64::new(pcm.len() as u64));
        s.normalization_gain = Arc::new(atom(10f32.powf(db / 20.)));
        s.normalization_controls = Some((deck, c.clone()));
        s
    };
    let render = |m: &mut Mixer, seconds: usize, f: &mut std::io::BufWriter<fs::File>| {
        let mut remaining = RATE * seconds;
        while remaining > 0 {
            let frames = remaining.min(256);
            m.render(frames, |_, sample| {
                assert!(sample.iter().all(|v| v.is_finite()));
                for value in sample {
                    f.write_all(&value.to_le_bytes()).unwrap();
                }
            });
            remaining -= frames;
        }
    };
    tx.send(Command::Load(0, make(0, 0), true, 1)).unwrap();
    render(&mut mixer, 20, &mut file);
    let mut handoffs = Vec::new();
    for turn in 0..10 {
        let incoming = (turn + 1) % 2;
        let song = (turn + 1) % prepared.len();
        tx.send(Command::Load(
            incoming,
            make(song, incoming),
            false,
            turn as u64 + 2,
        ))
        .unwrap();
        tx.send(Command::Fade {
            to: incoming as f32,
            seconds: 8.,
        })
        .unwrap();
        render(&mut mixer, 20, &mut file);
        handoffs.push(serde_json::json!({"index":turn+1,"incoming_fixture":songs[song]["id"],"entry_seconds":prepared[song].2,"deck":incoming,"gain_db":get(&c.auto_gain_db[incoming]),"blend_seconds":8}));
    }
    file.flush().unwrap();
    drop(file);
    let measure = |start: usize, seconds: usize| {
        let measured = Process::new(&decoder)
            .args([
                "-nostdin",
                "-hide_banner",
                "-nostats",
                "-threads",
                "1",
                "-f",
                "f32le",
                "-ar",
                "44100",
                "-ac",
                "2",
                "-ss",
                &start.to_string(),
                "-t",
                &seconds.to_string(),
                "-i",
            ])
            .arg(&raw)
            .args([
                "-af",
                "ebur128=peak=true:framelog=verbose",
                "-f",
                "null",
                "-",
            ])
            .output()
            .unwrap();
        assert!(measured.status.success(), "Independent R128 meter failed");
        let log = String::from_utf8(measured.stderr).unwrap();
        let value = |name: &str| -> f64 {
            log.lines()
                .rev()
                .find_map(|line| {
                    line.trim()
                        .strip_prefix(name)
                        .and_then(|s| s.split_whitespace().next())
                        .and_then(|s| s.parse().ok())
                })
                .expect("Missing finite meter summary")
        };
        let lufs = value("I:");
        let peak = value("Peak:");
        assert!(lufs.is_finite() && peak.is_finite());
        (lufs, peak)
    };
    let mut windows = Vec::new();
    let initial = measure(2, 16);
    windows.push(serde_json::json!({"kind":"initial_solo","start":2,"seconds":16,"lufs":initial.0,"true_peak_dbtp":initial.1}));
    for turn in 0..10 {
        for (kind, offset, seconds) in [("blend", 0, 8), ("solo", 10, 10)] {
            let start = 20 + turn * 20 + offset;
            let (lufs, peak) = measure(start, seconds);
            windows.push(serde_json::json!({"kind":kind,"transition":turn+1,"start":start,"seconds":seconds,"lufs":lufs,"true_peak_dbtp":peak}));
        }
    }
    let whole = measure(0, 220);
    let underruns: u64 = c.underruns.iter().map(|v| v.load(Relaxed)).sum();
    let unchanged = identities.iter().all(|(path, before, prep, prep_before)| {
        amp_core::preparation::fingerprint(path).unwrap() == *before
            && amp_core::preparation::fingerprint(prep).unwrap() == *prep_before
    });
    let loudness_pass = windows
        .iter()
        .all(|w| (w["lufs"].as_f64().unwrap() + 14.).abs() <= 1.);
    let peak_pass = whole.1 <= -1.;
    let report = serde_json::json!({"schema":1,"scope":"Actual desktop Source gains/master limiter; private copies, deterministic handoffs; not AutoMix selection, server/Android, listening or broad-genre acceptance","fixture_count":songs.len(),"initial_fixture":songs[0]["id"],"initial_entry_seconds":prepared[0].2,"decoder_sha256":manifest["decoder_sha256"],"analysis_source":manifest["analysis_source"],"target_lufs":-14,"master_gain":1,"transitions":handoffs,"windows":windows,"whole_true_peak_dbtp":whole.1,"underruns":underruns,"inputs_and_preparations_unchanged":unchanged,"loudness_within_one_lu":loudness_pass,"peak_pass":peak_pass,"physical_audio":false,"owner_library_written":false});
    fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    assert!(unchanged, "Private inputs/preparation changed");
    assert_eq!(underruns, 0);
    assert!(peak_pass, "True peak exceeds -1 dBTP; report retained");
    assert!(
        loudness_pass,
        "One or more windows exceed +/-1 LU; report retained"
    );
}
