# AMP Verse 1.1.0-rc.38 — test release candidate

Candidate only: not published until exact-source packages and updater manifests
are verified. Android build82 retains the existing signing identity.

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

Checks and publication receipts will record exact source/run/artifact hashes.
PR80 current workspace tests passed Windows/Linux and Linux strict Clippy;
final current UI renders and release-tree platform/Android/installer gates
remain pending at this cut. Earlier failed qualification is retained honestly.

Known beta limits: short/scaled cards scroll for full platters and lower sampler
controls; some Linux reset glyphs need font polish. Physical listening, the
Task24 real-music leveling check, hand-annotated beat accuracy, production optional
model packaging and unfinished engine/library tasks remain open. No original
music, cues or playlists are rewritten by this release preparation. No household
installation or device screen takeover has been performed.
