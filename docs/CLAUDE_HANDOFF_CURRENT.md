# AMP Verse continuation — December 6, 2026

## Resume here

Owner rules changed on December6: merge finished increments and publish
beta/test prereleases through the updater without another approval stop.
Run checks and disclose non-critical failures; never claim an unrun check.
Keep one PR per task and mark finished work ready. RC35's published assets
stay intact; prepare RC36. Protect original music, tags, cues and playlists
outside the tested features. Do not take over busy computer/phone screens.
The dirty main Source checkout remains separate maintenance work: do not
overwrite it. Source/build artifacts belong on the NAS.

Use docs/AMP_VERSE_IMPROVEMENT_QUEUE.md as the canonical queue. Complete the
Task42 add-on button/update behavior first forRC36, then remaining Task24/25
qualification and Task26/28 existing-data UI work before
advancing its order. Skip unavailable physical/listening/model annotation
checks while doing independent code work; never claim those checks passed.

## Task 42 active checkpoint

Built-in desktop cards now expose separate card/update/details actions and queue shared-core updates once. Optional installs complete before the core restart; failed optional installs pause the restart with explicit retry or core-only continuation. Core installer ownership remains busy after helper launch. Android Update all persists across recreation and repeated clicks without resetting a pending installer. Existing download/checksum/install algorithms remain in use.

Verification: Android main/module/instrumentation sources compile with UTF-8; Rust check passed before the final queue/status refinements. Final Rust manager tests are running; do not claim them passed. New interaction/recreation tests still need emulator execution. Third-party downloader update integration and its API-2 host dependency remain unfinished, so Task 42 is not complete or release-qualified. No release, household install or original music change was made.
### Task 42 third-party continuation

Added host-owned Windows x64 AMP Downloader release lookup and card update/details/confirmation UI, bounded download progress, exact-tag unique assets, strict SHA-256 receipt and package identity/publisher checks. Existing package validation and permission review remain authoritative; API-2 host integration from PR55 is still needed for current Downloader packages. Changed permissions require review. Registry adoption compares the captured installation under its lock so removal/newer installs/grant changes cannot be overwritten. Completion runs from application logic; verified bytes stay in pending review after installation failure. Original files untouched.

CI f4104af: Windows desktop 625 passed, 1 layout test failed (4px overflow); Android workflows stopped on AppCompatCustomView lint for Task26 fader. Both corrected in the continuation. Android sources compile with UTF-8 after AppCompat fix. Initial third-party Rust check passed; final ownership refinement check pending. Local Rust test execution failed before running tests: Windows error193 launching rustc/cargo-fmt; use CI for execution, do not count compilation as test success. New source tests cover duplicate/cross-tag assets, missing checksums and already-installed versions; emulator and real updater acceptance remain pending. No RC36 published.
## Active Task 40 local Genius increment

Owner asked why Genius was idle/not working; existing source only had queue requirements, no implementation. New isolated feature/genius-local worktree adds a Library selected-song Genius button and local ranking preview: 25/50 songs or up to one hour, Any/Avoid explicit/Clean only, duplicate/alternate-copy exclusion, score explanations, explicit preview and Save as new playlist. It never calls Genius.com, touches tags/preparation, or starts playback on open. Current IDs/path playlist mechanism is reused; Task31 migration remains separate.

Added tests for 25 clean matches, unchanged preparation, duplicate seed/candidate exclusion and opening without queue/audio mutation. Checks pending; local toolchain has intermittent Windows executable errors and CI is authoritative. Remaining Task40: API metadata proposals, LRCLIB cache/timed lyrics, lyric advisory proposals, Android/Remote, save smart snapshot/start Auto DJ and learned feedback. Do not claim full Task40 complete or released.
## Current drafts and evidence

- Task24: PR47, fix/shared-loudness, worktree shared-loudness, source48c367b.
  All five workflows passed. Candidate common-master gain/limiter work has
  substantial automated evidence. Task24 remains open: legacy independent
  AudioTracks/common-master/default migration, physical listening and strict
  short-term loudness acceptance. Ten real transitions were already rendered;
  all peaks passed, four pairs still had musical short-term dips also present
  without the limiter. Do not rerun unchanged or hide the failed criterion
  behind integrated averages. See its existing handoff and private report
  Build/task24-master-limiter/real-music/report.json.
