# Numerical energy evaluation — 2026-12-03

Candidate measurement, **not a listening or musical-accuracy qualification**. Four
previously reported EDM recordings were copied from the owner's library into an
isolated local test library. No audio is included in this repository. Original
and copy SHA-256 hashes matched before and after analysis; original preparation
was never written by the test worker.

## Measurements

| Recording | Track energy (1–10) | Section range | Sections | Analysis seconds |
| --- | ---: | ---: | ---: | ---: |
| Calabria (Alex Dreamz Mash) | 4.450 | 2.793–5.160 | 5 | 2.813 |
| Dirty Talk (CK Party Starter) Dirty | 4.433 | 2.942–4.958 | 5 | 2.219 |
| Get It Started (Jump Smokers Remix) CK Cut | 4.370 | 3.826–5.108 | 7 | 2.656 |
| Give Me Everything (Intro - Clean) | 4.657 | 3.672–5.384 | 9 | 3.656 |

These are AMP's provisional activity scores, not Mixed In Key scores or human
ratings. Four similar EDM recordings do not establish calibration across genres.
Durations are one serial local run, not a throughput or real-time guarantee.

All four downbeat hypotheses remained **unknown**. The analyzer did not turn a
stable tempo or regular kicks into a claimed verified bar 1. No human section,
drop, vocal or downbeat labels were supplied.

## Mastering-gain regression

The same Calabria recording was decoded to floating PCM at unity and double
amplitude (+6.02 dB), preserving peaks above full scale without clipping.
A hard onset counter initially failed: maximum normalized curve difference
was **0.0229097068**, above the **0.01** acceptance limit. Rounded LUFS values
could move a small onset across the hit threshold. Continuous peak weighting
with amplitude-based refractory peak selection corrects this discontinuity.

- Corrected maximum curve difference: **0.0006872363**.
- Corrected maximum section-energy difference: **0.0005162274**.
- Both are below **0.01**; section boundaries and section counts also matched.
- Track energy matched the duration-weighted section mean on each recording.
- A near-threshold rounded-LUFS unit regression accompanies this measured case.

## Reproducibility and limits

- Analyzer: `amp-prep-heuristic-6`, Profile v2, Windows MSVC debug build.
- Analyzer binary SHA-256: `35a7b3d0ab55c15f7da9e6708b34ae5eada308bb0f8daabee2589d039cb7f19c`.
- Rust toolchain: `1.100.1-x86_64-pc-windows-msvc`.
- Codec: `ffmpeg version 78d2765 Copyright (c) 2000-2026 the FFmpeg developers`.
- Local private evidence contains source identities, copied audio, preparation
  and full per-section measurements; these are deliberately not published.

Human listening, 10–20 hand-annotated recordings, phrase accuracy and 20 actual
transition listening records remain outstanding. These results do not establish
semantic chorus/drop detection, physical speaker output or completion of Tasks
3–10. See [candidate status](ENGINE_UPGRADE_STATUS.md) and the
[annotation protocol](../evaluation/structure/README.md).
