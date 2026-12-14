# Fluid key acceptance and status

Task8 source669ecfb merged through PR227 as bd1303d4. This is merged development work, not a published update: RC52 remains the available release.

The existing chroma estimator now measures eight-bar windows and independent whole sections, then smooths24 possible keys with Viterbi. Reviewed variable downbeats supply measurement boundaries when available; otherwise4/4 windows are explicitly estimates. The longest sustained known segment supplies the track key. No neural model was added.

Source-bound timelines validate version, source identity, duration, record counts, order and finite values. Unknown passages remain unknown. Explicit manual keys win; manual/reviewed preparation receives proposals, and timeline approval never implicitly replaces unrelated cues or grids.

Desktop, server and Android use actual incoming decode starts and outgoing source exits through the shared harmonic policy. Desktop ranking, loading and trick admission share one start plan including minimum passage, rate and pre-roll. Radio binds its effective target once and retains the audible outgoing snapshot through retries. Deck labels follow source positions with UI-owned caches; runtime caches do not serialize into settings.

## Qualification

All five final-source workflows passed: full49406549632 (Windows/Linux workspace tests, strict lint, release builds, packaging, update/restart/rollback and actual UI capture), engines49406549730 (both platforms), Android beta49406549578, cardUI49406550263 and native49406550250 (25 instrumentation tests). Build merge snapshot2f86728f has the qualified production tree; PR227 merge tree was checked against669ecfb.

An isolated native FFT/DSP harness passed14 tests, with1 existing benchmark ignored. Coverage includes all24 key states, silence/ambiguity, gain, short outliers, sustained semitone modulation and variable downbeat windows. Core/phone fixtures cover source validation, approval authority, immutable cursors and source-point harmony. Decode-plan regressions distinguish long fades and pre-roll spanning a modulation. Radio regressions retain the learned target and shortened runtime exit.

On the Windows laptop/NAS, generated preparation passed parallel/repeat analysis, manual-cue protection and relocated metadata. The first smoke attempt exposed fixture-held SQLite handles; the helper now closes them before another process opens the catalog. A generated128-second recording changing key at64s produced the change at63.855s, with its audio hash unchanged.

The final Windows artifact processed four existing music test copies in7.25s. All retained their audio bytes and produced valid source-bound timelines and section estimates. Unknown coverage was62.3%,71.5%,65.5% and43.5%. No reference key annotations were available: this is decoding/integrity evidence, not real-song accuracy. Confidence thresholds were not loosened to hide uncertainty.

## Still open

Real-song key accuracy and listening remain open. Existing loudness19/21 is unchanged. Task9 section controls and Tasks10/27 phrase-aware mixing/tricks are separate work. Compact/high-scale UI still requires scrolling; capture success is not a claim that every control fits simultaneously.

No automatic library reanalysis was scheduled; no owner audio, tags, cues, playlists or household installs were changed. Update all clients before sharing newly generated heuristic7 preparation. [Optional listening guide](FLUID_KEY_TEST_GUIDE.md) requires no musical notation or annotation work.
