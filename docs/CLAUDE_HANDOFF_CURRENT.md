# AMP Verse release handoff — owner queue replacement, 2026-12-06

## RC39 candidate — packaging in progress

Release branch `release/rc39` starts at main `8c6ce3a67226168506c6b0255608b6b0ba21ffeb`.
Versions: desktop/server1.1.0-rc.39, Android83. RC38 stays immutable.
The codec-free updater preservation/rollback regression and strict updater Clippy
passed locally; seven update-manifest and one engine-metadata checks passed.
RC39 will omit the two codec-bearing fresh Windows installer bundles while
matching codec source provenance is unresolved. Normal portable/core update
packages retain installed tools/settings; no household install is claimed.
Downloader0.1.4 is qualified and queued for publication/catalog update with this
batch. No RC39 assets or Downloader0.1.4 are published yet. Details and remaining
limits: `RC39_TEST_NOTES.md`. Library activation remains owned by its lane; all
shared-root clients must be updated before activation. Part B is not taken over.

## Current source and next release

RC39 PR101 source4be03dffbdd59794e37c6c9f7f011d49eb7b3856 (Android83) is in
fresh exact-source checks; private stage Build/rc39-delivery-r2. Initial native
47980987897 passed17/18 and timed out closing nested AndroidX scenarios after
assertions. The fixture teardown is now serialized; native47982778535 must prove
it. RC38 remains immutable. RC39 portable/core updates preserve installed tools;
two codec-bearing fresh Windows installers are omitted while source provenance
is unresolved. Downloader0.1.4 draft assets are hash verified; catalog PR5 remains
unmerged until public verification. Neither release is published yet.

Engine branch feature/beat-windows-model adds explicit Windows CPU model/MP3
proposal qualification. Transfer tests pass; actual inference is pending. The
opt-in artifact includes only MIT model, generated fixtures and upstream license,
no runtime/decoder/owner media. Production model pack/caller and annotated
accuracy remain open; see BEAT_WINDOWS_MODEL.md. Task0 waits for Task32; PartB
stays with Library Codex.

Library reports PR98 head4978ab752d35bc2550d3d441076fa6a1eab04bd7 under fresh
checks and owner backup hash verification; activation is not claimed enabled.
It enters the next frozen release after merge. Shared-root older clients must
be updated before format3 activation. Root retains sole RC publishing.

## Current delivery — RC38 published, 2026-12-07

Current engine increment: `feature/beat-hq-decoder-bridge`, from PR96 merge
`9b54747b11d3165c63d79e1bb3b92017e8e1d288`, already including Library mainb405f499.
The SWR candidate is disqualified and manual-only. A separately selected external
Windows HQ decoder passed all12 resampling and three MP3 waveform comparisons
with identical values/counts; no existing app decoder was changed. The Rust
process→decoded snapshot→worker→proposal check passed all nine mandatory WAV/MP3
cases at0ms in native47977112857. Windows10host tests/Clippy also passed.
See `BEAT_HQ_DECODER_BRIDGE.md` and its receipt;
no production neural caller/model pack or Windows model execution is claimed.
PR95 compiler fix is merged; the shared-startup smoke remains failing onb405f499
and is recorded under Library Codex status. RC38 is immutable; RC39 is next.

[RC38 is published](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.38)
at 23:24:34 UTC (3:24 p.m. Los Angeles). Release ID472990143; Android82.
Published source: `5c9da7a0d346183ca33324da82404de5916cf3e8`; tested merge:
`908d5ba1db4ec009eb6e9de4070d67057f0977fa`; tree:
`8550547d90805e8a58efadb516931dd1271318ed`. PR83 merged as93aaea7.
All41 public assets, hashes/sizes and14 updater entries were verified without
authentication. Seven APKs retain the historical signing certificate. Windows/
Linux workspace, strict Clippy, engines, packaged stems, Android native/UI,
embedded installer and fresh isolated desktop/server installer checks passed.
132 release-source image dimensions were verified; actual1080p/1440p layouts
were inspected. Receipt directory: `V:/AMPVerse/Build/rc38-delivery-r1/`, sealed
by `PUBLISHED_IMMUTABLE.txt`. Never alter/rebuild those published assets.

