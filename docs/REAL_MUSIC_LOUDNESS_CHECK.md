# Private real-music loudness render

Task 24 objective desktop check, separate from musical/listening acceptance.

`dj_engine::tests::real_music_ten_handoffs_measure_master_loudness` is ignored
unless explicitly selected. Set `AMP_REAL_MIX_FIXTURE` to a private fixture root.
It never opens an output device or calls the library/preparation save API.

Fixture contract:

- `.amp-real-mix-fixture` contains `amp-real-mix-fixture-v1` (LF/CRLF accepted).
- `sources.json` supplies `decoder`, `decoder_sha256`, `analysis_source`, and
  fresh single-component `render_directory`, and 4–20 `songs` with `id`,
  relative `path`, `preparation`, and audio `sha256`.
- Audio and freshly measured preparation are staged private copies. Preparation
  must bind the same source hash and contain valid main-section loudness.
- Select the highest-energy analyzed section with at least 32 contiguous seconds
  inside measured main ranges; ties choose the earliest. This uses the existing
  energy profile, not the output meter or expected target. Missing/short intervals
  fail explicitly; no substitute track or gain. Entry seconds appear in the report.
- Decode exactly 32 seconds through the explicitly hash-verified FFmpeg.

The actual desktop Source gain and master limiter render 220 seconds: an initial
20-second solo, then ten deterministic 8-second fades with 12 seconds afterward.
Master is unity, with default neutral controls. Songs cycle in manifest order.
The independent FFmpeg EBU R128 meter checks the initial solo, each blend and
each following solo, plus whole-render true peak. Windows must be within ±1 LU
of −14 LUFS and whole-render true peak at or below −1 dBTP, with no underruns.
These are gated integrated measurements per window, not a continuous short-term
loudness trace. Audio and preparation hashes must remain unchanged.

The explicitly named fresh render directory holds raw F32 master output and
`report.json`.
Existing output is never overwritten. Final acceptance failures retain the report before the assertion; setup, render
or meter failures retain the test log but may occur before a report exists.
Do not loosen thresholds to hide a failure. Private files/paths stay out of Git.

This checks neither Auto Mix selection/scheduling nor server/Android/stream
paths, asynchronous on-load probing, physical output or subjective sound.
Four earlier EDM fixture copies are available for the first run; that does not
cover the dynamic old master and long-intro acceptance set. Task 24 remains
partial until those distinct checks and owner listening are completed.

## First observed failure and correction

The first actual render (test source14a37d4) failed its loudness threshold:
three ordinary selected solos were roughly−16.5 to−16.9 LUFS at unity master,
while direct decoding with the same per-Source gains measured roughly−13.5 to
−13.9. Production code applied another fixed1/√2 music pad after normalization,
including the Player-only broadcast tap. The correction removes that second
music pad, keeps the master limiter, and preserves manual trim/channel/master
controls. Existing headphone-cue and sampler gain staging stays unchanged.
A nonignored render test checks unity, source gain, manual controls and both
broadcast modes; existing true-peak and routing tests must still pass.

The first chronological selected interval on fixture1 was independently much
quieter than its representative main loudness. It was selected because ranges
are sorted by time, not energy. The revised harness chooses the highest-energy
eligible section independently of loudness results. It does not change the
analysis gain, rewrite preparation, substitute audio, or relax ±1 LU/−1 dBTP.
The first failed result is preserved in
`benchmarks/real-loudness-first-pass.json`; private raw output remains intact.
Neither this narrower fixture correction nor a future pass proves broad musical
or continuous short-term loudness acceptance. Listening and the wider set remain
required. The e2588f3 revised render completed ten handoffs: all ten blend windows and
19 of21 total windows met±1LU,0underruns,maximum−3.1dBTP,all input/preparation
hashes unchanged. Two solo windows measured−12.9LUFS,1.1LU above target, so the
strict check remains FAILED. See `benchmarks/real-loudness-music-pad-correction.json`.
The original failure and both raw outputs remain intact. Production mixer and
ignored-render-body digests bind this measurement to unchanged code despite later
unit-test/doc-only corrections. No further real-music rerun is claimed.

The first correction unit run had59passes/2failures/9ignored: one existing sine
RMS expectation still included the removed pad; the new unity test sampled before
existing gain/trim ramps settled. The expectations now use unity sine RMS and a
settled control state; tolerances and production ramps are unchanged. Current
unit/platform checks remain pending. RC42 is published and unchanged.


Final-source follow-up: Linux workspace source01ec2ed confirmed the unity/manual/
broadcast and updated sine-RMS tests pass. Its app suite had668passes/2failures/
77ignored: two six-deck reference equations also still multiplied the old fixed
music pad. Those references now preserve the real crossfader weights while
removing only the obsolete master pad; tolerances and filter/cancel checks remain
unchanged. Full final-source checks are pending, not claimed passed. The local
unit retry stopped at compiler startup again (Windows193), before executing tests;
its log is retained. A local strict-lint run is separate evidence, not a unit pass.


Final source4d56c7b passed complete Windows/Linux build/test/strict-lint/packaged
stems workflow48187962610 and Android48187962542. PR134 merged511eedc.
Earlier failures above remain chronological evidence. Strict real-music rendering
still fails by0.1LU in two solos, has not been rerun or relaxed; Task24 partial.
RC43 combined release checks are separate and pending.
