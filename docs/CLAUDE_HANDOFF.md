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
