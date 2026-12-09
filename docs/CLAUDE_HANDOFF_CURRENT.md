# AMP Verse current release handoff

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

## Current delivery and source — RC45 published, December 8, 2026

[RC45 test update](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.45)
is published: release474842560, source85522dc92fad908d1417719b610742454e203ad0,
tested merge49d9bc3d6d1783dbbc27e2ad2554ecc9aa65ac00, identical tree
2863d80f59db8e11242849d5219e4710817949c8. PR154 merged e7b3139.
Includes ready main through7be44e7: PR144 desktop event launch, PR146/151 explicit
manual-grid precedence, PR148 shared clock policy, PR149 Android JNI planning,
and PR153 actual-event waveform lines. Downloader0.1.4 remains unchanged.

All seven exact-source workflows passed: full48241321352, engines48241321317,
UI48241321458, native48241321228 (25 actual emulator tests), beta48241321278,
unsigned48241786197 and model48241319442. Windows/Linux workspace tests, strict
lint, release builds and update/restart/rollback passed. Seven historically
signed Android89 APKs, 14 updater packages, 41 public assets; six of132 actual
captures inspected. Public catalogs/hashes/asset availability verified. Independent
public-feed checks select45 from36/44 across four native roles; this is not a
replay of the installed Rust resolver or occupied desktop UI.

Fresh Linux packaged model caller passes four generated MP3s at0ms event error.
Fresh Windows worker/host passes5/9 generated cases, but its packaged caller was
not rerun: Windows optional archive is explicitly retained unchanged with RC44
qualification. Earlier plan requested both fresh packaged callers; this remaining
Windows check is disclosed, not relabeled as passed. Optional models remain
experiments; no hand-annotated musical accuracy or automatic activation.

Evidence: V:/AMPVerse/Build/rc45-delivery-r1/FULL-RELEASE-VERIFICATION.json,
PUBLIC-VERIFICATION.json and PUBLIC-UPDATER-FEED.json. RC44 staging/publication
remains immutable. No household installation, music/tag/cue/playlist writes,
owner ID activation, unsolicited analysis or occupied screen used.

Next source: PR155 constant-grid editor preview, rebased2298fdb onto PR154;
Spec/Standards source reviews clear, runtime/style CI pending. Not in RC45.
Then actual Android render-boundary scheduler/current verified identity and
owner-generation integration, remaining display/status/cue readers and local-rate
planning. Task6 annotated accuracy and Task7 full inference/export remain open.
Model-grid approval stays disabled.

Task24 strict real-music remains19/21, not passed (10/10 blends,0 underruns;
two solo windows0.1LU outside tolerance). No threshold patch masks it. Physical
Android/LAN/stream listening and endurance remain open. Concurrent new-root Cast
startup baseline run48237714511 may fail Shared record busy; retry after reloading;
container/unattended startup acceptance is not claimed. Library lane owns that
root-coordination issue and mixed/nested-source identity activation. Owner IDs
remain inactive/unqueued; Task0 waits full Task32; PartB stays with Library Codex.

All project source/tools/caches/logs/artifacts use \\LAG-qnap\Dev. Local D: is the
owner's action-camera card; no access or tool fallback. NAS Rust tooling is not
provisioned, so local Cargo helpers fail early and source checks use GitHub CI.
The owner handles card cleanup. Staging has about100MB remaining; budget the
next build before allocating, with no fallback to owner drives.

For prior failures/checkpoints read
[history](history/ENGINE_CHECKPOINTS_RC37_RC44_20261208.md).

**Owner UI direction (2026-12-07):** size panels and faders dynamically from
available space; no arbitrary maximum display sizes. Reflow or scroll when the
window is small, retain usable controls. Every button needs hover help explaining
its action, including the C/E/? content badge next to Dislike. RC37 fixes initial blank
Deck faders and the Library divider; RC38 reserves the pad bank and fixes pitch
clipping. Continue compact-layout polishing without shrinking usable controls. PartB
remains owned by Library Codex; coordinate shared surfaces through its handoff.


**Parallel ownership update (owner, 2026-12-07):** this lane keeps Part A and engines (Task 6 onward, then 7–10 and 27). Another Codex owns Part B Tasks 31–41 and43 on `library/...` branches. Postpone Task0 until Task32's shared Library merges. Rebase engine work onto Task31 immediately after it merges. Engine Codex alone publishes RCs; Library Codex only merges ready PRs. The next RC includes everything on main, without an agreement/approval step. Record release number/cut/contents under `Library Codex status` in `CLAUDE_HANDOFF_CURRENT.md`. These instructions override older Task0/release sequencing below.

