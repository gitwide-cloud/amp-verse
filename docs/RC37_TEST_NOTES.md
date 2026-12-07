# RC37 test candidate

Source base: `8e04ca47b07c3f01ababd7665ae8c7e81d6306d6`, all main at cut.
Android build81. This candidate is being qualified; it is not published yet.
RC35/RC36 published assets stay unchanged.

## Changes since RC36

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
5. Listen through ten real transitions and flag any level jump or pumping.
   Automated synthetic tests do not establish musical quality or strict±1LU
   real-music acceptance.

## Still open

Physical listening and real-music loudness acceptance; managed-offline content
marking/outbox; optional speech detection; Rust beat frontend/postprocessor,
real-audio/chunk parity, annotated accuracy and model-pack distribution;
remaining PartA/engine tasks. PartB continues independently. RC37 does not
claim that the whole queue or Task6 is finished.
