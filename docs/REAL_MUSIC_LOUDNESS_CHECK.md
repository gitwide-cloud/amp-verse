# Private real-music loudness render

Task 24 objective desktop check, separate from musical/listening acceptance.

`dj_engine::tests::real_music_ten_handoffs_measure_master_loudness` is ignored
unless explicitly selected. Set `AMP_REAL_MIX_FIXTURE` to a private fixture root.
It never opens an output device or calls the library/preparation save API.

Fixture contract:

- `.amp-real-mix-fixture` contains `amp-real-mix-fixture-v1` (LF/CRLF accepted).
- `sources.json` supplies `decoder`, `decoder_sha256`, `analysis_source`, and
  4–20 `songs` with `id`, relative `path`, `preparation`, and audio `sha256`.
- Audio and freshly measured preparation are staged private copies. Preparation
  must bind the same source hash and contain valid main-section loudness.
- Select the first measured main-section interval at least 32 seconds long.
  Missing/short intervals fail explicitly; no substitute track or gain.
- Decode exactly 32 seconds through the explicitly hash-verified FFmpeg.

The actual desktop Source gain and master limiter render 220 seconds: an initial
20-second solo, then ten deterministic 8-second fades with 12 seconds afterward.
Master is unity, with default neutral controls. Songs cycle in manifest order.
The independent FFmpeg EBU R128 meter checks the initial solo, each blend and
each following solo, plus whole-render true peak. Windows must be within ±1 LU
of −14 LUFS and whole-render true peak at or below −1 dBTP, with no underruns.
These are gated integrated measurements per window, not a continuous short-term
loudness trace. Audio and preparation hashes must remain unchanged.

A fresh `render-r1` directory holds raw F32 master output and `report.json`.
Existing output is never overwritten. Final acceptance failures retain the report before the assertion; setup, render
or meter failures retain the test log but may occur before a report exists.
Do not loosen thresholds to hide a failure. Private files/paths stay out of Git.

This checks neither Auto Mix selection/scheduling nor server/Android/stream
paths, asynchronous on-load probing, physical output or subjective sound.
Four earlier EDM fixture copies are available for the first run; that does not
cover the dynamic old master and long-intro acceptance set. Task 24 remains
partial until those distinct checks and owner listening are completed.
