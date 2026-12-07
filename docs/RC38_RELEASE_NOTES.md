# AMP Verse 1.1.0-rc.38 — published test release

Published2026-12-07 at23:24:34 UTC. Android build82 retains the existing signing
identity. [Public release](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.38).
Source5c9da7a; tested908d5ba;41 assets/14 updater entries publicly verified.

Changes since the published RC37 payload:
- DJ cards reserve measured space for both cue rows and the sampler bank before
  growing faders. Taller cards share space with the platter; pitch/track details
  keep their natural height. Resizing preserves mixer values and playback.
- Includes main's Library work: inactive registered-library staging and registered
  preparation routing. This is integration of Library Codex's finished work;
  the shared Library rebuild remains with that lane.
- Developer-only beat-analysis proofs now cover whole-waveform/chunk joining,
  PCM16/MP3 decode and bounded HQ resampling. These tools do not install or enable
  a neural model in the base player.

All exact-source Windows/Linux workspace, Clippy, engines/stems and Android
native/UI checks passed.132 capture dimensions were verified; actual release
UI was inspected. Embedded/fresh isolated desktop and server installer checks
passed, as did public hashes/catalogs/download availability. Receipts are sealed
under `V:/AMPVerse/Build/rc38-delivery-r1/`. Later main-only PR84/85 follow-ups
are reserved for the next RC; this release source remains immutable.

Known beta limits: short/scaled cards scroll for full platters and lower sampler
controls; some Linux reset glyphs need font polish. Physical listening, the
Task24 real-music leveling check, hand-annotated beat accuracy, production optional
model packaging and unfinished engine/library tasks remain open. No original
music, cues or playlists are rewritten by this release preparation. No household
installation or device screen takeover has been performed.
