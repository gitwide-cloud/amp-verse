# AMP Verse engine and delivery handoff

## Owner correction — 2026-12-15

Read [SYNC_OWNER_CONTRACT.md](SYNC_OWNER_CONTRACT.md) before more sync work.
The owner clarified backup, visibility/access and client download selection as
separate concerns. All music/playlists are backed up, including Private lists;
Private is hidden and direct links grant access immediately. Unlisted names
are discoverable with owner-approved access; Public is accessible to paired
devices. Download deselection never edits the owner's playlist or excludes a
song from streaming. Recipients follow changes and copy a list before editing.
Smart-list Update requires review. These confirmed answers override conflicting
earlier T1.1/T1.2/T1.3/visibility assumptions. The default-off flag prototype is
paused and unmerged; retain it as historical work, not shipping behavior. PR237
offline-picker work remains unmerged pending qualification and alignment.

Follow-up confirmed that Private links require pairing and phone storage cleanup
keeps server backups. Servers share pairing trust. Remove Stations as a product
feature while retaining server discovery, casting, playlist streaming, and
optional offline downloads. Join carries the actual live mix with minimal
latency. The contract records the Cast UI dependencies to preserve during removal.

Updated 2026-12-14. The owner queue remains
`docs/AMP_VERSE_IMPROVEMENT_QUEUE.md`; this note records current delivery evidence.
Codex owns RC publishing and engine work. Other app/library work stays with its
existing owner. No owner music, tags, cues, playlists or installed household apps
were changed by the engine increments below.

## RC53 qualified — owner signing pending

PR230 merged as `e9d104e3`; tested source `889a02dc` has the identical file tree.
All seven release workflows passed: full49422997941, engines49422980434,
beta49422985173, cardUI49422989655 (92 tests), native49422976867 (25),
server49422994072 and sections49422972378. Native Windows/Linux update,
restart, rollback and settings/identity preservation passed. Six actual desktop
and three emulator captures were inspected; compact/high-scale controls need scrolling.

RC53/Android97 includes fluid keys, the older manual key panel correction, and
exclusive outgoing-cut key lookup on native/Android. Server decoded exit evidence
respects the protected cue-out. Eight unsigned APKs and native/server/engine
packages are staged on the NAS; the existing-key signing window awaits owner input.
**RC53 is not signed or published yet. RC52 remains the available update.**
No signing key was created and the agent entered no password. The release helper
requires the owner-produced eight-package signing receipt before publication.
See [RC53 notes](RC53_RELEASE_NOTES.md) and [five quick checks](RC53_TEST_GUIDE.md).

## Engine development after RC52

Task8 fluid keys merged in PR227: qualified source669ecfb, main integration bd1303d4 with matching tree. All five final-source workflows passed: full49406549632, engines49406549730, beta49406549578, cardUI49406550263 and native49406550250 (25 tests). Windows/Linux workspace tests, strict lint, packaging/update/restart/rollback and generated-audio checks passed. Three desktop and two Android captures were inspected; compact/high-scale controls still need scrolling. No physical-phone install/listening claim.

The laptop's final Windows artifact processed four existing music test copies without altering audio. Timelines are structurally valid but43.5–71.5% remained unknown; accuracy is not established. Synthetic decoding found a64s semitone change at63.855s. [Acceptance and limitations](FLUID_KEY.md); [optional owner guide](FLUID_KEY_TEST_GUIDE.md). Loudness remains19/21. RC52 assets are unchanged: this merged engine work is not yet deployed.

Task9 native queued-section/countdown prefix **merged** in PR228 as `6d32deac`. Final source `b89955dc` passed full49430527972, engines49430527919, beta49430527957 and cardUI49430527862. It adds fixed-boundary/Shift-click section jumps, acknowledged intent and queue-independent cancellation, the full-deck section popup, observed odd/fractional bar countdowns and shared bounded timing snapshots. Source reviews passed. Earlier UI API/visibility/texture-cleanup failures were corrected; earlier timing/fixture retries are retained in the private qualification record. This slice is on main **after the frozen RC53 cut**, not in RC53.

Next Task9 slice PR233 (`feature/section-countdown-surfaces`, `397135b1`) shares the countdown across platter badges and the waveform header; both source reviews passed and final platform qualification is pending (full49441607661, beta49441607675). Actual egui text tests cover three platter sizes, invalid/uncovered timing and fractional bars. Earlier qualification caught a small/high-scale fader-visibility regression; the header now takes space from the existing waveform budget, suppresses empty rows and scrolls long names horizontally. An eight-frame drag regression protects the original saved waveform height from repeated caption deductions. Existing fader-visibility fixtures now include long section names. At predecessor b04, the Linux workspace tests passed, including the actual surface, long-name fader and repeated-divider tests; strict lint then found one test-only range loop, corrected without production changes in397. Both source reviews remain applicable. Final-source platform qualification is pending; no full-window visual acceptance claim. Phrase sync, shared phrase strip, cue proposals, playlist learning and Android Remote parity remain open. Task0 waits for Task32 shared Library; app/library ownership is unchanged.