This cut includes PR80 measured fader/pad reservations and naturally sized pitch/
track controls, plus Library staging/preparation routing merged before the cut.
Short/enlarged views still use deck scrolling; Linux reset glyph polish remains.
No household installation, physical listening, owner-media edit or unsolicited
reanalysis was performed. Real-music leveling/listening and annotated beat
accuracy remain open. The optional neural model pack is not shipped.

**Continue development:** PR84 source-rate MP3→resample→model proof and PR85
reviewed-grid publication protection merged after the fixed RC38 source cut;
they are main-only follow-ups for the next test build, not RC38 payload claims.
PR84 passed38 local tests/Clippy and native oracle47933039353, with0ms event
error at44.1/48kHz. PR85 reproduced a reviewed120→128BPM overwrite, then passed
356 core tests (5 ignored) and strict Clippy; automatic results now use the
existing proposal path when only grid_reviewed:true protects the song.

**Engine progress after RC38:** PR87 merged as
`5fb645f856dccf7261adcf41f53c7005c2e7c6cc`. The explicit local-pack beat worker
passed34 Windows /35 Linux unit tests, both strict Clippy checks and6 harness
tests. Real-process run47949009127 matched all three independent generated
inputs at0ms event error, including3001frames/three chunks (236beats/65downbeats).
Peak RSS was322/319/1135MiB;13 malformed invocations returned controlled errors.
Receipt: `benchmarks/beat-this-worker-process.json`. The first oracle attempt
failed before worker execution on tuple indexing; fixed with regression coverage.
This is numerical fixture parity, not annotated musical accuracy or an installed
analyzer. RC38 assets remain unchanged; this work is for later integration.

PR88 proposal-only publication merged as
`5b456cf720561ba9ea2262becc5e11185b162e56`: an explicit mode in the existing guarded
preparation transaction, preserving all active values even on unreviewed songs.
Initial promotion/missing-source/stale-snapshot failures were reproduced;363 core
tests (5ignored), all-target Clippy and fresh Spec/Standards review passed locally.
Registered routing/missing-record acceptance passed. Final PR88 engine CI
47951672057 and Android47951671997 passed. Earlier engine47951359765 was superseded/
cancelled, not passed; desktop47951672078 remains pending. The source-only
merge adds no production queue caller or model activation.

PR89 typed host response validation merged as
`12dbde984e201a7a76d196f6d3010fe7471ddc67`, after rebase onto Library PR82.
All376 combined core tests (5ignored), strict Clippy and fresh reviews passed.
The module-list ordering was missed by the earlier targeted formatter invocation;
broader CI caught it. PR93 merged the one-line canonical ordering correction as
`ce87c28466ee01950f85855a895a7aa512f082a9`; corelib rustfmt check passed.

**Merged: PR92 `feature/beat-host-integration`**, worktree
`V:/AMPVerse/Worktrees/beat-proposal-publication`. It joins the actual pinned worker,
typed validator and guarded proposal writer in generated temporary libraries.
Native run47963223721 passed all three cases at0ms event difference, exactly one
proposal each, with reviewed preparation and source audio unchanged. Receipt:
`benchmarks/beat-host-integration.json`; artifact16124982424 SHA256
160ddcd517f63ab22b0dde7fbe2aa762802b400a6c9c4efe668c6fb6b582699f.
No owner-library argument or production queue/UI/installer is added.

