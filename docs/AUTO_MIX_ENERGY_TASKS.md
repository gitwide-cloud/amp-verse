# Auto Mix energy fixes — implementation contract

Build order and additional tasks, including Task 39, are tracked in the owner's
[master improvement queue](AMP_VERSE_IMPROVEMENT_QUEUE.md).

User-supplied review of e314628 / RC33, accepted 2026-12-02. Implement in this
order. This file records requirements, not completion claims. See
[primary-source research](research/DJ_ANALYSIS_PRIMARY_SOURCES_20261202.md).

1. **Explicit entry energy in ranking.** Add `smart::cost_with_entry`; stop
   rewriting a cloned `extensions.energy`. Test equal whole-track perceptual
   scores with different audible entry scores and preserve all preparation.
2. **One normalized scale.** Apply the -14 LUFS gain and common scoring to
   section descriptors. Derive whole-track energy from the duration-weighted
   section/curve measurements. Produce profile v2, retain readable v1 with
   explicit legacy provenance, engine `amp-prep-heuristic-6`. Never compare raw
   legacy RMS sections to normalized track scores. No unsolicited reanalysis.
   Check desktop/server selection, review, filters, waveforms and Android readers.
   Test +6 dB invariance, percussive loop versus loud sustained pad and weighted means.
3. **Richer original features.** Measure low/mid/high band drive, kick/hats/onset
   activity, positive spectral flux, centroid and normalized loudness. Keep
   documented tuneable weights together and export constituent descriptors.
   Test kick+hats versus equal-loudness pads, adding kicks and removing kicks
   for breakdowns. Audition the existing real-song fixtures before quality claims.
4. **Evidence-based boundaries.** Use chroma/timbre/energy feature novelty and
   peak picking, with bounded local checkerboard computation rather than an
   unbounded whole-song matrix. Estimate downbeat phase/confidence separately.
   Stable tempo/beat phase alone must not authorize bar/phrase snapping. Snap
   to supported 8/16/32-bar positions only with adequate downbeat evidence.
   A no-clear-peak fixed-block estimate must be labelled as such, with confidence;
   never present it as a detected structural change. Test known synthetic section
   boundaries and one-beat phase errors without modifying saved anchors.
5. **Style energy arcs.** Hype rises to a later peak and resets; Steady stays
   within a narrow band; Chill stays lower and relaxes. Use planned set progress
   or an explicit repeating time cycle for indefinite stations. Penalize jumps
   gently within one level (1/9 on normalized scale) and steeply beyond it.
   Preserve explicit target/progression settings and exact queue permutations.
   Test rising/falling Hype pools, available smooth steps and Steady neighbors.

## Owner open-source additions (2026-12-05)

The same-header master list is [AMP Verse — improvement task list](AMP_VERSE_IMPROVEMENT_QUEUE.md).
Its top-level license rule and task-local **Reference (open-source)** notes
are authoritative; this engine contract remains the detailed technical supplement.

- Task 5 follow-up: ClubCraft whole-set ordering for the Hype energy arc.
- Tasks 6/7: compare its beat grid and structure model with the current experiments.
- Tasks 9/10: eight fixed auto-cue slots, a measured vocal map, vocal-gap timing
  and drum-alignment checks; AutoMix Engine is ideas-only under the master rule.
- Task 25: optional local whisper.cpp explicit-lyric proposals.
- Task 27: one shared trick system with prepared-stem controls.
- Task 21: Inbox → In Prep → Play Ready.
- Tasks 37/38: beets-inspired genre/tree, cautious cleanup, duplicate review and naming.
- New Task 39: VirtualDJ/rekordbox/Serato/Mixxx and M3U8 imports as reviewable
  suggestions; existing AMP preparation and playlists remain protected.

These additions neither reopen completed RC34 Tasks 1–5 nor change the build
order/release approval rule. The wish list is empty; work is in the master queue.

## Scope and constraints

- Never rewrite manual cues, reviewed preparation, sources, or audio. Put new
  analysis of protected records in a separately reviewable recommendation.
- No GPL/AGPL engine code, unlicensed repository code or neural model dependency
  is imported into the MIT base player. Research informs an original implementation.
- Key detection, stem separation and new transition effects are out of scope
  for Part 1. Part 2 explicitly adds a key timeline and use of prepared stems.
- Keep Android and desktop energy units and prepared decision formats aligned.
- 11.025 kHz sampling has a 5.5125 kHz Nyquist limit. A requested 5–11 kHz band
  cannot exist at that rate; choose a supported upper band or explicitly raise
  the analysis rate and qualify its CPU/memory cost.
- Strict Clippy, workspace checks, real Android interactions and actual musical
  listening remain distinct acceptance gates. Publication/installation is separate.

## Part 2 — Structure analysis and phrase-aware performance

User extension accepted 2026-12-02. Execute after Tasks 1–5. Reference behavior
is djay Pro 6 TrackSense; implement independently without proprietary code or
binaries. These are requirements, not implemented or accuracy-qualified features.
See [model and integration research](research/STRUCTURE_MODELS_PRIMARY_SOURCES_20261202.md).

### Packaging and evidence gates

- Neural inference and models belong in an optional analysis add-on, never the
  base player. Verify code, checkpoint, export and runtime licenses separately.
  An optional worker is an isolation mechanism, not a licensing exemption.
- Keep Part 1 usable without the add-on. Record which analyzer produced a result;
  a heuristic estimate must never be presented as verified neural analysis.
  Explicitly requested model analysis failures must be reported, not silently
  replaced with another analyzer's successful result.
