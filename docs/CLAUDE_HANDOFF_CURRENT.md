# AMP Verse engine and delivery handoff

Updated 2026-12-13. The owner queue remains
`docs/AMP_VERSE_IMPROVEMENT_QUEUE.md`; this note records current delivery evidence.
Codex owns RC publishing and engine work. Other app/library work stays with its
existing owner. No owner music, tags, cues, playlists or installed household apps
were changed by the engine increments below.

## Available update

[RC49](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.49)
is published and immutable. It contains phone playlist contents/checkboxes,
Remote settings, Android Downloader delivery and protected re-analysis. Android
build 93; eight owner-signed APKs, 44 release assets. All six final release
workflows passed and the public catalogs/updater feed were verified. The owner
entered signing passwords; no new signing keys were created.

The release includes [plain testing instructions](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.49/RC49_TEST_GUIDE.md).
It does not enable the new section model. Physical phone installation, receiver
listening and long-run acceptance are not implied by automated checks.

## Engine source after RC49

- PR195 merged the optional eight-fold worker. Windows/Linux contracts, strict
  lint and worker builds passed, plus actual Linux numerical comparison with
  original-reference model outputs. Android, Linux beat-model and both engine
  jobs passed. Broader desktop runtime/packaging checks were still running when
  the source-only inactive component merged.
- PR196 merged the prepared-stem frontend. Four generated-audio cases match the
  independently qualified frontend bit-for-bit; unchanged inputs and completed
  outputs are checked. Eight-fold inference comparisons passed again. Windows/
  Linux contract/lint/build and Android checks passed; broader platform checks
  were still running when merged. This is not an end-to-end owner-song test.
- PR197 merged section packages into the existing shared model store. Windows/
  Linux installation-feature tests, lint and worker builds passed. The actual
  qualified-model package completed nine Linux diagnostic actions covering
  install, restart, update, rollback and failure preservation without inference
  during installation. Broader platform checks were still running at merge.
- PR198 merged actual Windows inference, prepared-stem conversion and package
  round trips. Both OS jobs passed; the Windows 10,241-frame case measured
  455,495,680 bytes peak RSS and 48.38 seconds on its runner, with raw-logit error
  at most 1.44e-6. The first Windows source-integrity failure was fixed by
  preserving pinned source bytes at checkout; no tolerance was relaxed.
- PR199 merged the owned host transport and four-part separator response
  contract. Both OS host suites passed 23 tests (one owned subprocess fixture is
  deliberately ignored as a top-level test), plus strict lint and existing
  actual worker/frontend/store regressions. The public app remains unchanged.
- PR200 merged the selected native separator. Windows and Linux actual execution
  passed on a one-second generated stereo source; reconstruction error was below
  2.1e-8, with source/model preservation. Both review axes were clear. Broader
  build/engine checks were still running at merge; Android and beat checks passed.
- Current work assembles complete bounded PCM snapshots using overlapped native
  windows and owned temporary stems. Exact-length, failure and two-window native
  execution checks are in qualification. See `STRUCTURE_SECTION_HOST.md`.
- The following increment connects the owned temporary stems to the selected
  frontend and eight-fold inference stages, with host response/file validation.
  Its combined generated-audio execution checks are pending. Independent pure
  postprocessing now returns unreviewed labels and optional observed bar counts,
  with tests for odd lengths and uncertain/no-chorus material. Compressed decode,
  EDM annotations, Profilev3/UI and proposal publication remain open.
- A separate following increment adds explicit MP3 decoding into an owned finite
  stereo44100 snapshot before that pipeline. Its generated gapless compressed
  execution and cleanup checks are pending; it does not start owner analysis.
- The next host increment groups those stages under one admission and adds a
  final source check before returning an unreviewed proposal candidate. It does
  not write library data; current lease/revision publication stays with the app.

The 10,241-frame compiled-worker case matched original raw logits within
1.44e-6 under unchanged 1e-4 tolerances. Its latest measured peak was about
811 MiB on the Linux test runner. This is distinct from the earlier export
measurement of 2,132,500,480 bytes near the 2 GiB ceiling. Neither measurement
proves maximum-window inference capacity. The real-music loudness
result remains 19/21; thresholds have not been changed to pass it.

## Next work and owner help

Shared-store qualification and fixed-case Windows inference have passed. Connect
complete prepared stems and the owned host job to explicit section suggestions. Preserve active cues,
reviewed grids and preparation through the existing revision/proposal path.
Qualify whole-song bounds, decode section labels/bar counts (preserving odd
lengths), then run accuracy/listening checks before claiming Task7 complete.
Tasks8–10 and27 follow. Task0 stays postponed until the shared Library merges.

The owner has no hand-annotated song set. Continue implementation and automated
checks; do not ask for annotations again or make them a prerequisite. The RC49
guide explains optional listening help in plain words. Real song/transition
accuracy, full-song capacity and listening acceptance remain open.
