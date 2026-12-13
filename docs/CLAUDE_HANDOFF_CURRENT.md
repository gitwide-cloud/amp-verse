# AMP Verse engine and delivery handoff

Updated 2026-12-13. The owner queue remains
`docs/AMP_VERSE_IMPROVEMENT_QUEUE.md`; this note records current delivery evidence.
Codex owns RC publishing and engine work. Other app/library work stays with its
existing owner. No owner music, tags, cues, playlists or installed household apps
were changed by the engine increments below.

## RC51 deployment — awaiting owner Android signing

Owner requested deployment of all currently merged ready work. PR219 merged as
`80580865`; its tested source `aed2c327` has the identical file tree. Version
1.1.0-rc.51 / Android95. It includes the merged EDM hints, section colors and
shared key-score extraction; fluid-key timelines and phrase-aware Auto Mix remain
unfinished. RC50 stays the current public release until publication completes.

All seven final-source workflows passed with no source-check failures/retries:
full 49161347535, engines 49161350208, Android UI 49161353206 (88), native audio
49161355778 (25), server containers 49161358181, Android beta 49161360812 and
sections 49161363381. Eight unsigned APKs, native/UI evidence and both section
packs are staged on NAS. Seven actual desktop and three Android images inspected;
135 desktop PNGs inventoried. Existing Android status-bar overlap is disclosed.

Owner must sign with the historical Android identity locally; no new keys or
agent password entry. Then finalize catalogs, publish RC51 and verify the public
updater. Do not claim source/CI artifacts are already deployed. No household
installs or owner music, tags, cues or playlists changed. Use
[RC51_TEST_GUIDE.md](RC51_TEST_GUIDE.md) after the release is published. The usual
loudness 19/21, real-song accuracy, physical/LAN and endurance limits remain.

## Available update

[RC50](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.50)
is published and publicly verified. Source `8e859881` was integrated by PR212 as
main `4459c7d2`, with an identical file tree. Android build 94; eight owner-signed
APKs, 49 assets and 15 updater packages. The owner entered signing passwords;
the historical Android identity is unchanged and no new keys were created.
RC49 and RC50 assets/tags remain immutable.

RC50 includes the optional desktop **Suggest song sections** workflow and separate
Windows/Linux `amp-sections` model packs with full dependency notices. Existing
`amp-structure` packs are beat models. Models are explicit imports, separate from
the base app. Android reads shared Profile v3; it does not run this neural job.
The phone playlist/Remote/Downloader/re-analysis features shipped in RC49 remain.

All seven final-source workflows passed: native build/update/rollback
[49109633945](https://github.com/gitwide-cloud/amp-verse/actions/runs/49109633945),
engines 49109636756, Android beta 49109647544, card UI 49109639345 (88 tests),
owned master 49109641862 (25 tests), server containers 49109644650, and sections
49109650355. Public asset hashes/catalogs and native updater selection from
RC48/49 were verified. This was not an installed-household update test.

Use the [five quick checks](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.50/RC50_TEST_GUIDE.md)
and [section listening guide](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.50/SECTION_MODEL_TEST_GUIDE.md).
No annotated song set is required. Physical phone installation, receiver
listening and long-run acceptance remain open.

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

Task 7 is still partial. PR213 (`e193276b`) merged as `71bbd2ac` after
Windows/Linux native 49114861226, Rust engines 49114861275, Android beta
49114861274 and section-model 49114861255 passed. It adds separate
Build/Drop/Pre-chorus hints with reasons, preserving original functional labels.
It is not in RC50.

PR215 (`0c57c032`) merged as `12b15f94`: shared desktop section colors under
Settings → Appearance, including overview, zoom and preparation strips, saved
preferences and full hover details. Both final source reviews are clear. Android
beta 49117840422 passed. Native run 49117840404 passed the complete Linux job;
Windows workspace tests, strict lint, release build and update/rollback passed,
with final base/packaging checks still running at this checkpoint.

The source-identified UI artifact 16679015828 contains 135 original PNGs,
SHA-256 `938d4c86f5907822ac8e3998635326795596b48aa77000ece7d42c1f48d36d8d`.
Six selected settings/loaded-deck images were viewed across classic/light/dark,
1280×720, 1920×1080 and 150% scaling; no new blocking defect was observed. Dark
settings need scrolling for later palette rows. Narrow strips retain hover
information; static images do not establish interactive or physical acceptance.

PR216 (`9a0486a3`) merged as `dc7efa86`: existing key-score extraction only,
not a key timeline. Spec/Standards reviews and complete Windows/Linux engine
workflow 49118462182 passed, including all 24 key states, gain/unknown checks and
existing audio-chroma tests. Android beta 49118462191 passed. Broader native
49118462180 is still running; it is not claimed fully passed.

These increments are on main for the next test RC, not immutable RC50. No new
release is reserved or published here. Next: Task 8 bounded window summaries,
sustained-change smoothing, validated source-bound timeline proposals and shared
transition-point key ranking. Manual/reviewed keys retain priority. Real-song
section accuracy/listening and the rest of Tasks 8-10 and 27 remain open. Task 0 stays postponed until
the shared Library merges. Owner permanent IDs are not activated by Profile v3.
The real-music loudness result remains 19/21; thresholds were not changed to pass it.

The owner has no annotated song set. Do not ask again or block progress on it.
`SECTION_MODEL_TEST_GUIDE.md` and `RC50_TEST_GUIDE.md` provide optional plain-language
listening checks. No owner music/tags/cues/playlists, household installs or screens
were changed during these source/build checks. RC50's final capacity job measured
211.19 seconds on Windows (1,311,985,664-byte neural peak) and 313.42 seconds on
Linux (1,721,950,208-byte neural peak). Those are generated-input observations,
not speed or accuracy promises.

Observed non-blocking issues remain disclosed in RC50 notes: an Android Add-ons
heading overlaps the status bar in one capture; one Linux two-deck capture shows
an ALSA audio-output error. Passing render/native checks do not establish that
output-device recovery is solved. No automated final release gate failed.