- Version structure output separately (proposed engine `amp-prep-structure-1`).
  Protect reviewed/manual records through proposals; no automatic reanalysis.
- Before claiming accuracy, establish 10–20 user-owned recordings with human
  beat/downbeat, meter, section boundary/label and unusual-bar annotations.
  Use `evaluation/structure/README.md`; never invent ground truth from a model.

### Task 6 — Variable beat and downbeat grid

Evaluate Beat This! (`CPJKU/beat_this`) and its `final0` checkpoint. Qualify the
actual reference preprocessing, tensor layout, frame rate, postprocessing and
checkpoint license before choosing Rust `ort`/ONNX. An ONNX export is a proposed
integration path, not an assumed upstream artifact. Compare exported inference
with reference Python beat times within 10 ms on representative recordings.

Store variable beat/downbeat timestamps, meter and per-bar confidence. Keep
median BPM for display/ranking. Low-confidence results retain a clearly marked
unverified heuristic grid. Update rhythm quality and snapping to use supported
downbeats. Report downbeat precision/recall/F-measure on the annotated set and
phase stability through a live-drummer tempo-drift recording.

### Task 7 — Labeled sections and actual bar counts

Evaluate `mir-aidj/all-in-one` (`allin1`) for start/end/intro/outro/break/bridge/
inst/solo/verse/chorus labels. Prefer qualified Rust inference; otherwise use a
separate optional JSON worker. Cross-check model beats against Task 6. Snap
boundaries only when supported by verified downbeats; retain uncertainty and
original time evidence when snapping cannot be justified.

Profile v3 adds label, bars, start_bar, confidence and source (model/heuristic/
manual); preserve older readers and odd 9/10/12-bar lengths. Derive build/drop/
pre_chorus proposals from Task 3 features and neighboring sections, with distinct
heuristic provenance. A build rises over 4–16 bars; a drop follows break/build
with strong low-band/energy increase; pre_chorus is a distinct 2–8-bar region
before chorus. Do not force chorus labels onto verse-only material.

Show customizable section colors and label + bar count; retain RGB waveform
option. Report boundary hits within one beat, label accuracy, and a verified
9-bar example on the human-annotated set.

### Task 8 — Key timeline

Use existing chroma to estimate section and 8-bar keys. Smooth 24-key evidence
with HMM/Viterbi persistence and supported section boundaries. Save start/end,
Camelot key and confidence; track key represents the longest supported stretch.
Harmonic pair cost uses outgoing exit and incoming entry keys. Test a semitone
modulation at bar 33 within one bar, plus a steady-key track with no spurious
changes. Unknown/ambiguous key remains explicit.

### Task 9 — Section-aware controls and cue rules

- Shift+click queues a section jump at the current section end using the fixed
  landing scheduler; blink queued state and click again to cancel. Optional
  boundary actions: prepared-stem mute pattern or pause. Test sample accuracy.
- Phrase Sync shifts by whole beats, at most one section length, to align the
  next incoming/outgoing boundaries within one beat; avoid moving the live deck.
- Show current/next section bar countdowns on platter/waveforms and a shared
  phrase strip. Unknown meter/phase must not produce invented bar counts.
- Rule-based auto cues: N bars before first verse, first chorus, intro, with
  names/colors and banks A/B. Default to uncued tracks only; manual cues win.
- Learn from playlist measures existing cue label/bar offsets and proposes
  majority patterns for review. Test 8-bar, 4-bar and verse-start patterns from
  ten synthetic cued tracks. Never apply learned rules without user review.
- Share prepared decisions with Android/Remote rather than adding an unrelated
  phone analyzer. Preserve existing transport and manual controls.

### Task 10 — Phrase-aware Auto Mix

Respect Quick/Balanced/Full duration choices and manual cue-out/mix-out first.
Choose supported outgoing section boundaries and time incoming intro overlap
so a style-selected verse/chorus/drop lands on the outgoing exit. Pick 4/8/16-bar
blends that fit the actual intro, accounting for variable beats/playback speed.

Avoid two vocal sections overlapping: use already-prepared outgoing vocal mute
when available, otherwise choose instrumental entry or shorter blend. Do not
infer vocal activity solely from a verse/chorus label. Include structural fit
and Task 8 transition keys alongside Task 5 energy arcs in pair ranking.

Render synthetic labeled transitions with target landing within one beat and
record pass/fail listening notes for 20 real transitions. Preserve all saved
cues, manual overrides and reviewed preparation. New stem models/effects and
external recommendation services remain out of scope.

## Related queued UI request

Receiving Player glows and identifies sender device + Player/DJ. AMP Verse's own
active audio navigation tabs replace their icons with the animated spectrum.
These are queued behind this engine work; they are not implemented by this document.

## Owner reference details (2026-12-06)

The master queue now covers Part B Tasks 31–40. It adds exact upstream
inspection paths, reported benchmark/resource figures to verify (not AMP
results), native whisper.cpp reuse for Transcribe, fixed auto-cue roles,
per-stem preset curves and optional persistent model packs. Task 39 includes
M3U8/PLS/XSPF round trips. Task 40 adds optional Genius metadata proposals,
LRCLIB lyric evidence and local-library Genius recommendations, with manual
preparation and classification protected. Follow the master queue's license
and deferred-integration rules; no new code/model/provider is installed by
these notes. Current Task 24/25 qualification and the RC35 freeze are unchanged.