The event-driven process owner uses push cancellation and one-shot deadlines,
terminates the namespace on every parent outcome, then bounds tree cleanup/IO
drain. Fresh Spec review found a parent-exit/live-descendant gap; an actual
regression failed before the fix and now passes for success/failure parent exits.
Windows host6tests pass (1ignored fixture), Linux host6pass/1ignored; strict Clippy
passes. Core378pass/5ignored and Clippy pass. Cancellable publication checks the
actual commit guard; late cancellation rolls back both file and SQLite storage
without completing its lease. Fixes-only review cleared the concern; Standards
has only an optional duplicate socket assertion helper note. First broader PR92
CI47963223773/47963223812 failed solely at module-order formatting; the correction
is on main and brought into this branch. They are not claimed passed. New broader
checks will follow the corrected push.

Next: production host/process selection, cancellation/retry ownership, resource
budgeting, model installer/retention and variable-grid approval/consumers. Windows
model execution, compressed production input and annotated real-song accuracy
remain open. Task7 research is saved uncommitted in the old beat-this-whole-frontend
worktree at `docs/STRUCTURE_MODEL_PACK_RESEARCH.md`; model/source MIT evidence is
separate, four aligned stems are required, and ClubCraft's label/four-bar snapping
must not be copied unchanged. Decoder-bridge primary-source research is underway.
No owner-media changes or household installation occurred. No PartB implementation
or Task0 split was started; Task0 still waits for Task32.

Engine Codex owns publication; **RC39 is next**. Library Codex owns PartB and
merges ready PRs only. Task0 still waits for Task32. Keep working after progress
reports; no approval stop for authorized beta delivery. Preserve the independently
dirty `V:/AMPVerse/Source` checkout. Optional old D: installer-fixture cleanup was
blocked by automatic approval review ("blocked by policy"); it remains untouched.

## Previous delivery — RC37 (2026-12-07)

**RC37 is published:** https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.37
Published19:39:46UTC /11:39amLosAngeles. Release472781342; Android81.
Source4c1fe075efbf75a8227389c830cc7c1abaee6eae; testedmerge27ca1fce6b2cd328d346c65a34630f520627f5a2;
tree3979808e1ce66f606eb495b06fdde16d8120000d. PR65mergedb61142c.
All41publicasset hashes/sizes and14updater entries verified without authentication;
Windows setup and APK downloads are available. Seven APKs retain the historical
signer. Windows/Linux workspace tests, strictClippy, engine checks, Android
native/UI checks and isolated fresh desktop/server installer tests passed.

PR71merged3d1047a fixes initial fader visibility and the Library divider using
measured control geometry.132actual captures were verified; small/scaled and
large views were visually inspected. Known beta limits: short deck allocations
put platters/full deck details and lower cue rows behind card scrolling; some
Linux reset glyphs need font polish. Keep improving these after this release.
Never claim every control fits simultaneously or physical listening passed.

**Continue now:** qualify PartA PR80fix/deck-pad-budget b8664c7 after the
visual platter/fader rebalance, then publish the next qualified maincut asRC38.
Earlierd6371f0 passed Windows/Linux gates and132captures showed cue rows fixed;
1440p still starved fader travel, so currentb866 adds proportional platter
space and an800x700 minimum-travel regression. New gates/captures pending.
Task6 foundations PR75/77/78/79 are merged (chunk/waveform/PCM16/MP3 parity).
PR81 sourced611884 adds nativeHQresampling:35localtests/strictClippy and
oracle47925412605 passed all13cases with exact lengths and0f64/f32error.
Pinnedwheel and nativeABI/header/compiler/library provenance are recorded.
Next engine step joins source-rate decode/resample/model whole-song output,
then optional worker/modelpack and protected grid proposals. No production
neural pack or annotated musical accuracy claim. Do not recreate the existing
evaluator (10checks passed). PartB remains Library Codex's lane; Task0 waits
forTask32. RC37 remains published/immutable; owner media/installs untouched.

Evidence: `V:/AMPVerse/Build/rc37-delivery-r3/` contains source-cut.json,
PUBLIC-VERIFICATION.json, FULL-RELEASE-VERIFICATION.json, UI-VISUAL-REVIEW.json,
installer-fixture-proof.json and signed-APK receipts. AllR3gate IDs are recorded
there; full47890178001 passed. Published R3 assets are sealed immutable.
No household app installation, owner screen takeover or music/preparation edit
was performed. The owner was notified to update the AMP Verse card in Add-ons.
Automatic approval review blocked cleanup of the isolated D: installer fixture
with “blocked by policy”; it remains in place, with evidence retained on NAS.