## Library Codex status

Current merged Library sources: rescan PR97 `b405f499`; backup/rollback PR98 `c750313a`; early scope warning PR105 `7df2693b`; first shared native search PR102 `aa1e20f5`; physical-owner playlist references PR107 `41f3fb70`. Task32 survey is `SHARED_LIBRARY_SCREEN_SURVEY.md`; common cards/selection/columns/actions and mobile/Lab/Remote adoption remain unfinished. Task0 still waits for full Task32 completion.

Owner backup is complete/verified: private receipt `Backups/permanent-id-trial/full-library-b1a48164-2e9e-4bdb-8861-c71a038a0b92.json` covers19,872NAS metadata files and3local Downloads metadata files. The NAS snapshot also contains one nested version1 Library identity marker with a different UUID; it is already backed up. Do not infer that related parent-catalog preparation/sidecars are empty. Owner IDs remain NOT activated; request/approval are absent and the old finalizer is stopped.

Active Task31 PR110 `library/nested-owner-fence` head3e3c186 adds captured/live ownership checks during activation and registered enrollment. All418core tests passed/5ignored (92registry fixtures), strict all-target core Clippy passed and both final reviews are clear. The rebased core tree9c8fee04 matches tested4d0e9d3 exactly; platform CI is pending. Four regressions cover existing/late nested owners, final-commit recovery and post-activation nested enrollment while preserving cues/audio/ledger.

PR107 head6684d91 passed Android47990080309 and complete Windows/Linux engine47990080275 jobs; native tests/lint and Linux release build passed in47990080286, with Windows release/runtime/packaging still running. Local413core/5ignored plus all six final source-playlist cases and strict Clippy passed. Earlier test failures and generated-NAS-artifact lint failure remain recorded in PR notes/Build logs. No final combined release acceptance is inferred.

Essential remaining activation work: reconcile physical metadata owners (including parent catalog versus nested identity), physical-root planning, selected/smart/sync relinking and recoverable group backup/rollback with a device-bound request. Never delete the nested marker or remove a source just to evade the checks. Casing/tag-only/resource tuning remain follow-ups. Private detail: `Build/library-identity/MULTI_ROOT_ACTIVATION_NEXT.md`. No listening test is yet claimed; next real acceptance must verify the owner's playlists/cues and rollback after the group transaction is ready.

Engine Codex alone publishes RCs and acknowledged Downloader0.1.4 for the next RC. No household install, music-file change/reorganization or unsolicited analysis was performed.

## Library integration history

Historical checkpoints below retain their original status; the current section above supersedes older pending/complete claims.

Engine publisher checkpoint, 2026-12-07: rebased onto Library integration PR97,
main `b405f4993a707409537666a6bfa77187c92f067d`. Engine commits are identical
except preservation of both handoff paragraphs. No household activation is
claimed. Library lane is preparing full AMP-data backup/rollback-backed
activation; wait for its activation handoff before saying it is switched on.
Format3 deliberately fences older readers. Every desktop/server using the root
(including OFFICECOMP/Sager) needs current routing before activation; no LAN
acceptance claim while an older reader remains. Publisher has not activated the
NAS or changed household installations. Library lane owns backup/rollback proof.

Next RC delivery queue: Downloader0.1.4, merged source
`702a4cf03b0a45cb766fdb1cd081d59bfc5c17b6` (amp-downloader PR4), ZIP provider
import and embedded Save provider guide. Candidate:
`Build/downloader-provider-import/amp-downloader-0.1.4-windows-x64.ampplugin`,
12134472bytes, SHA256bc5a7c0473a05f5b299c712541bdaf8324ab3e11b9c821d6dd60f6ec62068299.
Source/ZIP identity checked; originating seven Rust tests passed. Publisher
reran all five package checks successfully with the normal local temporary
install path (log: `Build/downloader-014-publisher-check/local-temp-package-checks.log`).
The same verifier exceeded60s with its installation fixture on NAS; retained
in `package-checks.log`, not counted as passed. No descendant processes remained.
Catalog/release remain pending; do not claim0.1.4 published. Sole RC publisher remains Engine Codex.

