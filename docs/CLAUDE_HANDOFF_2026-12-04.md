# AMP Verse continuation handoff — 2026-12-04

**Historical checkpoint, superseded by `CLAUDE_HANDOFF.md` (2026-12-05).**
RC35 is now published/frozen. The on-load Task 24 work described below as
uncommitted was subsequently committed and pushed. Use the current handoff for
status and the owner's source-only/no-release authorization boundary.

Latest additional owner request: Requests must be available in server Studio DJ and Remote, searching the full host library as the user types. Source branch `fix/remote-dj-requests` extends the Balanced branch. See `REMOTE_DJ_REQUESTS.md` for the implemented paths and the remaining release qualification. Do not lose the separate uncommitted Task 24 volume work while integrating this branch.

## Release boundary

Public release remains RC34. Work below is source-only in draft PRs; no household app restart, installation or release is claimed. Continue the owner's current `AUTO_MIX_ENERGY_TASKS.md` queue. Task 24 remains open.

## Qualified source already on GitHub

- Task 23 transition reports: draft PR 45, `feature/transition-reports`, commit `ef2e9241ab08a299a9cd4dae80dc655157c4f900`. Exact full Windows/Linux, engines, Android beta, Android native audio and 56 UI checks passed. Packaged server report flag/export was tested on an isolated loopback fixture.
- Task 24 first pass: draft PR 47, `fix/shared-loudness`, commit `62fb4c069585f097776e6dca1edb9d261357bbee`. Shared -14 LUFS target, bounded main-section measurement, protected preparation proposals, broadcast peak limiter replacing the second loudness follower. Exact engines workflow 47399309001, full 47399308451 and Android beta 47399308447 passed. Generated real FFmpeg fixtures measured -14.0 to -14.5 LUFS with peaks at or below -1.5 dBTP. This is not physical listening qualification.

## Balanced playback correction

The owner clarified that songs changed too soon, not that blends were too short. `fix/balanced-duration` branches from the qualified Task 24 first pass. See `BALANCED_DURATION.md` for the new duration policy. Manual exits remain authoritative, and early section candidates cannot bypass the Balanced listening window. Final library tests: 225 passed, 2 intentionally ignored. The earlier full default core test run also passed integration tests; final extra early-marker regression was then added and passed with the library suite.

## Uncommitted Task 24 continuation — preserve this work

Active source: `\\LAG-qnap\Dev\AMPVerse\Source`, branch `fix/shared-loudness`. There are uncommitted on-load volume changes; do not reset or overwrite them:

- Optional core `playback` feature, `loudness_probe.rs`: bounded session-only measurement for unprepared local music; child processes cancel when their owner is dropped. Prepared songs use their existing measurement. Three excerpts, at most 30 audio seconds, eight-second overall deadline; explicit errors rather than substituting songs. Clips shorter than three seconds have an explicitly reported exemption.
- Desktop gain belongs to each loaded `Source`, so a late worker cannot alter the replacement deck. Pending measurement does not consume audio. Clearing the source cancels measurement. Added regression tests for these ownership rules.
- Server decode and transition reporting use the actual measured decision and its stated basis.
- Three test fixture `Source` initializers were repaired after the first all-target check identified missing new fields.

These continuation changes are NOT yet qualified or pushed. Next: run core with the playback feature, the actual child cancellation test and ignored generated f12 FFmpeg test; desktop all-target check and Source ownership regressions; server decode/handoff tests; strict Clippy and workspace formatting. Add explicit f12 CI execution before pushing. Audit short-clip semantics and error paths.

Task 24 still needs Android gain before quantization in both PCM paths, master limiting and clock/marker latency tests, shared target UI/sync, limiter telemetry and ten real transitions/listening checks. ExoPlayer volume above one is not a solution: it clamps. The existing Android path clips/quantizes before the desired master stage.

## R&B playlist data issue — confirmed, not repaired

Read-only inspection of installed local server RC31 found R&B playlist `smart_demo`, 172 songs, selected genres `R&B` and `soul and r&b`. Genre matching itself does not alias hip-hop to R&B. Some admitted MP3 tags are demonstrably conflicting:

- Track 3661: Rihanna, Only Girl In The World (Liam Keegan Mix), embedded genres `R&B` and `Quick Hit/R&B`, 128 BPM.
- Track 10041: Ante Up (Robbin Hoodz Theory), embedded artist `B2K/Funkmaster Flex/M.O.P.`, genres `R&B` and `Soul and R&B`.
- Track 10210: Yeah Look At Me Now (Transition Dirty), DjStarski, genres `R&B` and `Electro / Dutch / Fidget / PartyBreaks / RnB`; website-spam metadata and several related EDM bootlegs in the same pack.

Earlier cleanup did not resolve these conflicts. Do not claim all genres were fixed. Exact DJ edits/mashups must be identified independently; original artist genre is insufficient. No MP3, cue, playlist or household database has been modified in this investigation.

Latest active desktop saved session separately showed Kitty, Chill/Full, with pop and hip-hop explicitly allowed. This does not prove what was loaded when the owner heard the R&B problem. Do not dismiss the earlier report using the later snapshot.

Installed local server APIs used read-only: `/api/studio/playlists`, paged `/api/studio/tracks`, and `/api/studio/tracks/{id}/preparation`. Preparation write API forces manual override and revision checks, so do not use it for a blind genre-only bulk rewrite. A coordinated tag correction must preserve audio identity, existing preparation and playlist references. Ambiguous versions need a review queue rather than guessed tags.

## Practical environment

Use NAS source/build storage. Balanced worktree: `\\LAG-qnap\Dev\AMPVerse\Worktrees\balanced-duration`. Shared build target: `\\LAG-qnap\Dev\AMPVerse\Build\target`. Private Windows build wrapper `C:\Users\pfgpe\.codex\storage-migration\run-loudness.ps1` accepts optional `AMP_BUILD_SOURCE_DIR` to choose a worktree. Serialize Cargo builds sharing that target. NAS incremental-cache finalization emitted an access-denied warning once; the test run still completed successfully. No local build-copy migration or destructive cleanup was performed here.

Continue in background while the owner uses the computer. No physical-device, speaker, LAN takeover or musical listening acceptance is implied by synthetic fixtures.
