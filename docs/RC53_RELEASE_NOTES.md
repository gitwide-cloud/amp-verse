# AMP Verse1.1.0-rc.53 — test release candidate

## Not in this build yet

- Section-jump, phrase-sync and cue-rule controls from Task9 are still being developed separately.
- Phrase-aware Auto Mix and the expanded DJ tricks remain unfinished.
- This engine update does not complete the remaining playlist-sync, sharing, product-packaging, memory/standby or casting backlog.
- Real-song key accuracy and physical-phone listening are not established. Four test songs had43.5–71.5% unknown key passages. The earlier real-music loudness check remains19/21.

## Included

- Fluid keys: section and eight-bar chroma measurements, smoothed key changes and a source-bound timeline. Reviewed variable downbeats are used when available; estimated4/4 windows do not become reviewed grids.
- Auto Mix compares keys at the actual incoming decode start and outgoing source exit. Desktop pre-roll and long-fade planning share the decoder's plan. Server selection and retries retain the same target and audible outgoing snapshot.
- Desktop/server/Android readers share validation and confidence-aware harmonic policy. Native and phone deck readouts follow the current source position, including the older manual-mixing panel. Explicit manual keys stay authoritative.
- Re-analysis preserves protected preparation as a proposal. No automatic library re-analysis is scheduled, and this update does not move or rewrite music, tags, cues or playlists.

## Checks and limits

Feature source669ecfb passed Windows/Linux workspace tests, strict lint, packaging/update/restart/rollback, engine checks, Android beta/cardUI and25 native instrumentation checks before merging. This candidate still needs its own release qualification and owner signing; it is not published yet.

Laptop tests used isolated profiles and copies. All four music fixtures kept their audio hashes and produced valid timelines. A generated key change at64s was detected at63.855s. These checks do not establish musical accuracy. Unknown passages display as unknown instead of borrowing another section's key.

The optional eight-fold section model keeps its2GiB free-memory safety margin; one fold reached about2.13GB. Model packs remain optional and are retained across app updates. This release does not reduce that requirement.

Update desktop, server and phone together before sharing newly generated heuristic7 preparation. RC52 and earlier releases remain unchanged. [Five quick checks](RC53_TEST_GUIDE.md).

Outgoing cuts exactly on a key change use the last passage actually played; incoming entries use the passage beginning at the entry.
