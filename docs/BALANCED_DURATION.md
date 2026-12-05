# Balanced listening duration

User correction, 2026-12-04: Balanced changed songs too soon. The request concerns time spent playing a song, not the overlap between decks.

The runtime-only policy now targets the following listening horizons, measured from cue-in over the playable span:

| Style | Balanced target | Bounds for longer tracks |
| --- | --- | --- |
| Hype | 70% | 150–210 seconds |
| Steady | 75% | 180–240 seconds |
| Chill | 80% | 210–300 seconds |

Short songs can finish naturally. Valid phrase boundaries can move the horizon by approximately one phrase; an early section marker cannot override the listening window. Automatic Hype lull selection must also respect the Balanced minimum. Fade length is unchanged.

Saved manual mix-out cues and overridden cue-out remain authoritative. Quick and Full retain their existing behavior. This does not rewrite preparation or start reanalysis.

Implementation: `crates/amp-core/src/dj_phrasing.rs`. Regression coverage includes every style, short songs, saved exit cues, early section candidates and unchanged preparation. These source changes need release integration and a listening check before claiming the installed app is fixed.
