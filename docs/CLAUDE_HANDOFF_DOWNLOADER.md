# Downloader host handoff — 2026-12-06

## Latest checkpoint

Downloader 0.1.2 is published at https://github.com/gitwide-cloud/amp-downloader/releases/tag/v0.1.2 (source 3db0637). Package SHA-256: `229ada1011797002d9387033590a6a192109919f191d4de438d59c8b5651f042`. Exact-source GitHub Windows verification passed; local strict Clippy, 26 CLI, 15 executable GUI and 3 clean-package checks passed. No private provider or music published.

Host fe4d81b passed GitHub Windows/Linux workspace tests and strict Clippy, Android beta/card UI/native broadcast and engine workflows. Packaging remains running. Isolated native UI verified removal/reinstall and catalog upgrade from 0.1.1 to 0.1.2, direct main-navigation access, original-path Library handoff, fixed footer. No household install changed; RC35 frozen.

New source separates navigation hide from explicit close, retaining one bounded plug-in process across tab changes. Reopening revalidates saved identity/digest/grants and renders once after pending actions, without timer polling. Cargo check, strict all-target Clippy and six third-party host tests passed, including the child-process lifecycle test. Open test executable remains fe4d81b until rebuilt.

TV parity: separate V:/AMPVerse/Worktrees/tv-parity, fix/tv-library-parity; shared Library playlists, direct Add-ons & Updates, D-pad image-button focus. Compilation pending, no TV runtime proof. Android downloader listing/local analysis still missing. OFFICECOMP read-only audit: RC22, 18,143 tracks, idle, no reported error. No server update applied.

Clipboard finding: native paste repeatedly left the URL unchanged while a virtual-key character worked. `eframe` had default features disabled without its official `clipboard` feature; enable that feature and its lockfile dependencies. Cargo check passed. Native paste verification after rebuilding is pending, so this is not yet claimed fixed end to end. Do not use the old response-file extern paths for this rebuild: the dependency feature set changed.

TV PR56 source7987929: Full Java and Android-test Gradle compilation passed. TvDeviceTest is now explicitly in the CI emulator class list; older green card runs did not execute it. SHIELD online, but ADB5555 refuses connections; owner network-debug request pending. OFFICECOMP read-only audio byte-range request returned206 for an actual MP3; no server state changed.

## Earlier continuation (historical)


Owner authorized publishing the testing work on December 6. Downloader source is public at https://github.com/gitwide-cloud/amp-downloader (c1bdd14); Windows add-on 0.1.1 is a testing prerelease. Its published catalog/package SHA-256 is `0aa2458d97f8401db7fce063512540c37af19f0c068f0d816b3e857d3a26d19c`. Downloaded back from GitHub and verified. No source-specific private adapters or owner music are published.

Desktop host now supports card/workspace/details presentation, independent feature/results scrolling, a fixed results action area on wide windows, matching main-navigation module tabs, and visible package installation in Add-ons & Updates. Catalog checks are explicit/once-on-open with completion-triggered repaint, not timer polling. Downloads verify exact release URL, hash, package identity and API; installation retains the existing review/trust/grant flow. Existing saved sources can be explicitly promoted to full-folder sources; temporary downloader workspaces are excluded from scans.

Downloader executable: strict Clippy plus 26 CLI, 14 GUI workflow and 3 clean-package checks passed. GUI checks include history selection surviving refresh, drafts surviving card navigation, and original playlist URL preserved during selected-only download. Actual 50-file dataset passed decoding, original-order playlist save/reload, original audio hashes and no-copy reference checks. Metadata remains unreviewed; no tags rewritten.

Current host native build, new layout geometry test, catalog validation test, strict all-target check and visual check are still in progress at this checkpoint. Do not mark them passed based on the older checkpoint below. Stock RC35 cannot load the new handoff capabilities/layout; publication of this add-on does not update the base player. Household installs remain untouched.

Next after this task: audit TV parity and server using the authoritative queue in Worktrees/content-advisory/docs/AMP_VERSE_IMPROVEMENT_QUEUE.md. TV's current shell still directs sync through Remote and has outdated Settings/update navigation. Do not transplant phone touch controls to TV without D-pad checks. Android downloader playlist listing/local analysis are still missing.

Branch feature/downloader-launcher, forked from frozen RC35. Other active worktrees untouched. Downloader GUI/converter source: C:/Users/pfgpe/Downloads/amp downloader, local commit38a4e39 (not pushed). Generic extension contract: that repo docs/PROVIDER_HANDOFF.md. Details here: docs/DOWNLOADER_ADDON.md.

Owner requires source references, not imported copies; no server or Companion requirement. Desktop brokers lab.open/library.add_reference with separate capability grants. Selected-file sources persist without adding sibling files; older clients skip the scoped source IDs. Optional-engine analysis is queued for the chosen file and missing-metadata lookup supplies review suggestions. Lab keeps its unsaved-edit protection. Originals/tags/manual preparation remain protected.

