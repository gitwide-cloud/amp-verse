# AMP Verse continuation — 2026-12-05

## Owner's current order and boundaries

RC35 is published and frozen. Work is source-only, one draft PR per task.
Do not publish another release until the batch is fully verified AND the owner
explicitly approves it. Do not modify music files, cues, playlists or household
installs without asking. Background builds do not authorize device/app takeover.

Continue Task 24, then 25, 26 and remaining Task28. Finish Task6 before the pure
Task0 file split, then Tasks7–10 and27. PartB Tasks31–38 follow engines/tricks,
then LAN, reliability and meeting controls. Task30's genre review contract (draft
PR51, docs only) is now folded into Task37. The single queue is
`docs/AMP_VERSE_IMPROVEMENT_QUEUE.md`; its latest owner revision governs order.


## Task 24 — active draft PR 47

Source: NAS `V:\AMPVerse\Source`, branch `fix/shared-loudness`. Base checkpoint
`8bcbd7879547c35fbd869afbca6f3d3085307c7d` already includes published RC35.
Contrary to the earlier dated handoff, on-load loudness work was committed and
pushed before this turn (4c5c1ad, ee056f7); it is not lost/uncommitted work.

- Core session-only probe measures three bounded excerpts, cancels its actual
  child when dropped, and never writes preparation. Prepared data uses its own
  measurement. Invalid measurements fail explicitly; songs are not substituted.
- Gain belongs to the loaded desktop Source. Pending sources do not consume
  frames; replaced/cancelled sources cannot alter a replacement's gain.
- Server decode/reporting uses the same actual gain decision and basis.
- Measured readiness breaks ties only between equal musical scores. Explicit
  preferred-song requests retain priority.

New Android `TruePeakLimiter` is a floating-point, allocation-free render primitive:
5 ms lookahead, stereo-linked four-phase windowed-sinc detector, -1.5 dB ceiling,
60 ms release, reduction/heavy-limiting counters, explicit reset. It is qualified
in isolation but **not wired into playback yet**. Existing Android master still
saturates PCM16. Do not claim normalization/limiting is active on Android.

## Checks this turn

- Core loudness: five tests passed, including actual child cancellation; two
  explicit fixture-only tests excluded from the ordinary run. Generated FFmpeg
  f12 probe test separately passed, preserving preparation.