- Task25: PR52, fix/content-advisory, worktree content-advisory, 8caa4f5.
  Android card run47645698736 passed65/65, including the new offline cleanup
  race preserving a later cue/content edit. Android beta, Rust engines and
  owned-master native broadcast and full desktop workflow47645698766 passed. At3ab2937 the same suite had64/65: owned streamed MP3 did not
  reach its500ms marker. e748 adds state/focus/gain diagnostics; it changes no
  production playback behavior or deadline. The timeout did not recur, so its
  cause remains unproven. Failed logcat is in
  Build/task25-policy/android-prune-3ab/test-output/android-card-ui/logcat.txt.
  New8caa4f5 adds captured Library snapshots/CAS to all3structural writers;
  stale review/cue, cross-library andlegacy arrival/precedence tests compile
  and passed read-only review; native68case run47648276498 passed. Local branch
  fix/content-local-review is merged into52, no extra PR. Open: local/offline
  quick marking, coordinated LibraryStore/sidecar and
  RadioOffline writers, durable review outbox, server-live fade/event checks,
  optional licensed local speech proposals. No missing transcript proves Clean.
- Task26: PR53, fix/dj-faders, worktree dj-faders. Source251b58a includes
  vertical desktop faders, round Dislike, two-row cues/in-place sampler bank,
  full-width rack, clipped scrolling titles including waveform captions, and
  Android in-place cue/sampler bank toggles. Full Android/instrumentation
  compile passes. Native toggle assertions still need the current card run.
  Caption redundant-reference Clippy failure is corrected276a4e7.
  Earlier30c1ded workspace unit/strict Linux checks passed and wider workflows
  progressed; no current-source whole gate is yet claimed. Loaded-title/fader
  screenshots at required sizes/scales and equivalent phone mixer faders remain
  open. Android does not have desktop-only stem/private-headphone processing;
  never bind decorative sliders to invented behavior.
- Task28: PR54, fix/manual-mix-info, worktree manual-mix-info, stacked on53.
  Code commits23ecc4e/0ef9a25 plus newer parent merges are the current basis;
  read git HEAD rather than assuming this document names the newest merge.
  Large countdown, sounding-key/tempo fit, guarded phase/phrase counts, section
  energy/curve, centered waveforms, explicit-anchor cue bars and loop markers
  are implemented for qualification. Source scratch guards suppress unreliable
  clock/key/tempo/phase information. Local4manual,2scrolling-title and1cue-bar
  tests passed. Linux678f17f passed615 tests with one jog-layout failure;
  loop-marker, title/cue-bar and long-title-window tests passed.23ecc4e retains
  original rack sizes while removing duplicate short-window captions. Latest
  complete layout/strict gates are pending. Review found stale loop markers on
  denied receiver output;0ef9a25 publishes telemetry on both render paths and
  adds that regression plus nonzero cue origin/pitched-loop coverage. Read-only
  Spec recheck is clean; Linux5b9892b executed all workspace tests successfully, including this regression; the later Clippy borrow error is corrected276a4e7.
  Local latest loop build failed BEFORE execution with Windows compiler-launch
  error193 (Build/task25-policy/loop-marker-tests.log); use exact-source CI,
  do not repeatedly rerun the unchanged failing tool or change security settings.

Every draft has docs/CLAUDE_HANDOFF.md historical receipts. PRs remain drafts.
No household app was launched, upgraded or controlled during this continuation.

## Two-repository owner addition

Task41 now covers AMP Verse AND gitwide-cloud/amp-downloader: AMP owns the
canonical missing playlist rows/placeholders and resolution; downloader shows
its To find card, per-song Copy, row/manual pasted links, Copy all and remove.
A row resolves only after accepted Library handoff; uncertain recording/edit
matches ask for confirmation. Persist/sync identities, preserve order and
repeated occurrences, use events, and never start searches/downloads simply
because AMP sends a list. This is queued, not implemented, and remains after
its shared Library/identity prerequisites.