Android discovers add-on activities and accepts persistent content-URI Library references, reading embedded metadata. Local DJ analysis and online enrichment are not implemented on Android. Pixel7 connected but RC33/code77 lacks the new add-on and handoff entries. No phone sideload, household install change, GitHub push or release occurred. RC35 remains unchanged. Private source-specific test code is outside Git and must never be published.

Passed: 26 CLI checks, 11 executable GUI checks, 3 clean-package checks; Android assemble/lint and Full host javac; full host cargo check; selected-file source persistence/audio/manual-cue preservation unit;3 amp-plugin tests. Strict all-target host Clippy caught2 existing startup-index fixtures missing the new optional field; fixed and exact-source strict all-target Clippy passed.

Open: Android local analysis/enrichment; physical-device cross-process/grant/restart/audio checks; matching host build distribution via ordinary updates; desktop status push (currently Check result). Do not present the combined workflow as release-ready. User listening test should cover conversion output and file handoffs after a compatible build is installed.

## Runtime proof at source582a2d2

Normal native Cargo build passed after closing the isolated test executable (the earlier error5 was a locked test binary, not a compiler failure). Native SHA2871D823870240404D4DF276154A7313DE7A5501A3996BF311AAC541D1B4BB1B. Paste now works. Generated-audio35sec download completed while Library was visible; returning to Downloader automatically showed Finished. Actual MP3 decoded successfully (25,748bytes). Private evidence: Build/amp-downloader/navigation-download-proof.json. Restored original playlist/provider/output/completed-song selection;50 preview tracks,0selected,no active job. No original audio downloaded again or household state changed. Open isolatedPID43500/window794060. Native Windows/Linux CI packaging still running; Android/engine checks passed.

TV1ab77f9 repairs focus-in-touch-mode after first explicit emulator run found1failure in61 (new Library test passed). New run pending. SHIELD online but ADB5555 refused; owner debugging reply pending. OFFICECOMP RC22 serves actual audio range206; Sager has no AMP process/listener,2.9GB available memory. No server installation or playback changes.
## Contextual Downloader redesign checkpoint — December 6

Owner request: minimal left feature cards; URL X/check; explicit inspection
before download; one right workflow; per-job queue progress and Explorer,
Library, Lab actions. Implementation is uncommitted in downloader and PR55
worktree. Matching host adds small vector icon buttons, bounded artwork,
read-only push invalidation (no timer), and validated asynchronous batch
Library references. No audio copies or tag writes. New source file
apps/amp-player/src/plugin_import.rs must be included when committing.

Standalone release build and strict all-target Clippy passed. Executable GUI
14 and CLI26 checks passed before the final inspection-size guard (final
rerun pending). amp-plugin4 tests and amp-core batch atomicity/source-preserving
regression passed. Host eight renderer/protocol tests still building in session
20550. Do not claim rendered visual acceptance or an installed new UI.

Package0.1.2 assets and running isolated app remain unchanged. Private provider
edits stay outside all Git/package staging. Android revised UI is not done.
No computer takeover during the owner's post-8:30 meeting restriction; obtain
availability before the final visual test. Other chats' source/worktrees and
household music/installations remain untouched.


Latest qualification: standalone source4de2eb4 release binary passed15GUI,
26CLI and4clean-package checks; strict all-targetClippy passed. Local candidate
package0.1.3 SHA56a4b5dfdd9556f42d44206252599269be9cf0cde58be53b04aab1adb8e9caf4
is installed only in the isolated test profile, not publicly released. Host
all8third_party tests passed (7m36link), including push without command and
300px X/check geometry. amp-plugin4 and source-preserving batch1 passed.
Final host Clippy attempt53558 failed to launch compiler with Windows193
before compilation; no code diagnostics. Runnable native-fast11184 pending.
User has now made PC available; old isolated window794060 closed via Alt+F4,
household202284 unchanged. Reopen the isolated test launcher after build; actual
new rendered UI has not yet been inspected. Public package0.1.2 unchanged.


Final host:7efca7d native-fastPASS9m47,
SHA805ACB276FDD72E27CFBF7574FD2B4487109D7C44B324E49103923211AFD0575.
All8hostUI/protocol testsPASS; strict all-targetClippy48123PASS2m01 after
Windows193compiler-start failures on53558/50636. Downloader21b0290 public source
includes contextual cards/serialqueue;15GUI+26CLI+4package checksPASS. Final
small Explorer separator normalization rebuild60570 pending at this note.
Visual: actual149-row source with artwork/source quality,0selected; Start above
track list, footer fixed165px with readable status/bar/folder/Library/Lab;
queue contextual view verified. No new music download. Restart retains draft.
Private provider urllib import scoping bug fixed only in private directories.
No source-specific code published. Public add-on0.1.2 unchanged; local0.1.3
candidate requires this new host, do not offer it to an old API2 host without
compatibility qualification. Android redesigned layout remains pending.

## Name-only ownership preview — December 6

