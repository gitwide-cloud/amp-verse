# Numerical energy evaluation — 2026-12-03

Candidate measurement, **not a listening or musical-accuracy qualification**. Four
previously reported EDM recordings were copied from the owner's library into an
isolated local test library. No audio is included in this repository. Original
and copy SHA-256 hashes matched before and after analysis; original preparation
was never written by the test worker.

## Measurements

| Recording | Track energy (1–10) | Section range | Sections | Analysis seconds |
| --- | ---: | ---: | ---: | ---: |
| Calabria (Alex Dreamz Mash) | 4.450 | 2.815–5.149 | 5 | 3.000 |
| Dirty Talk (CK Party Starter) Dirty | 4.433 | 2.933–4.962 | 5 | 2.375 |
| Get It Started (Jump Smokers Remix) CK Cut | 4.370 | 3.860–5.131 | 7 | 2.829 |
| Give Me Everything (Intro - Clean) | 4.657 | 3.683–5.379 | 9 | 3.859 |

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
- Corrected maximum section-energy difference: **0.0005211762**.
- Both are below **0.01**; section boundaries and section counts also matched.
- Track energy matched the duration-weighted section mean on each recording.
- A near-threshold rounded-LUFS unit regression accompanies this measured case.

## Reproducibility and limits

- Analyzer: `amp-prep-heuristic-6`, Profile v2, Windows MSVC debug build.
- Analyzer binary SHA-256: `ada6547ed6d129a550991b1b5d4f86304bb9adcbb3fcb4cfdbc8d2b400eb4113`.
- Rust toolchain: `1.100.1-x86_64-pc-windows-msvc`.
- Codec: `ffmpeg version 78d2765 Copyright (c) 2000-2026 the FFmpeg developers`.
- Local private evidence contains source identities, copied audio, preparation
  and full per-section measurements; these are deliberately not published.

Human listening, 10–20 hand-annotated recordings, phrase accuracy and 20 actual
transition listening records remain outstanding. These results do not establish
semantic chorus/drop detection, physical speaker output or completion of Tasks
3–10. See [candidate status](ENGINE_UPGRADE_STATUS.md) and the
[annotation protocol](../evaluation/structure/README.md).

## Broader tag-stratified smoke check

Ten additional private MP3 copies passed fresh analysis with the same binary
hash above. Existing tags were used only to choose samples; they are not verified
genre labels. Each source and copy retained its SHA-256, and each track score
matched its duration-weighted section mean. No household preparation was written.

| Unverified sampling tag | Track activity (1�10) | Sections |
| --- | ---: | ---: |
| Rock | 4.535 | 6 |
| Classical | 5.214 | 27 |
| Country | 4.526 | 4 |
| Hip-hop | 5.074 | 6 |
| Pop | 4.837 | 5 |
| Reggae | 4.692 | 7 |
| Latin | 5.367 | 2 |
| R&B | 4.728 | 3 |
| Jazz | 3.678 | 3 |
| Soundtrack | 5.177 | 3 |

No eligible Gospel sample was selected. All downbeat hypotheses remained unknown.
The sample is small and selected by existing tags, not random or human reviewed.
A Classical-tagged sample scoring above Pop is a reason to inspect the actual
recordings, not evidence that either score is correct. No weights were tuned to
force a genre ordering. Musical calibration and listening acceptance remain open.
The sampling harness rejects fewer than eight tag groups; an initial empty run
caused by selecting audio keys instead of preparation keys is not counted.
