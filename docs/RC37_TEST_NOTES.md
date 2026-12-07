# RC37 test candidate

Source base: `e6a943d5199e447fcfb512a44395dc6d8dcb80d3`, all main at cut.
Android build81. This candidate is being qualified; it is not published yet.
RC35/RC36 published assets stay unchanged.

## Changes since RC36

- Desktop DJ default Deck view shows EQ/stem/filter/volume/headphone faders
  and the cue/sampler bank. Sizing follows the available space; Library
  divider drags resize the deck area. Small windows keep usable controls
  reachable through scrolling. Hover help explains the C/E/? content badge
  and deck actions.
- Lab stem/filter/EQ controls use the same labeled vertical faders, with
  values above them and rows that reflow. Other fixed display ceilings in
  meters, waveforms, auxiliary banks, Player EQ/spectrum, Lab timeline and
  details/review panels now use finite viewport budgets.
- Android playback notifications get a distinct identity per service
  lifetime. Delayed dismissal of a retired session cannot resolve a newly
  playing session through a reused notification key; normal Stop still works.

- Ordinary Android Player/DJ/sampler audio uses the shared loudness target
  and true-peak limiter even when live casting is disabled. Live broadcasting
  remains opt-in; private headphone cue stays separate.
- Pads can initialize audio before any deck plays. Decoder reset restores
  the required output rate, fixing mono44.1kHz playback after reset.
- On-load loudness lookup and each finite excerpt have separate bounded
  deadlines. Errors stay explicit, without a substitute playback path.
- Library can mark selected songs or all filtered matches Clean/Explicit/
  Unknown, including songs beyond the visible page. Progress, stop after the
  current save and complete failed-song reasons are available. Existing
  guarded owner-specific saves preserve music bytes, cues and playlists.
- Developer tools now evaluate beat/downbeat grids and prove a pinned Beat
  This export through Python and Rust ORT. These are compatibility tools;
  the neural model is not installed in the player or offered as a model pack.
- Shared handoff assigns PartB to Library Codex and RC publishing to Engine
  Codex. File splitting waits until Task32; Task31 triggers an engine rebase.

## Qualification

This recut adds PR67 Rust frontend proof, PR68 notification lifetime repair
and PR69 dynamic desktop UI. The first candidate891c43a failed one native
Open-with scenario and was not signed/published. Revised Android source2a462e3
passed18native,80card UI and beta build. UI source75066b8 passed the Linux
workspace suite (646desktop tests,76special tests separately scheduled),
including tiny-window wheel scrolling, fader containment, cue/sampler toggling,
Library resizing and clocked playback. A test-only Clippy style warning was
corrected next. Fresh RC37 qualification, strict Clippy and screenshots still
must pass; earlier source checks are not claims that this RC is published.

Before the version-only cut, the Android changes passed16native playback
checks,80card/UI checks,7bulk-worker tests and123audio unit tests. All252Java
sources compiled. The metric tool passed10tests on Windows/Linux; five
synthetic Python/Rust model comparisons passed. RC37 package/build checks
must be recorded separately; those earlier results do not imply RC37 is
already built, signed, published or installed.

## Owner testing after publication

1. Update through AMP's normal updater and check Android build81.
2. With live casting off, play local/offline and streamed songs through
   Player and DJ. Try a sampler pad before loading a deck and a mono file
   after stopping/reloading playback.
3. Change the loudness target in Audio settings, load another song and
   confirm the new target applies. Existing playing-source gain stays frozen.
4. Filter Library to a small set. Mark selected songs or all matches and
   check the confirmation count, progress and failed-song list. Stop a batch
   and verify remaining songs are untouched.
5. On desktop, open DJ without choosing a tool tab. Check the faders, drag
   the Library divider, resize/maximize, and switch the Sampler/Cue bank.
   Hover C/E/? and deck buttons. In Lab, check the vertical stem/filter/EQ
   faders and narrow-window rows.
6. Open an audio file on Android, background AMP, then send an invalid
   second file. The first playback should keep running. Normal notification
   Stop should stop it.
7. Listen through ten real transitions and flag any level jump or pumping.
   Automated synthetic tests do not establish musical quality or strict±1LU
   real-music acceptance.

## Still open

Physical listening and real-music loudness acceptance; managed-offline content
marking/outbox; optional speech detection; production beat frontend/resampling/postprocessor,
real-audio/chunk parity, annotated accuracy and model-pack distribution;
remaining PartA/engine tasks. PartB continues independently. RC37 does not
claim that the whole queue or Task6 is finished.