Location-only registered rescan is in `library/registered-rescan` / `Worktrees/library-registered-rescan`:390core tests passed, strictClippy passed. Content reconciliation precedes metadata lookup and verifies all canonical records including offline IDs. Unknown new files explicitly require enrollment; no incomplete default preparation is published. Task31 remains incomplete. Activation PR90 head225f89d has387core+Clippy PASS; Android CI passed, Windows/Linux/engine integration in progress. No release or household data/installation changes.

Engine lane finding, 2026-12-07: headless run47969443452 exposed a generated-only
concurrent startup failure after the compiler mismatch was fixed. Command:
`python3 tools/smoke_coordination.py target/release/amp-prepare target/release/amp-cast`.
One of two simultaneous `amp-prepare <same generated root> --jobs 2` processes
exits with `Shared record busy; retry after reloading` at smoke line27. The
core/server unit tests, release build and preparation/energy smokes passed first.
Container-image jobs were skipped. This is a reported failure, not a root-cause
claim or a passed acceptance. Evidence: run47969443452/job147151490362 and
`Build/beat-this-export/headless-toolchain-47969443452.log`. Library owner should
qualify simultaneous first initialization; engine lane has not edited Part B or
weakened the smoke. PR95 changes only the two compiler pins.
The same failure remains on mainb405f499: run47971744327/job147159256652,
`Build/beat-this-export/library-headless-b405.log`. Core/server unit tests passed
first; the shared-startup scenario and container images still did not pass.

Engine publication checkpoint: RC38 is published and publicly verified; next
number is RC39. Its fixed source cut is5c9da7a, before later PR84/85 main-only
follow-ups. See Current delivery above for receipts and exact included changes.
Library Codex continues merging finished work; Engine Codex alone cuts/publishes.
No agreement step or owner approval is needed for the next test RC.


Owner coordination update, 2026-12-07 (supersedes older sequencing/release rules):

- **Engine Codex:** Part A loose ends and engine Tasks 6 onward, then 7–10 and 27. Do not start Part B.
- **Library Codex:** Part B Tasks 31–41 and 43, using `library/...` branches. Merge finished PRs to main; no RC publishing by this lane.
- **Task 0:** postponed until Task 32 shared Library has merged, to avoid conflicting file moves. Do not start it merely because Task 6 is done.
- **Task 31:** PR66 merged83fc34a; Engine Codex immediately rebased onto it. PR72 planning merged5c04cd2; PR73 staging merged7367819 after the RC37 cut. Preserve inactive/reviewed migration boundaries; no automatic migration is claimed enabled.
- **RC publisher:** Engine Codex alone. No agreement or approval step. The next small test RC takes everything on main at its cut; Library Codex only merges ready work and records notes here.
- **Next RC:** RC38 takes the next main cut. Engine Codex alone publishes; no agreement/approval step. RC37 source4c1fe07 is already published and immutable. Library PR73 staging merged after that cut and is queued for RC38; keep merging ready Library work.

- **Current published:** RC37 (release472781342, source4c1fe07, Android81) and Downloader0.1.3. Published assets remain immutable. Downloader0.1.4 provider-import package remains unpublished.
- **Engine progress:** PR63/67/70 developer export, Rust frontend and minimal event proofs are merged. PR75 bounded whole-piece split/merge/global-event proof is in qualification. Production decode/resample, optional runtime/model-pack distribution and annotated real-song accuracy remain open.
- **Library progress:** PR74 gated routing merged38054ccd; PR82 catalog initialization merged1358065cf69b61ab6408d7325dfc2c60ffde4db1 after Android47930979712, engines47930979922 and full Windows/Linux47930979880 passed. Task31 is incomplete; normal scans still do not adopt IDs and sync protocol1 remains unchanged.
- **Qualification:** Active library/identity-activation implements an explicit single-root JSON/catalog activation transaction and journal recovery. Format4 fences the commit window; format3 commits authority. Original preparation/audio are retained; unexpected recovery state requires review. Additional sources remain explicitly unsupported in activation pending ownership work. 387 core tests passed (5 ignored) and strict all-target Clippy passed at f0ceb6c; final independent reviews clear. Includes checkpoint/error/normal-read/edit, automatic scan recovery, retained-evidence rejection and queued source publication. PR90 platform integration running after rebase; initial CI stopped on main module ordering and Android NDK archive download. Source-only: no user library or household installation changed. Evidence in REGISTERED_PREPARATION.md and Build/library-identity/identity-activation-*.log.
- **Next:** catalog initialization merged in PR82 (1358065); finish activation recovery review and source qualification. Afterward qualify normal rescan reconciliation, remaining reference consumers, casing/tag-only identity, server/Android/offline and resource/full-app acceptance before enabling migration. No ID migration is claimed active. Performance.rs edits remain three test-field initializers only.
- **Provider import:** Downloader PR4 merged702a4cf, with embedded Save provider guide (.md), reviewed ZIP import and retained backups. Windows47826973797 passed. Local0.1.4 package: Build/downloader-provider-import/amp-downloader-0.1.4-windows-x64.ampplugin. No release/household installation by this lane; Engine Codex alone publishes RCs. Original music/tags/cues/playlists/household installs remain untouched.


