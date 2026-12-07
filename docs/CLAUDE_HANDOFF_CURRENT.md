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



## Current development checkpoint — 2026-12-07

PR61 merged as main4c0761b3ea3e8cfe70a30889fe3a96321c69e9e2 after exact36ba50f Android beta47802071592SUCCESS,16native47802071768SUCCESS and80card/UI47802071817SUCCESS. Both new wizard/filter/cancel and guarded hash-verified batch-save regressions passed. Seven worker tests and252Java compile passed locally. It is not yet a new signed release; RC36 assets stay unchanged. Spec/Standards reviews are closed.

Task6 evaluation tool PR62 merged as6077d3cc23d51532a337645bfacbb74c39f68b70;10tests passed locally and both Windows/Linux47803055796. It measures beat/downbeat F1 and drift without changing production analysis; no real accuracy result is claimed.

Active: feature/beat-this-export, V:/AMPVerse/Worktrees/beat-this-export. Developer-only export parity experiment pins upstream source and measured final0 checkpointSHA2568c328b45f59d8dd3dff219253ff6a8d6482be57d0133a29140e2febbf8eb8331 (81058141bytes). Python syntax and actual checkpoint verification passed locally; CPU ONNX export/reference parity has not run yet. Next run the dedicated experiment, diagnose its actual result, then continue Rust/frontend and real-song verification. Never call a model shipped or accurate on the strength of synthetic export alone. Base player/music unchanged.




Task24 Android shared playback merged as PR60, main08c007019a4621da902b65d740ef827fac91f0ee, tested source98b1ad9d73ca8605e79329c5362334f67a8a203c. Ordinary Player/DJ/pads use the float master and true-peak limiter with casting disabled; live broadcasting stays opt-in. Private cue stays separate. Pad-first initialization and explicit hardware failure have real regressions. Decoder reset restores the48kHz output rate; a mono44.1kHz regression failed before the fix. Probe stages are finite and individually bounded to8seconds (duration plus3excerpts), with no retries or silent playback substitutions. Unchanged paused-source metadata retains its identity.



Qualification: Android beta47799998570SUCCESS;16 native checks47799998702SUCCESS;78 card/UI checks47799998725SUCCESS;123local audio testsPASS; all249Java sources compile. Initial7/78card failures on older a738 were diagnosed and fixed, not hidden by an unchanged rerun. Standards and Spec follow-up reviews found no remaining actionable issues. Logs V:/AMPVerse/Build/task24-master-migration/{98b-native.log,98b-card.log,unit.log}. Physical10-transition music/strict±1LU acceptance remains open. These changes are on main, not in immutable RC36 assets.



Task25 continuation: PR61 fix/content-review-bulk, V:/AMPVerse/Worktrees/content-review-bulk. Filtered Library matching songs (including beyond pagination) can be selected or marked together through the existing shared bounded content-review lane. Progress, cancel-after-current-save and a complete failed-song identity/reason report are included.252currentJava sources compile;7worker testsPASS. New wizard/count/cancel and actual hash-verified Catalog batch device regressions passed in the80-test run above. Standards review found no issues; the Spec review's missing per-song-report finding was fixed and independently closed. Pending operations never create a DJ engine merely to adopt metadata. No offline outbox, new advisory authority, MP3-tag writing or polling.



Next: continue remaining PartA from canonical queue, followed by Task6/0/7–10/27 and later library tasks. At most2–3active branches; no approval pauses for source/release work. Do not substitute compilation for native/UI acceptance.



## Open acceptance and working constraints



Physical phone/listening and ten real-music loudness transitions, strict main-section±1LU acceptance, authenticated Genius metadata. Genius desktop local recommendations/metadata proposals/LRCLIB cache/editor shipped in RC36; Android/Remote Genius not done. Optional explicit-speech and structure models, managed-offline content actions, Task6model evaluation, Task0split, Tasks7–10/27, Library31–43, LAN17–21, reliability soak and meeting controls remain queued. Saved cues/manual preparation and original music stay protected. Never present shipped increments as completion of the full queue.



Source/builds remain on NAS. V:/AMPVerse/Source has independent dirty maintenance work: do not overwrite it. Follow docs/AMP_VERSE_IMPROVEMENT_QUEUE.md. Skip external listening/annotation waits and proceed with independent queue work, recording exact gaps. Local Windows Rust sometimes fails with process error193; that is a tool failure, not a test pass. RC35/RC36published assets remain immutable.

