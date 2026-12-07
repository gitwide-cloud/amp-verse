# Android bulk content review

Task 25 continuation after RC36. Library's filtered music list offers **Mark
content** for selected songs or all matching songs, including matches beyond
the first displayed page. The current folder, subfolder and search filters
define the scope. A confirmation shows the song count and chosen label.

The operation uses the same single bounded content-review worker as deck and
single-song marking. Each song uses its owning Library's verified, field-only
save. The list is frozen before work starts. A failed song is counted and
reported; successful songs are not retried. Stop waits for the current save
and leaves the remaining songs untouched. Closing the Activity requests the
same cancellation. Confirmed metadata is adopted only by an existing DJ.

Music bytes, cues, unrelated preparation fields and playlist membership are
outside this action. Missing preparation, changed audio, stale markings and
unsupported/offline owners remain explicit per-song failures. This adds no
offline outbox, alternate save authority, automatic tag rewrite or polling.

## Evidence

- All 252 current application/instrumentation sources compile locally.
- Seven worker tests pass: isolated failure, cancellation before/during work,
  interruption, duplicate execution, contention with the shared lane and complete per-song failure reports.
- A new Catalog wizard regression checks filtered matches beyond pagination and cancellation before saving. A second device regression runs the real hash-verified local save on
  three isolated songs. It expects two saves and one changed-audio refusal,
  while asserting exact audio, cue, metadata and playlist preservation.
  Emulator execution is pending; compilation alone is not acceptance.

## Still open

Real Android wizard interaction and the new device regression must pass before
claiming this increment verified. Managed-offline marking/synchronization,
optional speech analysis and the remaining full Task 25 acceptance are separate
unfinished work. RC36 assets are unchanged.
