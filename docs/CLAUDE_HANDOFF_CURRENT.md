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

## RC50 candidate (not published)

Branch `release/rc50-section-preview` selects 1.1.0-rc.50 / Android 94 from main
through PR211. Final-source native build, engine, Android, card UI, owned-master,
headless server/container and section-model workflows must qualify before release.
The owner signs Android with the historical key; no passwords are typed by the
agent and no new signing keys are created. RC49 stays immutable. A candidate is
not an installed app or a published updater entry.

## Engine source after RC49

PR195-204 built and qualified the optional eight-fold worker, exact prepared-stem
frontend, shared model Store, owned native separator, complete overlap assembly,
functional postprocessing, MP3 decode and final source-job verification.

PR205 merged Profile v3 metadata and pure normalized-energy projection, including
shared desktop/server/Android readers. PR206/210 merged the reusable package
builder and locked worker dependency notices; actual model install, update,
rollback and failure preservation passed on both platforms. PR207 merged
independent beat/section model controls. Its initial unused-import strict-check
failure was fixed; the corrected broad native workflow passed.

PR208 merged explicit **Suggest song sections**, guarded proposal publication and
review. It keeps primary analysis, reviewed grids, manual cues and active sections
until explicit review/save. Windows/Linux workspace tests and strict Clippy passed.
The initial busy-state review bug was corrected with a headless regression.
Measured 11.025/44.1 kHz decoder rounding is handled only within one energy-analysis
sample at the final endpoint; larger duration disagreements remain errors.

An earlier Linux native-playback fixture failed with an ALSA I/O error. Its
failure is retained; the later source passed that step without playback-logic or
time-limit changes, and diagnostics are now retained. The cause of the transient
output failure is not claimed resolved. PR209 fixed an independent Android test's
redundant cleanup click; the complete card/navigation suite then passed 88/88.

PR211 qualified a complete generated 327.68-second MP3 source job: 32 separation
windows, 32,768 inference frames, exact source/duration and temporary-audio cleanup.
All four component jobs passed. Linux full job: 220.16 seconds, neural inference
82.83 seconds / 1,719,377,920 bytes measured peak. Windows full job: 321.58 seconds,
inference 94.80 seconds / 1,312,100,352 bytes. These are operational capacity tests,
not musical accuracy or owner listening acceptance.

## Limits and next work

Neural inference retains the 2 GiB / 240-second ceiling; native separation uses
its existing 3 GiB ceiling. The earlier export measurement of 2,132,500,480 bytes
remains a distinct near-ceiling warning. No threshold was relaxed. Optional jobs
require 4 GiB available memory, matching normalized energy analysis, a section
pack, native Live stems and installed audio tools. MP3s longer than 327.68 seconds
are rejected explicitly. No automatic library reanalysis occurs.

Task 7 is still partial: EDM build/drop annotations, section colors and real-song
accuracy/listening remain open. Tasks 8-10 and 27 follow. Task 0 stays postponed until
the shared Library merges. Owner permanent IDs are not activated by Profile v3.
The real-music loudness result remains 19/21; thresholds were not changed to pass it.

The owner has no annotated song set. Do not ask again or block progress on it.
`SECTION_MODEL_TEST_GUIDE.md` and `RC50_TEST_GUIDE.md` provide optional plain-language
listening checks. No owner music/tags/cues/playlists, household installs or screens
were changed during these source/build checks. The next release still needs final
qualification, same-source main integration and owner Android signing.
