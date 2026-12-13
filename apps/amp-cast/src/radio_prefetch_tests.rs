use super::*;
use tokio::sync::Notify;

async fn fixture(index: usize, frames: u64) -> Decoded {
    let temp = tempfile::NamedTempFile::new().unwrap().into_temp_path();
    let bytes: Vec<_> = (0..frames)
        .flat_map(|n| {
            let sample = ((n as f32 * 0.03).sin() * 0.1).to_le_bytes();
            [sample, sample].concat()
        })
        .collect();
    std::fs::write(&temp, bytes).unwrap();
    Decoded {
        file: tokio::fs::File::open(&temp).await.unwrap(),
        _temp: temp,
        frames,
        index,
        preparation: Preparation {
            cue_in: 1.25,
            ..Default::default()
        },
        rate: 0.8,
        candidates: Vec::new(),
        normalization: amp_core::loudness::probe::Decision {
            gain_db: 0.,
            basis: "fixture",
            duration: None,
        },
    }
}
fn clock() -> Clock {
    Clock {
        limiter: amp_core::limiter::LookaheadLimiter::new(RATE as u32),
        start: tokio::time::Instant::now() - std::time::Duration::from_secs(10),
        frames: 0,
    }
}

#[tokio::test]
async fn completion_during_partial_pcm_write_preserves_every_sample_and_prepared_identity() {
    let frames = 4096;
    let mut current = fixture(0, frames).await;
    let incoming = fixture(9, 3000).await;
    let ready = Arc::new(Notify::new());
    let signal = ready.clone();
    let mut prefetch = AbortTask(tokio::spawn(async move {
        ready.notified().await;
        Ok(incoming)
    }));
    // Seven bytes forces write_all to suspend inside a stereo PCM frame.
    let (mut output, mut reader) = tokio::io::duplex(7);
    let capture = tokio::spawn(async move {
        let mut first = [0u8; 7];
        reader.read_exact(&mut first).await.unwrap();
        signal.notify_one();
        let mut captured = first.to_vec();
        reader.read_to_end(&mut captured).await.unwrap();
        captured
    });
    let mut actual_clock = clock();
    let event = prefetch_during_audio(
        &mut prefetch,
        &mut current,
        frames,
        &mut output,
        &mut actual_clock,
    )
    .await
    .unwrap();
    let incoming = event.decoded.unwrap();
    assert_eq!(incoming.index, 9);
    assert_eq!(incoming.rate, 0.8);
    assert_eq!(incoming.preparation.cue_in, 1.25);
    assert!(event.emitted > 0 && event.emitted < frames);
    assert_eq!(actual_clock.frames, event.emitted);
    emit(
        &mut current,
        frames - event.emitted,
        &mut output,
        &mut actual_clock,
    )
    .await
    .unwrap();
    drop(output);
    let captured = capture.await.unwrap();
    assert_eq!(captured.len() as u64, frames * 8);
    assert_eq!(actual_clock.frames, frames);
    let mut reference = fixture(0, frames).await;
    let mut expected = Vec::new();
    emit(&mut reference, frames, &mut expected, &mut clock())
        .await
        .unwrap();
    assert_eq!(
        captured, expected,
        "decoder readiness must not cancel or duplicate PCM"
    );
}

#[tokio::test]
async fn failed_decode_reports_consumed_frames_so_the_remaining_song_can_finish() {
    let frames = 3072;
    let mut current = fixture(0, frames).await;
    let mut prefetch = AbortTask(tokio::spawn(async { Err("bad incoming file".into()) }));
    tokio::task::yield_now().await;
    let mut output = Vec::new();
    let mut timeline = clock();
    let event = prefetch_during_audio(
        &mut prefetch,
        &mut current,
        frames,
        &mut output,
        &mut timeline,
    )
    .await
    .unwrap();
    assert_eq!(event.decoded.err().as_deref(), Some("bad incoming file"));
    assert_eq!(timeline.frames, event.emitted);
    emit(
        &mut current,
        frames - event.emitted,
        &mut output,
        &mut timeline,
    )
    .await
    .unwrap();
    assert_eq!(output.len() as u64, frames * 8);
    assert_eq!(timeline.frames, frames);
}