## Published checkpoint — 2026-12-07



RC36 is public: https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.36 . All requested PR47 and PR52–58 plus release PR59 merged. Main19954d02b6970c0e141913b316e115158a4e795c contains tested sourcee53454c3a5d3034658a04bba51f474fe5391cb12, tree29fe10daae6cbec41b1de649d7c4afd45be57e72. RC35 and RC36 published assets are immutable.



Downloader0.1.3 for Windows is public, with its catalog updated through downloader PR3. Package SHA2567139740324a45237e0e91322eed32ec8095f1fa50af4d9d65d766c6771fc3851,size12081434. Android downloader distribution/physical handoffs remain open.



Qualification: full Windows/Linux workflow47782398924, engines47782398937, Android beta47782399013, native broadcast47782398948 and78 card interactions47782398905 all SUCCESS. Unsigned release build47779971702 SUCCESS; its Android runtime is identical to final source (later desktop-only corrections). Seven historically signed APKs, code80. All41 remote hashes/sizes verified,14 updater packages verified publicly without authentication. Fresh isolated desktop/server installer verification passed; no apps started, household installs and original music unchanged. Representative actual Player and loaded DJ fader captures inspected. Evidence V:/AMPVerse/Build/rc36-delivery/{PUBLIC-VERIFICATION.json,FULL-RELEASE-VERIFICATION.json,installer-fixture-proof.json,draft-upload-verification.json}.



## Current development checkpoint — 2026-12-07

- **Task24:** PR60 merged main08c007019a4621da902b65d740ef827fac91f0ee, source98b1ad9. Default Android Player/DJ/pads use shared float master/limiter independently of casting permission. Pad-first startup, explicit hardware error and mono decoder reset are fixed. Private cue stays separate.16native47799998702,78UI47799998725, Android beta47799998570,123local audio tests and249Java compile passed. Physical ten-transition/±1LU acceptance remains open.
- **Task25:** PR61 merged main4c0761b3ea3e8cfe70a30889fe3a96321c69e9e2, source36ba50f. Android filtered/selected bulk content review uses bounded owner-specific field saves with progress, cancel-after-current and complete failed-song reasons.80UI47802071817,16native47802071768, Android beta47802071592,7worker tests and252Java compile passed. Original audio/cues/playlists stay protected. Managed-offline outbox and optional speech analysis remain open.
- **Task6 metrics:** PR62 merged6077d3cc23d51532a337645bfacbb74c39f68b70.10tests passed on Windows/Linux47803055796 and locally. Read-only evaluation includes beat/downbeat F1, coverage and late drift; no real-song accuracy result is claimed.
- **Task6 model proof:** active PR63 feature/beat-this-export, V:/AMPVerse/Worktrees/beat-this-export. Exactf29a310 workflow47806373040 passed all five Python ONNX and standalone Rust ORT comparisons against PyTorch. Generated audio yielded26beats/6downbeats; all event deltas0ms. Python export process peakRSS1682194432bytes is an experiment measurement, not a production RAM requirement. Source/model hashes and receipts are in docs/BEAT_THIS_EXPORT_EXPERIMENT.md and docs/benchmarks/beat-this-*.json. Local Rust check stopped before compilation on registry mtime error87; actual Linux compile/execution passed. Standards and Spec reviews found no issues in this increment.

