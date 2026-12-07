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

## Current action: release, no new feature work

Owner explicitly requested merging PR47, PR52, PR53, PR54, fix/addon-actions (PR57), feature/downloader-launcher (PR55), feature/genius-local (PR58), and fix/tv-library-parity (PR56), then publishing RC36 and amp-downloader 0.1.3. Unfinished parts are release notes, not holds. Keep at most 2–3 active branches after consolidation. Queue authority is docs/AMP_VERSE_IMPROVEMENT_QUEUE.md, including new Task43 auto-organize after import.

## Current source and evidence

- Active integration: V:/AMPVerse/Worktrees/genius-local, PR58, source409cbfa; it includes Task42 integration of committed downloader host d98dfdf and the one-catalog updater f99a9ea.
- Task24 PR47 source48c367b passed all five workflows. Real-music rendered peak checks passed; four strict short-term loudness dips also existed without the limiter. Legacy independent-track Android migration, physical listening and complete loudness acceptance remain open.
- Task25 PR52 e033b34: field-only content review on server and analyzed local content URIs, preserved newer cues/metadata, Library marking; optional explicit-speech model, bulk/offline/outbox work remains open.
- Task26 PR53 75b75ec plus subsequent AppCompat fader lint correction in Task42; Task28 PR54 e109a48 includes later six-slot/short-layout capture correction. Physical phone and latest complete visual acceptance remain pending.
- Task42 PR57: actionable card/badge/confirmation, durable Android update-all, core restart after optional installs, retained verified pending packages, expected-owner registry checks. Downloader host integration shares one pinned catalog; updated catalog metadata merged in amp-downloader PR1 (afa35e1), without changing v0.1.2 binaries. API-2 downloader runtime and TV parity are included in release merge scope. Task42 detail/action polish and full native card acceptance are still open.
- Genius PR58: local 25/50/hour recommendation, Clean policy, duplicate exclusion, preferences/rejects/ratings/saved playlists, preview/save/start DJ; optional Genius official metadata proposals and LRCLIB synced lyrics, cache/editor. Verified audio identity required for durable cache; unidentified lookup is session-only. Manual lyric layer stays separate from provider cache. Optional Genius token uses existing protected storage. Never write music/tags/preparation automatically.
- Proven local checks: 2/2 earlier Genius core tests and 1/1 earlier headless UI test passed. Later preference, lookup, cache/edit protections and merged-host revisions still need current-source checks. Lookup pre-integration compilation passed. Do not extrapolate those receipts to the final release.
- Latest earlier CI failures were actionable Clippy issues (collapsed if, boxed update event, test module placement); source corrections made. New lookup checks and final batch checks remain required. Optional authenticated Genius live check requires owner configuration; never claim it ran without a token. LRCLIB live smoke test is explicitly ignored unless requested by test command.

## Build/runtime constraints

Main V:/AMPVerse/Source contains separate dirty maintenance work; do not overwrite it. Use isolated worktrees for merges/release, keep source/build artifacts on NAS. No screen takeover, household native installation, original music/tag/cue/playlist modification was performed in this continuation. Existing RC35 assets stay immutable. Publish RC36 through standard versioned manifests and the persistent Android signing identity.

Local Rust launch sometimes returns Windows error193; report it as tool failure, never as test pass. Formatter at C:/Users/pfgpe/AppData/Local/AMPVerseBuildTools/formatter needs the D:/CodexBuildCache/amp-native-tools/rustup/toolchains/1.100.1-x86_64-pc-windows-msvc/bin DLL directory on PATH. Evidence logs are in V:/AMPVerse/Build/task25-policy (genius-core-tests.log, genius-ui-tests.log, genius-lookup-check.log, genius-lookup-clippy.log, addon-merged-check.log). Historical detailed handoffs remain in git history and task worktrees.
## Release integration checkpoint (2026-12-07)
All eight requested PRs (47,52–58) are merged to main (415b824). Downloader v0.1.3 is public; catalog PR3 is merged (4e40179), exact package SHA7139740324a45237e0e91322eed32ec8095f1fa50af4d9d65d766c6771fc3851, size12081434. RC36 release branch bumps desktop/Android to1.1.0-rc.36/code80; combined checks pending. After publication continue the replacement queue; do not stop at release. Physical listening, authenticated Genius, Android Genius/Remote surfaces and unfinished subitems remain explicitly open. No original music or household installs changed.