- Android owned audio suite: 86 tests passed, including six new limiter tests.
  Independent 16x / 64-tap Blackman reconstruction checks the generated hot signal
  below -1 dBTP (distinct from the limiter's own detector).
- Tests use actual Media3 processors with a fake hardware clock. They do not
  qualify a handset, Android encoder, speakers, or musical quality.
- A subsequent suite run exposed an existing cold-encoder fixture's 500 ms
  scheduling race. It now awaits the preparation gate before rendering, uses
  finally/cancel to release the gate, and retains a bounded overall test timeout.
  Production broadcast code is unchanged. Failed evidence is retained beside
  the final passing suite log, not discarded as an unchanged rerun.
- Desktop mixer: 57 tests passed, 8 explicitly ignored; Source ownership and
  cancellation regressions also separately passed. An initial compiler launch
  failed with Windows error 193 before executing rustc; direct version invocation
  worked and the single-job rebuild completed. Two mistakenly named filters
  selected zero tests and were not counted. The corrected `dj_engine::tests::`
  run is captured in `task24-native/mixer.log` (13.09 s).
- Server rerun initially returned 145 passed, 1 failed, 13 ignored: its Cast
  event/heartbeat test used 2 ms heartbeats and a 100 ms real-time deadline and
  unexpectedly hit that heartbeat deadline under load. Evidence:
  `task24-native/server-before-clock-fix.json`. The session now accepts a monotonic
  clock; production supplies `Instant::now` with unchanged timeout values, while
  this fixture advances time deterministically on receives. A new silent-receiver
  test proves the heartbeat deadline still expires without status polling.
  All 12 Cast tests passed, followed by the complete server suite: 147 passed,
  13 explicitly ignored (17.88 s). A direct test launch initially omitted FFmpeg
  from PATH and failed three media tests; after restoring the same test-only
  tool path used by the build wrapper, all passed. Retained failed fixture log:
  `task24-native/server-missing-ffmpeg.log`; final proof: `task24-native/server.log`.
  Strict server all-target Clippy also passed (`-D warnings`).
- Before the clock-only change, exact-source GitHub engines, Android beta and
  native broadcast gates passed; UI and Windows/Linux were still running.

Evidence is on the NAS: `V:\AMPVerse\Build\task24-owned-pcm\test.log` and
`V:\AMPVerse\Build\task24-limiter`. Release proofs remain separately under
`V:\AMPVerse\Build\rc35-delivery`; do not rebuild, retag or replace RC35.

## Next implementation and risks

1. Bind normalization to each decoder stream/Source, before the first PCM16
   quantization, in legacy and owned playback. A mutable global deck gain can
   race auto-advance. ExoPlayer volume above one clamps and is not a solution.
2. Integrate the floating master limiter with delayed media markers and EOS tail.
   Clearing/seeking/closing one voice must discard its delayed audio without
   discarding another deck. Pause, ownership changes, scratch and fanout need
   parity tests; merely adding 240 to a position is insufficient.
3. Legacy separate AudioTracks are mixed by Android: per-deck limiters cannot
   guarantee master true peaks. Resolve this explicitly, without silently
   switching the user's mixer mode or claiming per-deck protection is master
   protection.
4. Wire shared target setting/UI/sync and actual limiter telemetry into reports.
5. Complete ten real-music transitions with independent short-term LUFS and
   true-peak measurements, then ask for the owner's listening test. Listening
   remains necessary for pumping/level jumps; synthetic tests cannot prove it.

## Genre review

R&B mismatch evidence remains unchanged: Liam Keegan's Only Girl mix, Ante Up
(Robbin Hoodz Theory), and Yeah Look At Me Now (Transition Dirty) have conflicting
DJ-pool tags. Do not rewrite tags or preparation. Task 30 calls for preview,
reasoned flags, Keep/Change/Exclude, reviewed overrides, revision-safe undo, and
an opt-in smart-playlist exclusion policy. Household data remains untouched.

## December 5 Android floating headroom increment — Task 24 remains incomplete
The owned playback sink now runs gapless trim and Sonic rate conversion before EQ, then carries floating PCM into float voice rings. EQ and Player envelopes no longer saturate at an intermediate PCM16 boundary; common master gain/fader is applied before the existing final saturation. Legacy playback and sampler DSP remain unchanged. No user mixer setting was switched.
Tests: 88 Java/actual Media3 checks pass (fake hardware, not a phone). New regressions prove >0 dBFS DSP samples survive until an attenuated master, retired generations cannot publish float PCM, playback position remains correct, and no clipping occurs for the headroom fixture. Existing EOS, pause, resampling, scratch ownership and broadcast checks remain green. Evidence: V:\AMPVerse\Build\task24-float-path\java.log.
Float rings double per-voice sample storage (default stereo half-second ring: 192000 bytes, formerly96000; max24 default voices~4.4MiB); bounds unchanged. EQ now runs at the common48k output rate after Sonic, rather than before time stretching. Real-music listening still needs qualification.
Remaining: immutable per-stream gain binding, legacy gain/limiter topology, common master lookahead with per-voice seek/clear/ownership/marker/tail parity, target setting and telemetry, independent ten-transition music measurements and owner listening. The limiter primitive is still NOT integrated. No release, installed-app changes, or music changes made.
The owner's replacement queue is copied verbatim; Task30 is folded into37. RC35 remains frozen.
Review follow-up: conversion now rejects non-finite values after float scaling as well as before it, preventing extreme input × zero gain from poisoning another voice. Added an invalid/extreme-input mixed-voice regression; final suite89passed7.934s. Standards review found no hard violation and noted producer-loop duplication as a maintenance judgment; spec review found no concrete regression in this increment. Neither review qualifies fullTask24 or handset behavior.

## December 5 — owned Android per-period loudness binding
Implemented immutable StreamLoudness snapshots matching native target/bounds and main-section precedence. Invalid new measurement stays unknown rather than selecting old whole-track data; stale synced-source measurements are not reused. Unknown is preserved as null, with neutral playback gain. No preparation or file writes occur.
Owned StreamAudioRenderer stamps the snapshot into input Format metadata before Media3's onInputFormatChanged, so Media3's timestamped format queue associates gain with decoded output (including PCM bypass), not the UI's current item. Renderer input snapshot is per media period, excludes ad periods, survives adaptive format changes, and clears output cache on seek. PlaybackService uses this renderer only for owned PCM; legacy rendering remains unchanged.
Sink gain changes drain old processors/queued audio through the presentation clock before applying the incoming snapshot; initial gain binds before the first PCM, unknown resets neutral, seek retains the active measurement and clears an uncommitted next gain. Multiplier applies before floating output, independently of fader/manual deck volume.
Qualification:96 actualMedia3/fakehardware tests passed7.961s, including main-section precedence, malformed/unknown/stale metadata, snapshot immutability, gain bounds, old/new tail and seek, plus Media3 timestamp-queue propagation. Complete application sources compile against cached pinned Android/Media3 APIs (UTF8). Initial source compiler invocation used Windows default encoding and failed existing Unicode source; explicitUTF8 fixed the tool invocation; failed log retained. Evidence V:\AMPVerse\Build\task24-stream-gain. These are not real decoder callbacks/device/packagedAPK acceptance.
Standards review: no hard violation, duplicated cross-platform metadata validation noted as adapter-maintenance risk. Spec review: no concrete lifecycle bug; officialMedia3 1.8.1 source confirms timestamped Format propagation. Neither review ran a device test.
Task24 remains incomplete: master limiter integration with delayed markers/tail/owner/clear parity; legacy normalization/master topology; shared target UI/sync (owned snapshot currently default-14); Android unanalyzed-onload probe; actual limiter telemetry and ten real-music transition measurements/listening. Positive gain is in draft source only; do not release before limiter qualification. No release or household/data changes.

## December 5 — owned master limiter, transport parity and measured reports
OwnedAudioOutput now enables a common queued-preview true-peak master. Each non-ended voice retains240decoded frames for five-millisecond lookahead; EOF releases all retained frames. Only actual audible source consumption advances media markers. Peeked frames stay in the SPSC ring, so seek/clear/pause/owner changes can invalidate future audio without discarding another voice. Limited queues of240frames or fewer are rejected rather than deadlocking. Fixed buffers and bounded arithmetic; no render locks, allocations, I/O or callbacks.
Master uses the existing four-phase detector/-1.5dB ceiling. An independent16x/64tap meter caught a +0.45dBTP transient across forced phase changes; added64-sample(1.33ms) raised-cosine transport de-click and kept this failing evidence. The short control tail extends presentation-pending state without adding media time. Tests include full EOS tail, underflow, pause/resume, source clear, ownership, scratch takeover, postlimiter local/fanout equality, reconstructed hot/abrupt-change peaks, and short-EOS de-click timing. These are fakehardware/actualMedia3 tests, not physical listening.
Limiter interval counters and explicit session-wide maximum now reach completed/cancelled transition records and JSON/CSV export. Applied normalization snapshots come from the actual voices, separately marking unknown measurement. Legacy and unavailable owned paths are labeled; legacy output is not claimed master-limited. Counter snapshots use two preallocated banks with AtomicLong versions and volatile payloads, published per render block; report-side copies allocate only outside rendering. Snapshot unavailability/encoding problems are recorded as explicit limiter errors rather than blocking audio or inventing numbers.
Current local suite111passed10.068s; allAndroid application and instrumented-test sources compile. Focus-output finite fixture now explicitly declaresEOS. A cancellationHTTP fixture hit its2second scheduling timeout under concurrent native rebuild; bounded test-only limits became5seconds, production deadlines unchanged. A concurrent-counter fixture initially finished before its reader started; explicit first-publication/release latches fix the test race. Failed evidence retained under Build/task24-master-limiter.
Full GitHub checks at prior ffbad34: AndroidcardUI, Androidbeta, engines and nativebroadcast succeeded; Windowsfulltests/Clippy/build succeeded. Linux fulljob failed only a stale ten-transition gain assertion expecting0dB after onloadprobing now applies~+8dB to the generated-22LUFS sine. Updated it to verify both measured gains within0.15dB and assert no loudness metadata was persisted. The actual ignored native ten-handoff test now passes14.06s locally; ordinary cargo first selected it as ignored and is NOT counted. Source test build took10m34s on NAS. Exact next-head Linux/full gates still required.
Task24 still open: legacy common-master topology, shared configurable target/UI/sync, Android missing-measurement probe, scratch normalization parity, ten real-music transitions and owner/device listening. Owned setting remains opt-in; no household app setting changed, release or music modification performed. Continue work rather than treating this component checkpoint as completion.

## December 5 — scratch normalization parity
Owned vinyl scratch now captures the exact loaded song's immutable normalization before pausing the normal renderer. Session snapshots retain media ID as well as period ID; matching reads one immutable reference, so a decoder replacement cannot swap gain between the identity check and capture. A song whose owned source has not prepared its snapshot is not interrupted. Active scratch normalization is used in mix diagnostics.
The production OwnedScratchPcm helper runs the actual VinylPcm window through floating AudioDsp with that captured gain, then writes float PCM into the same limited master. Deck/fader gain remains separate. Legacy and private-cue AudioTracks are unchanged.114 Media3/fakehardware tests pass9.341s, including the exact scratch worker headroom path and paused/preloaded song identity checks; all app and instrumentation source compiles. Physical scratching/latency still needs device qualification. The new test initially selected Player ownership for a DJ source; correcting the fixture's explicit DJ owner removed that fixture error. UTF8 source compiler caught one newly inserted Windows-encoded quote; fixed to plain ASCII and retained the failed log. No music or installed app changed.


## December 5 - shared library playback target and complete streamed preparation (draft)
Library playback target now has one bounded, versioned ampdj/playback.json contract, default -14 LUFS only when settings are absent and the library exists. Explicit edits use compare-and-swap and library change events. Desktop UI reads/saves off-thread on completion; server routes require existing authority and library identity. Native deck/server decode captures the target without changing playing-source gain. Android local settings and server/offline metadata preserve source ownership; a server target is resolved without reading an unrelated broken phone preference. No library setting was written outside temporary tests.
Updated clients negotiate playback_v2 playlist preparation, receiving loudness, section energy, rhythm and reviewed cues through an explicit bounded allowlist; legacy projection stays six fields. Private worker paths are not exported. Preparation is capped at64KiB per track and16MiB per response incrementally. Offline manifests and playlist synchronization carry the same target.
Local checks so far: all Android app/instrumentation sources compile;34 playlist/stream model tests passed;3 core settings tests passed, including stale-edit preservation, malformed-settings rejection and event classification. Owned mixer suite rerun passed117tests11.09s. Server player-control suite passed9tests0.85s(two generated-audio scenarios remain explicitly ignored in that command). Strict Clippy for amp-core, amp-player and amp-cast(all targets, warnings denied) passed2m25s. Exact-head generated native playback and Linux CI qualification remain required. These are source checks, not installed-device acceptance.
GitHub Linux at0a1f3f4 passed the ten-handoff fixture, then exposed a dislike fixture made entirely of12seconds silence: the new meter correctly rejected it. Changed that playback fixture to a generated440Hz tone; no production silence acceptance was weakened. Exact-head native qualification remains required.
Still open Task24: Android unmeasured-song probing, legacy master topology,10real-music level/peak checks and physical listening. RC35 remains frozen; no release, install, music/preparation change or app takeover.


## December5 - exact-head native playback and offline compatibility correction
At1b3499f, exact-source Windows dislike replacement test passed8.75s and ten AutoMix handoffs passed13.44s; native test build11m14s. GitHub Windows/Linux workspace tests, strictClippy and integrated playback/transition checks passed. Android beta, engines and nativebroadcast passed; full packaging remains in progress. AndroidcardUI caught CatalogDeviceTest legacy offline catalogs without source: new items() assumed source existed. Fixed by an explicit legacy-format default(-14) only when source is absent; malformed present source/settings still reject. Added pure and actual-catalog instrumentation checks for old default/custom source target. No error was hidden by a generic fallback. Four pure target tests passed; full app/instrument compilation and updated catalog-device test compilation passed. Targeted catalog compilation initially exceeded its128MiB compiler heap;256MiB passed, failure log retained. Emulator gate remains required. No release or install.


## December 5 - Task25 separate worktree started
Source-only worktree V:/AMPVerse/Worktrees/content-advisory, branch fix/content-advisory, based on Task24 commit1b3499f. Do not mix its edits into PR47. Initial core work adds bracketed title/basename advisory proposals, preserving conflicting labels for review; ordinary song/folder words never classify audio. Field-specific review loads fresh preparation, rejects changed source/advisory baselines and uses existing revision-checked save, preserving unrelated cues/analysis. All11 advisory tests passed0.39s, including attached-source ownership and fresh embedded-tag preservation. A specification review caught virtual attached paths being loaded directly; resolving actual source audio fixed it and the new regression test passed. Existing desktop preparation review now displays name-based suggestions; choices change only its draft until explicit Save. Strict desktop/core Clippy(all targets, warnings denied) passed3m16s; preparer format check passed. Deck/library bulk marking, Android/Remote, content policy and optional speech analysis remain pending. No household data was changed. Next: run these core tests after native build, fix any failures, then wire asynchronous deck/library review and versioned playlist policies across clients.


## December5 - Task25 desktop deck quick marking (draft increment)
Content menu next to deck Dislike can explicitly mark Explicit/Clean/Unknown using a single off-thread guarded review. eframe logic consumes completion and patches only advisory in matching cached tracks/snapshots. Current gain, cues and preparation stay intact. Existing Clean-filter AutoMix can request the next mix only when the matching active deck is actually playing; paused completion must not start audio. Full content policy/preload revalidation remains open before Task25 release acceptance.
Specification review found same-path replacement vulnerability when source hashes are absent. Completion now captures existing RemoteIntent(engine identity/generation, app intent, owner) for each deck and library_generation; loaded patches/transport require unchanged intent. No-hash library cache updates also require an unchanged matching loaded source. Reviewer verified fix. Added regression tests for paused marking, stale same-path replacement and cue/loudness snapshot preservation; all compile under strictClippy, actual execution pending CI. No complete Track is cloned during card rendering; clone occurs only on explicit choice. Completion state holds one boxed payload, no render-thread file I/O.
Final exact-source desktop all-target strictClippy passed55.86s with a task-private launcher using the existing mapped V: target instead of long UNC paths. Earlier compiler launch failed with Win32193 before execution at28,901UTF16 units; shortening paths kept the same NAS output files and succeeded. This is a build-environment mitigation, not an app fallback. Source-only draft PR52 remains in progress; no release/install/library modification.

## December5 - staged content admission and compact deck badge
Task25 correction: content badge is now compact E/C/? with full tooltip, preserving the original640x900 responsive layout. Existing Clean-playlist rules are rechecked against both staged preparation and the current catalog before preload reuse/armed handoff. A rejected candidate stops staging and keeps the sounding deck; no Dislike exclusion, playlist edit or audio/preparation write is invented. Broader advisory presets/mobile/bulk remain open.
Exact source qualification: four deck state tests passed1.61s; responsive layout passed7.41s; strict amp-player all-target Clippy passed1m36s. Broad player tests with Python/FFmpeg passed603 with one fixture-toolchain failure and76ignored; that remaining third-party fixture separately passed5.07s with the required Rust/MSVC environment. Do not describe this as a single604-green suite. Evidence Build/task24-master-limiter/task25-{deck-tests,layout-pipe-test,strict-standard-entry,all-player-tests,third-party-toolchain-test}.log. Independent spec/standards reviews found no defects. No release, install or music change.
## December5 - Linux qualification dependency repair
At94c8411 AndroidcardUI now passes the legacy/custom offline-target cases; Androidbeta/nativebroadcast also pass. Linux engine qualification failed before application tests because forced archive.ubuntu.com/security.ubuntu.com HTTPS downloads stalled; one specific-job retry also failed with apt100. Failed job IDs145893835709 and145899746613 retained as evidence. No additional blind retries.
Removed the temporary hardcoded apt-source override in build, engines, library-workflows and server-google-cast workflows. They now use each runner's configured signed package sources. Package lists, signature verification, existing step limits, bounded retries and all qualification tests remain unchanged; added HTTP acquisition timeout matching HTTPS. Allfour workflow YAML documents parse. Independent specification and standards reviews found no skipped/weakened gates. Remote execution must verify connectivity; no app behavior or release changed.


## December5 - verified volume checkpoint and Android meter foundation
Allfive GitHub qualification workflows pass at9eafc7a: fullWindows/Linux builds, engine qualification, Androidbeta, AndroidcardUI and owned-master broadcast. Removing the hardcoded Ubuntu mirror restored Linux qualification without removing tests. RC35 remains frozen.
New PcmLoudness is a bounded48k mono/stereo BS1770K-weighted and gated measurement(max30seconds,400ms windows/100ms hops), not a true-peak meter. Unsupported formats/nonfinite input reject; insufficient/silent data stays unmeasurable. FourJava8-target tests pass, and independent FFmpeg comparison on five measurable generated cases differs by at most0.054LU; silence staysunmeasurable while FFmpeg reports its-70floor. Source receipts/rawfixture hashes under Build/task24-master-limiter/pcm-loudness-tool-check. Both independent reviews found no defects.
Reusable tools/check_android_loudness.py runs the actual productionJava source against generatedPCM and FFmpeg, with a source-hashed receipt. Engine CI now runs it with JDK17 onWindows/Linux. The ownedPCM qualification list also includes the meter tests. No audio output or music-library access is used.
This is measurement foundation only: decoder/resampling, cancellation/scheduling and adopting the result before Androidload remain pending. Legacy/common-master topology, physicaldevice/listening and ten real-music level/peak transitions remain open. Do not claim Task24 complete or ship.

## December5 - Task25 portable playlist content choices
Any/Avoid explicit/Clean only are one view over existing portable filters, not a second serializedsetting. New AvoidExplicit flag skips Explicit while retaining Unknown; known-clean/manual-Unknown semantics remain conservative inRust andAndroid. Negative/custom content filters stay labeledCustom until an explicit choice. Unrelated filters stay unchanged.
Desktop and phone editors expose the choice; newly created smartplaylists defaultAvoidExplicit only during explicitcreation, leaving all existing playlists untouched. Purpose-specificpresets, Unknowncounts, bulk/mobile/Remote marking, optionalSTT proposals remain open. Existing native deck/stagedadmission checks cover the newflag throughsharedallows_content.
AvoidExplicit requiresSettings/syncdocument5 andportableexport6; older declarations reject. Server advertisesmax5. Phone retains draftsblocked against olderservers, releases them on supportedcapabilityupdates and rejects downgradedackswithoutdiscardingpendingoperations. Rule-schema ownership moved fromcategoryhelper intoPhoneSmartRules(no duplicatewrapper); Androidpolicy uses named constants. Sharedfieldcontract updated.
Qualification:238coreunitspass9.64s(2ignored);13focusedadvisory tests pass; Rust/Android fieldcontract passes;50Android classification/rule/draft/sync tests pass1.392s; completeapp/instrumentationsourcescompileUTF8; strictClippy amp-core/amp-player/amp-cast alltargets -Dwarnings passes3m03s. InitialClippy caught testmoduleordering, corrected withoutallowances. FirstRust launchfailedWin32193 beforeexecution; directcompiler/version and identicalbuildenvironmentvalidation passed before boundedfollowup. Initial standaloneJSONtestclasspath selectedAndroidstubs; corrected toexistingrealJSON modelclasspath; failuresretained underBuild/task25-policy.
Independent spec/standards reviewers found no actionable defects; ownership/naming suggestions addressed. These are source/draft changes, not published or installed. RC35 remains frozen. Newpolicy's exactGitHub/platform/runtime gates remain required before release.
## December5 - silent decoder PCM adaptation
LoudnessProbePcm resamples mono/stereo PCM16 with the actual pinned Media3 Sonic processor to48k before the BS1770 meter, preserving channel weighting. LoudnessProbeSink implements a silent decoder target with explicit EOS/flush/reset/release; it creates no AudioTrack and does not touch Player/DJ buses. Both share one excerpt's bounded measurement, with no source writes.
Independent reviews found an initial resampler allocation/work bound depended on decoder buffer size. Fixed by queuing at most2048sourceframes at a time, draining immediately and stopping at the excerpt cap; unused bytes are consumed without resampling. Added20second8k-stereo input/400ms cap regression. Both reviewers confirmed resolved. Sonic EOS at rational rates can round by one frame; the test explicitly permits that single frame, not timing drift.
Eight adapter/sink tests pass; full actualMedia3/fakehardware suite passes130tests9.812s after compilation against pinned Android/Media3 APIs. Evidence Build/task24-master-limiter/probe-all-test.log and probe-{pcm,all}-compile.args. The qualification script includes these cases for CI. No handset or actual codec acceptance is claimed.
Next: job lifecycle/selected-source decode, deadline/cancellation and source-bound gain adoption before load. This increment is not wired to playback. Legacy shared-master topology and10real-music/device listening remain open. RC35 frozen; no installed app/music/preparation/settings changed.

## December5 - source decode job (not adopted by playback yet)
LoudnessProbeJob owns one silent Media3 decoder at a time on its supplied handler. Duration comes from timeline events; unknown progressive duration waits for another event under the same eight-second deadline. It rejects live/dynamic sources, applies native20/50/80percent cue-region excerpts(max10seconds each), resamples through the new sink and returns only the loudest measured LUFS. Short clips explicitly return no automatic measurement. Cancellation closes first, removes deadline and releases the player; stale excerpt callbacks cannot advance a later excerpt. Caller serialization/source-release cancellation and playback adoption remain required.
Source access uses existing StationMediaSourceFactory, including private-library authority; no new credential/redirect path. Decoder buffer target2MiB,500-1000ms; video renderers absent, no audio hardware or focus requested. Both independent reviews found no concrete defect. All app/instrumentation sources compile against pinned APIs(UTF8);2plan tests pass. Initial compile reused a Windows-1252 argument file and failed existing Unicode source; explicitUTF8 command passed, no source text was converted.
New LoudnessProbeDeviceTest uses only a generated12second cache WAV and real extractor/codec; registered in the native emulator workflow. Emulator runtime result is pending, and the job is deliberately not wired into household playback. Task24 remains incomplete. No release/install/music/preparation/settings change.

## December5 - owned playback adopts source-bound load measurement (draft)
Opt-in owned Player/DJ playback now uses one service-owned LoudnessProbeQueue before eligible finite audio sources expose a playback timeline. Capacity is acquired before handler posting(max7retained requests), only one decoder runs, source release cancels its request, and service shutdown closes the queue. Preview/privatecue/legacy and radio/live sources retain their existing paths; no household setting was enabled. Probe decoding calls the unwrapped source factory, preserving existing protected-library access, while child playback reuses the configured factory without recursive probing.
The wrapper respects the intersection of saved cues and MediaItem clipping, probes duration on the full source, and carries ephemeral measuredLUFS plus a frozen target into the child timeline. StreamLoudness uses the result before its existing immutable period/format binding. Nothing is persisted to files/preparation. Invalid existing loudness fails explicitly rather than inventing a replacement.
Spec review caught locally frozen targets being mistaken for server authority on reusedMediaItems. Fixed with a transient-local marker: new sources clear local freezes and prior measurements, retaining genuine server-library targets. Regression is in the emulator fixture. Child creation exceptions become source errors. Both review axes confirmed the identified target issue resolved; final source/app/instrument compile passedUTF8, and the130actualMedia3/fakehardware checks passed9.723s. Two excerpt-plan tests separately pass.
At432a53f the native emulator compile and actual codec test step pass; job is uploading artifacts. This proves the standalone silent job, NOT this newer source-adoption change. Expanded device checks cover measured source timeline/target ownership and malformed preparation rejection; exact new-head emulator result remains required. Physical listening, ten real-music transitions and legacy common-master topology remain open. RC35 frozen, source-only draft PR47.

## December5 - first integrated runtime failure and real-music measurements
615855f native emulator job145924417943 failed sourceTimelinePublishesOnlyItsMeasuredTarget at12seconds. The standalone local codec, reused-target, malformed-preparation and existing broadcast/settings/external-audio tests passed(10of11). Logs show duration-player release then first-excerpt player lasting until the8secondjob deadline; exact stalled state is not yet known. Retained artifact15967210499/ZIP/logcat under Build/task24-master-limiter/source-adoption-failure. Do not retry unchanged or claim adoptionqualified.
Added diagnostic frame counts and deadline state/position/play/suppression/range; fixture now reads the source's error after the same unchanged12second assertion wait. No deadline extension, skippedtest or playback fallback. Final Androidapp/instrumentation compile passes. Next inspect the diagnostic run and correct cause.
Read-only real-music qualification:11NAS source MP3s, three10second excerpts each,10controlled equal-power transitions through actual OwnedPcmMixer/OwnedMasterLimiter. Independent FFmpeg16x reconstruction peaks allbelow-1dBTP(worst-1.474203); integrated transition LUFS-14.3..-13.9. Fourtransitions fail strict short-term3second +/-1LU:1,2,5,6(minima-15.7,-16.1,-15.6,-15.9). Overall means are not a substitute for this failed acceptance. Investigate source dynamics versus blend contribution before changing gain behavior; no AGC invented. Subjective listening NOT performed.
Private evidence Build/task24-master-limiter/real-music/report.json contains hashes, original-size/mtime/hash verification(all11unchanged), generated fixture/production hashes, limiterstats, meters and10private WAVrenders. Corpus selection excluded shortclips; initial invalidshortinput and JSON-stub harness failures retained. No originalaudio, tags, cues or preparation changed; no test audio/private filenames uploaded to GitHub. StillTask24OPEN, RC35frozen.

## December5 - fader continuity correction and final local volume render
The real-music unlimited reference exposed avoidable waveform changes even when limiter reduction was0dB: weighted-preview equality treated every ordinary fader step like a seek and held the last sample for64frames. Added a tone regression that failed with0.02587RMS phase error before correction.
OwnedPcmMixer now proves continuity using fixed per-voice identity/buffer/expected-read/covered-preview metadata; known gain-only changes remain in the existing240frame/5ms limiter FIFO, with source clocks unchanged. Real transport/owner/voice/generation changes retain the existing exact comparison/reset/declick. No render allocations, locks or I/O. Spec review caught an initial underflow loophole that could emit retained audio without consuming it; current/prior underfilled non-ended blocks now force the original comparison. Regression verifies no-refill silence/source clock, then the correct retained/refilled sample order. Both review findings resolved.
Limiter counters now follow actually emitted delayed audio, so a gain mute cannot hide its limited tail. Added exact240frame telemetry check plus phase/5ms-control timing and rapid16frame gain-step independent16x peak tests. Full134actualMedia3/fakehardware tests pass9.471s; complete application/instrumentation source compilesUTF8. Exact new-head CI remains required.
Final source-hashed/private-bytecode-hashed10real-music rerender: all11 originalMP3s unchanged; all10true peaks pass(worst-1.474203dBTP), integratedLUFS-14.4..-13.9. Strict3second +/-1LU still fails pairs1,2,5,6; the limiter-free reference has similar musical dips. Unnecessary attenuation for pairs1/2 falls to0LU after the fix; pair5 retains up to0.9LU of actual limiting. No claim of complete volume/listening acceptance. Evidence Build/task24-master-limiter/real-music/report.json, privateWAVs and before-fader-fix report; sources/audio not uploaded.
7801c87 diagnostic native emulator, AndroidcardUI/beta and engine workflows pass. Its earlier615855f excerpt timeout did not reproduce, without a deadline change; root cause remains unproven/intermittent, not fixed by a fallback. Keep that risk, physicalphone/listening and legacy common-master topology open. RC35 stays frozen.

## December5 - excerpt readiness deadlock diagnosed and corrected
At8d13459 native job145932693772 reproduced the timeout in both standalone and gated fixtures. Diagnostics: BUFFERING(state2), position0, playtrue, suppression0, but119999or81599frames already measured; first/second4secondexcerpts exceeded the loader's1second window. The silent sink always reported hasPendingData=false, so Media3 could lose renderer readiness after draining available input while its playback clock stayed0. This explains the intermittent schedule-dependent stall; no decoder error or alternate source was involved.
Analysis sink now advertises virtual pending after successful NONEMPTY decoded PCM and until EOS/completion. Its clock is still actual decoded timestamps, not a wall-clock invention; silence and Sonic startup input count, emptybuffers do not. Flush/reset/release clear readiness. The8secondjob deadline and12secondfixture wait are unchanged. Independent contract review confirms this matches Media3 readiness behavior; exactruntime CI must still prove the fix.
135actualMedia3/fakehardware tests pass9.211s, including pending/empty/silent input/EOS/flush regression. Full app/instrumentation source compilesUTF8. Added silent12second WAV job fixture requiring explicit unmeasurable completion instead of timeout. Standalone codec fixture now uses a48,397byte synthetic test-only MP3(independent-15.5LUFS); WAVstillcovers sourcegating. Generation/hash/reference are documented beside the test asset; no user audio is committed and productionAPK gains no test asset.
Task24 remains open for exactnewhead runtime, strictshortterm real-music/listening acceptance and legacy common-master topology. No deadline increase, skipped assertion, polling or playback fallback was added. RC35 frozen; household unchanged.


## December5 - Remote content marking continuation (source candidate)
Task24 exact48c367b now passes all five GitHub workflows: native Android broadcast/codec, card UI, Android beta, Rust engines, complete Windows/Linux build verification. This does not close physical listening, legacy common-master topology, or the four strict short-term real-music failures already recorded.
Task25 Remote adds selected-deck Clean/Explicit/Unknown actions via existing command transport and metadata-only background review. Commands carry a token bound to control session, physical deck, library/load intent, owning root/path, audio fingerprint and current manual advisory; delayed dialog taps are rejected after those change. No token is offered for fingerprintless/unanalysed songs: a path alone cannot detect external replacement. Existing review verifies fingerprint and revision off-thread, preserves cues and audio, and applies completion only to matching loaded sources. Busy and worker-start failures are returned instead of reporting a successful save. HTTP acceptance means queued, not persisted; completion/status uses existing events.
Full Android production/instrumentation source compilation passes; 50 existing content/sync contract tests pass1.774s. Strict amp-player all-target Clippy passed before the final fingerprint guard; focused native tests/final exact-source qualification pending. Read-only standards review clean; spec review found fingerprintless risk, now blocked. Broader Task25 bulk marking, own-phone/streamed-library marking, use presets, Unknown counts and optional local speech proposals remain open. No release, household install, music, playlist or saved-preparation mutation performed.

Prior Task25 e4cf44f also now passes all five GitHub workflows. Final independent spec review confirms fingerprintless Remote risk resolved; no further actionable findings. Current Remote candidate still requires focused native test and final Clippy receipts.

Remote focused desktop regression:6/6 pass in1.20s after7m31s native compile/link; includes actual command deserialization, tokenless rejection, deck/intent/root/manual/session identity changes and existing stale completion/on-air/paused protections. Existing browser Remote suite6/6 pass574ms, including push-only behavior and credentials. Full Android compile final passes. Exact-source strict check is running; no physical phone UI claim.

Final Remote exact-source strict amp-player all-target Clippy passes (-D warnings),1m13s. Ready for source-only draft PR52 push; all larger Task25 scope remains open.


## December5 - Library batch marking candidate and formatting gate
Remote b587536 pushed to PR52; local strict/native/Java/browser receipts above passed, but GitHub Windows/Linux jobs stopped at cargo fmt because the new MarkContent match arm needed multiline formatting. Corrected separately in073f5b2, pushed; exact-head CI pending. No unchanged rerun or skipped gate.
Uncommitted Task25 next delta: Library Mark content menu for checked songs or whole selected folder, Clean/Explicit/Unknown, using same single off-thread worker and field-specific review. Baselines/results retain only source fingerprint and manual advisory, not waveforms/analysis; batch catalog application uses one path map/pass, then existing loaded-source guards. Failed files report counts and first reason; on-air transition warnings remain visible. No recurring scans for menu counts; selection enumerated only on action.
Independent spec review caught one-song unanalysed stale-cache risk: all new worker marking now refuses fingerprintless songs before any save (menu says analyse first). This is an explicit limitation until a safe pre-analysis identity workflow exists. Existing core metadata review API is unchanged. Temp-library test covers two fingerprinted songs and one refused unanalysed song, preserves source bytes/manual cue-in, and verifies cache matches saved classification. Focused test build running; strict all-target Clippy passes1m03s. Bulk source not committed/pushed yet. No original music, cues, playlists or installed apps touched.

Library batch final local receipts:7/7 deck-advisory tests pass2.23s after4m28s compile/link, including actual temporary source bytes/cue preservation/cache update/two verified successes/one unanalysed refusal. Full workspace cargo fmt --all --check passes; strict amp-player all-targets passes1m03s. Spec review confirms stale-display/warning findings resolved. Source ready for draft PR52; household unchanged. Bulk UI is not physically inspected and large-folder completion latency remains to qualify before Task25 closure.


## December5 - progressive bulk follow-up candidate
Library batch marking a71787a pushed. Next uncommitted improvement replaces all-results-at-end with a16-item synchronous channel and max16 UI completions per actual repaint. Worker sends/closure request repaint; full drains request another frame; empty drains wait for worker events (no timer/status polling). One worker and bounded compact results; active song sorted first off-thread for early content-policy handoff. Busy state retained until total/disconnect; cumulative failures/first reason/transition warnings survive partial drains. Lost worker/disconnection reports remaining unmarked songs.
Performance review found per-repaint whole-catalog scans; fixed with one launch-captured path/index map, root/generation/path/hash guards, and batch helper update_catalog=false to avoid indirect scans. Both reviewers confirm correctness/performance findings resolved. Added two-step progress/busy/warning test and adjusted actual-library test to consume events while worker runs. Latest index change happened during prior test compilation: current running test receipt must NOT be treated as exact latest-source coverage; rerun focused tests and strict checks after it ends before committing. No release/install/user library changes.

Progressive exact final source:8/8 advisory tests pass3.96s after4m21s build; strict all-target player check passes1m08s; workspace formatting passes. First strict launch failed WinError193 before cargo-clippy execution; retained progressive-index-final-strict.log. Direct same-environment cargo-clippy --version succeeds before bounded follow-up check; intermittent local process-launch risk remains unproven, not claimed fixed. Reviewers confirm final source path-index update removes all per-frame catalog scans and loaded-helper indirect scans. Four a71787a GitHub workflows pass; full build still running at last check. Progressive candidate ready to push source-only; no physical UI/large-corpus completion-time claim.


## December5 - browser Remote content marking candidate
Progressive Library source53e424b pushed to PR52. Browser Remote adds a native accessible dialog with physical loaded-deck choice and Clean/Explicit/Unknown. It captures displayed title/token at open; incoming events never retarget that open selection. Cancel/Escape/disconnect clear pending choice; host tokens still reject changed songs. Business command rejection preserves the live subscription; transport/reply-identity failure still disconnects. Existing events show actual host Saving/Marked/error status; HTTP acceptance is not reported as persisted. No polling or playback commands added.
Seven direct shipped-script Node tests pass421ms, covering stale-tap rejection without reconnect and cancellation with no command. Both independent reviews clean. Headless isolated Chrome layout/action qualification at390x844,1280x720,844x390,320x568: dialog within viewport,96x48 marking buttons, correct a3/Explicit/captured token, source completion reflected, zero page errors. Actual screenshot inspection confirms long title wraps. Evidence/source hashes and private screenshots: Build/ui-validation/remote-content-report.json and remote-content-*.png. Fixture host replies were simulated; not a physical phone/server/audio test. Pinned Playwright-core1.56.1 installed only in NAS Build/ui-validation; no global/repo dependency or household profile change. Exact final markup (added adjacent unavailable explanation) needs final direct-script/layout rerun before push. No release/install/music changes.

Browser final exact markup/script rerun passes7 Node tests442ms and all four isolated Chrome viewports/actions; source hashes refreshed in report. Ready for source-only draft push.


## December5 - explicit content presets candidate
Browser Remote41aa314 pushed. Uncommitted presets: Meeting/Walk-In/Recognition/Background/Everyday apply AvoidExplicit; Party applies Any. Explicit menu/dialog action changes draft filters only, preserving unrelated rules and leaving saved playlists unchanged until Save. No second purpose setting/schema/default migration. Rust/Android tables share fixture tests; Android uses paired name/policy values rather than positional Party-last behavior.
14 Rust advisory tests pass0.47s after2m29s compile; full Android source compiles and51 policy/sync tests pass1.429s. Both reviewers clean except positional-mapping nit, fixed before final Java compile/test. Three-package all-target strict check + workspace format running; no native compiler parallelism. New fixture must be included when committing: crates/amp-core/tests/fixtures/content_presets.json.
Own-phone marking investigation (NOT implemented): LibraryStore.read prioritizes per-track CatalogStore record tracks/<filename>.json over library-entry preparation; content-URI local tracks instead embed preparation in the library record. Offline album roots have separate catalog.ampdb files. CatalogStore.put replaces whole records; a new field review must use a fresh SQLite transaction/revision guard and actual audio identity, preserving concurrent cues. Avoid whole-library stale write or another parallel advisory authority. Current loaded MediaItems also need metadata adoption without reloading decoder/transport; do not assume replaceMediaItem is inaudible. Server/private streamed tracks need an explicit field-review endpoint, not blind whole-preparation upload. Remaining server UI/own-phone/streamed-library marking and optional local speech work are still open.

Preset final strict amp-core/amp-player/amp-cast all-target check passes2m10s (-D warnings); full workspace formatting passes. Ready to push source-only; no physical editor interaction claim.


## December5 - server field-only review candidate
Presets a9f9c1d pushed to PR52. Uncommitted server child player_control/content_review.rs adds POST/api/library/content, advertised capability content_review:1; API contract docs/CONTENT_REVIEW_API.md. Strict8KiB typed request, existing auth, selected+mounted library identity, portable indexed path, expected source fingerprint and raw prior advisory only. Explicit absent-vs-null map. One process-wide try-acquire semaphore; catalog lookup, source verification and field-only revision-guarded save run in blocking worker. Rejects unrelated expected fields/whole-preparation uploads. Returns current preparation+revision after save; no playback commands/selection/generation changes.
Spec review clean. Standards review found catalog lookup on async thread before permit; moved inside permitted worker. Initial type conversion compile failure retained server-content-review-tests.log; corrected Option receipt. First runtime fixture failed because its simulated concurrent cue editor used legacy blind save; production correctly rejected that. Fixture now reloads and uses guarded save, without weakening production. Exact final route matrix passes1test0.58s after4m07s build: auth/library/path/body/field restrictions, fresh cue preservation, unchanged audio, stale/changed/unanalysed rejection, null-vs-absent repair and station generation/selection unchanged. Evidence Build/task25-policy/server-content-review-guarded-fixture-tests.log. Strict+format running; no phone UI/server live-station fade integration claimed.
Next mobile seam: LibraryStore prioritizes owning tracks/<filename>.json over library-entry prep; offline albums have separate SQLite catalogs. Need field-level transactional edit and audio identity, not LibraryStore.write of a stale whole list. Loaded MediaItems need safe metadata adoption without decoder/probe/clock reset. LoudnessMediaSource currently has no canUpdateMediaItem/updateMediaItem override, so do not assume ExoPlayer.replaceMediaItem is seamless. Reuse the existing private source Binding/credentials; do not route Library edits through Cast discovery. Server endpoint alone is only a prerequisite. No release/install/household data changes.

Server field-review final strict amp-cast all-targets passes1m07s (-D warnings); full workspace format passes. Endpoint source ready for draft push. Catalog metadata commits refresh future request snapshots; existing running Radio workers intentionally retain old Cast snapshots, so fresh content admission at decode/current-live policy handling remains a Task25 integration item. Do not claim this metadata API alone fades a running server station. Phone storage/decoder adoption and optional speech proposals remain open.


## December5 - fresh server candidate admission candidate
Server field review1c22eb7 pushed. Uncommitted radio.rs guard reuses the freshly loaded preparation (moved into temporary Track, no analysis clone/additional I/O), checks existing content rules before cue/rate/normalization/decoder startup, then moves preparation onward. This blocks an old immutable Cast catalog from admitting a now-Explicit candidate at decode time. Actual temp-file regression passes1test0.60s after4m29s build for AvoidExplicit and Clean-only; saved prep/audio unchanged. Both reviewers clean. Strict+format running.
Not complete final admission: an already-decoded/preloaded candidate can still change after this guard; current-live fade/event handling remains open. Existing candidate-error behavior has a16-attempt bound; requests do not silently substitute, and exhausted preparation ends after outgoing tail. Do not claim this closes every running-station path. Evidence Build/task25-policy/server-fresh-admission-tests.log.

Fresh candidate admission final strict amp-cast all-target check passes1m03s; workspace formatting passes. Ready for source-only draft push. No current-live or predecoded-revocation claim.

## December5 - Android content-only source adoption
Fresh Radio admission f9d61e7 pushed. Android AdvisoryMediaItem permits only a canonical manual content label to change: source/clipping/configuration, metadata, cues, gain, target and other preparation remain identical. LoudnessMediaSource delegates an in-place update only after its prepared child accepts it; no new probe, decoder or transport operation. This helper is not persistence or identity authority; caller revision/source checks and phone review wiring remain open.
Exact all-source plus instrumentation Java compilation passes; 55 host policy/sync/JSON tests pass0.908s. Four new tests cover field preservation, legacy/root precedence, numerical comparison and invalid/unrelated changes. Independent spec/standards review clean. New emulator fixture checks a playing real MP3 keeps one source, the same period and frozen gain/target across a content update; compiled but NOT RUN at this checkpoint. Evidence Build/task25-policy/advisory-metadata-final-compile.log and advisory-metadata-contracts-test.log. Pinned Media3 1.8.1 bytecode confirms the standard in-place update path; no custom timeline wrapper added. No physical playback or phone data changes, release or installed update.

## December5 - streamed phone field-review client
Android content-only source adoption6182ff1 pushed; native continuity fixture still running on GitHub at this checkpoint. New ContentReviewProtocol validates selected server/library capability, indexed portable path, prepared audio hash and previous raw root advisory (absent/null/Unknown preserved); request bound8192bytes. CastClient.reviewContent verifies host once, posts once with Library identity headers and validates committed response identity/hash/marking/revision copies. Returns ONLY confirmed marking, not replacement preparation, avoiding cue/gain adoption. No retry/discovery/playback command/whole-record fallback. Synchronous API requires an off-thread caller; own-phone UI, safe ready-source adoption and local/offline owner edits remain unwired.
All Android app/module/instrumentation source compiles with explicit UTF8; first local attempt omitted encoding and failed on existing non-CP1252 UI text, retained log. Exact65 host contracts pass1.603s, including actual loopback HTTP identity/one-post test and refusal before POST for unsupported/changed hosts. Both read-only reviews clean. Evidence Build/task25-policy/content-review-client-compile-utf8.log and content-review-client-contracts.log. No household data/install/audio changes.

## December5 - native Android receipt and preloaded guard candidate
Android source6182ff1 native workflow47617694556/job145981483106 passes all13 instrumentation tests59.151s, including contentUpdateRetainsPlayingPeriodAndFrozenGain. Tested PR merge526e61ff92ae98f7888e0d3454669f384c03dfcb (6182ff1 into48c367b); isolated receiver encoded169344bytes, decoded7.056s, RMS1591.60. Emulator/adb-reverse only, no physical speaker or LAN-latency claim. Streamed field-review client1412061 pushed;65 local hostcontracts and full Android compilation pass.
Uncommitted next guard rechecks an already-decoded candidate before crossfade, only when content filters exist. Standards review caught an unbounded NAS wait; fixed with1s timeout, a single try-acquire permit kept inside the worker even after timeout, and a2s outgoing-audio lead while checking. Failure finishes available outgoing tail and reports stationerror; no request substitution. No per-frame/polling reads, no cue/gain replacement or file writes. Regression includes a blocked worker pool timeout/busy/cleanup test. Initial test compile predates this fix: do not claim it qualifies finalsource; rerun finalformat/tests/strictchecks. Current-live subscription/fade, post-check→audible race, own-phone storage/UI and optional detection remain open.

## December5 - optional Android module compile correction
GitHub1412061 failed allthree Android build gates before runtime: optional amp-cast/amp-remote source subsets include CastClient but not app-only ContentReviewProtocol. The combined local compile did not exercise those boundaries. Correction moves save orchestration into ContentReviewProtocol (app layer); CastClient retains only generic JSON POST transport and Library headers, with no reference to app-only review classes. Preserve failed run47618265580/job145983269024 as evidence; do not rerun unchanged or add the entire app dependency graph to optional modules. Local corrected-source compile/65contracts running; exact-head GitHub module gates still required.

Corrected-layer source compiles across combined Android inputs and all65 host contracts pass7.619s. Optional-module GitHub build gates remain required; fix ready for source-only push. Radio guard is still uncommitted and awaiting final-source test/strict receipts.

Preloaded final-source qualification status: initial pre-fix test completed after8m46s and failed because the fixture edited legacy metadata without a read snapshot; production refusal retained. Fixture now reloads current preparation+revision for each simulated marking and uses save_if_unchanged, without weakening production. Final formatting passes. The final local test was queued behind another existing cargo check sharing the NAS target directory; cancelled only our waiting test (PID9780), leaving that other build untouched. Final-source test and strict lint are therefore PENDING, not passed. Push this source-only draft for isolated Windows/Linux CI (workspace tests include the deadline/busy regression), and inspect exact-head results before any completion claim. Both independent code reviews accepted the bounded fix; <1s outgoing lead can still be shorter than the bounded check, and current-live/post-check race remains open.

## December5 - shared JSON comparison cleanup
While tracing offline review ownership, found existing SyncMerge.same converted every numeric value to double, collapsing distinct revision counters above2^53 and losing conflict reports. Reuse that comparator for content patches/receipts instead of maintaining a second JSON comparator; upgrade its numeric comparison to exact BigDecimal and bound nested comparisons to64levels. Same1/1.0 semantics preserved. Actual three-way merge regression retains phone value and reports different remote largecounter;70levelcomparison fails closed. Both reviews clean; all Android sources/instrumentation compile and67 host contracts pass4.283s. Evidence Build/task25-policy/shared-json-comparison-compile.log and shared-json-comparison-tests.log. No I/O, retry, queue, per-frame hook or schema change introduced.
Offline ownership clarification: LibraryOffline and RadioOffline load preparation inside owning offline-playlist items (RadioOffline.items); do not assume all downloads use LibraryStore.item track records. OfflineSongMetadata already preserves remote_preparation/revision three-way baselines, while PhoneCues stores intentional local cue edits. Phone marking must integrate those owners and synchronization instead of adding a parallel hidden label cache. Local content-URI Library entries and managed track records remain distinct paths. No household records changed.

0c46b14 isolated CI receipt: Linux engine workflow47619434732/job145987011554 SUCCESS; exact preloaded_handoff_rechecks_marking_without_adopting_new_cues_or_gain test passes, including1s timeout/busy/cleanup, and strict engine lint passes. Windows job145987011440 has passed core/server tests and strict lint, optional manager build still running at last observation. Android native workflow47619434674/job145987049209 SUCCESS/all13tests incl contentUpdateRetainsPlayingPeriodAndFrozenGain; Android beta workflow47619434690 SUCCESS, confirming optional-module compile correction. Full platform/card-UI gates not yet all finished. New shared-comparison3b731fb source has local67tests+all-source compilation; exact-head CI still required after push. No household changes or release.

## December5 - keep reserved outgoing audio flowing during decode
Follow-up inspection found the preloaded guard awaited decode BEFORE emitting its2s reserved outgoing lead, reducing the time decoding could finish without a gap. Correction moves owned prefetch waiting and content admission into the same background task. Caller emits all reserved lead immediately, then receives Decoded/result; failure emits remaining tail only. Nested AbortTask ownership preserves cancellation/decoder cleanup. Existing real-FFmpeg smart_cycle_station integration now applies AvoidExplicit so it exercises the content branch, rather than only Any; full Windows/Linux build workflow already explicitly runs that ignored generated-audio test. Both reviewers clean; workspace formatting/diff checks pass. This final timing correction requires new exact-head CI; do not reuse earlier-source render receipts. Extended storage stalls/short lead/current-live race remain open, no claim of gap-free physical LAN playback.

## December5 - owner open-source plan incorporated
Accepted owner addition without replacing the RC35 queue with the older December3 Downloads copy. Preserved master header '# AMP Verse — improvement task list', active24/25 priority and frozen-release rule. Added task-local references for5follow-up,6/7/9/10,21,25,27,37/38; newTask39 imports VirtualDJ/rekordbox/Serato/Mixxx+M3U8 as staged proposals with manual AMP data protected. PartB now31–39; wishlistempty. Engine supplement docs/AUTO_MIX_ENERGY_TASKS.md points to the same authoritative additions, not a secondqueue.
Verified upstream rootlicense links: ClubCraft MIT/Apache2, whisper.cpp MIT, beets MIT; AutoMixEngine LGPL2.1 is ideas-only by this plan. Before copying any eligible component, pincommit/checkfile/dependencies/NOTICE; models independentlylicensed, optional neural workeronly. No code/model imported. Structural checks passall10tasknotes, single39/all5formats, originalheader/releasegate.
Final localpreloadqualification attempted aftersharedtargetfreed but rustc launch failed WinError193 before execution; retained preload-flow-final-unit.log. Directsame rustc-Vv succeeds (1.100.1,111104bytebootstrap). IntermittentWindowslaunchfailure remains unexplained; no blind retry/securitychanges. Isolated a247906 CI is the qualification path, not a claimed localpass. Runtime/source test failures remain distinct.

## December5 - verified playback checkpoint and Remote dialog candidate
Allfive exact-source workflows for a2479060b7c932c3702161e15eefebf8b7db55a0 SUCCESS: fullWindows/Linux build47620997108, Rustengines47620997124, Androidbeta47620997134, nativeaudio47620997147, cardUI47620997141. CardUI job145991832534 runs58tests; nativeaudio remains13. The encodedSmartcycle underAvoidExplicit passed onbothplatforms. These are source/fixture checks, not household install, physical listening or completeTasks24/25.
New RemotePanel feedback says content marking REQUESTED on acceptance and NOTCONFIRMED on failure, since a transport timeout can occur after a save. Previouslygenericplayback/connectionhelp obscured the reason; existingconnectionretention was alreadypresent, not claimednewfix. New nativewidgetfixture checksCancel→noHTTP, thenchangesdeck/sourcewhileMarkdialogopen, clicksExplicit, capturesoriginala3/token/session, gets409 and confirmsactualreason/connectedstate. No retry/discovery/sourcecache/playbackchange. BothreviewsflaggedambiguousNotSavedwording, corrected toNotConfirmed beforeexactfinalcompile.
Full Android app/module/instrumentation inputs compile,67 hostcontracts pass2.085s; new dialog fixture is compiled but NOTRUN yet. Evidence Build/task25-policy/remote-content-dialog-final-compile.log and remote-content-dialog-final-contracts.log. It is inexistingRemoteTaskCardsDeviceTest, alreadylistedbycardUIworkflow; nextemulatorcheckshouldinclude59tests. No newhousehold/deviceactions. Ownerqueue802ea38 docs are included in nextpush; originalheader/activeorder preserved, newTask39queued/proposalonly.

## December5 - offline recording identity guard and native selector correction
Found actual legacyRadioOffline gap: it passes old preparation to the3waymerge even when downloading changedfile bytes, which can carry a localClean choice onto a newExplicit file. OfflineSongMetadata.requireSameSource rejects known saved/preparationchecksum mismatches and unidentified manualadvisories (includinglegacy nested) before mutation; RadioOffline preflights before fetchingreplacementaudio. Unchangedsource localchoices/conflicts/newercues stillmerge; legacybasiconly/noadvisory remainscompatible. No newcache/retry/poll/worker or MP3 writes. The existing published download/prep/cues are kept for review, even when a changedfile might only contain tag edits; audio-only permanent identity remainsTask31 work.
74 hostcontracts pass2.567s includingall7OfflineSongMetadataTest methods; first67-testattempt omittedthatclassfromtheprivate selected suite, correctedbeforequalification. Failure-before-mutation, conflictingmanualmarking/newercue, missingidentityandcaseequivalence covered. NativeRadioOfflineTest now seeds alocalClean choice, changesfakehostbytes/hash+Explicit, and assertszeroadditionalaudiofetch/catalog+audio+phonecue retained. Entire Android app/module/instrumentation source compiles (offline-and-native-selector-final-compile.log); newnativecase NOTRUNyet. Both reviews clean.
5391e8e cardUIrun47623237284/job145998844650 ran59tests and failedonlynewRemoteCancel selector atline53. Dialogtitle wasfound, but By.text(Cancel) didnotfindthe nativebutton. Replacedwithplatformnegativebuttonresource android:id/button2, withoutremovingCancel/noHTTP/targetcapture/rejectionassertions or addingfallbackselectors/retries. Compilepasses; newemulatorreceipt required. Keepfailureevidence; notclaimedpassed. Other5391 Androidbeta/nativeaudio/Rustengineworkflows pass; fullbuildatlastcheckinprogress. No household installs/music/cues/settings changed; RC35frozen andTasks24/25stillopen.

## December6 - narrow the offline advisory replacement guard
Exact4c6 cardUI run47624524765/job146002864421 ran59tests and failed2: the new RadioOffline guard fixture had repeated occurrences without a stable track_key (PreviousSongs deliberately refuses ambiguous duplicate-title matches), and the existing IncrementalSyncDeviceTest replacement step was rejected. Remote Cancel/captured-target/rejection test now passes; its resource selector correction is qualified.
Correction narrows source-mismatch refusal to records carrying a root/legacy content_advisory, including null/Unknown. This prevents a saved marking moving onto a changed/unidentified file while keeping established unmarked replacement, cue, repair and retained-membership behavior. New host regression exercises unmarked replacement; native fixture now has the same stable track_key in manifest and metadata. No production identity fallback added, no tests skipped or weakened. Both read-only reviews clean. Initial new host assertion incorrectly expected an unchanged baseline-only flag to survive a remote deletion; corrected to test refreshed cue/no invented marking and untouched old record. Final full Android/instrumentation source compilation passes;75 hostcontracts pass2.010s. Evidence Build/task25-policy/offline-guard-scope-final-{compile,tests}.log. Final emulator run required; keep failed4c6 receipts.
Current-live investigation: Catalog snapshots clone the existing Arc<library_events::Hub>; metadata commits already publish semantic preparation notifications. Reuse that shared subscription for a future bounded event-driven check; do not add a second server list, polling loop or per-frame storage read. No current-live fade implementation is claimed. RC35 frozen; no music, household installs/settings/cues/playlists changed.

## December6 - Android queued/staged content admission
6825672 offline correction passes Androidbeta/nativeaudio/Rustengines and59cardUItests; Windowsfullbuild alsoSUCCESS, Linuxpackaging stillinprogress atlastcheck. Failed4c6regressions resolved, no unchanged rerun/skip.
New PhoneSmartRules content-only guard mirrors coreClean/AvoidExplicit flagpolarity, validates types and avoids unrelated filterevaluation. DjLogic.rank replacement, Auto Mix startup/staging/repeat and finalbeginMixTo recheck current in-memory marking rather than trusting an already-eligible pool. Any bypasses full preparation JSON parsing. No I/O or new polling. Reviews caught and corrected two edges: policy-exhausted pending candidates now attempt exactlyone existing-policy refill; stale same-ID loadedExplicit vsqueueClean is skipped, and finalboundaryrefusal stopsAutoMix/removesits tickwithclearmessage insteadretryingforever. Audibledeck, sourcepool and savedplaylist remain intact; this is admission, not a savedDislike exclusion.
Full Android/instrumentation source compilePASS and77hostcontracts PASS5.048s at finalsource (android-admission-final-{compile,tests}.log). Native DjLoadPads fixture exercises realengine staging/replacement/repeat, exhaustedpending→boundedrefill, stalequeue→latercandidate, terminalboundary refusal, untouchedoutgoing/source/rules. Compiled, NOTRUNyet; it testsselection/transportpreservation, notdecodedmusic. Both read-onlyreviews cleanafterfixes. ExpectedcardUIcount60. Freshservermetadata subscription/current-livefade, own-phone marking storage/UI and optional speech remainopen. RC35frozen; nohouseholdstate/music/installchanges.

## December 6 — streamed phone content marking
The phone DJ now has Mark content beside Dislike for active private-library streams. The dialog captures the selected song; Cancel sends nothing, and confirmation after a deck change is rejected. One service-owned worker has one execution slot and no queue. Closing the engine cancels its future and ignores late callbacks. HTTP acceptance alone is not shown as a saved marking: the existing identity/field/revision receipt must validate first.

A captured StreamReview uses the existing private binding, validated reference and source hash. Its completion matches the same session, media ID, source configuration, hash and previous raw advisory, and rechecks stale-source flags. It patches only the current manual marking, preserving concurrent cues, gain, target and unrelated preparation. Other stream sessions are deliberately not adopted by this completion; cross-session fresh-metadata propagation remains open. Session/pool/staged copies are refreshed without file writes. Loaded decks update in place only when ready; at most four validated pending receipts wait for source-ready/source-change events and participate in admission before becoming audible. Another review is blocked while that deck waits, avoiding an unbounded chain of pending edits.

Confirmed changes wake existing Auto Mix handling: a rejected live song requests an early mix; a rejected incoming song is withdrawn from an automatic crossfade while retaining the outgoing deck. No new server polling or timer was introduced. Review found a partial-failure bypass (auto=false left the automatic crossfade running); both failure paths now cancel that automatic mix, pause incoming, restore the outgoing fader and retain the pending admission receipt if source replacement fails. Manual mixes are not cancelled by this failure handler. Native regression injects malformed pool metadata after a real saved receipt to cover this branch.

Also fixed PrivateLibraryPlayback.prepareSaved dropping the saved filters when forwarding mix settings. The existing LibrarySyncCards streamed Dislike scenario now carries schema-5 AvoidExplicit and asserts the filters reach DJ rules before playback. This is a policy-transport correction, not a new preference store.

Verification: all Android app/module/instrumentation inputs compile; 77 host contracts pass in 5.730 s (Build/task25-policy/stream-review-ui-verified-{compile,tests}.log). Both read-only reviews are clean after corrections. New native cases are COMPILED, NOT YET EXECUTED: real bounded HTTP save/field-only adoption and native Mark/Cancel/Clean controls, stale confirmation, deferred-ready feedback and partial-failure protection; and an actual streamed MP3 test using the tracked 48 KB tone, on-load measurement and playback markers, checking unchanged period/source/cues/frozen gain/target/fader with continued playing. Expected card UI count is 62. Passing earlier native source-helper checks do not qualify this new complete flow.

Earlier checkpoint 6825672 passed all five workflows. Admission checkpoint 3dcbcce passes Android beta, native audio, Rust engines and all 60 card UI tests, including staging/replacement/repeat regression; its full Windows/Linux run was still packaging at last observation. Final new-source CI is required after push. No physical speaker/listening claim, household install or original music/tag/cue/playlist changes. RC35 stays frozen. Task 25 remains open for local/offline marking with owner-safe persistence/outbox, current-live server subscription/fade, independent-session propagation, unknown counts and optional speech proposals.

## December 6 — refuse stale offline document publication
Local/offline marking groundwork found another ownership issue: RadioOffline.save could publish an old download snapshot over a newer catalog edit. It now captures the exact packed document with the parsed previous snapshot and uses CatalogStore.putIfUnchanged for existing-folder publication. The SQLite transaction inserts only when the record is absent, or updates only when its raw document still equals the expected snapshot. A mismatch reports an explicit conflict; existing cleanup removes staged work and cue migrations do not run. Newer markings/cues remain unchanged. No automatic retry, fallback, polling or whole-preparation bulk write was added. Legacy JSON-only folders retain the absent-record migration behavior; this does not claim atomic protection against external edits to standalone JSON files.

All Android/instrumentation source compiles and the 77 host contracts pass in 1.607 s (Build/task25-policy/offline-owner-cas-{compile,tests}.log). Both read-only reviews are clean. Compiled native regressions, not yet executed: two concurrent SQLite writers have exactly one winner; stale/absent insertion cannot overwrite fresh records; conditional read/write works with a >3 MB Unicode playlist without CursorWindow; an edit injected after download snapshot capture keeps its Clean marking, cue-in 6, exact catalog and original audio while stale publication fails and pending storage is cleaned. Expected UI count becomes 63. This is publication protection, not a completed local field writer/outbox or LibraryOffline folder-swap solution. Original music, household installs and RC35 remain untouched.

## December 6 — latest owner task-list additions
Merged the supplied updated improvement list into the existing master rather than replacing current status with an older baseline. The exact master header, completed RC35 work, active Task 24/25 order, AND release-approval gate, source-only drafts and empty wish list are retained. Part B now runs through Task 40. Added the supplied per-task implementation paths, fixed auto-pad roles, optional model packs, native whisper.cpp/Transcribe reuse, stem presets, native beets workflow detail and deferred integrations. Upstream accuracy/resource figures are explicitly reported reference numbers, not AMP benchmarks or promises.
Task 39 retains proposal/undo/provenance protections and now names VirtualDJ database.xml, rekordbox XML, Serato crates/tags, Mixxx DB and M3U8/PLS/XSPF import/export round trips. New Task 40 queues official-API Genius metadata proposals, optional LRCLIB plain/synced lyrics and a local-library Genius recommendation button. Lyric text positions, line timing and actual vocal activity remain distinct; a no-match scan never proves Clean. Network lookups remain optional/event-driven; music-file writes and playlist creation require their explicit user actions. No code/model/provider was installed by the document update.
Structural checks pass for header, task uniqueness, current priority, Part B range, formats, release gate, qualified benchmarks/model packs and empty wish list. Engine supplement points to the same master queue. Source attachment is recorded in local project memory; no raw chat export was added to the repository.

## December 6 — correct schema-5 reception and qualify both playback modes
5a84567 card UI run 47630208567/job146020769658 ran62 tests with two failures. The streamed Mark/Cancel/stale-target/deferred receipt and partial-refresh failure case passed; actual playback gain assertion and the streamed schema-5 playlist scenario failed. Native audio workflow47630208587 succeeded. Keep the failed receipts; no unchanged rerun or skipped assertion.

Actual schema bug: PlaylistSyncModel accepted a version-5 document but rejected its version-5 container at an older ceiling of4. Raised only that ceiling to5, matching the implemented/server-supported content policy. New host test pulls published AvoidExplicit version5 and still rejects future version6 containers/documents.

The playback fixture assumed on-load measured gain on the default legacy path. Task24 deliberately enables that probe only with the owned-master candidate; production defaults are unchanged. The corrected fixture explicitly stops its isolated service, selects/verifies each existing mode, and restores both original preference presence/value in finally. Owned mode retains the non-null measured-gain requirement. An additional legacy test preserves its actual optional gain, period/cues/target/fader/source and playing state without inventing LUFS. Both use the real streamed tone and confirmed field-review path; original assertion causes are now retained in failures. This does not complete Task24's legacy common-master work or qualify physical playback.

Final Android app/module/instrumentation source compile succeeds;78 host tests pass2.889s (Build/task25-policy/schema-five-playback-modes-{compile,tests}.log). Both read-only reviews clean. Native cases remain pending at this source; expected cardUIcount64 including the conditional offline publication test. Owner's latest task-list merge is commit5ed4f06, atop offline CAS71342e2; those source-only commits await the same final push/checks. Task24/25 remain draft; RC35, household installs and original music unchanged.

## December 6 — queued Lab mixer-style processing controls
Added the owner's two-image request under Task14 without moving the current engine work. Replace the Lab's stem/filter knobs and cramped EQ controls with CQ12T-inspired vertical channel-strip faders for real AMP parameters. Show the control name and live value above each slider, with dB and Hz/kHz where applicable; expose actual frequency/gain/filter bindings, neutral markers and accessible resets. Preserve AMP appearance, touch/keyboard usability, preview/export processing, trim/cue state and original audio. No imitation hardware inputs or proprietary artwork, no full-file processing on every pointer move. This is queued documentation, not an implemented/published Lab change.

## December 6 — shared schema ceiling and queued DJ faders/pads
Replaced the two independent client schema ceilings with one MAX_SMART_DOCUMENT_VERSION used by both document and container checks, removing the drift that caused version5 rejection. Focused production compilation and all78 host contracts pass13.380s (Build/task25-policy/schema-five-constant-{compile,tests}.log); the future-version6 rejection checks remain intact.

Queued the latest deck-controller screenshot request under Task26: mixer-style vertical EQ/stem/deck-volume/private-headphone faders, name/live value above each, round accessible Dislike preserving its action, and hot-cue rows1–4/5–8. Sampler/Cue switches the active bank in the same panel while retaining both banks, assignments, loops and saved cues; mode changes do not trigger sound. Main jog controls and compact quick-track workflow stay intact. This is queued UI specification, not an implemented controller redesign. Lab sliders are already queued under Task14 (26928b0). The owner's new Task40/reference/import additions remain in the master; source-only/frozen release rules unchanged.

### 2026-12-06 exact-source Android follow-up

Pushed source dc76f4cc829731c9cd6071973ba93a399faf2cca: Android beta,
Rust engine and native audio workflows passed. Card UI run47632600550,
job146028338941 executed64tests with one failure: streamed Dislike publication.
The actual owned/legacy streamed MP3 continuity, Mark/Cancel/stale/deferred
receipt, partial-refresh protection and conditional SQLite publication cases
passed. Full Windows/Linux workflow47632600631 remains in progress.

The remaining fixture advertised max_smart_document_version4 while publishing
and editing a version5 AvoidExplicit playlist. The client correctly withheld an
unsupported server operation. Corrected that fixture advertisement to5; no
production validation relaxation, retries, wait inflation or skipped tests.
Exact corrected instrumentation execution is still pending.

Desktop Unknown counts now share the existing eligible-song pass; title hints
are not treated as known Clean. Source reviewed, targeted native unit compiling
under Build/task25-policy/content-count-test.log; do not count it passed yet.

Owner's Lab and DJ vertical-fader/pad requests are saved under Tasks14/26 in the
master queue. DJ requires round Dislike, eight hot cues in rows1–4/5–8 and an
in-place Sampler/Cue bank switch. These are queued requirements, not shipped UI.

Corrected fixture qualification: complete Android production/module/instrumentation javac passed;78 host contracts passed3.835s. Logs Build/task25-policy/dislike-schema-fixture-{compile,tests}.log. This does not substitute for the pending emulator publication scenario.


### Owner queue addition — 2026-12-06

Attachment422b743f-db0c-4afc-8d27-0c7538d4f511 adds Task41: streaming playlist
metadata-only import via official providers or explicit text/CSV/M3U8 import;
recording/version-aware matches, ordered missing placeholders, reviewed source
refresh, missing export and Inbox-event rechecks. Master queue now covers31–41.
Existing Lab/DJ faders, review protections, draft priority and RC35 freeze are
retained. API details remain requirements to verify before implementation;
no provider/audio integration is claimed complete. Prepared-vocal-stem input
for optional whisper proposals is also recorded under Task25.

Task25 desktop matching/Unknown-count regression passed on Windows (1test,
684filtered;0.26s;12m30s build), log Build/task25-policy/content-count-test.log.
Strict all-target amp-player Clippy is pending in content-count-clippy.log.
Android exact3edffb0 cardUI run47634115109/job146033139961 now succeeds,
qualifying the schema5 Dislike fixture correction. Beta47634115173,
nativeaudio47634115187 and engines47634115147 succeeded too. Full platform
run47634115275 remains pending at this checkpoint. No household installation,
release, original audio, tags, cues or playlists changed.

Strict local Clippy attempt failed before amp-cast compiler execution with Windows error193 (clippy-driver launch, not a lint diagnostic). Retain Build/task25-policy/content-count-clippy.log; do not rerun unchanged or mark this gate passed. The targeted Unknown-count unit passed. Exact-source Windows/Linux CI must qualify the source before merge.


## Task26 — DJ faders and in-place pads (draft implementation, 2026-12-06)

Isolated source branch fix/dj-faders, worktree V:/AMPVerse/Worktrees/dj-faders,
stacked on Task25 checkpoint5b44c2ec3bcdce7bc59af908d62970069e58ea6f. That base
now passes all five exact-source workflows, including full platform47635312954.
Task24/25 unfinished integration/listening requirements above remain open.

Main cards use vertical EQ/stem, filter, deck volume and shared private-headphone
faders with values/units, neutral marks and resets. Existing DSP ranges and
stem-neutral0 behavior retained; no new audio engine/routing. Dislike is a round
labelled button retaining its existing action. Hot cues have four columns/two
rows and display labels. Cue/Sampler switches in-place; all nine original sample
assignments use the existing actions in a four-column bank. Additional Cue Deck
and advanced tools remain available. No cue/assignment persistence format change.

Short cards have an explicit Deck/controls view inside the card: selecting a
control page temporarily replaces the platter/info area with the chosen controls,
retaining track header and transport; Deck restores the platter. This prevents
forcing eight pads under a fixed140px platter in a220px card. The drawing uses
one page snapshot per frame to avoid transient content-over-platter overflow.
Taller cards retain jogs and pad bank while faders may scroll independently.

Verification pending: local native card tests compiling (session63532, log
Build/task25-policy/dj-faders-cards-tests.log); formatting and diff checks pass.
New actual-pointer tests cover pad-bank toggling without audio/source/cue/sample
changes; compact pad8 clip/card containment at280/480width,220/280/360height,
and actual-neutral reset for EQ/stems/deck/headphones. Compilation must finish
before claiming these tests passed. Final exact-source strict checks, Linux
screenshots and mouse/keyboard/layout review still required. No household app,
original music, cues, playlists, install, merge or release changed. RC35 frozen.

Task26 first local cards run:7passed/2failed/1ignored (Build/task25-policy/dj-faders-cards-tests.log); it compiled an earlier drawing snapshot. Exact8bfbeb0 Linux job146045220648/run47637892404:604passed/4failed/75ignored. Failures are narrow card width, private cue geometry, compact eighth-pad clip and secondary neutral reset. Retain both receipts. Current corrections use direct-size round Dislike, no duplicate clipped headphone control, focus-page header actions rather than a wrapped extra toolbar row, actual toolbar-height budget, and pointer secondary-down/release reset because Slider does not report dial-style secondary_clicked. Targeted final local run session23830 remains compiling; no corrected-source pass claimed. Task26 still draft. Base5b44c2e all5gates pass; no release/install.


Exact140f6fd full workflow47639032245 failed on Windows/Linux unit checks. Linux job146048895352:605passed/3failed/75ignored. Fader secondary reset and private-cue geometry now pass. Remaining: compact pad8 viewport, narrow card width, and old two-deck cue test looking for a hidden bank while the new Deck page is selected. Current correction budgets five fixed-width small tabs in one row, keeps Dislike/marking in the track header and private cue in transport, and explicitly selects the Cue page in the existing geometry fixture. Clip/bounds assertions are retained; no skip or relaxed tolerance. Corrected-source execution pending; no release/install.


Exacta1e07a4 Linux job146052375844/run47640128133:607passed/1failed/75ignored. Width/phones/reset/two-deck-resize now pass. Sole failure pad8 at220pxcard:bottom221 vsclip212.5. Padheight now40 (previous44), with distinct11pxnumber/10pxname/9pxtime baselines, retaining all8pads in2rows and originalboundsassertions. RoundDislike now has an accessible vector thumbs-down rather than a confusing remove/minus glyph. Source qualification pending.


Task26 long-title/fill-space follow-up: shared scrolling_text widget clips text to its allocated slot, holds at the start/end, scrolls26logicalpx/s only on overflow and restarts on title change. State is bounded perUI-scope/salt; only visible overflow requests33ms animation repaint, no I/O/audio action. Main/mini DJ titles and main artist plus Player/window/mini-title variants use it with full hover names. Pureoffsettestpassed (Build/task25-policy/scrolling-title-math.log); nativepaint-clip/new-title-pause test added, executionpending. Localpinnedegui0.37 APIschecked(scope_id,Id::unique,Hash+Debug). Read-only standards review clean. Removed1900pxrackwidthcap and modestlyincreasedmaxjog240;2560x1440geometrycaseadded. Screenshots/fullstrictnewsourcechecksremainpending.

## Task28 — manual-mixing readouts (partial draft, 2026-12-06)

New worktree V:/AMPVerse/Worktrees/manual-mix-info, branch fix/manual-mix-info,
stacked on Task26fix140f6fd (unpublished local source commit eae3880 plus guard).
Read-only module manual_mix_info.rs provides larger current-rate remaining time
with last30s warning, effective BPM/key using the production shared sounding_key,
directional key hints and BPM/% delta, beat phase milliseconds on reliable grids,
bar/phrase counters ONLY with explicit anchors, and v2 current/next section energy.
Whole-track energy remains separately labelled; no full energy-curve JSON parse,
network, analysis, file I/O, preparation mutation or new playback command.
Corrected card total-source-time conversion: mixer.remaining is wall-clock seconds,
so multiply by the actual rate before adding to source position for seek/duration.

Spec review caught that KeyLock bypasses during scratch/manual vinyl. A shared UI
steady-clock guard now suppresses key/BPM/ETA/phase estimates during manual scratch
or an active Scratch transition; real source-position counters/energy remain.
Both read-only reviews clean after guard. This is not completed Task28: phase bar
under waveforms, overview energy curve, waveform/grid/cue details and section/model
items6–10 remain open. Final full app compilation, strict checks and1920x1080
readability/screenshots remain pending. Two direct-source pure-math checks passed
for directional keys, tempo deltas and wrapped signed phase; this does not qualify
app integration. Other native tests are included but not yet executed.

Task26 verification update: local final cards run8passed/2failed/1ignored;
compact pad8 clipping and narrow-card width still failed in that compiled source.
Private cue geometry now passed. Log dj-faders-cards-final-tests.log retained.
Fix140f6fd is pushed and exact-source full workflow47639032245 pending;
Androidbeta47639032244 passed. Component-only egui reset harness hit compiler
launch error193 at unicode-general-category BEFORE executing tests, retained in
Build/task25-policy/egui-fader-component-check.log, no unchanged rerun. Do not
claim corrected-source fader/reset/layout acceptance before final CI results.

RC35 frozen; no merge/release/household apps/music/cues/playlists changed.

Task28 follow-up source: beat-alignment strip now renders beneath the shared waveform lanes using actual pair clocks, reliable grids and the same scratch guard. It explicitly reports unknown without valid data. Added bounded (at most1024points) v2 energy curve to overview thumbnails using their already-read profile, no new decode/profile copy. Formatting passes; exact-source compile/screenshot checks pending. This addresses phase strip/overview curve source work, not their final visual acceptance; waveform/grid/cue detail and section-model items remain open.


Task28 overview follow-up reuses one energy-profile parse per lane paint instead of two, bounds overview curve points to1024 and follows deck color. Existing explicit bar anchors now draw stronger bar lines on normal DJ waveforms as well as the frequency view; unanchored review estimates are labelled Est.bar rather than claiming confirmed bar1. Formatting passes; exactsourceUIcheckspending. Exact21df822 fourmanual_mix_info nativeunitspass inLinuxjob146050837136 (609pass/3base-layoutfail/75ignored overall). Those base failures were addressed subsequently inTask26; no cleanwholeTask28 gateclaim yet.


### December 6 — title and phone pad-bank continuation
72dd3b2 fixes the headless title test's unapplied texture delta; the prior d9 Windows/Linux run failed only that test (Linux609pass/1fail). Title reset now includes width/font extent. Phone Hot cues/Sampler buttons now switch existing banks in place, preserving their views, transport and crossfader; native action assertions added to existing DjLoadPadsDeviceTest. Full Android source/modules/instrumentation compiles (Build/task25-policy/dj-phone-compile.log); current-source native UI execution pending. Equivalent Android vertical EQ/stem faders remain open: do not pretend desktop-only processing or private headphones exist on Android. Actual9e empty-DJ screenshot inspected, but loaded long-title/fader acceptance remains pending. RC35 frozen; no household changes.

### December 6 — manual-mixing continuation
79fc2b6 added centered waveform seek/render coordinates, 56/72px normal/expanded lanes, readable section header strips and explicit-anchor-only cue bar positions (with overflow guard). CI47643733374 compiled far enough to catch phase-meter accessibility closure moving its String; corrected8f093a6 borrows it. The local manual-current-tests.log independently compiled the earlier source and hit that same error; no pass claimed. Latest source includes Task26 phone pad-bank integration; Android bank compile passed there, native UI run pending. RC35 frozen; source-only, no music/cue/settings changes. Loop-boundary display still needs real mixer telemetry, not invented positions; later labelled section/key tasks remain open.

Task28 loop-marker follow-up source: mixer publishes completed loop bounds as one packed atomic source-second pair per render block; unfinished captures publish no invented endpoint. This is read-only UI telemetry, with no source cursor/gain/loop scheduling changes. Lane and overview render highlighted bounds; telemetry test covers capture, finish, halve and release while play remains on. Formatting/diff checks pass; new source compile/render test pending. Source times use existing source_origin and captured loop rate. UI uses f32-second bounds only for drawing, never audio scheduling.
Task25 offline cleanup owner guard: LibraryOffline.synchronize captures exact rawcatalog snapshot, conditionally publishes its durable removal plan before deleting audio, and conditionally finalizes only againstthatplan. A newerreview/cueedit survives withpendingcleanupkeptfor nextactualsyncevent; indexfolderguard remains. Reuses CatalogStore.putIfUnchanged; no newstore/poll/retryqueue. NewCatalogDeviceTest isolatesfiles/context and injectsClean+cue6 while firstplan waitsfor main-thread retirement, checks byte-exactlatestdocpreservation, then nextsynccompletespendingwithoutlosingreview. CompleteAndroid/app/module/instrumentation javac passes;78hostcontracts pass1.403s (Build/task25-policy/prune-owner-{compile,tests}.log). Bothread-onlyreviews clean. Nativecase compilednotexecuted: expectedcardUI65. Existinglocal/offlinereviewUI/outbox, RadioOffline conflict-resolutionwriters andLibraryOffline stagedfolderpublicationstillneedownercoordination; notclaimedcompletedTask25. Nooriginalaudio/musicfiles/householdinstallschanged.


### December 6 — offline cleanup race qualification
Source 8d1456e: Rust engines, Android beta and native master broadcast pass. Card UI ran 65 cases: 64 pass; new race fixture rejected before cleanup because its audio filename included the song_ identity prefix. Corrected fixture to use the existing 64-hex audio filename contract; production path checks remain unchanged. Native rerun pending; no household files changed.

### December 6 — cross-repository To find queue
Owner attachment90601263 adds Task41 missing-song handoff across AMP Verse and amp-downloader. Updated only Task41 additions in the canonical improvement queue; preserved existing task statuses, fader/Lab requirements, API/matching safeguards, build order and RC35 freeze. Downloader companion requirement docs added locally in Downloads/amp downloader/docs/TO_FIND_INTEGRATION.md; this is queued, not implemented. Existing downloader pre-push/private-provider hold preserved. Canonical list/playlist owner is AMP; downloader displays card, row Copy/manual link input; completion resolves only after accepted Library handoff with explicit uncertain-match review. No automatic search/download/polling.

Task28 qualifying receipt: local manual-fixed-tests.log finished in9m04s, all4 manual_mix_info tests passed. Do not infer latest loop marker/layout source qualification from that compile; source was edited while compiler ran. Exact-source CI still required. Previous8d186 Linux compiled615active tests:614pass/1short-windowoverflow/75ignored.6392425 reserves the phase strip in short-window breakpoints; no assertion tolerance changed.

678f17f Linux CI146069774024:615pass/1layoutfail/75ignored. New completed-loop-bounds test passes; title scrolling, anchored cue bars and long-title-window bounds pass. Failure is usable vinyl size after short-window change also shortened the rack at760px. Preserve the original rack-height/width budgets and reserve phase space by hiding duplicate waveform captions at shorter heights only; do not shrink the jog or relax its size assertion. Added actual size/rect diagnostics to unchanged minimum assertion. Latest correction pending.

Read-only two-axis loop review: Standards clean; Spec found stale loop telemetry when receiver admission denies rendering after command processing. Factored publish_loop_regions and call it on both output paths. Added denied-output halve/replacement-capture regression with silence/source-cursor assertions; completion test now covers12s source origin and1.25 capture rate. Spec recheck found the fix consistent, no additional defect; execution pending. No audio behavior or saved state changed.
3ab Android native receipt: 64/65 cases passed, including offlinePruneKeepsAnEditPublishedWhileTheAudioRetirementIsWaiting. The single failure was owned streamed-marking playback never reaching500ms, not cleanup. Logcat retained Build/task25-policy/android-prune-3ab/test-output/android-card-ui/logcat.txt; no app exception or sink error around11:36:31-55. Cause unproven; add exact engine message/state/playWhenReady/suppression/window focus/gain to the failed assertion before another diagnostic run, preserving20s timing and all assertions. Do not label it flaky or increase timeout without evidence.

Current build continuation: read [CLAUDE_HANDOFF_CURRENT.md](CLAUDE_HANDOFF_CURRENT.md) first for current priorities, exact evidence and open risks; earlier sections above are historical receipts.
### Task25 local Library owner foundation (December6)
Separate local integration branchfix/content-local-review frome7481af. LibraryStore now returns an owner snapshot holding its exact read publication; write requires that snapshot and atomically compares it, rejecting newer edits without retry or whole-document fallback. All3production phone/TV structural writers capture before their edits; fixture writers updated explicitly. Changed legacy source andcross-Library scope are rejected; latestfield/cue-preservation andfresh retry native tests added. FullAndroidmodules/instrumentation compilePASS in Build/task25-policy/local-owner-compile.log. Native67caseexecution/review pending. This is notlocal/offline quick-mark UIcompletion: actualfield save, sourceidentity/outbox andoffline conflict-owner work remainopen. No household data/files touched; no release/install.

Owner foundation review: Standards clean. Spec identified legacy index absence/precedence edge (no current writer reproduced); shared selector now verifies the same selected index or absence before canonical publication. Added absent-to-fallback andfallback-to-preferred regression. Recheck clean. FullAndroid/instrumentation compilePASS inlocal-owner-final-compile.log; total card suite expected68cases, executionpending. This protects structural writers only; local quick-mark field API and offline owners remainopen.

### Loaded-deck capture qualification fixture
Added explicit AMP_SCREENSHOT_DJ_FIXTURE path, requiring a marked generated temporary root before loading6paused synthetic tracks. Captures wait for actual decode readiness and show long names/artists, cue names, section strips and existing-data values; no autoplay/analysis/model call is added to normal sessions. Dedicated module keeps fixture logic outside main. CI adds classic1280x720/1920x1080/2560x1440 at1/1.5UIscale anddark/light deck/fader/pad pages at1920; this is UI scale onLinux, not physicalWindowsDPI qualification. Python fixture tests2PASS in2.522s, verifyingvalidPCM/temp-rootguard/nonemptyrefusal/audiohashes andexistingprep preserved. Rust marker/missing-library guard test andactualrender/capture gates pending. WorkflowYAML parser unavailable locally (noPyYAML), no dependency installed. Existing failed evidence preserved; no householdUI/audio/files touched.

Capture review: Standards clean; Spec found defaultXvfb monitor clamping andinsufficient fader/pad sizes. Corrected to explicit3840x2160 virtualscreen, assert each PNG's actual IHDR size, andall3themes×3sizes×2UIscales×3pages. Added wrong-dimension/bad-header checker tests; all3fixture testsPASS14.877s (buffered sequential WAV writes, samehash/header checks). Read-only Spec recheck clean; fullPNGintegrity/actualrender/marquee-motion andWindowsDPI stillrequiretheir separate evidence. No assertion/deadlinewasrelaxed.

Loadedcapturedevice setup: Engine usesCPAL; earlier clocked-Pulse fixture exits viaits trap, so capture explicitly restarts its existing temporary null-sink configuration withownPID/exitcleanup andseparate log. Startup readiness precedescaptures; noapplicationfallback. Xvfb96DPI plusPNGdimensionchecks makes requested sizes explicit. Read-only Standards lifecycle recheck clean; actualLinuxexecution remainsrequired.
Ownerfoundation8caa qualification: AndroidcardUI47648276498/job146078199101 PASS68/68, includingall3newlocalLibrary snapshot cases. Beta, Rustengines andownednativebroadcastalsoPASS; fulldesktopworkflow47648276495 stillpending. Downloader remote main3db0637 independentlyadvanced andincludesTask41Tofinddocs f8/f329; initialunpublished/pre-pushhold notes arehistorical, followits currentdeliveryinstructions andretainprivate-provider exclusions. LibraryImportActivity onits unmergedhostPR55stillneedsSnapshotAPIadaptationwhencombinedwithTask25; notedindownloaderdocs withoutmodifyingtheactivehostworktree.

Task25 local-reference marking increment (2026-12-06): DJ Mark content now supports analyzed content-URI references saved in the phone Library, through the existing canonical Library owner. Fresh raw rows are patched only at content_advisory; captured source/hash and both root/legacy marking locations guard review conflicts, while independent newer cues/unknown row fields remain intact. Actual source bytes are hashed off the UI thread before save; changed/unavailable audio refuses without writing audio. Local/server saves share metadata-only adoption and keep frozen gain, item configuration and loaded cues. SavedStreamReview renamed SavedReview to reflect both owners. Three new CatalogDeviceTest scenarios cover field/cue preservation, cross-library/source/ambiguity/legacy conflicts and actual content-provider byte verification; all Android/app/module/instrumentation Java compile PASS in Build/task25-policy/local-content-field-compile.log. Read-only Standards: no breaches, naming issue fixed. Spec: legacy nested conflict found/fixed/rechecked clean. Native runtime execution pending. This does not complete managed-file/offline marking, durable sync outbox, coordinated offline conflict ownership, speech proposals or physical listening. No household/original data/install touched.

Task26 Android mixer increment: existing Master, Cue Deck volume, Sampler volume and Pitch controls now use vertical native sliders with values, units, neutral marks and Reset. Native rotated slider retains range actions/focus; explicit LTR axis keeps up=increase in RTL, signed pitch accessibility maps -16..16 and translates set-progress without altering caller Bundle. Deck settings scroll for short/large-text windows. Round56dp Dislike retains action/tag and accessibility description. No new Android stem/private-headphone DSP or fake controls; crossfader remains horizontal and original gain/routing callbacks unchanged. New native fixture exercises rail touch under RTL, keyboard, reset, real Cue Deck gain with master/fader unchanged, signed pitch range/action. Complete Android Java source/instrumentation compile PASS in Build/task25-policy/phone-faders-compile.log. Independent Spec RTL and Standards paint/allocation/accessibility findings fixed and rechecked clean. Native execution/screenshots pending. Prior251b58a Android68cases PASS includes in-place pad-bank switching. RC35 frozen, no release/household install/music changes.

Loaded visual qualification: run47692641954 Linux PASS, UI artifact16006531567 contains54 physically size-verified images. Inspected normal1920 Deck/Faders and1280x720 at150% Pads in Build/task25-policy/ui-loaded-aeb17ad. Found two defects in qualification/layout: fixture forcedtwo-deck mode (notquickslots), and optionaltwo-deckshortlarge-textmaster controls clippedbelowwindow. New source uses bounded rack viewport wheneither mode cannot fit, preserving internalcontrol/jogsizes; defaultgeneratedcapture now6slots with explicit2slotoption, adds3enlargedtwo-deckcaptures and retainspartialimagesonfailure. Added short853x480logical master-boundsregression. RustfmtPASS; exact-source workspace/runtime/visual checks pending. This supersedes any statement that54oldimages fully qualifiedsixslotlayout.