This is export/runtime feasibility, not an installed neural engine: Rust frontend/postprocessor, real-audio/chunk parity, annotated accuracy, resource qualification and optional model-pack distribution remain open. Base player/neural dependencies and original music are unchanged. No model weights are uploaded as distributable add-ons by the experiment workflow.

## Next work and releases

Continue PartA and engine Tasks6 onward, then7–10/27. Do not start PartB; Library Codex owns31–41/43. Task0 waits for Task32's shared Library merge. Rebase onto Task31 immediately when it merges. Keep the `Library Codex status` section above current. Engine Codex alone publishes: next plannedRC40 takes all main at cut, with honest notes about unfinished acceptance. No agreement/approval stop. RC35/RC36assets remain immutable.

Remaining acceptance: real-music/phone listening and strict±1LU, authenticated Genius metadata, Android/Remote Genius, optional speech/structure engines, later LAN/reliability/meeting work. Do not call the full queue complete. Source/builds stay onNAS; V:/AMPVerse/Source is independently dirty and must not be overwritten. Current evidence/memory checkpoint: C:/Users/pfgpe/.config/LIFEOS/USER/MEMORY/ampverse-rc36-20261207.md.


## Beat-event proof continuation (2026-12-07)
PR70 source3e3e19e passed standalone oracle47831010486, full workspace/build47831010457 and Android beta47831010474. Five model fixtures and eight adversarial fixtures match event counts/times exactly. Receipt: docs/benchmarks/beat-this-events-rust-report.json. This is developer proof only; production pack, chunking/resampling, confidence and annotated listening accuracy remain open. No owner music or preparation changed. RC37 is still unpublished: candidate31e0d27 held after actual compact UI screenshots; PR71 corrects initial mixer priority before recut. Task31 PR66 remains open; Task0 still waits for Task32.
## Dynamic mixer continuation (2026-12-07)
PR71 original regression b37e67e failed exactly the hidden initial fader case at1280x720/150%. First correction beb6ec0 passed that new regression but exposed12 layout regressions (browser/footer space, compact fader clipping, old platter-order assertion). Current724eb7a removes duplicate compact toolbar, reserves full footer, derives rack from actual viewport and preserves divider preference; checks pending, not ready to release. Do not publish held RC37 candidate31e0d27. Re-render actual small/scaled and full-HD startup before merging/cutting. PR70 merged0a8e0b70099e5b009c22aa929eb8b5f69de9537b with independent oracle/build/Android gates passed on source3e3e19e plus docs-only evidence2b03b8a. Task31 PR66 remains open as checked today; Task0 waits for32. No screens taken over or owner media modified.


## Compact layout qualification correction
Source18675ea failed7tests (640passed), recorded Build/compact-layout-sixth.log. Native standalone scene bypass expanded failures and is reverted; no claim it fixed startup. Current correction uses remaining clipped height below the card top, not full inherited clip height. Still needs startup/default/max-divider qualification and actual captures before RC37. Earlier b96a345 passed644/647 tests, with3layoutfailures. No release published.


## Current integration checkpoint (supersedes older pending-Task31 notes)
Task31 PR66 merged83fc34a5c3363b4bcb4778a89fa95e49dcb1c794; PR72 preparation-record planning merged5c04cd27457eee358f8dd93aceda9f52e66bd15c. Engine/UI branch was immediately rebased onto5c04cd2 as requested. Both handoff conflict sections retained; owner media unchanged. Latest pre-rebase measured-layout sourcec3a9640; current tree retains it. Windows sourcee9ccc12 passed650tests with one narrow-crossfader failure; current code moves that crossfader before the cards. Startup default/max-Library faders passed at e9ccc12. Current reservation measures minimum actual row geometry and removes variable slider travel for stable feedback. Fresh rebased checks and actual capture verification remain required before merging PR71 or cutting RC37. RC37 remains unpublished; source31e0d27 is still held. Next release includes all main at cut, including Library work; Engine Codex remains sole publisher.

## RC37 replacement candidate R3 (unpublished)
Prepared from main5c04cd2 plus PR71 headb19e4e1, retaining version1.1.0-rc.37/Android81. R2 source31e0d27 remains held and must never be published. This replacement includes PR70 beat-event proof and Library PR66/72 permanent IDs/preparation planning. Windows full tests passed before rebase atc3a9640; combined candidate and actual screenshot checks remain required. PR71 must merge before release publication; final main inclusion/source tree must be rechecked at cut. No owner installs or media changed.
