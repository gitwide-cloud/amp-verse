# AMP Verse release handoff — owner queue replacement, 2026-12-06
**What AMP Verse is (owner, 2026-12-06):** a self-hosted **media server**
with a built-in DJ and player. Casting, syncing and downloading are parts of
it. Roles:
- **Server** = the server (library, analysis, Auto DJ, casting, sync).
- **Desktop** = server UI + remote client.
- **Android phone** = remote client (with offline playback/DJ).
- **Android TV** = player / receiver.
- **Downloader** = add-on feeding the Library.
Build features where their role says; don't rebuild the same feature for
every surface.

**Working rules (owner, 2026-12-06): this is beta — speed over caution.**
- **No approval stops.** Merge finished work to main, cut and publish test
  (pre)releases, and push updates through the normal in-app updater without
  waiting for the owner. Breaking things in beta is acceptable; fix forward.
- Still run the automated checks and report results honestly (never claim a
  check passed that didn't run). A failing non-critical check doesn't block a
  test release; note it in the release notes.
- Tell the owner what was merged/released each time (short summary).
- Keep one PR per task for history, but don't leave finished work as drafts.
- **Merge daily and release small:** a test RC every day or two with
  whatever is ready; unfinished parts go in the release notes. At most 2–3
  branches open at once; don't stack long chains of branches.
- **Do not hold a release for one unfinished task** (e.g. Task 42). Ship what
  passes, fix forward in the next RC.
- The only remaining limits: don't delete or rewrite the owner's **music
  files, tags, cues or playlists** outside the features being tested (data
  loss isn't "breaking software"), and don't take over the owner's computer
  or phone screen while he's using it.

## Published checkpoint — 2026-12-07

RC36 is public: https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.36 . All requested PR47 and PR52–58 plus release PR59 merged. Main19954d02b6970c0e141913b316e115158a4e795c contains tested sourcee53454c3a5d3034658a04bba51f474fe5391cb12, tree29fe10daae6cbec41b1de649d7c4afd45be57e72. RC35 and RC36 published assets are immutable.

Downloader0.1.3 for Windows is public, with its catalog updated through downloader PR3. Package SHA2567139740324a45237e0e91322eed32ec8095f1fa50af4d9d65d766c6771fc3851,size12081434. Android downloader distribution/physical handoffs remain open.

Qualification: full Windows/Linux workflow47782398924, engines47782398937, Android beta47782399013, native broadcast47782398948 and78 card interactions47782398905 all SUCCESS. Unsigned release build47779971702 SUCCESS; its Android runtime is identical to final source (later desktop-only corrections). Seven historically signed APKs, code80. All41 remote hashes/sizes verified,14 updater packages verified publicly without authentication. Fresh isolated desktop/server installer verification passed; no apps started, household installs and original music unchanged. Representative actual Player and loaded DJ fader captures inspected. Evidence V:/AMPVerse/Build/rc36-delivery/{PUBLIC-VERIFICATION.json,FULL-RELEASE-VERIFICATION.json,installer-fixture-proof.json,draft-upload-verification.json}.

## Active continuation: Task24 remaining Android master path

Worktree V:/AMPVerse/Worktrees/android-master-loudness, branch fix/android-master-loudness, starts from main19954d0. Complete shared Android leveling before continuing PartA. Existing master limiter/clock/tail tests passed in RC36; the legacy independent AudioTracks still bypass shared normalization when owned-pcm-master-candidate is false. PlaybackService also catches shared-output preparation errors and silently returns a default sink. Settings incorrectly ties loudness controls to the live-casting opt-in. Build a regression around ordinary playback with casting disabled and explicit output failure; decouple audio leveling from permission to broadcast. Do not start broadcasting or change playback ownership merely by enabling the shared path.

Open acceptance: physical phone/listening and ten real-music loudness transitions, strict main-section ±1LU acceptance, authenticated Genius metadata. Genius desktop local recommendations/metadata proposals/LRCLIB cache/editor shipped; Android/Remote Genius not done. Optional explicit-speech and structure models, remaining PartA bulk/offline actions, Task6 model evaluation, Task0 split, Tasks7–10/27, Library31–43, LAN17–21, reliability soak and meeting controls remain queued. Saved cues/manual preparation and original music remain protected. Never present shipped increments as completion of the full queue.

Source/builds remain on NAS. V:/AMPVerse/Source has independent dirty maintenance work: do not overwrite it. Current queue is docs/AMP_VERSE_IMPROVEMENT_QUEUE.md. Continue autonomously; skip external listening/annotation waits and proceed with independent queue work, recording exact gaps. Keep at most2–3 active branches. Local Windows Rust sometimes fails with process error193; this is a tool failure, not a test pass. Current public CI receipts supersede older failed attempts.
### Task24 migration increment
Baseline PR60 fe2f559 native run47791383325:13 existing native cases passed; new ordinary-playback regression failed exactly because shared output was null with casting disabled. Evidence V:/AMPVerse/Build/task24-master-migration/baseline-native.log. Production now always creates the shared output/probe queue and keeps phone broadcasting behind its existing opt-in. Master sinks initialize hardware lazily through OwnedMediaAudioSink.handleBuffer, preserving Media3's explicit error/retry path; no independent-sink fallback. Private cues keep their separate sink. Loudness settings now work independently of casting, including Lite. New failure regression injects failed hardware at the real renderer factory, checks the shared sink and non-consumed PCM/error propagation, and preserves private cue routing. Pad lifecycle test migrated to the shared path with the same stop/deck/cue assertions; its generated WAV is now a measurable tone rather than silence. Local current DSP suite122 tests PASS in9.578s; service/UI/native integration pending. No household install/music changes, no RC36 asset replacement.


Independent review: Standards found no breaches at8037856. Spec identified a real pad-first startup regression from lazy hardware initialization. Fixed by preparing shared hardware inside OwnedSamplerAudio.play before queuing the pad; IOException becomes DjEngine's existing visible message, no SoundPool fallback. Added pad-first native case with no Player/deck items and broadcasting disabled. All249 Java files compile after this change.803native run47794197770: shared-master default and explicit-hardware-error regressions passed; beta pad completion timed out with frames0 (matches reviewed bug), and external Open-with timed out without enough state. Added exact Player/owner/master failure diagnostics to the external fixture; do not guess a production fix or relax timeout. New pad/failure fixes still need current native execution. Scratch already calls owned.prepare at its explicit start.