#[tokio::test]
async fn exhausted_audio_horizon_waits_for_completion_without_reading_more_pcm() {
    let mut current = fixture(0, 1024).await;
    let incoming = fixture(7, 1024).await;
    let mut prefetch = AbortTask(tokio::spawn(async { Ok(incoming) }));
    let mut output = Vec::new();
    let mut timeline = clock();
    let event = prefetch_during_audio(&mut prefetch, &mut current, 0, &mut output, &mut timeline)
        .await
        .unwrap();
    assert_eq!(event.decoded.unwrap().index, 7);
    assert_eq!(event.emitted, 0);
    assert!(output.is_empty());
    assert_eq!(timeline.frames, 0);
}

#[tokio::test]
async fn positive_horizon_finishes_before_decoder_is_released_without_reading_extra_pcm() {
    let mut current = fixture(0, 2048).await;
    let incoming = fixture(7, 1024).await;
    let ready = Arc::new(Notify::new());
    let signal = ready.clone();
    let mut prefetch = AbortTask(tokio::spawn(async move {
        ready.notified().await;
        Ok(incoming)
    }));
    let before = 512;
    let (mut output, mut reader) = tokio::io::duplex(7);
    let capture = tokio::spawn(async move {
        let mut expected = vec![0; before as usize * 8];
        reader.read_exact(&mut expected).await.unwrap();
        // Preparation cannot complete until every permitted PCM byte arrives.
        signal.notify_one();
        let mut extra = Vec::new();
        reader.read_to_end(&mut extra).await.unwrap();
        (expected, extra)
    });
    let mut timeline = clock();
    let event = prefetch_during_audio(
        &mut prefetch,
        &mut current,
        before,
        &mut output,
        &mut timeline,
    )
    .await
    .unwrap();
    assert_eq!(event.decoded.unwrap().index, 7);
    assert_eq!(event.emitted, before);
    assert_eq!(timeline.frames, before);
    drop(output);
    let (expected, extra) = capture.await.unwrap();
    assert_eq!(expected.len() as u64, before * 8);
    assert!(
        extra.is_empty(),
        "a pending decoder must not consume beyond its audio horizon"
    );
}

#[tokio::test]
async fn actual_replacement_rate_entry_and_short_overlap_determine_the_launch() {
    let mut current = fixture(0, 10 * RATE).await;
    current.rate = 1.;
    current.preparation = Preparation {
        bpm: Some(120.),
        beat_offset: Some(0.),
        manual_override: true,
        ..Default::default()
    };
    let mut actual = fixture(9, RATE).await;
    actual.rate = 120. / 110.;
    actual.preparation = Preparation {
        bpm: Some(110.),
        beat_offset: Some(0.),
        cue_in: 0.2 * 60. / 110.,
        manual_override: true,
        ..Default::default()
    };
    let original = serde_json::to_value((&current.preparation, &actual.preparation)).unwrap();
    let consumed = 2 * RATE;
    let plan = prepared_handoff(&current, &actual, consumed, 4 * RATE);
    assert_eq!(actual.index, 9);
    assert_eq!(plan.overlap, RATE / 2);
    assert!(plan.unquantized_reason.is_none());
    // Actual incoming phase is .2 of a beat at its actual tempo-matched playback rate;
    // shortened overlap moves the desired exit to9.5s, then alignment picks9.1s.
    let launch = (consumed + plan.before) as f64 / RATE as f64;
    assert!((launch - 9.1).abs() <= 1. / RATE as f64);
    let mut predicted = fixture(1, 10 * RATE).await;
    predicted.rate = 1.;
    predicted.preparation = current.preparation.clone();
    let wrong = prepared_handoff(&current, &predicted, consumed, 4 * RATE);
    assert_eq!(wrong.overlap, 4 * RATE);
    assert_ne!(wrong.before, plan.before);
    let late = prepared_handoff(&current, &actual, 9 * RATE, 4 * RATE);
    assert_eq!(late.before, RATE / 2);
    assert!(
        late.unquantized_reason
            .unwrap()
            .contains("insufficient remaining lead")
    );
    assert_eq!(
        serde_json::to_value((&current.preparation, &actual.preparation)).unwrap(),
        original
    );
}
