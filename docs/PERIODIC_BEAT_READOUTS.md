# Honest periodic beat readouts

Task6 / Task28 follow-up. This corrects periodic-only display consumers; it does not implement an event-grid counter or enable model approval.

## Acceptance criteria

- An explicit reviewed event record must never produce a periodic beat phase/count from median BPM. This includes valid, future, unreviewed and malformed/null records, even with manual/review flags.
- A preparation marked sync_source_changed must not show its stale periodic phase/count.
- Legacy scalar grids retain their phase behavior. Bar counting requires the supplied bar-one anchor; it is unknown before that anchor and is not inferred from the beat offset.
- Deck-card beat lights use the same read-only helper as the manual readout, with hover help explaining unavailable counts.
- No source audio, cues, preparation, playlist, playback rate, audio callback, saved timing or actual-event waveform changes.

Tests first add valid-event, future/malformed, stale-source and nonzero bar-one fixtures to the actual manual_mix_info helper. The first two should fail on current main. The test-only commit815cce6 remains in CI so its assertions can be checked independently. Its Linux job failed during package setup (Microsoft apt403), before tests; this is not red-test evidence. The subsequent fix refuses periodic readouts for explicit event/stale-source metadata and routes deck lights through the shared helper. Final execution is pending. NAS rustfmt and diff whitespace checks pass. No owner files or devices are used.