Earlier checkpoint sections below are historical evidence. This delivery status
and the current owner working/ownership rules govern ongoing work.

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



## Library Codex status

Latest verified Library checkpoint (December 7, evening): registered rescan is merged via PR97 b405f499. Full metadata backup is COMPLETE: private receipt `Backups/permanent-id-trial/full-library-b1a48164-2e9e-4bdb-8861-c71a038a0b92.json` covers 19,872 NAS metadata files (906,354,353 bytes) and three metadata files (61,805 bytes) in the saved local AMP Downloads source. Music files are untouched.

Correction: the earlier catalog-only count missed that additional physical source. `music_sources::list` and the full-backup receipt confirm it. PR98 deliberately rejects multi-root activation; no owner activation request or approval is written. Finish explicit additional-source identity/preparation ownership before saying Task31 is switched on. Casing, tag-only identity and resource tuning remain nonblocking follow-ups. Engine Codex has been warned and remains sole RC publisher, including queued Downloader0.1.4.

PR98 final head e647124 has408 core tests passed/5ignored, strict core Clippy and clear independent Spec/Standards reviews. Final native/Android/engine checks47983306829/47983306852/47983306861 remain running. Prior native653passed/one cache test artifact-count failure was corrected; a subsequent formatter-edition mistake was corrected using workspace2024 settings. Local native Rust process-launch error193 occurred before app compilation and is not counted as a pass.

Task32 survey is `docs/SHARED_LIBRARY_SCREEN_SURVEY.md` in PR98. First implementation PR102 (`library/shared-browser`,86e3220) shares native metadata/path search across Library/Player/DJ and excludes nonmusic only in DJ. Three new fixtures and clear independent reviews; platform test execution remains pending. Cards/shared selection/columns/actions and mobile/Lab/Remote adoption remain open. Do not claim Task32 complete.

Library merge checkpoint (2026-12-07): PR90 recovery activation merged as `b4a810a621223928f32f8ed6173a57c283511c8e`; PR91 registered rescan was stacked, then integrated to main by PR97 as `b405f4993a707409537666a6bfa77187c92f067d`. Both exact sources passed Android, Windows/Linux and engine workflows. Local registered-rescan qualification:390core tests/5ignored and strict Clippy passed.

Owner's current beta rule: finish Task31 to switched-on in the next test RC, with a full AMP-data backup and visible path-ID rollback, never music-file writes. Casing, tag-only identity and resource tuning are follow-ups. PR98 (`library/activation-backup`, worktree `V:/AMPVerse/Worktrees/library-registered-rescan`) contains backup/restore recovery, idle-only native controls, new-content enrollment and alias normalization. Latest core run:405passed/5ignored; strict all-target Clippy passed after a lint-only correction. Native/cache and platform qualification are still running. The owner NAS backup is copying19872metadata files to `V:/AMPVerse/Backups/permanent-id-trial`; it is not complete. No owner activation request is written and no installation/RC is changed by this lane.

Task32's required written source survey is in PR98 as `docs/SHARED_LIBRARY_SCREEN_SURVEY.md`; shared-browser implementation starts after activation is ready. Downloader0.1.4 was explicitly requested from Engine Codex and is in the publisher's queue below. Engine Codex remains sole RC publisher.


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

Continue PartA and engine Tasks6 onward, then7–10/27. Do not start PartB; Library Codex owns31–41/43. Task0 waits for Task32's shared Library merge. Rebase onto Task31 immediately when it merges. Keep the `Library Codex status` section above current. Engine Codex alone publishes: next plannedRC39 takes all main at cut, with honest notes about unfinished acceptance. No agreement/approval stop. RC35/RC36assets remain immutable.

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
