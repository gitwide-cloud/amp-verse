# Task 24 — playback loudness (in progress)

## Current checkpoint — 2026-12-07

Native loudness, the shared target and Android limiter telemetry shipped in RC36. PR60 subsequently merged ordinary Android playback into the shared float master even with casting disabled, including pad-first startup and decoder-reset format repair.16native,78card/UI and123audio tests passed. This post-RC36 source is not yet in a release. Physical real-music ten-transition and strict±1LU acceptance remain open. The implementation notes below describe earlier increments and must not be read as the current remaining-work list. Android probing now bounds each finite duration/excerpt stage separately to8seconds; the native process deadline described below is unchanged.


## Implemented in this pass

- Prepared desktop and server playback use a common -14 LUFS target, with
  automatic gain bounded to -12 / +9 dB. The existing lookahead limiter handles
  peaks instead of preventing dynamic recordings from receiving their boost.
  Manual deck trims remain separate.
- Explicit analysis measures main-section loudness into `mix_loudness` v1.
  It samples the upper half of sections by duration, ranked by normalized energy,
  bounded to 120 seconds / 128 intervals. The actual ranges are stored. Whole-song
  `loudness` remains available for display and older preparation remains readable.
  A malformed new measurement is rejected, rather than selecting another one.
- New measurements on protected preparation go into the existing review proposal;
  saved cues, manual choices and reviewed preparation stay intact. No automatic
  library reanalysis is triggered. The section-analysis engine ID is unchanged;
  the new loudness field has its own version.
- The optional live-broadcast volume filter is now peak protection, without a
  second -16 LUFS follower. Its saved setting is retained and its label describes
  the actual function. Lab export normalization is a separate user-requested edit.
- Automatic selection prefers a saved valid loudness measurement when musical
  costs are equal, reducing avoidable on-load work. Energy/tempo/key fit and the
  owner's preferred-song choices still win; this is not a new musical penalty.

The measurement runs outside the audio callback. It seeks to the first selected
range and stops after the last, suppressing per-frame meter logs. Scattered ranges
still require decoding their intervening span. This is an additional analysis pass,
not a claim that library preparation becomes faster.

## Verification

```sh
cargo test -p amp-core --lib loudness --locked
cargo test -p amp-core --features analysis --test loudness_playback --locked -- --ignored --nocapture --test-threads=1
cargo test -p amp-player --bin amp-player f11_live_encoder --locked -- --ignored --nocapture --test-threads=1
```

The generated fixtures cover loud and dynamic recordings, a quieter intro,
main-section selection, existing preparation/proposal protection, and rendered
true peaks. A separate real MP3 encoder test checks that manual level changes
survive broadcast with or without peak protection. CI runs these explicitly on
Windows and Linux. Generated tones do not establish musical quality on real songs.

## Remaining before Task 24 is complete

- Native unprepared-song measurement is now implemented: at most three 10-second
  excerpts, an eight-second overall deadline, and child-process cancellation when
  the source is replaced or cleared. It remains session-only. A pending source
  cannot consume PCM; its owned gain is adopted before reporting ready, and an old
  worker cannot change a replacement deck. Server decode uses the same decision.
  Invalid metadata and measurement failures remain errors. This portion passed
  six core tests, the actual FFmpeg silent-intro fixture, 57 mixer tests, 144 server
  tests, and strict native Clippy locally. Cross-platform qualification of this
  follow-up and UI failure presentation remain required.
- Android gain/limiter parity on both local and owned casting output, including
  scratch and source-clock/latency acceptance.
- One user-facing target setting carried consistently through playback and sync.
  The validated common-target API exists; that setting is not wired yet.
- Actual heavy-limiting telemetry in transition reports (not an estimated claim).
- Ten-transition stream-level acceptance and listening/short-term LUFS checks on
  representative real recordings. Physical phone/speaker checks remain separate.

Do not remove peak protection, overwrite preparation, or mark Task 24 complete to
make the remaining acceptance checks pass.

## Android owned-stream increment (draft)
Owned PCM now carries a per-period immutable loudness snapshot on Media3's timestamped format queue, applying gain before floating master mixing. Old audio drains with its original gain; unknown measurement resets neutral. 96 fake-hardware checks and the full source compile passed. Legacy parity, shared target, on-load measurement, the master limiter and real-device/music acceptance remain unfinished. This is not released.


## Owned master protection (draft)
The owned Android hardware path now uses the common queued-preview limiter with a64-sample smoothing step at unforeseen transport changes. Source clocks count actual content; control-tail presentation is tracked separately. Completed mix reports include measured limiter counter deltas and a clearly labeled session-wide maximum.111fake-hardware tests pass, including independent reconstructed peaks and concurrent snapshot reads. Legacy topology, shared target, missing-measurement handling, scratch parity and real-device/music acceptance remain open. Not released.

