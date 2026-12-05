# AMP Verse continuation — 2026-12-05

## Owner's current order and boundaries

RC35 is published and frozen. Work is source-only, one draft PR per task.
Do not publish another release until the batch is fully verified AND the owner
explicitly approves it. Do not modify music files, cues, playlists or household
installs without asking. Background builds do not authorize device/app takeover.

Continue Task 24, then Task 30, Task 25, Task 26, remaining Task 28, Task 0
(pure file split), Part 2 engines, then Task 27. Task 30's contract and this
priority update are in draft PR 51 (`feature/genre-review`); it is currently
documentation only. Do not confuse recording requirements with implementing them.

## Task 24 — active draft PR 47

Source: NAS `V:\AMPVerse\Source`, branch `fix/shared-loudness`. Base checkpoint
`8bcbd7879547c35fbd869afbca6f3d3085307c7d` already includes published RC35.
Contrary to the earlier dated handoff, on-load loudness work was committed and
pushed before this turn (4c5c1ad, ee056f7); it is not lost/uncommitted work.

- Core session-only probe measures three bounded excerpts, cancels its actual
  child when dropped, and never writes preparation. Prepared data uses its own
  measurement. Invalid measurements fail explicitly; songs are not substituted.
- Gain belongs to the loaded desktop Source. Pending sources do not consume
  frames; replaced/cancelled sources cannot alter a replacement's gain.
- Server decode/reporting uses the same actual gain decision and basis.
- Measured readiness breaks ties only between equal musical scores. Explicit
  preferred-song requests retain priority.

New Android `TruePeakLimiter` is a floating-point, allocation-free render primitive:
5 ms lookahead, stereo-linked four-phase windowed-sinc detector, -1.5 dB ceiling,
60 ms release, reduction/heavy-limiting counters, explicit reset. It is qualified
in isolation but **not wired into playback yet**. Existing Android master still
saturates PCM16. Do not claim normalization/limiting is active on Android.

## Checks this turn

- Core probe: two tests passed, including actual child cancellation; two explicit
  fixture-only tests excluded from the ordinary run. Generated FFmpeg f12 probe
  test separately passed, preserving preparation.
- Android owned audio suite: 86 tests passed, including six new limiter tests.
  Independent 16x / 64-tap Blackman reconstruction checks the generated hot signal
  below -1 dBTP (distinct from the limiter's own detector).
- Tests use actual Media3 processors with a fake hardware clock. They do not
  qualify a handset, Android encoder, speakers, or musical quality.
- A subsequent suite run exposed an existing cold-encoder fixture's 500 ms
  scheduling race. It now awaits the preparation gate before rendering, uses
  finally/cancel to release the gate, and retains a bounded overall test timeout.
  Production broadcast code is unchanged. Failed evidence is retained beside
  the final passing suite log, not discarded as an unchanged rerun.
- Native desktop/server final requalification is still being recorded. An initial
  compiler launch failed with Windows error 193 before executing rustc; rustc
  version invocation worked. Follow-up uses one build job. Do not report that
  environment failure as a passing code check.

Evidence is on the NAS: `V:\AMPVerse\Build\task24-owned-pcm\test.log` and
`V:\AMPVerse\Build\task24-limiter`. Release proofs remain separately under
`V:\AMPVerse\Build\rc35-delivery`; do not rebuild, retag or replace RC35.

## Next implementation and risks

1. Bind normalization to each decoder stream/Source, before the first PCM16
   quantization, in legacy and owned playback. A mutable global deck gain can
   race auto-advance. ExoPlayer volume above one clamps and is not a solution.
2. Integrate the floating master limiter with delayed media markers and EOS tail.
   Clearing/seeking/closing one voice must discard its delayed audio without
   discarding another deck. Pause, ownership changes, scratch and fanout need
   parity tests; merely adding 240 to a position is insufficient.
3. Legacy separate AudioTracks are mixed by Android: per-deck limiters cannot
   guarantee master true peaks. Resolve this explicitly, without silently
   switching the user's mixer mode or claiming per-deck protection is master
   protection.
4. Wire shared target setting/UI/sync and actual limiter telemetry into reports.
5. Complete ten real-music transitions with independent short-term LUFS and
   true-peak measurements, then ask for the owner's listening test. Listening
   remains necessary for pumping/level jumps; synthetic tests cannot prove it.

## Genre review

R&B mismatch evidence remains unchanged: Liam Keegan's Only Girl mix, Ante Up
(Robbin Hoodz Theory), and Yeah Look At Me Now (Transition Dirty) have conflicting
DJ-pool tags. Do not rewrite tags or preparation. Task 30 calls for preview,
reasoned flags, Keep/Change/Exclude, reviewed overrides, revision-safe undo, and
an opt-in smart-playlist exclusion policy. Household data remains untouched.