Downloader source is C:/Users/pfgpe/Downloads/amp downloader. Local doc commits
f8eb54c/f329e69 add docs/TO_FIND_INTEGRATION.md and the client-doc pointer. Local f4d02f6 documents host Library snapshot API integration.
Other project work has published these docs in downloader main3db0637; follow current delivery instructions and retain
private-provider exclusions. Do not stage its unrelated untracked helper files.
AMP queue addition917ee0a is on GitHub. Avoid song_identity::same_song for exact
missing-song matching: those repeat-avoidance aliases deliberately collapse
mix/edit distinctions. Task31 permanent IDs are still a prerequisite.

## Next acceptance and handoff

1. Finish current Windows/Linux and Android gates; investigate failures before
   editing more layout. Preserve assertion bounds and failed evidence.
2. Capture loaded analyzed songs at1280x720,1920x1080,2560x1440 and100–150%
   scaling, with cue/fader/sampler banks and long titles. An empty DJ screenshot
   does not prove these flows. Prefer isolated headless captures, no desktop
   takeover while the owner uses the computer.
3. Finish local/offline review ownership before exposing unsupported quick-mark
   UI. The existing whole-library writer and offline conflict writers can erase
   later fields; a second marking store or whole-preparation save is not a fix.
4. Keep real listening, legacy master topology, twenty-transition musical
   review and10–20 hand-annotated songs explicit. Optional model tasks6–10 need
   pinned artifact/license/frontend/runtime and resource qualification; no
   neural section/bar accuracy is established by heuristic tests.
## Current build continuation

Task26 source0b3c12e passed Windows full build and Linux workspace, Clippy, audio, receiver and update checks in run47650583800. Linux loaded capture failed because the runner had no audio device. Source0645803 supplies a test-only clocked Pulse device and96DPI Xvfb;251b58a merges current Task25 docs. This is a test-environment correction, no production fallback or skipped screenshot. Loaded screenshots remain unqualified until the new run completes.

Task25 source8caa4f5 passed68 Android interactions. Local/offline review and durable coordinated owners remain open. Downloader hostPR55 must adapt LibraryImportActivity to the captured snapshot API when integrated; do not restore the blind write overload.

Integration note: PR55 committed1208ab3 now includes its own online add-on catalog and retained-package install path, beyond the earlier API-2 work. A merge exposed overlapping third_party UI and package borrowing plus CatalogStore changes; aborted cleanly. Reconcile into one catalog/update UI before release, retaining Task42 card actions/background completion/atomic expected-owner checks and both CatalogStore CAS + LibraryNames notifications. Do not overwrite the other chat's active worktree. aa20ae0 regression added for removed/replaced/grant-changed installed ownership. Latest CI47717207773 desktop and47717207860 Android running; no claim of pass.

Genius source follow-up: PR58 localmatching implementation pushed4569368; ranking now one backgroundworker with compact snapshots (no cue/stem/waveform/section copies), resultadoption checks librarygeneration/seed/policy/length, Save-onlypathcloning. Collapsedwindowlibraryreplacement regression fixed; addedstaleAny-vsClean workerresult regression. Pre-worker desktopcheck passed(5m12s); finalcoretests andCI47745513045/43pending. No API/lyrics/AndroidGenius/releaseclaim. C formatter needs D toolchain bin onPATHforrustc_driver DLL; missingDLLcausedsilentexit beforeformat, nowcorrected. Task42PR57 2fb1d20 fixesformatandcase-insensitive native dialoglabel matching (actualtransformedlabel hypothesis stillpendingemulatortest).

Genius evidence: local core genius::tests passed2/2 (compact snapshot parity included), no originals changed. CI4569368 Linux workspace had626app testsPASS/1test-harnessfailure: new egui test discarded unconsumed texture delta. Fixed harness toclear test-onlytextureoutputs, keepingallqueue/preparation/collapsed-state assertions. AddedStoppreview. Finaldesktop/regressionCIpending; noclaimfullTask40ready.