PR232 (`fix/lyrics-budget`, tested `d90bd5a3`) **merged** as `28b54d47` after full Windows/Linux49436748401 and Android beta49436748429 passed. Workspace tests, strict lint, release/UI captures, generated-audio and packaging/update/rollback/stems checks passed; both source reviews cleared the same production component. Generated original-parser regression reproduced and the actual new module's standalone5/5 passed. Timed-lyrics input, expanded text and rows are bounded before allocation/persistence; editable cached text and plain-text hints survive rejection. No owner cache/music was used. This merge differs from tested source only in the two status documents, verified locally. It is on main for a later candidate, **not in frozen RC53 and not yet deployed**.

## Available update — RC52

[RC52](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.52) and [Downloader 0.1.5](https://github.com/gitwide-cloud/amp-downloader/releases/tag/v0.1.5) are published and publicly verified. Tested host source `379c7dff` merged through PR223 as `bc714b1e`, with the same file tree. Android96; 49 release assets, 15 updater packages and eight owner-signed APKs. The historical certificate is unchanged; no new signing keys or agent-entered passwords. Prior releases remain immutable. The Downloader catalog now offers 0.1.5.

Included: separate Downloads / Playlist importer / To find panels, official metadata-only YouTube/Spotify readers with host-held service access, persistent ordered Library placeholders, explicit owned-recording selection, and durable exact-song delivery with retry or skip while retaining saved audio. Existing change notifications drive completion; reading/importing never starts playback.

All seven final-source workflows passed: full49276776765, engines49276781901, phoneUI49276787909 (92 tests), native49276793092 (25), server49276798607, beta49276803921 and sections49276809019. Windows/Linux update, restart, rollback and settings-preservation passed. Three phone and six desktop captures were inspected. Compact/high-scale deck content needs scrolling; some waveform labels remain crowded. Live service-account testing and physical installation/listening are not claimed.

Prior candidates: stale companion-version assertion corrected; one existing offline-checkbox operation timed out and its unchanged rerun was superseded/cancelled. Final source passed 92/92 without changing that checkbox implementation or timing thresholds. Packaged Downloader checks passed 5/5 unchanged on their second NAS attempt; first readiness timeout retained privately. Downloader native package source517f7ba7 and Android-only navigation sourcecb6fbefa have identical native package inputs.

Owner tests: [five quick checks](RC52_TEST_GUIDE.md), [playlist importer setup](PLAYLIST_IMPORTER_TEST_GUIDE.md), and [section listening guide](SECTION_MODEL_TEST_GUIDE.md). Android unresolved placeholders remain local; cross-device placeholder sync, source-update review, ISRC/duration matching and private YouTube login remain open. Engine accuracy, fluid key, phrase-aware mixing, advanced tricks and real-music loudness 19/21 remain open. Keep the 2 GiB model memory margin; one fold reached about 2.13 GB. No owner media or household installation was changed for this delivery.

## Previous release — RC51

[RC51](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.51)
is published and publicly verified. Tested source `aed2c327`, PR219 integration
`80580865`, identical file tree. Android build 95; 49 assets, 15 updater packages
and eight owner-signed APKs. The historical signing identity is unchanged;
no new keys or agent password entry. Earlier releases remain immutable.

This deploys all ready work merged at the cut: separate EDM Build/Drop/Pre-chorus
hints, shared desktop section colors, and unchanged key scoring prepared for a
future timeline. Fluid-key timelines, phrase-aware Auto Mix, advanced tricks and
other unfinished queue items are not claimed completed.

All seven exact-source workflows passed without source-check retries: full
49161347535, engines49161350208, Android UI49161353206 (88), native49161355778
(25), server49161358181, beta49161360812 and sections49161363381. Update/rollback
preservation and full-capacity generated model jobs passed on both platforms.
Seven actual desktop and three Android captures inspected;135 desktop PNGs
inventoried. Existing Android status-bar overlap remains disclosed.

Public hashes/catalogs and feed selection from RC49/50 were verified; that is a
feed/catalog check, not execution of an installed household updater. No household
installs or owner music/tags/cues/playlists changed. Physical/LAN listening,
endurance, musical accuracy and real-song loudness 19/21 remain open.
Use the [five quick checks](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.51/RC51_TEST_GUIDE.md).

## Previous release — RC50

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
and the remaining base/packaging checks subsequently passed.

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
49118462180 subsequently passed on both platforms.

These increments shipped in RC51; RC50 remains immutable. Next: Task 8 bounded window summaries,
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