Companion add-on source: gitwide-cloud/amp-downloader 441279f. It fixes the
checkbox action envelope (args.args.index) and implements normalized names with
separate version/featured comparisons, ownership counts, filters, match details,
missing-only defaults and copied missing list. Manual choices remain explicit.
No preview Library writes, audio reads, fingerprinting or analysis.

This host's existing library.read grant now exposes a versioned name-snapshot
file descriptor rather than only500track summaries. Snapshot contains loaded
tag text/basenames only; serialization is off-thread and library-generation
changes repaint/invalidate it. Add-on caches it per revision. No network polling
or provider-verb substitution. New nodes color checkboxes and copy text only on
user click. APK integration uses LibraryNamesProvider, a dedicated dangerous
read permission,200-row queries, cached saved text metadata and ContentObserver
notifications from CatalogStore Library commits. Provider refuses mutations.
Default placeholder artist/title strings are treated as missing metadata.

Qualification: host native build31334PASS11m05, final native rebuild64666PASS3m35;
10hostUI/protocol/grant testsPASS; strict hostClippy58971PASS; fullhostAndroidJava
compile59110 and69771PASS, AAPT2permissionresourcecompilePASS. Add-on19executable
GUIworkflows/26CLI/7Rustunit/18sharedRust-Javafixtures/4clean-package checksPASS;
strictadd-onClippyPASS. Android0.1.3/code3assemble+lint18975PASS3m15 (debug only).
Source names: docs in the add-on's docs/LIBRARY_NAME_CHECK.md.

Actual isolated native check:149preview songs ->5Have,1Might,143Missing;
143defaultselected. Green/yellowdetails displayed matched original basename;
manualgreencheck persisted after a later snapshot (selected144), then restored
(143). Yellow identifies alternate/unknown version against an unlabeled match.
No downloads/analysis/Librarywrites started. No household install/music changed.

Remaining: normal host/add-on update release qualification; physical Android
read-permission/ContentObserver/inspection/selected-download IPC test. No phone
install or public0.1.3 release. Public package/catalog0.1.2 remains immutable.
Private provider/installer stays excluded. Native visual profile uses isolated
NAS source; these5/1/143counts are not a claim about the household Library.

Final ownership follow-up: companion source1251de0 (public main) adds the single-
song manual override and neutral-filter reset;20executable workflows nowPASS.
Final local package SHAacf44054a75fc367510cd96518bba01dfe478a47b636f9fb87397f061d0a36af;
final host native SHAc4c7c1978e5bf0f097e8e76b882a213ccc8ab567bd3e112e4e367979fa55d3d9.
Native test window is refreshed with this package; no public release. Updated
Android matcher APK/lint18975PASS after tag-priority changes. Phone runtime
qualification remains open; no private provider code or music was published.

2026-12-06 active UI repair: background progress Render requests previously inserted/removed a spinner and disabled the workspace, causing movement/dimming on every notification. Fixed stable20px activityslot, spinner only for actions, background renders remain interactive. New egui controlbounds/enabled-state regression; pending local checks. Live downloader remains running while candidate builds.

Verificationfollowup: initial11-test run10pass, newlayouttest hit egui TexturesDelta disposal assertion in harness; corrected output.textures_delta.clear(). Exact helper/test extracted into small nativeprobe and PASS (boundsstable acrossidle/background/action, enabled duringbackground). Full rerun/native/Clippy stillpending. Oldnative-replay rejected stale amp-core dependency(add_files absent); replaced with Cargoresolved nativecandidate outputseparate fromrunninghost. No music/runtimeinterruption.

Library usability followup: Analyze music… shortcut beside Edit song details/cues opens existing page6 controls/progress without starting duplicateanalysis. Header Select-all checkbox checks/clears currentfolder/searchresults (includingoffscreenrows), indeterminate onpartial, disabledempty, preservescheckedotherresults andusesexistingcheckedqueue/playlistactions. Native40358building; no music/tags/cues changed.

Playlistimport active: addonSendselectedtoplaylist; hostnew/existingdestinationchooser; sharedcoreplaylist_import handlespreservingorder/exactreferencededup/CASexistingplaylist. ExistingnormalLibrary import sortingbugfixed(firstseenorder instead ofBTreeSetorder). Core2fixturetestsPASS,25addonworkflowchecksPASS; native33426/protocol62745/Clippy99842pending. No Genius implementation changed; verifyinstalledhashbeforelocalupdate sootherCodexGeniusisnotreplaced.

Playlistvalidation: protocol5testsPASS; final current coremodule3testsPASS via nativecandidate probe (create+append/order/dedup/sourcebytes/preparationrevision, externaldownloadreferences/no-copy, stale-edit/missingfile/emptyname).25addonworkflowPASS+ClippyPASS. HostClippyblockedbeforeexecution byexistingWindows193; CIneeded. Nativebuildpending. New/existing chooserwritesonlyonexplicitdestinationconfirmation; actualuserplaylistsnotmodifiedduringchecks.

Finalimporterrorhandling: importworkererrors now produce a visible hostnotice (with explicitrepaint), ratherthan only hiddenplug-instatus. No automatic retries or destinationfallback. Localnativefinalpass44361pending.
