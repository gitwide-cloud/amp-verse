# AMP Verse — improvement task list

## Corrected owner contract — 2026-12-15

[SYNC_OWNER_CONTRACT.md](SYNC_OWNER_CONTRACT.md) supersedes conflicting earlier
sync/visibility requirements: back up ALL music/playlists; Private is hidden and
accessible by direct link, Unlisted exposes only its name and requires approval,
Public is accessible to paired devices. Per-song checkboxes affect only that
client's offline downloads. Shared lists follow their owner; editing requires
an independent copy. Smart lists update only through explicit review. Do not
ship the earlier default-off backup/upload restriction prototype.

Private links require a paired device. Removing phone audio keeps its server
backup, and servers share pairing trust without mirroring libraries. Remove
Stations from the product. Keep casting, playlist streaming and optional offline
downloads, and make Join play synchronized live audio with minimal latency.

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

## Additional owner fix backlog — 2026-12-14

[The supplemental fix backlog](AMP_VERSE_FIX_BACKLOG.md) adds Batches1–15 and the owner's release-acceptance rules. It supplements this queue. Reported completed items require code/release verification; private audit details stay outside the public repository. Engine Task8 continues; app/library edits must respect current ownership. Future release notes start with **Not in this build yet**.

## Qualified candidate — RC53 (2026-12-14)

PR230 merged (`e9d104e3`), identical to qualified source `889a02dc`.
All seven final-source release workflows passed, including Windows/Linux
update/restart/rollback, Android92 UI/25 native tests and optional section packs.
RC53/Android97 is staged and awaiting owner-only existing-key signing; it is
**not published**. RC52 remains the available updater release. Task8 fluid-key
implementation is included, while real-song accuracy stays open. Task9's native
queued-section/countdown prefix merged after the RC53 cut via PR228 (`6d32deac`)
with all four final-source workflows passed. Platter/waveform countdown PR233 and
bounded-lyrics PR232 (merged `28b54d47`, full Windows/Linux and Android checks passed)
are after the frozen RC53 cut. PR233 is still qualifying. Phrase sync, shared phrase
strip, cue rules, learning and Remote parity remain open.

## Current delivery — RC52 (2026-12-14)

[RC52](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.52) and Downloader 0.1.5 are published and publicly verified. Host source379c7dff / PR223 integrationbc714b1e have identical file trees. Android 96, 49 assets, 15 updater packages and eight owner-signed APKs; existing signing identity retained. All seven final-source workflows passed, including 92 phone UI cases and 25 native audio/JNI cases. Windows/Linux update, restart, rollback and preservation checks passed. Earlier releases are immutable.

This delivers the separate Playlist importer and To find workflow, official metadata-only service readers, ordered missing positions, explicit Library recording selection and persistent exact download delivery/recovery. See RC52_TEST_GUIDE.md and PLAYLIST_IMPORTER_TEST_GUIDE.md. API setup is required; live account and physical-phone acceptance remain owner testing.

Task 41 remains partial: Android unresolved placeholders stay local; cross-device placeholders, source-update review, ISRC/duration-assisted matching and private YouTube login are open. Engine accuracy, Task 8 fluid-key timeline, Tasks 9–10 phrase controls/mixing, advanced tricks and loudness 19/21 remain open. Keep other app/library work with its existing owner; Task 0 still waits for the shared Library.

## Delivered phone test batch

The owner asked to finish the current source fixes/checks, then implement the
[phone test batch](CODEX_PHONE_TEST_BATCH.md): playlist contents and checkboxes,
remaining Remote controls, Android Downloader delivery and protected Re-analyse.
This is a scoped update to Codex ownership; other Claude app-side batches remain
separate. These additions shipped in RC49 and are retained in RC50. Physical
phone and LAN listening acceptance remain owner testing, separate from the
passing automated checks. Preserve earlier release assets and tags.

## Owner addendum (2026-12-12)

This adds to the queue. Claude Code owns app-side playlist sync, Remote/web UI,
sharing and device lists; leave those batches alone. This lane owns releases,
legacy PR disposition, private review follow-through, engines, downloader
providers and the release side of Batch12.

Order: RC48 after PR178 platform rerun; resolve PR43/44/45/51/110 against current
main by qualified merge or closure with a reason; remaining RC46/private review;
provider/runtime work; then release packaging. Engine work continues alongside:
Tasks6,7,24, then8-10,27. Keep the19/21 loudness result and roughly2.13GB section
model peak near2GiB visible. Never change thresholds to pass. Detailed private
review findings and private provider artifacts stay outside the public repo and
release packages; their checklist is tracked privately.

Downloader providers follow that repo's PROVIDER_HANDOFF.md and
PROVIDER_ZIP_GUIDE.md. Prefer one portable ZIP per source across Windows/Linux/
Android. Bandcamp supports entitled purchase/free/name-your-price downloads,
album tracks, tags and artwork; streaming-only tracks stay unavailable. Android
ZIP import needs bundled Python, the same stdin/stdout protocol, temporary fetch
files, clear rejection of executable-tool ZIPs and physical-phone acceptance.
No Play Store release is planned.

Batch12: Windows/Linux Server contains DJ, Library, Player, Cast and engines.
Client Basic contains Player/Library/Remote; Full adds every official add-on.
DJ engine belongs to the DJ add-on, not Basic. Android stays one host app.
Agree exact names with Claude before asset renames; release and updater catalogs
must agree on Server/Client/Add-ons grouping. RC48 retains existing verified
asset names; distribution changes follow separately. No new signing keys,
password entry, owner music/tag/cue/playlist changes or D: project storage.

## Latest delivery - RC48 published

[RC48 test update](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.48)
is live: source/tag e9d8c75807b159424a58691d8f706e97f38e7f53,
PR181 integrated as55874b4d, Android92. All six exact-source workflows passed:
full49054180476, native49054182750, engines49054184863, UI49054187136,
server49054189654 and beta49054152587. Public catalogs and updater feed verified;
41 assets,14 updater packages,7 APKs signed with the existing identity.
No new keys, password entry, household installs or owner media changes.

Includes beat/grid preview and counter fixes, original eight-fold section-model
comparison/export/Rust-binding qualifications and updated manuals. Production
section worker/model-pack integration and musical accuracy remain unfinished.
Peak model memory2132500480 bytes leaves only14983168 bytes below2GiB; this is
not robust device-memory qualification. Strict real-music loudness stays19/21.
Physical phone, LAN, listening and endurance checks remain open.

Legacy PR43/44/45 closed because their heads were already merged; PR51 closed
because its documentation-only Task30 has been folded into Task37. PR110 is
being updated and qualified separately for a later release. RC48 is immutable.
The earlier RC47 delivery below is retained as history.

## Current delivery and source — RC47 published

[RC47 test update](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.47)
is published: release479365222, pinned source/tag
5457b779dd5c106fbfd1fc353bbbf825f8ee38df, Android91. PR169 integrated the release
source into main at e1041f2ba3a8c82d69e8ba0ae2d2df230df82406 by normal merge,
preserving the later engine changes. The owner resumed this already-qualified
cut after deferral; it was not silently rebuilt from advanced main.

The cut includes Claude's changes through PR164–168: laptop deck layout,
backup/storage preservation, offline Player/DJ routing, device pairing and
playlist ownership/sync/deletion behavior. Update servers, computers and phones
together; older clients do not support the new pairing/deletion contract.
See the release notes for the shipped scope and five suggested device checks.

All six required source workflows passed: full48922644191, server48922655246,
engines48922649640 attempt2, native48922646770, UI48922652623 and beta48922540982.
Windows/Linux tests, strict lint, builds, update/restart/rollback and sustained
CPU stem-worker checks passed, as did both container architectures,25checked-JNI
native tests and81Android interactions. Original engine attempt1 timed out in
javac startup before assertions; the one owner-authorized retry passed. The first
local signing attempt stopped before completion; the replacement signed and
verified all seven apps against the unchanged historical identity. No new Android
or update-signing key was created.

All41public assets match staged hashes/sizes;14updater packages and Android91
catalogs are verified. Unauthenticated catalog/download checks and an independent
public-feed check select47from36/46 for all four native roles. This is not an
installed-app UI/resolver or physical listening test. Evidence is the release's
[FULL-RELEASE-VERIFICATION.json](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.47/FULL-RELEASE-VERIFICATION.json).
RC46 and RC47 staging/publication remain immutable. Private audit findings and
provider bundles were not published.

### Library Codex status

Publisher checkpoint: RC47 is live at the pinned cut above. Post-cut PR155
(constant-grid preview), PR170 (honest periodic beat readouts), PR171 (scalar
native-attention proof) and PR172 (actual checkpoint head-shape coverage) are
merged for the next update, not included in RC47. PR172 passed34numerical cases,
including17with the actual two12-wide heads; older17case evidence covered broader
three32-wide-head controls only. PR173 merged at9136e68e after its complete original-package numerical gate and
Windows/Linux/Android checks passed. Its six API cases use the normal CPU build
flags; the earlier240s compile timeout is retained in its experiment notes.
PR174 merged at72db1acb after genuine original eight-fold/ensemble parity passed
run48990593606 plus Windows/Linux/Android checks. Original/gather logits differed
by at most5.7220458984375e-6, ensemble probabilities by8.940696716308594e-8.
PR176 merged at428cc8bd after all platform checks and dynamic ONNX proof48994307078
passed six lengths; releasing completed tensors reduced peak RSS from a failed
2180276224bytes to1520070656bytes without changing the2GiB ceiling or tolerances.
PR177 merged at5a4dab8e after all platform checks and eight-fold workflow48995151177
passed48cases plus two ensemble comparisons. All eight artifacts were independently
re-aggregated; largest probability difference was2.384185791015625e-7. One fold
reached2132500480bytes, close to2GiB; keep that memory-margin risk visible.
PR178 merged atf441e05b after Rust workflow48997591425 passed compilation, tests,
strict Clippy and six actual inference comparisons with zero output difference.
The new isolated crate is outside the base-player workspace. Its six added files
leave app/Android/platform-test source identical to fully qualified PR177; those
platform checks were reused. The separate PR178 platform rerun was still running
at this checkpoint and is not claimed passed. Initial import and runtime-pin
failures are retained; the corrected1.22.0 library pin came from the verified
official wheel, not a substituted runtime. These are developer qualification
results, not musical-accuracy validation or model approval.

PartB remains the Library lane; Task 0 follows the owner's shared-Library
coordination rule. This engine lane made no owner-library activation, music,
tag, cue, playlist or household-install changes. Task6 annotations and production
Android event scheduling, Task7 optional-worker/model-pack integration and accuracy, physical LAN and
listening/endurance remain open. Task24 strict real-music loudness remains19/21,
not passed; no threshold patch hides it.

All local source/tools/caches/artifacts use the NAS development share. The NAS
formatter works; complete builds remain on GitHub CI. Never use the owner's D:
camera card as a tool/cache fallback. For earlier checkpoints read the
[history](history/ENGINE_CHECKPOINTS_RC37_RC44_20261208.md).

**Owner UI direction (2026-12-07):** size panels and faders dynamically from
available space; no arbitrary maximum display sizes. Reflow or scroll when the
window is small, retain usable controls. Every button needs hover help explaining
its action, including the C/E/? content badge next to Dislike. RC37 fixes initial blank
Deck faders and the Library divider; RC38 reserves the pad bank and fixes pitch
clipping. Continue compact-layout polishing without shrinking usable controls. PartB
remains owned by Library Codex; coordinate shared surfaces through its handoff.


**Parallel ownership update (owner, 2026-12-07):** this lane keeps Part A and engines (Task 6 onward, then 7–10 and 27). Another Codex owns Part B Tasks 31–41 and43 on `library/...` branches. Postpone Task 0 until Task32's shared Library merges. Rebase engine work onto Task31 immediately after it merges. Engine Codex alone publishes RCs; Library Codex only merges ready PRs. The next RC includes everything on main, without an agreement/approval step. Record release number/cut/contents under `Library Codex status` in this file. These instructions override older Task 0/release sequencing below.

Baseline status (RC35): released — Tasks 1–5, 15, 22, 23, 29, Task 28 items 11–14
(grid review) and Task 24 part 1. In progress: Task 24 (on-load loudness,
Android leveling/limiter) and Task 6 (beat model experiment). Task 30 (genre
review) is in Codex's own queue and is folded into Task 37 below.

Previous delivery checkpoint (2026-12-07): RC36 was published through the updater. Task24,25,26,28,42 increments, Downloader API2 integration, desktop Genius/lyrics and TV parity shipped; unfinished subitems remain open. All current platform/engine/native checks and78 Android interactions passed. That legacy shared-output increment subsequently shipped in RC37; physical listening remains open. Downloader0.1.3 Windows/catalog published; Android distribution remains open. Full evidence is in git history (docs/CLAUDE_HANDOFF_CURRENT.md before its removal).

This file is the single work queue. Work top to bottom.

Build order (owner priority):
A0. **Task 42 (Add-ons & Updates buttons do nothing)** — quick fix, do it
   with the add-on updater work in RC36.
A. **RC34 follow-ups** — Tasks 22–26, 28 and 29 (bugs heard while
   listening, DJ screen layout, manual-mixing info, tricks not firing). First.
   Inside Part A, start with **Task 28 items 11–14 (beat-grid review view)**
   and **Task 29**, then Task 22, then the rest.
0. **Task 0 — split the giant files.** After Task 6 finishes and before
   Tasks 7–10, because Tasks 9–10 work inside these files.
1. **Engines** — Part 2 (Tasks 6–10), then Task 27 (DJ tricks).
2. **Library and playlists rebuild** — Part B (Tasks 31–41, 43), in order.
   Task 31 (permanent song IDs) is the foundation for everything after it.
3. **LAN library and remote playing** — Part 4 (Tasks 17–21).
4. **Reliability** — Task 16, before relying on long unattended runs.
5. **Companion / meeting show control** — Part 3 (Tasks 11–14), last.


**Open-source references (2026-12-05 review).** AMP Verse is MIT. Code may be
copied/adapted only from MIT / Apache / BSD projects (ClubCraft, beets,
whisper.cpp), with attribution in THIRD_PARTY_NOTICES. GPL / AGPL / LGPL
projects (openDJ, Mixxx, AutoMix Engine, Essentia, Navidrome,
Audiobookshelf) are **ideas only** — study, then write our own. Skipped for
now to keep AMP light: Navidrome/Subsonic API, Music Assistant,
Audiobookshelf, WhisperX, Mixxx controller mappings, plugin hosting,
streaming services. Per-task notes are marked "Reference (open-source)".

---

# Part A — RC34 follow-ups (do first)

## Task 22 — Auto Mix mixed into the same song (bug)

Heard on RC34: Auto Mix transitioned into the song that was already playing.

**Evidence (owner screenshot):** the same file, "The Goodfellas Havent You
Heard Of Lev…" (artist missing, 128 BPM, 12A, 5:40), was loaded on **A2 and B1
at the same time** (A2 at 0:52, B1 at 0:33), and also on a third side deck in
the left panel. Both main decks show the red X icon next to the title, so
check what that state means (missing analysis, failed load or excluded) and
whether it affects selection. With six physical decks (A1–A3, B1–B3), the
"already loaded" exclusion must cover **every** loaded deck, not only the
active A/B pair.

**Second screenshot:** A2 had "The Goodfellas Dance The Night Away El…"
(130 BPM, 3A, 4:35, likely an extended mix) and B1 had "The Goodfellas
Dance The Night Away" (130 BPM, 2A, 3:37). Same song, different edits, mixed
into each other: exactly the "same song, different edit" case below. The
two versions also show different keys (3A vs 2A), so check whether one key
reading is wrong. The status bar showed "Dirty Talk (CK Party Starter) Dirty
removed from edm · mixing next now", so Dislike/removal itself worked.

**Likely causes** in `crates/amp-core/src/show.rs::ranked_candidates()`:
1. The current song is excluded by **index** (`Some(i) != current`), not by
   identity. If the same song appears at another index, or `current` is
   `None` / the list changed while playing, it can be chosen again.
2. `song_id()` is path-based, so duplicate files of the same audio, or the
   same song in another folder or edit, bypass the recent-repeat filter.

**Fix:**
- Exclude the currently playing and currently loaded songs by identity in
  every selection path: desktop, server `radio.rs`, Android
  `DjEngine`/`PhoneSmartRules`, `smart::order` and the new bounded
  reordering pass.
- "Same song" = same audio hash, OR same normalized artist + title
  (ignore case, "feat.", and bracketed mix/edit labels). A different edit
  of the same song counts as a repeat for the recent filter.
- Never allow the current song as a candidate, even when the recent
  fallback relaxes. If it is the only candidate, stop or use the configured
  fallback, and log why.
- Repeats a user deliberately placed in a regular playlist stay allowed,
  but never back-to-back.

**Tests (must fail before the fix):** same file at two indices; two paths
with identical audio hash; "Song (Radio Edit)" vs "Song (Extended Mix)" by
the same artist inside the recent window; `current = None` with the playing
song in the list; matching Android parity tests.

---

## Task 23 — Transition log and "Flag last transition" button

The owner can't always catch song names, so problems need to be recorded
automatically.

**Do:**
- Record every Auto Mix transition: time, outgoing and incoming song
  (title, artist, file path, song ID), style, target vs actual energy,
  entry/exit points, gain applied to each deck, and why the incoming song
  was chosen (top candidates and scores).
- "Flag last transition" button on desktop, Android and Remote (Companion
  action later). One press marks the most recent transition as bad, with an
  optional quick reason: repeat song / beats off / bad timing / volume jump /
  energy jump / vocal clash.
- Keep the last 500 transitions; export flagged ones as a JSON/CSV report.
- Read-only: logging and flagging never change songs, cues or preparation.

**Acceptance:** after 10 transitions and 2 flags, the export lists exactly
those 2 with all fields filled; the log survives an app restart.

---

## Task 24 — Volume normalization still uneven

Implementation checkpoint (2026-12-07): shared Android default playback merged in PR60/main08c0070 after 123 audio tests, 16 native and 78 UI checks passed. This is post-RC36 source; physical ten-transition/±1 LU acceptance remains open.

Heard on RC34: levels between songs are still a little off.
Code: `crates/amp-core/src/loudness.rs::auto_gain_db` (target −14 LUFS),
`apps/amp-player/src/live_mix.rs` and `apps/amp-cast/src/{radio,studio}.rs`
(ffmpeg `loudnorm I=-16`).

**Problems and fixes:**
1. **Peak cap blocks boosting quiet, dynamic songs.** Gain is
   `min(-14 - LUFS, -1 - true_peak)`, so a -18 LUFS song with peaks near
   0 dBTP gets almost no boost and stays ~4 LU quieter. Boost to the target
   and let a true-peak look-ahead limiter on the deck/master catch peaks.
   Keep a max boost (e.g. +9 dB) and report heavy limiting in the log.
2. **Whole-song loudness is skewed by long quiet intros/breakdowns.**
   Measure loudness for mixing on the main sections (e.g. loudness of the
   upper half of sections by energy, from the RC34 section data). Keep
   whole-song LUFS stored for display.
3. **Double normalization on streams.** Server/Cast/live broadcast applies
   real-time `loudnorm` (−16) on top of the deck gain (−14), which can pump
   around transitions. Use one target everywhere, and replace real-time
   `loudnorm` on already-normalized DJ output with a plain limiter
   (keep `loudnorm` only for sources that have no analysis).
4. **Unanalyzed songs get 0 dB.** Measure loudness quickly on load (or
   before a song is chosen by Auto Mix) when it is missing, and prefer
   analyzed songs for automatic selection.
5. Single configurable target (default −14 LUFS) shared by desktop,
   server, Android and streams.

**Acceptance:**
- Test set: a modern loud master, a dynamic older recording, a track with a
  long quiet intro, and an unanalyzed file. Played through Auto Mix, the
  main sections of all four measure within ±1 LU of each other (short-term
  loudness), with no true peak above −1 dBTP.
- Stream path: loudness of the server stream across 10 transitions stays
  within ±1 LU, without pumping at the transition points.
- Saved trims and manual gain stay respected.

---

## Task 25 — Explicit songs get into Auto Mix

Implementation checkpoint (2026-12-07): Android bulk marking merged in PR61 after80UI and16native tests passed;7worker tests/all252Java compile passed. Managed-offline outbox and optional speech detection remain open. Task6 evaluation harness PR62 also merged after10tests passed on Windows/Linux; no neural inference or real-song accuracy result is claimed.

**Reference (open-source):** Use **whisper.cpp** (MIT, native C/C++, no Python) for speech-to-text with word timestamps on the vocal stem; reuse it for the Transcribe page. Skip WhisperX unless speaker labels are needed later.

Heard on RC34: a very explicit track ("The Goodfellas Haven't You Heard
Of L…", artist missing, 128 BPM 12A) played in Auto Mix.

**Current behavior:** `crates/amp-core/src/content_advisory.rs` only knows a
song is explicit from an embedded iTunes-style ParentalAdvisory tag or a
manual setting. Most MP3s have neither, so they are `Unknown`. The smart
filter "Clean / non-explicit (known clean only)" exists, but a playlist only
gets it if the user adds it, and it excludes every `Unknown` song.

**Fix:**
1. **Quick marking:** a "Mark explicit" / "Mark clean" action on the deck
   (next to Dislike), in the library list (multi-select and whole folder),
   on Android and Remote, and as a Flag reason in Task 23. Marking a song
   playing on air also lets Auto Mix fade it out early if the playlist
   requires clean songs.
2. **Name hints:** treat "(Dirty)", "(Explicit)", "[Explicit]" in title or
   file name as Explicit; "(Clean)", "(Radio Edit)", "(Clean Edit)" as a
   Clean hint. Hints are proposals the user can confirm in bulk.
3. **Automatic detection (optional analysis add-on):** run local
   speech-to-text (e.g. a Whisper model via ONNX) on the vocal stem, check
   against a profanity word list, and store Explicit/Clean with a confidence
   and the timestamps of matches. No cloud upload. Results are proposals;
   manual choices always win.
4. **Playlist policy per style/use:** each smart playlist gets a content
   setting: Any / Avoid explicit (skip Explicit, allow Unknown) / Clean only
   (known clean). Defaults: Meeting, Walk-In, Recognition, Background,
   Everyday = Avoid explicit; Party = Any. Apply on desktop, server and
   Android.
5. Show an "E" badge on decks and library rows; show the count of Unknown
   songs per playlist so the user knows what still needs checking.

**Acceptance:** a playlist set to Avoid explicit never selects a song marked
Explicit (desktop, server, Android tests); marking the on-air song Explicit
in a Clean-only playlist triggers a fade to the next song; detection on a
known explicit test clip proposes Explicit with timestamps and never
overwrites a manual Clean.

---

## Task 26 — DJ screen layout: fill the space, readable song names

Owner request after using RC34 (desktop DJ view).

**Do:**
1. **Remove the empty space** to the sides of the main decks (A and B) and
   between the decks, the level meters and the side panels. Use the full
   window width.
2. **Main decks slightly larger:** give the freed space to the two main
   deck panels (platter, title area and controls scale up a little).
3. **Mini decks bigger:** the side decks (A1/A3, B2/B3 panels on the left
   and right) grow to fill the remaining space; title, time, Play/Sync/Loop
   and the deck button must be easy to read and press.
4. **Scrolling song names:** when a title or artist doesn't fit, scroll it
   (marquee) instead of cutting it off with "…". Pause briefly at the start,
   scroll smoothly, loop. Apply to main decks, mini decks, the Player and the
   library "now playing" line. Hovering shows the full name as a tooltip.
   No scrolling when the text fits.
5. Must still work at the smallest supported window size and on a
   1920×1080 screen; no overlapping controls. Respect Windows display
   scaling (100–150%).
6. UI-only change: no change to audio, mixing or saved data.

**Acceptance:** screenshots at 1280×720, 1920×1080 and 2560×1440 show no
large empty side margins, larger main and mini decks, and a long title that
scrolls fully. Existing UI tests pass.

---

## Task 28 — More DJ information on screen for manual mixing

**Reference (open-source):** Add a beat and phrase counter per deck (openDJ idea, GPL — don't copy code).

Owner feedback: the DJ screen doesn't show enough to mix by hand, compared
with djay Pro 6. Do the parts that use data AMP already has now; the parts
that need Task 7 sections plug in when Task 7 lands (see also Task 9).
Works together with the Task 26 layout change; keep the screen readable.

**Now (existing data):**
1. **Big time display per deck:** remaining time large (e.g. "-3:42"),
   elapsed smaller; flash in the last 30 s. Today's "00:03 / 04:35" is too
   small.
2. **Key match between decks:** show each deck's key in Camelot with a
   color: green = compatible (same, ±1, relative), amber = energy-boost
   jump (+2/+7), red = clash. Show the key at the current position once
   fluid key (Task 8) exists.
3. **Tempo match:** each deck's current BPM (after pitch) and the
   difference to the other deck ("+1.5 BPM / +1.2%"), with a one-tap
   match.
4. **Beat phase meter:** a bar under the waveforms showing whether the
   decks' beats line up (how many ms or fractions of a beat apart), plus
   a 1-2-3-4 beat counter per deck.
5. **Energy:** current energy level (1–10) per deck and the next section's
   energy (from RC34 section data), with a small energy curve on the
   overview waveform.
6. **Zoomed waveforms with beat grid:** scrolling, zoomable waveforms for
   both decks stacked, with beat and bar lines (bar lines stronger), cue
   and loop markers, and the current playhead aligned in the middle.
7. **Readable section labels on the overview waveform:** today the labels
   (e.g. "energy drop") are tiny and overlap the waveform. Draw them as a
   colored strip above the waveform with readable text.
8. **Cue markers with names** on both the overview and zoomed waveforms;
   hot cue pads show the cue name and its bar position.

**After Task 7 (sections with labels and bar counts):**
9. Color-coded sections (intro/verse/pre/chorus/build/drop/break/outro)
   with bar counts, user-customizable colors.
10. Bar countdown: "Chorus · 8 bars · 3 left" per deck and on the platter
    ring, plus a phrase strip that shows both decks' sections lined up in
    time (Task 9 phrase sync uses the same strip).

**Beat-grid review in Library (blocking — do this part first):**
The owner can't see where beats and phrases are on the current waveform, so
he can't confirm a grid or pick mix points. That also blocks Auto Mix
tricks, which need a reviewed/reliable grid (Task 29).
11. A grid editor view in Library: large, zoomable, scrollable waveform
    colored by frequency (low/mid/high) so kicks and snares stand out
    clearly, with beat lines and stronger bar lines drawn over it.
12. Controls: play/scrub with a metronome click on the grid, "set bar 1
    here" at the playhead, nudge grid left/right (fine steps), BPM ×2 / ÷2,
    tap tempo, and a "Grid looks right → mark reviewed" button.
13. Show the grid status per song in Library lists (reliable / estimated /
    reviewed / none), with a filter for "needs grid review" and a playlist
    batch view so the owner can step through songs quickly.
14. Saving marks the grid as reviewed (`analysis.reviewed` / manual
    override) without touching cues, regions or other preparation.

**Also:** show the meaning of the red X icon next to titles (or replace it
with a clear label, e.g. "Not analyzed", "Analysis failed", "No artwork").

**Acceptance:** with two analyzed songs loaded, a screenshot shows remaining
time, key match color, BPM difference, beat phase, energy and beat-gridded
zoomed waveforms, all readable at 1920×1080. UI-only for items 1–8: no change
to audio, mixing or saved data.

---

## Task 29 — Auto Mix tricks almost never play (bug)

Owner report on RC34: the current trick transitions don't kick in. Code
review of `apps/amp-player/src/performance.rs` and `transition_styles.rs`
found these causes:

1. **Scratch never runs in Auto DJ.** The scratch bridge requires
   `!self.run.auto` (`bridge_needed`), and the Auto DJ `effect_plan` has no
   Scratch branch. When the rotation picks Scratch in Auto DJ, nothing
   happens and the slot becomes a plain fade.
2. **Almost every trick needs a "reliable" beat grid on the outgoing song.**
   Stutter, Brake, Filter and Bass swap all go through
   `timing_reliable(outgoing)`; Scratch/Stutter/LoopBuild/Beatmatch also
   need it on the incoming song. `timing_reliable` requires
   `rhythm_quality.stable == true` with ≥ 3 windows and confidence ≥ 0.5
   (or a reviewed/manual grid). Many library songs probably fail this, so
   the trick is silently dropped. Brake and Filter don't need a precise grid
   and should fall back to a BPM-only or time-based version.
3. **Fixed rotation with no fallback.** A trick is attempted only on every
   Nth completed handoff (default 4), the type is chosen by a fixed rotation
   index, and if that one type fails its checks the transition is a plain
   fade. It never tries another enabled trick that would work.
4. **Other silent skips:** Dislike/feedback skips, Mix Now/immediate
   transitions and the `safe` check (outgoing must still be playing, not
   looping, > 0.9 s remaining) also drop the trick, with no log entry.

**Fix:**
- Add a Scratch branch to the Auto DJ path (Task 27 adds the real patterns;
  for now, run the existing scratch-in when Scratch is chosen in Auto DJ).
- When the chosen trick can't run, try the other enabled tricks whose
  requirements are met before falling back to a fade; keep the "every N"
  spacing.
- Brake, Filter and echo-style tricks work with BPM only (or no grid) using
  time-based lengths; only beat-synced tricks need the reliable grid.
- Log every trick decision in the Task 23 transition log: chosen trick, or
  the exact reason it was skipped (grid unreliable on outgoing/incoming,
  not the Nth mix, feedback skip, unsafe position, missing stems).
- Show in DJ Settings how many songs in the current playlist have a
  reliable grid, with a "Review grid" shortcut.

**Acceptance:** with every = 1 and all tricks enabled, a 10-transition Auto
DJ run on songs with reliable grids uses a trick on every transition; on
songs without reliable grids, Brake/Filter still happen and beat-synced
tricks are logged as skipped with the reason; Scratch plays in Auto DJ.

---

# Task 0 — Split the giant files (no behavior change)

**Where:** `apps/amp-player/src/mixer.rs` (~5.9k lines), `main.rs` (~5.6k),
`performance.rs` (~5k).

**Do:**
1. `mixer.rs` → `mixer/` module: audio render/callback path, deck state,
   sampler voices, output device setup, crossfade/fade math, tests.
2. `performance.rs` → `performance/` module: Auto Mix orchestration,
   transition scheduling, progression/energy arc, Companion/show actions,
   tests.
3. `main.rs` → keep app startup and top-level wiring only; move each
   screen/panel (player, DJ, library, sampler, settings, lab entry) into its
   own file.
4. Pure moves and visibility changes only: no renamed behavior, no logic
   edits, no new features in the same PR. Keep public APIs used by
   `control.rs`, Android JNI and the server unchanged.
5. Keep the lock-free audio path exactly as it is (no new locks, allocations
   or logging in the render callback).

**Acceptance:**
- Full workspace tests, strict Clippy and the rendered-audio transition
  checks pass with the same results before and after.
- No new file over ~1,500 lines.
- One PR, merged before Task 7 starts.

---

# Part 1 — Auto Mix energy fixes (done in RC34)

Review of `gitwide-cloud/amp-verse` at commit `e314628` (v1.1.0-rc.33).
Do the tasks in order: 1 and 2 are small and the later tasks depend on them.
Each task keeps the project's existing rules: never rewrite manual/reviewed
preparation, propose reanalysis results separately, no GPL or neural-model
dependencies in the base player, strict Clippy and workspace tests pass.

---

## Task 1 — Section energy is ignored during ranking (bug)

**Where:** `crates/amp-core/src/show.rs` (candidate `score` closure, ~line 502–530),
`crates/amp-core/src/smart.rs::energy`.

**Problem:** The scorer computes the incoming entry section's energy and writes
it to `prepared.extensions["energy"]`, then calls `smart::cost`. But
`smart::energy()` reads `perceptual_energy` first and only falls back to
`energy`. For every analyzed track (anything with loudness), the section value
is discarded and ranking uses the whole-track number instead.

**Fix:** Pass the entry energy into the cost explicitly instead of smuggling it
through `extensions`. For example, add `smart::cost_with_entry(a, b, target,
b_entry_energy: Option<f64>)` and use the entry value when present, the
track value otherwise. Do not mutate the cloned preparation's `energy` key.

**Acceptance:**
- New unit test: two candidates with identical `perceptual_energy`, but
  different entry-section energy; the one whose entry section is closer to the
  target ranks first.
- Existing `show.rs` tests still pass.

---

## Task 2 — Put track and section energy on one normalized scale

**Where:** `crates/amp-core/src/energy_profile.rs::build`,
`crates/amp-core/src/analysis.rs` (`result()` and the decode loop),
`crates/amp-core/src/perceptual_energy.rs`.

**Problem:** Two different measurements are compared as if they were one:
- `perceptual_energy` (track level, used as the *target*) = onset flux on a
  -14 LUFS normalized envelope.
- `energy_profile` sections (the thing matched *against* the target) = raw RMS
  in dB, mapped -48..-6 dB → 0..1, with **no** loudness normalization.
- The legacy `energy` key uses the same un-normalized RMS dB.

Result: section energy follows mastering loudness (a loud pop ballad can
outscore quietly mastered techno), and a target from one scale is matched to
sections on another.

**Fix:**
1. Pass `integrated_lufs` into `energy_profile::build` and apply the same gain
   `10^((-14 - lufs) / 20)` to the RMS before converting to dB.
2. Compute section energy with the same function used for track energy
   (factor the scoring out of `perceptual_energy::from_rms` so it can run on a
   slice). Track energy should equal the duration-weighted section mean (or be
   derived from the same features), so target and sections are comparable.
3. Bump `Profile.version` to 2 and the engine ID to `amp-prep-heuristic-6`.
   Version-1 profiles must still load (treat as legacy, lower confidence);
   do not trigger unsolicited library reanalysis.
4. Check the other readers of these values still behave:
   `hype_sections.rs`, `dj_phrasing.rs`, `transition_plan.rs`,
   `smart_filters.rs`, `review.rs`, `apps/amp-cast/src/radio.rs`,
   `apps/amp-player/src/{preparer,waveform,section_controls,performance}.rs`,
   Android `DjEngine.java` and `PhoneSmartRules.java`.

**Acceptance:**
- Test: the same synthetic track rendered at two gains (e.g. +6 dB) produces
  section energies within 0.01 of each other (mirror the existing
  `f07_mastering_gain_does_not_change_rhythmic_energy` test).
- Test: a sustained loud pad scores lower than a quieter, percussive loop at
  section level, not only at track level.

---

## Task 3 — Richer energy features (closer to Flow / Mixed In Key behavior)

**Where:** decode loop in `crates/amp-core/src/analysis.rs`, new module
e.g. `crates/amp-core/src/energy_features.rs`.

**Problem:** Energy uses only full-band RMS and a second-difference onset proxy.
Perceived dance-floor energy mostly follows drum density, bass weight and
brightness.

**Fix:** Per analysis block (and aggregated per section), compute on the
loudness-normalized signal:
- **Low band (≈30–150 Hz)** energy and onset rate → kick/bass drive.
- **High band (≈5–11 kHz at the 11.025 kHz rate, i.e. up to Nyquist)** onset
  density → hats/percussion.
- **Spectral centroid** → brightness.
- **Spectral flux** (positive, full band) → busy-ness.
- Normalized loudness (from Task 2).

Combine into one 0..1 score with documented weights (start roughly:
low 0.30, onset density 0.25, flux 0.20, centroid 0.10, loudness 0.15) and
expose the individual features in the profile for debugging. Keep the weights
in one constant table so they can be tuned.

**Acceptance:**
- Synthetic tests: (a) kick + hats loop > pad of equal loudness;
  (b) adding a four-on-the-floor kick to a pad raises energy;
  (c) breakdown section (kick removed) scores lower than the drop around it.
- Run on the supplied real MP3s used in earlier validation and log the 1–10
  values per section for a listening check.
- Note: Mixed In Key's energy method is patented/proprietary. Implement from
  the generic features above, not by imitating their scale's internals.

---

## Task 4 — Find real section boundaries instead of fixed 16-beat blocks

**Where:** `energy_profile::build`, `crates/amp-core/src/rhythm.rs`,
`crates/amp-core/src/energy_cues.rs`.

**Problem:** Sections are fixed 16-beat blocks starting from a beat offset that
the docs say is not a verified downbeat, so boundaries can fall mid-phrase.
Breakdown/drop candidates come from relative energy only.

**Fix:**
1. Build a per-beat (or per-bar) feature vector: chroma (already computed),
   Task 3 band energies, spectral centroid.
2. Compute a self-similarity matrix and a checkerboard-kernel novelty curve
   (Foote method); peak-pick boundaries.
3. Snap boundaries to the nearest 8-, 16- or 32-bar position when the grid is
   stable (`rhythm_quality.stable`), otherwise keep exact audio time.
4. Downbeat estimate: score each of the 4 beat phases by low-band onset
   strength + novelty peaks and pick the best; store confidence and leave it
   unknown when confidence is low.
5. Keep the current fixed-block sections as the fallback when the novelty
   curve has no clear peaks.

**Acceptance:**
- Synthetic test: a track built as 32 bars low energy → 32 bars high →
  16 bars low returns boundaries within one beat of bars 33 and 65.
- Test: a 1-beat offset error in the input grid does not move boundaries off
  the true change by more than one beat.
- Reference: Zehren et al., "Automatic Detection of Cue Points for DJ Mixing"
  (arXiv 2007.08411) and the switch-point follow-up (MDPI Signals 2024).

---

## Task 5 — Give each mix style an energy arc

**Reference (open-source):** Task 5 follow-up — ordering still can't make a full rise-and-release arc in some pools (Codex finding). Try a whole-set optimizer like ClubCraft `crates/core/src/planner.rs` (simulated annealing over key + tempo + energy arc, lock first/last). MIT/Apache: code may be adapted with attribution.

**Where:** `crates/amp-core/src/smart.rs::order`,
`crates/amp-dj-policy/src/lib.rs::pair_cost`/`pair_cost_with_context`,
`crates/amp-core/src/show.rs` (`target_energy`, `Style`).

**Problem:** `smart::order` is greedy nearest-neighbor, and its `target` stays
fixed at the first song's energy for the whole run. The energy penalty is
linear (`|Δ| × 4` plus `|target − b| × 6`), so a 3-level jump costs only 3×
a 1-level jump.

**Fix:**
1. Define a target curve per style as a function of set progress (0..1),
   in 1–10 units, e.g.:
   - **Chill:** 3 → 5 → 4
   - **Steady:** 5 → 6 → 6 → 5
   - **Hype:** 5 → 7 → 8–9 peak around 70% → 7
   Progress = elapsed time / planned duration, or song index / count.
2. Use the curve value at each step as `target` instead of the first song's
   energy. Server stations without a planned length use elapsed time with a
   loop.
3. Change the jump penalty to be gentle within ±1 level (0.111 on the 0..1
   scale) and steep above it (e.g. quadratic beyond 1 level).
4. Optional: replace greedy ordering with a short beam search (width 4–8)
   over the next 3 songs so one good pick doesn't strand the set.

**Acceptance:**
- Test: with a pool spanning levels 3–9, Hype ordering rises then falls with
  no step bigger than 2 levels when a smaller step is available.
- Test: Steady keeps all steps within ±1 when the pool allows it.
- Existing curate/order permutation tests still pass.

---

---

# Part 2 — TrackSense-style structure analysis (djay Pro 6 reference)

Goal: know bar 1, every section, its label and its bar count, then build the
DJ features on that. Reference behavior: djay Pro 6 "TrackSense" (labeled,
color-coded sections with bar counts, fluid key, pre-trigger jumps, phrase
sync, bar countdown, section-based auto cues, phrase-aware Auto Mix).
Implement independently; no proprietary code or binaries.

**Packaging rule for all of Part 2:** neural models ship as an **optional
analysis add-on** (same pattern as stems), never in the base player. Base
player must keep working with the heuristic results from Part 1 when the
add-on is missing. Results go into preparation as proposals; manual and
reviewed data stay protected. Bump the engine ID (e.g. `amp-prep-structure-1`)
and do not trigger unsolicited library reanalysis.

---

## Task 6 — Neural beat and downbeat grid

**Reference (open-source):** Compare the Beat This! experiment with ClubCraft's DSP grid (`crates/analysis/src/beatgrid.rs`; reported 99.3% BPM, 98.5% beat phase, 96.3% downbeat on 137 tracks). Keep the more accurate and lighter one on the owner's hand-checked songs. Build an evaluation harness like ClubCraft's `--example eval`.

**Where:** new crate e.g. `crates/amp-structure` (feature-gated), wired into
`crates/amp-core/src/analysis.rs` / `analysis_queue.rs` and the optional engine.

**Do:**
1. Run **Beat This!** (CPJKU/beat_this, MIT, ISMIR 2024) from Rust via the
   `ort` crate using an ONNX export of the `final0` checkpoint. Input is a
   128-bin log-mel spectrogram; output is frame-wise beat and downbeat
   logits at 50 fps. Match the reference preprocessing exactly and verify
   against the Python package on a few test files (beat times within 10 ms).
2. Store a **variable** beat list and downbeat list (not just constant BPM +
   offset). Keep the existing constant `bpm` as the median for display and
   ranking.
3. Derive meter (beats per bar) and a per-bar confidence. Low confidence →
   keep the Part 1 heuristic grid and mark it unverified.
4. Update `rhythm_quality` to report downbeat confidence; make the cue/grid
   snapping in `rhythm.rs` and `energy_cues.rs` use downbeats when available.

**Acceptance:** downbeat F-measure reported on a small hand-annotated set
(10–20 of the user's own tracks, mixed genres); grid stays phase-locked
through a whole song with a tempo drift (live drummer track).

---

## Task 7 — Labeled sections with bar counts

**Engine-lane status (2026-12-13):** PR195-211 delivered the optional native
worker/model Store, complete MP3 source job, Profile v3 readers and explicit
Library section suggestions/review. Generated full-source capacity passed on
Windows/Linux through 327.68 seconds; model import/update/rollback and dependency
notices passed. RC50 is being qualified, not published. Task7 remains partial:
EDM-specific annotations/colors and real-song accuracy/listening remain open.
See `SECTION_MODEL_TEST_GUIDE.md`; no owner annotations are required to proceed.

**Verified reference update (2026-12-08):** `beneaze/ClubCraft` and the AIO hosted
weights have explicit permissive licenses. The AIO frontend is 100 fps / 81 bins,
not Beat This's 50 fps / 128 bins. Do not adopt ClubCraft's four-bar boundary
rounding: it would alter the owner's odd-length sections. Exact pins, notices,
stem-dependency caveats and the next experiment are in `STRUCTURE_MODEL_REFERENCES.md`.

**Reference (open-source):** Start from ClubCraft `crates/analysis/src/allinone.rs` + `structure.rs` (All-In-One via ONNX from Rust, sections snapped to bars/4-bar lines, functional labels; MIT/Apache). Cost: ~15–30 s and ~2 GB RAM per track with stems → background, optional add-on. Ship models as separate checksum-verified **model packs** kept across app updates (ClubCraft `models/README.md` pattern).

**Where:** `crates/amp-structure`, `energy_profile.rs` (Profile v3),
`apps/amp-player/src/{waveform,section_controls,preparer}.rs`.

**Do:**
1. Run **All-In-One** (mir-aidj/all-in-one, `allin1`) for functional
   segments. Its labels: start, end, intro, outro, break, bridge, inst, solo,
   verse, chorus. Prefer an ONNX export run from Rust; if that is not feasible,
   run it as a separate optional worker process (like `amp-stem-worker`) and
   exchange JSON. Reuse its beats/downbeats to cross-check Task 6.
2. Snap every section boundary to the nearest downbeat; store `bars` per
   section (odd lengths like 9, 10, 12 bars must survive — no forcing to 4/8/16).
3. **EDM layer** on top (heuristic, using Task 3 features):
   - `build`: rising energy / onset density / high-band energy over the
     4–16 bars before a high-energy section.
   - `drop`: section starting with a large energy jump after a `break` or
     `build`, with strong low band.
   - `pre_chorus`: short section (2–8 bars) directly before a `chorus` that
     differs from the preceding verse.
4. Profile v3 section fields: `label`, `bars`, `start_bar`, `confidence`,
   `source` (`model` / `heuristic` / `manual`). Older profiles still load.
5. UI: color sections by label (user-customizable colors), show label + bar
   count, keep RGB waveform as an option.

**Acceptance:** on the hand-annotated set, boundary hit rate within one beat
and label accuracy reported; a no-chorus track (e.g. a long rap verse) is not
forced to contain a chorus; a known 9-bar chorus is reported as 9 bars.

---

## Task 8 — Fluid key (key changes over time)

Implementation merged after RC52 via PR227 (source669ecfb/mainbd1303d4); all five final-source platform workflows passed. Not published yet. Real-song accuracy remains open: four test songs retained43.5–71.5% unknown passages. See [acceptance evidence](FLUID_KEY.md) and [optional listening guide](FLUID_KEY_TEST_GUIDE.md). Task9 proceeds separately; no automatic reanalysis or owner-data changes.


**Where:** `crates/amp-core/src/analysis_chroma.rs`, `analysis.rs`.

**Do:**
1. Compute key per section (Task 7) and per 8-bar window using the existing
   chroma pipeline.
2. Smooth with an HMM/Viterbi pass over the 24 keys with a high self-
   transition probability, so the key only changes on sustained evidence and
   preferably on section boundaries.
3. Store a `key_timeline` (start, end, Camelot key, confidence). Keep the
   track-level key as the key of the longest stretch, not an average.
4. Use the key **at the actual transition point** in `amp-dj-policy`
   harmonic cost (outgoing key at exit, incoming key at entry).

**Acceptance:** synthetic test with a modulation up a semitone at bar 33
reports two keys with the change within one bar; a steady-key track reports
one key.

---

## Task 9 — Section-aware DJ controls

**Reference (open-source):** Auto cues: use ClubCraft's **fixed pad slots** (`crates/analysis/src/cues.rs`): 1 Start, 2 Mix In, 3 Vocal, 4 Build/Break, 5 Drop, 6 Break, 7 Drop/Outro, 8 Mix Out, all on downbeats; Mix In ≥ 32 beats before first drop/vocal on a phrase line; Mix Out at outro or 32–64 beats before the music ends. The same pad always means the same thing. Manual cues keep priority. Add a beat **and phrase counter** on decks (openDJ idea).

**Where:** `apps/amp-player/src/{mixer,live_mix,transition_controls,hot_cues}.rs`,
`crates/amp-dj-policy/src/transition.rs`, Android `DjEngine.java` (via Remote).

**Do:**
1. **Pre-trigger:** Shift+click a section to queue a jump that fires exactly
   at the end of the current section (use the fixed-boundary scheduler from
   `TRANSITION_LANDING.md`). Queued state blinks; click again to cancel.
   Optional queued actions at the same boundary: stem mute pattern
   (e.g. acapella), pause after section.
2. **Phrase sync button:** shift the incoming deck by whole beats so its next
   section boundary lines up with the playing deck's next section boundary;
   never move more than one section length.
3. **Bar countdown:** bars remaining in the current section and bars until the
   next section, on the platter and above the waveforms; a phrase strip that
   shows both decks' sections lined up in time.
4. **Auto cues from sections ("rules"):** rules like "N bars before first
   verse", "start of first chorus", "intro start", with color/name and two
   cue banks (A/B). Only fill songs that have no saved cues unless the user
   chooses otherwise; never overwrite manual cues.
5. **Learn from playlist:** for a chosen playlist, measure where the user's
   existing cues sit relative to sections (label + bar offset), keep patterns
   that appear in most songs, and propose them as rules for review.

**Acceptance:** pre-trigger fires on the boundary sample-accurately in the
render tests; phrase sync aligns boundaries within one beat; learn-from-
playlist reproduces a simple synthetic rule (8-bar, 4-bar, verse-start cues)
from 10 cued songs.

---

## Task 10 — Phrase-aware Auto Mix

**Reference (open-source):** Use a vocal-activity map like ClubCraft `crates/analysis/src/vocals.rs` (singing vs stem leakage, per 16th note) to avoid vocal clashes. From AutoMix Engine (LGPL, ideas only): **wait for a vocal gap** before ending the outgoing song (never cut a lyric mid-line), try several incoming entries and **check drum alignment** before choosing, optional gentle tempo return after the blend. Separate stems **only for the transition window**, on demand (ClubCraft).

**Where:** `crates/amp-core/src/{mix_schedule,transition_plan,show,dj_phrasing}.rs`,
`crates/amp-dj-policy`, `apps/amp-player/src/{performance,live_mix}.rs`.

**Do:**
1. **Exit choice:** end the outgoing song at a labeled boundary (end of a
   chorus, start of an outro/break), never mid-section, respecting the
   Quick/Balanced/Full length settings.
2. **Entry choice:** start the incoming song so its target section
   (verse/chorus/drop, by style) begins exactly at the outgoing exit; the
   overlap uses the incoming intro bars. Pick crossfade length in bars
   (4/8/16) to fit the intro, not a fixed number of seconds.
3. **Vocal clash avoidance:** if both decks have vocal sections overlapping
   in the blend and stems are prepared, mute the outgoing vocal during the
   overlap; without stems, prefer a shorter blend or an instrumental entry.
4. **Ordering:** add structure fit (does A have a clean exit that pairs with
   B's intro length?) and key at the transition point (Task 8) to the
   pair cost, alongside the energy arc from Task 5.
5. Keep every existing protection: manual cue-out/mix-out wins, saved cues
   and preparation are never rewritten.

**Acceptance:** render tests on synthetic labeled tracks show the incoming
target section starting on the outgoing exit boundary within one beat; a
listening log on 20 real transitions with pass/fail notes per transition.

---

## Task 27 — Auto Mix DJ tricks that sound like a real DJ

**Reference (open-source):** Unify tricks as presets with **per-stem Off / Swap / Crossfade** curves (ClubCraft: Stem blend, Bass swap, Crossfade, Vocal over, Filter out, Echo out, Cut, Mashup). Use the vocal map (Task 10) to pick acapella/mashup phrases.

Owner request after watching djay Pro 6 demos with scratching. Builds on
Tasks 6–7 (downbeats and sections); do it after Task 10.

**What exists today:** `apps/amp-player/src/transition_styles.rs` has
Scratch, Stutter, Tape brake, Filter sweep, Bass swap, Beatmatch, Loop
buildup, Stem handoff and Vocal/instrumental mashup. Auto DJ rotates through
the enabled ones every N mixes (default 4) and only when both beat grids are
confident. The scratch "flourish" is disabled for Auto DJ
(`performance.rs`: `!self.run.auto && chosen == Style::Scratch`).

**Do:**
1. **Musical timing:** every trick starts and ends on the bar/phrase grid
   (Task 6 downbeats, Task 7 section boundaries). Scratches and stutters
   land on bar 1 or a section change; brakes and echo-outs finish exactly
   on the incoming downbeat.
2. **Choose the trick by context, not rotation.** Score each enabled trick
   per transition from: genre/tags, tempo gap, key compatibility, energy
   direction, section types at exit/entry, stems availability and vocal
   overlap. Examples: scratch-in for hip-hop/throwbacks around 85–105 BPM;
   echo-out or tape brake when tempo or genre jumps too far to blend; bass
   swap for EDM at matching tempo; mashup only when keys match and stems
   are prepared; filter sweep into a build. Keep a short "recently used"
   memory so the same trick doesn't repeat back-to-back. Log the chosen
   trick and why in the Task 23 transition log.
3. **Real scratch patterns for Auto DJ:** baby, forward/chirp, transformer,
   flare (1-click), and tear, defined as platter-motion curves plus
   crossfader cut timing, scaled to the BPM, on the incoming or outgoing
   track's chosen sample (a vocal hit or drum hit found from stems/onsets).
   Enable the scratch flourish for Auto DJ when context allows.
4. **Record your own scratches:** record a scratch performance from the
   Android vinyl scratch or desktop (platter motion + crossfader) and save it
   as a reusable pattern Auto DJ can play at any tempo.
5. **New tricks:** echo-out (beat-synced 1/2, 3/4, 1 beat; optionally on
   the vocal stem only), loop roll (1/2 → 1/4 → 1/8 beat), spinback/backspin,
   and acapella-out/instrumental-in using stems.
6. **Per-mode intensity:** Meeting and Background = no tricks (clean blends
   only), Everyday = rare and subtle (filter, echo), Party = frequent and
   varied; owner can override per playlist. Recognition/Walk-In hits may use
   a scratch-in or brake if enabled.
7. **Safety:** never apply a rhythmic trick without a confident grid;
   respect manual cues and the Manual DJ Lock; no clipping (limiter after
   effects); a failed trick falls back to a clean blend, never silence.

**Acceptance:**
- Render tests: each trick starts/ends within 10 ms of the intended
  bar/beat at 90, 128 and 174 BPM; output peaks stay under the limiter
  ceiling.
- Selection tests: tempo gap > 8% never picks a beat-matched blend;
  mismatched keys never pick a mashup; Meeting mode picks no tricks.
- A recorded user scratch pattern replays at 90 and 128 BPM in time.
- A 30-minute Party listening log with tricks noted, for owner review.

---

# Part 3 — Meeting show control (replace AIMP + manual clips) — build last

Context: the meeting machine runs the **desktop app** (amp-player) feeding a
mixer, controlled by Companion (Node-RED → OnTime → Companion → AMP Verse).
Roles:
- **Library** — where cue points and clip regions are set (used by Player and DJ).
- **Player** — instant intro/walk-up songs (replaces AIMP + hand-clipped files).
- **DJ** — pre-meeting mix, recognition mixing, background.
- **Lab** — clip maker for sound effects and sampler pads.

The control network is closed/trusted; keep the current simple password model.
Build this part after the engines (Parts 1–2) and the LAN library (Part 4).

---

## Task 11 — Intro regions in Library, instant playback in Player

**Where:** `apps/amp-player/src/{preparer,main,control,session}.rs`,
`crates/amp-core/src/preparation.rs`, Companion module (`integrations/companion`).

**Do:**
1. **Named regions** in Library: on any song, save one or more regions
   (e.g. "Intro – Pedro", "Walk-up short") = start, end, fade-in, fade-out,
   gain. Non-destructive: the source file is never cut. This replaces
   hand-clipping files for AIMP.
2. **Player plays a region** start→end with its fades, then stops (or follows
   the region's "after" setting: stop / hand back to DJ / next region).
3. **Armed state:** Companion `arm_intro` loads and pre-decodes a region into
   memory so `fire_intro` is instant. Optional auto-arm of the next intro from
   an ordered intro list (run sheet), so one button press is enough.
4. **Restart semantics:** firing an intro always starts from the region start;
   a second press while playing does what the setting says (restart / ignore /
   fade out). Never resume from a random position.
5. **Latency target:** press → audio at the output in under 100 ms for an armed
   region. Add a test that measures command-accepted → first non-silent frame.
6. Companion: actions `arm_intro`, `fire_intro`, `stop_intro`, intro list
   next/previous; feedback for armed (amber), playing (green), failed (red);
   variables for armed region name and time remaining.

**Acceptance:** an armed region plays within the latency target 50/50 times in
a loop test; fades and end point are sample-accurate in a render test; the
source audio hash is unchanged.

---

## Task 12 — Player and DJ sharing the room

**Where:** `apps/amp-player/src/{mixer,live_mix,monitor,performance}.rs`, settings.

**Do:**
1. **Separate outputs (preferred):** let Player, DJ master and Sampler each
   pick an output device and channel pair (e.g. Player → interface 1/2,
   DJ → 3/4), so each lands on its own mixer channel. Default stays one
   shared output.
2. **Software coordination (always on as a safety net):** when an intro fires,
   the DJ automatically ducks or pauses (per-intro setting: duck level,
   fade time, pause vs duck); when the intro ends, the DJ restores/resumes.
   One Companion button = the whole sequence.
3. **Return-to-background:** after a recognition or intro moment, the DJ
   resumes the previous playlist/style/energy automatically (an interrupt
   stack), without anyone choosing the next song.
4. Emergency mute stays global across Player, DJ and Sampler.

**Acceptance:** with a shared output, an intro over a running DJ mix never
plays both at full level; with separate outputs, each engine plays only on its
assigned channels; resume returns to the same playlist and energy.

---

## Task 13 — Recognition and pre-meeting on the DJ

**Where:** `apps/amp-player/src/performance.rs`, `crates/amp-core/src/show.rs`,
Companion module.

**Do:**
1. **Recognition hit:** pre-load the assigned recognition songs so the mix-in
   starts without waiting for decode. Land on the saved cue; if none, land on
   the chorus/drop once Task 7 labels exist, play N bars, then hand back.
2. **Backup song:** if the assigned song is missing, unprepared or fails to
   load, play a configured backup hype song instead of silence and turn the
   Companion button red.
3. **Pre-meeting check:** one action that verifies every song/region/cue
   referenced by Companion buttons, the intro list and show playlists: file
   exists, prepared, cue/region valid, output device present. Result as one
   green/red feedback plus a list of problems in the UI.
4. Merge `docs/COMPANION.md` (old generic-HTTP description) into the module
   README so one document describes the current setup.

**Acceptance:** pre-meeting check catches a deleted file, a renamed file and
an invalid cue in a test library; recognition with a missing song plays the
backup within two seconds.

---

## Task 14 — Lab as clip and sampler maker

**Where:** `apps/amp-player/src/{lab,lab_editor,lab_audio,sampler}.rs`,
Android `android/features/lab`.

**Do:**
1. Lab exports a clip straight into the **sampler library** (name, color,
   gain, trim, fades) without a manual file step.
2. Sampler banks assignable from Library and callable from Companion
   (`sampler` pad action already exists — add bank select and feedback).
3. Import existing AIMP material: a folder or AIMP playlist of the hand-made
   clips becomes a sampler bank or an intro list, so current Companion
   buttons can be remapped quickly.

---

## Task 15 — Remove YouTube and Suno download

**Remove:** `apps/amp-player/src/{lab_youtube,lab_suno}.rs` and their wiring in
`lab.rs`, `lab_music_source.rs`, `main.rs`; Android `SunoImport.java`,
`UrlDownload.java` (+ `YouTubeUrl.java`, `ImportUrl.java` if only used for
this) and their tests (`SunoImportTest`, `UrlImportDeviceTest`);
`tools/setup_lab_youtube.py`, `tools/test_setup_lab_youtube.py`,
`tools/lab_youtube_fixture.rs`; the yt-dlp/Deno parts of
`tools/verify_music_import_engine.py`, `.github/workflows/music-import-engine.yml`
and `build.yml`; `docs/LAB_YOUTUBE.md`, `docs/SUNO_DOWNLOAD_RESEARCH.md`; the
yt-dlp/Deno sections of `THIRD_PARTY_NOTICES.md` and
`android/features/lab/assets/licenses/youtubedl-android`.

**Keep:** Lab import from local files and recording. Existing clips the user
already made stay untouched.

**Acceptance:** workspace builds and tests pass; `grep -ri "yt-dlp\|suno\|youtube"`
finds no remaining download code paths (docs/history mentions are fine).

---

## Task 16 — Unattended reliability

**Where:** whole desktop app, with priority on `mixer.rs`, `performance.rs`,
`main.rs`, `control.rs`.

**Do:**
1. Audit `unwrap()`/`expect()` (~2,700 in amp-player). Replace those on
   control, file, decode and network paths with errors that are logged and
   shown; keep the lock-free audio path panic-free.
2. A bad file, missing network drive or dropped output device skips or
   recovers; music never stops because of one failure.
3. The app auto-starts, keeps running minimized, and no modal dialog blocks
   Companion commands.
4. 24-hour soak test: continuous Auto DJ + periodic intro/recognition
   commands; report memory, handles, underruns and any stalls.
5. (Moved to Task 0 — file splitting.)

---

# Part B — Library and playlists rebuild (Tasks 31–41)

Owner design sessions, 2026-12-05. Build in this order; each task is its own
draft PR. Protect audio files, cues, preparation and playlist membership in
every step; anything that moves, rewrites or deletes is review-first with
undo.

**Current state (RC35 code survey):**
- Song IDs are a hash of the file **path** (`show::song_id`); moving or
  renaming a file changes the ID. A separate repeat identity (artist + title)
  exists only for repeat protection.
- "Organise library" (`consolidate.rs`) already does review-first,
  content-verified copying into a new library with optional Artist naming,
  and remaps IDs inside smart playlists.
- Library UI is duplicated: `organized_library.rs` (normal Library),
  `library_cards.rs` (cards), `dj_browser.rs` (DJ library, owner likes it),
  Lab's music source, Android, Remote, server Studio.
- Smart playlists (`show::SmartPlaylist`, `ampdj/smart-playlists.json`) are
  **live** rule sets: genres (separate OR picker), filters, folders, playlist
  sources, allowed/restrict, excluded, preferred, style, energy plan, etc.
  No crates, single-song sources, snapshots, suggestions or list stems.
- Filters already include Clean, Instrumental, Acappella, BPM, Key, Energy,
  Duration, analysis/grid/cue/section fields, Artist, Album, Year, Rating…
- Regular playlists are JSON queue snapshots; cue in/out is stored **on the
  song**, not per playlist entry.
- Media kind (music/podcast/speech/audiobook) is already detected.

**Vocabulary (use these exact meanings in code and UI):**
- **Folder** = real folder on disk, storage only.
- **Crate** = saved filter, always live, for browsing (label it
  "Crates (filters)" — in Serato crates are hand-picked).
- **Playlist** = hand-picked songs in the owner's order.
- **Smart playlist** = generated **snapshot** for playback/Auto Mix, built
  from sources + filters; changes only through Update + review.

---

## Task 31 — Permanent song IDs (foundation)

**Owner beta activation update (2026-12-07):** finish this to switched-on in the next test RC for the owner's library. Back up the complete AMP library data first (catalogs, preparation, playlists, smart playlists, cues), retain an obvious one-click path-ID rollback and never write the music files. Casing, tag-only identity and resource tuning are follow-ups. Verified registered-rescan is merged via PR97; activation/rollback UI and final qualification are in progress. After activation is ready, Task32 starts with its written implementation survey. Engine Codex alone publishes the RC and Downloader0.1.4.

**Do:**
1. Give every song a permanent ID that survives moves and renames (e.g.
   stored ID keyed by audio content hash, with path as a lookup only).
2. Migrate all references: regular playlists, smart playlists (allowed,
   excluded, preferred, sources), cues/regions, playlist-entry in/out
   (Task 35), transition log, Companion buttons, offline bundles, server and
   Android sync.
3. Moving/renaming a file outside AMP is detected on rescan and re-linked by
   content, not treated as a new song.
4. Keep `consolidate.rs` remapping as a safety net and extend it to every
   reference above.

**Acceptance:** move and rename 20 songs on disk; after rescan every
playlist, cue, smart playlist entry and log reference still points to the
same songs; no duplicates created.

---

## Task 32 — One shared Library for every module

Start from the **DJ library** and the **card view** (the parts the owner
likes); retire the weak normal Library view.

**Views:**
- **Sources:** playlists, smart playlists etc. as cards (keep current).
- **Crates:** crates as **cards** (name, song count, artwork collage, quick
  play / load / open actions; a "New crate" card). Replaces the current
  "Folders" genre-category cards.
- **Folders:** a real expandable **tree** of the Music folder on disk
  (Music → Artist → Album …); selecting a folder lists its songs (option to
  include sub-folders).
- **Playlists / Smart playlists:** as today, using the new builder (Task 34).
- **Artist view is virtual:** a song appears under every credited artist
  (main, featured, joint, remixer) even though the file sits in one folder.

**Shared behavior:**
- One component embedded in Player, DJ, Lab, Cast/Studio, Android and
  Remote, with the same search, columns, sorting and right-click menu.
  Each module adds only its own actions (Player: play/queue; DJ: load to
  deck; Lab: open in editor; Cast: send to room; Sampler: add to bank).
- **Playable sources everywhere:** crates, smart playlists, playlists and
  single songs.
- **DJ is music-only:** podcasts/speech/audiobooks are hidden from DJ
  sources; the Player plays them.
- Edits (tags, playlists, exclusions, save-to-playlist) show up in every
  module and device right away.

**Acceptance:** the same playlist/crate/folder opens with identical
contents in Player, DJ, Lab and Remote; DJ never lists a podcast; first
step of the PR is a written survey of every current library implementation
and how each maps to the shared component.

---

## Task 33 — Crates (saved filters)

**Do:**
1. Crates are named saved filters, always live.
2. Filter set = every metadata and analysis field. **Genre becomes a normal
   filter** (not a separate picker). A clear **Clean** control:
   Clean only / Avoid explicit / Any.
3. Live song count while editing; crates usable as sources everywhere.
4. Starter crates created on day one from the owner's current genre folders
   (crate "R&B" = genre R&B), plus a built-in **"Long Mixes"** crate.

**Acceptance:** creating a crate from filters lists matching songs; a tag
edit moves a song in/out of the crate immediately; starter crates match the
old genre folders.

---

## Task 34 — Smart playlist builder and snapshot model

**Reference (open-source):** Suggest music can reuse the Task 5 planner/annealing cost to score how well an outside song fits the list.

Replaces the current confusing smart playlist / filter screen. Same builder
on desktop, Android and Remote.

**1. Sources**
- **Full Library** selected by default with a **+/−** button
  (+ = pull songs from it, − = leave them out).
- **Add** → a crate, playlist, folder or single song; each source has its
  own +/− and a × to remove. Example: "Crate Hip-Hop + Playlist Bangers −
  Playlist Never Play".

**2. Filters** — same filter set as crates (Task 33), incl. Genre and the
Clean control; live count.

**3. Stems (DJ only)** — one list-wide stem preset used when the DJ plays
this list: **Full** (default), **Instrumental**, **Vocals low**,
**Acapella moments allowed**. Ignored by the Player.

**4. Generate list (snapshot)**
- Builds the full list once; it then stays fixed (new songs and tag edits
  don't change it by themselves).
- Each song: checkbox to select/deselect (deselected = excluded), preview
  play, **Exclude** button (also multi-select + keyboard shortcut),
  **Pin** to keep a song even if it stops matching.
- "Excluded (n)" and "Pinned (n)" views with Restore.
- Exclude also works from the decks/Player while the list plays (on-air song
  fades to the next).
- Excluding affects only this smart playlist, never the library or other
  lists.

**5. Suggest music — near-misses**
- Button at the bottom of the list. Suggests songs **not in the list that
  just miss the filters but fit the list's sound** (alternate mixes/remixes
  of songs in the list, slightly outside BPM/energy, different genre tag
  that sounds the same, mildly explicit in a clean list).
- Each shows **why** it's outside the filters ("BPM 108, range 90–105",
  "explicit: 1 word").
- **5 at a time**, each with preview play, **+ = include** (exception, stays
  through updates) and **− = reject** (blocked from this list for good;
  never suggested or pulled in again; not removed from the library). A new
  suggestion replaces a rejected one.
- Button greys out when there are no more; **Close suggestions** at the
  bottom exits suggestion mode.
- v1 fit score can reuse the DJ ranking costs (energy, BPM/key, genre,
  sound features); explain the score in a tooltip.

**6. Update (review first)**
- **Update** re-runs everything like a brand-new list (sources, filters,
  suggestions) but **never applies right away**: a review screen shows
  "+12 new, −3 no longer match" with reasons and previews; accept/reject
  each or all, then **Apply**; Cancel changes nothing.
- Memory always carries over: rejects, excludes, includes and pins.
- Show "last updated" and a hint when sources changed ("40 new songs since
  last update — Update?"). Never updates by itself.
- Generated order is kept until the next Update; Auto DJ still picks its own
  play order.

**Data:** extend `SmartPlaylist` (map `excluded` → Rejected/Excluded,
`preferred`/`allowed` → Included/Pinned), add crate and single-song
sources, snapshot list, suggestion rejects, stems preset; migrate existing
smart playlists by generating their first snapshot (with review).

**Acceptance:** build a list from Full Library − one playlist + Clean only;
exclude 3, pin 1, include 2 suggestions, reject 2; Update shows a review
with new songs and keeps all of those decisions; Cancel leaves the list
unchanged.

---

## Task 35 — Playlist entries with cue in/out (Player), DJ and Auto DJ cue rules

**Player — per-entry in/out:**
- Regular playlists store **entries**: song ID + optional in-cue + out-cue +
  fade-in/out. Default = full song. The same song can have different in/out
  in different playlists. Companion intro regions (Task 11) use the same
  structure.
- Each playlist row shows a badge: `1/6` (in Cue 1, out Cue 6), `-/-`
  (full song), `2/-` (from Cue 2 to the end), `-/5` (start to Cue 5).
- A toggle expands the row into a **mini DJ-deck cue editor**: waveform
  with numbered, colored cue markers, play/scrub, zoom, cue pads 1–8,
  **Set In / Set Out**, add/rename/recolor/nudge/delete cue (snaps to the
  grid when reviewed), preview the cut (lead into Out, start from In),
  fade lengths. Preview plays through headphones/cue output, not the room.
- Cues created in the editor are saved to the song (shared with DJ and
  Library); the In/Out choice is saved only on that playlist entry.
- Same look and controls as the DJ deck cue section.

**DJ:** the Hype / Steady / Chill buttons decide default entry/exit points;
Player in/out choices don't affect DJ mixing.

**Auto DJ:** picks entry/exit from the energy style; the song's manual cues
stay on the cue pad, and pressing one jumps there — Auto DJ continues from
that point instead of snapping back.

**Acceptance:** a playlist with `2/5` on one entry plays only Cue 2 → Cue 5
in the Player with fades; the same song in another playlist plays in full;
DJ mixing of that song is unchanged; a manual cue press during Auto DJ is
respected.

---

## Task 36 — Save the playing song to a playlist

- **Save to playlist** button on the Player, every DJ deck (main and mini,
  plus the deck "…" menu), Android Player/DJ, Remote now-playing, and later a
  Companion action.
- Picker: recent playlists first, search, "New playlist…"; smart playlists
  shown greyed out (they're generated).
- Up to **4 pinned quick-save playlists** as one-tap buttons.
- Duplicate check by permanent song ID ("already in playlist").
- Toast naming the song with **Undo**; in DJ mode a global "Save what's
  playing" saves the audible (louder) deck.
- Android/Remote saves sync to the server; offline saves queue and sync
  later. Never changes audio, cues or other playlists.

**Acceptance:** from each surface, save to a chosen playlist and a quick
slot; song appears once on all devices; Undo works.

---

## Task 37 — Review inbox: AI tag editor, genre review, library health

**Reference (open-source):** Borrow **beets** (MIT) rules, not its Python code: one **canonical genre tree + whitelist** that maps messy tags ("Soul and R&B", "Rap/Hip Hop", DJ-pool spam) to clean genres (`lastgenre` idea); auto-apply only above a strong match threshold, otherwise review ("timid" mode); AcoustID matching (`chroma`), `duplicates`, `missing`, `zero`/`scrub` for junk tags, `fetchart`/`embedart` for artwork. Essentia (AGPL) may be used only as a developer-side reference check, never shipped.

One Library screen with tabs; replaces separate tools. Includes Codex
**Task 30 (genre review queue)** — merge it here.

**Tabs:**
- **Tags (AI editor):** select songs/folder → AI proposes title, artist,
  featured artists, version (Radio Edit / Extended / Remix by / Clean /
  Dirty / Intro / Transition), genre, mood, explicit, year; cleans DJ-pool
  spam ("www…", "Quick Hit/", "[DjStarski]"). Sources: existing tags,
  file/folder names, MusicBrainz/AcoustID, AMP analysis. Old → new side by
  side with reason and confidence; accept one/all or edit; undo history.
  Choose "AMP library only" or "also write to file". Local vs cloud AI is an
  open decision — start with a pluggable interface.
- **Genre:** Task 30 rules (tag/sound mismatches with reasons; Keep / Change
  genre / Exclude from playlist; bulk by pack/folder).
- **Folders:** save each song's current **genre folder** as a genre/category
  before any move; flag songs that don't fit their folder's category.
- **Duplicates:** same audio or same song in several edits; choose which to
  keep; repoint playlists/cues to the kept copy (Task 31 IDs).
- **Broken / quality:** unreadable, zero-length, very low bitrate.
- **Missing info:** no artist/title, inconsistent artist spellings
  ("Jay-Z" vs "JAY Z"), junk tags.
- **Analysis:** never analyzed, failed, grid needs review, explicit unknown.
- **Unused:** songs in no playlist / never played (optional archive);
  empty folders, stray non-audio files.

Rules: nothing changes without approval; deletes go to a holding folder
first; never touches audio, cues, preparation or playlist membership except
through the approved action.

**Acceptance:** each tab lists real examples with reasons; accepting a tag
change updates the library (and file only if chosen) with undo; Task 30's
three example tracks appear in the Genre tab.

---

## Task 38 — Reorganize the music folder by artist

**Reference (open-source):** Folder rules follow beets path-template ideas (album artist, singletons, compilations) and its `ftintitle` idea: move "feat. X" from the artist into the title so artist folders stay clean.

Build on the existing organizer (`consolidate.rs`), after Tasks 31 and 37.

**Layout:**
```
Music/
  Rihanna/
    Loud (2010)/            original album tracks
    Singles/                originals with no album
    Live/                   live recordings
    Remixes & Edits/        remixes, extended/intro/clean/dirty DJ edits,
                            mashups and bootlegs of Rihanna songs
  Jay-Z & Kanye West/       joint releases, named as the release credits them
    Watch the Throne (2011)/
  Long Mixes/
    DJ Name/                continuous DJ mixes, grouped by the mixing DJ
      Mix Title.mp3
    Unknown DJ/
```

**Rules:**
1. File under the **releasing artist** (album artist). Featured artists
   don't get the file ("Umbrella (feat. Jay-Z)" → Rihanna).
2. **Joint releases** get their own folder named exactly as credited.
3. **Remixes belong to the original artist**; remixer kept in tags.
4. No "Various Artists" folder; compilation songs go under their own artist
   (album kept in tags).
5. Album folders include the year when known.
6. **Long mixes:** about 10+ minutes **and** a mix word ("mix", "megamix",
   "minimix", "continuous", "set", "live set") or many artists in one file →
   `Long Mixes/<DJ>/` (unknown DJ → `Unknown DJ/`). Extended songs (6–9 min)
   are not long mixes. Mark media kind **"DJ mix"**: Auto DJ skips them by
   default; the Player plays them start to finish; they can be added to
   playlists.
7. Anything uncertain (version, album, artist, mix or not) goes to the
   review inbox (Task 37), never a guessed folder.
8. Clean artist names first (Task 37), then **preview the whole move**
   (old path → new path), then move only after approval. Old files are kept
   until the new layout is verified (organizer behavior).

**Acceptance:** preview on a copy of the owner's library shows every move
with reasons; after applying, all playlists, cues, smart playlists, crates
and Companion references still work (Task 31); starter crates still match.

---

## Task 39 — Import cues and playlists from other DJ apps

Owner already prepared songs in other software; bring that work over
instead of redoing it (openDJ idea; write our own importers).

**Do:**
1. Import from **VirtualDJ** (database.xml), **rekordbox** (XML export),
   **Serato** (crates + cue/loop/grid tags in files) and Mixxx (library DB):
   hot cues (names, colors), loops, beat grids, BPM/key, playlists/crates.
2. **M3U8 / PLS / XSPF** playlist import and export.
3. Imported cues/grids arrive as **proposals** per song (keep AMP's /
   replace / merge); never overwrite reviewed or manual AMP data. Match songs
   by permanent ID / audio identity (Task 31), not path only.
4. Report: matched, unmatched (file not found), conflicts.

**Acceptance:** importing a VirtualDJ database and a rekordbox XML brings
cues and grids for matching songs as reviewable proposals; an M3U8 exported
from AMP re-imports to the same playlist.

---

## Task 40 — Genius song details, LRCLIB lyrics, and a "Genius" button

Owner request (2026-12-06). Library today: Tags & artwork uses MusicBrainz
(song info, genres) and the Cover Art Archive (artwork); no Genius, no
lyrics.

**A. Genius.com song details (official API only)**
- Look up a song (API token in settings) and propose: release date, album,
  primary and featured artists, producers, writers, and song relationships
  (samples, remixes, covers).
- One more source for the review inbox / AI tag editor (Task 37): proposals
  shown old → new with source and confidence; never auto-written.
- The Genius API does not return lyrics. **Do not scrape Genius pages**
  (against their terms).

**B. Lyrics from LRCLIB (free, open lyrics database)**
- Fetch plain and **time-synced** lyrics by artist + title + duration;
  cache locally for offline; optional per-song lyrics editor.
- Show lyrics in the Player and on DJ decks (synced lines follow playback).
- **Explicit check from lyrics:** scan against the profanity list and
  propose Explicit/Clean with word positions (feeds Task 25); use
  whisper.cpp transcription only when no lyrics are found.
- **Vocal timing:** synced lines mark where singing starts/stops; use as a
  hint for "wait for a vocal gap" (Task 10) and the Player In/Out editor
  (Task 35).
- Store lyrics in AMP's library data; write into the file only when chosen.

**C. "Genius" button (songs that go well together)**
- On any song: build a list from the library of songs that go well with it
  (sound, energy, BPM/key, genre, era), using the Suggest music fit score
  (Task 34).
- Options: length (25 / 50 songs / 1 hour), Clean control; save as a
  playlist or smart playlist snapshot, or start Auto DJ from it.
- Learns from likes/dislikes, Save to playlist (Task 36) and rejected
  suggestions.

**Rules:** network lookups are optional and rate-limited, results cached;
never change audio, cues, preparation or playlist membership.

**Acceptance:** a known song gets Genius details as reviewable proposals;
LRCLIB synced lyrics scroll in time in the Player and DJ; a song with an
explicit word in its lyrics is proposed Explicit with the word position;
the Genius button on a song builds a 25-song list that respects Clean only.

---

## Task 41 — Import a streaming playlist by link and match it to the library

Implementation checkpoint: dedicated Downloader importer and To find completion are being qualified in host PR223 / Downloader PR8. See `PLAYLIST_IMPORTER_TEST_GUIDE.md` for setup and remaining scope. This is not a claim that every Task 41 acceptance scenario has passed.


Owner request (2026-12-06): paste a link to a Spotify / YouTube Music / other
playlist, import its **track list only**, match it to the library, and show
missing songs in red. Never downloads audio from streaming services.

**Sources:**
- **Spotify** — official Web API, owner logs in once (stored in the existing
  secret store). Read title, artists, album, duration and **ISRC**. Some
  Spotify-owned/algorithmic playlists may be unavailable to new apps; say so
  clearly instead of failing silently.
- **YouTube / YouTube Music** — YouTube Data API (API key) for public
  playlists; owner's Google login for private ones. Clean messy titles
  ("Artist - Song (Official Video)", "Lyrics", "HD") before matching.
- **Fallback** — paste a text list, or import CSV / M3U8 (e.g. from
  Exportify or TuneMyMusic; M3U8 also in Task 39).
- Other services (Apple Music, TIDAL, Deezer, SoundCloud) later, behind the
  same importer interface.

**Matching (in order):**
1. ISRC when both sides have it.
2. Normalized artist + title (case, "feat.", "(Official Video)",
   "Remastered", punctuation), featured artists counted.
3. Duration within a few seconds to confirm.
4. Version-aware (Clean/Explicit/Radio Edit/Extended/Remix): if only another
   version is owned → **amber "other version owned"**, not missing.
5. Low-confidence fuzzy matches → **amber "please confirm"**.
Use permanent song IDs (Task 31) for the result.

**Result screen:**
- Tracks in playlist order: **green = matched**, **amber = other version /
  confirm**, **red = missing**. Counts at the top.
- Click a row to change the match (library search) or mark "skip".
- **Save as an AMP playlist**; missing songs stay as red placeholders so the
  order is kept. Can also be used as a smart playlist source (Task 34).
- **Send to downloader:** sends the red (missing) songs to the AMP
  Downloader add-on (`gitwide-cloud/amp-downloader`) as a **"To find"** list
  for that playlist. (Optional checkbox: include amber "other version".)
- **"To find" list in the downloader** (cross-repo: AMP host passes the list
  through the add-on API; downloader shows it as its own card):
  - each row: `Artist - Title (version)`, the playlist it belongs to, and a
    **Copy** button that copies **only that song** to the clipboard;
  - the owner searches other sources by hand, copies a link, and pastes it
    into the downloader — either into that row's own link box (exact) or the
    normal link box;
  - after the download finishes and is sent to the Library, AMP **detects
    which "To find" song it is** (pasted-into-row link = exact; otherwise
    match by tags/title/duration/fingerprint, same rules as above) and
    **removes it from the list**; the red placeholder in the playlist turns
    green and fills its spot;
  - uncertain matches ask "Is this <song>?" instead of guessing;
  - manual "Found elsewhere / remove" per row, and a "Copy all" button for
    the whole remaining list;
  - the list survives restarts and syncs with the playlist.
- No automatic searching or downloading from any service: the owner finds
  and pastes links manually.
- Also available: whole missing list as text/CSV export.
- **Auto re-check:** when new songs arrive through the Inbox (Task 21), red
  placeholders that now match turn green and fill their spot.
- Keep the source link; **Update from source** shows added/removed tracks
  for review before applying (same review pattern as Task 34).

**Rules:** nothing in the library changes except the new playlist; API
calls rate-limited and cached; credentials never logged.

**Acceptance:** a public YouTube playlist and a Spotify playlist import with
correct green/amber/red states on a test library; saving keeps order with
placeholders; adding a missing file to the Inbox turns its row green in the
saved playlist; Send to downloader shows exactly the red tracks as a To find
list, each row's Copy puts only that song on the clipboard, and a finished
download of one of them removes it from the list and fills its placeholder.

---

## Task 42 — Simpler Add-ons & Updates screen (bug + redesign)

Owner report (2026-12-06): add-on cards show a green **Installed** and a
yellow **Update** button, but **neither does anything** when clicked.

**Do (desktop and Android, same behavior):**
1. **Card with an update available:** clicking the card **starts the update
   right away** (download → verify checksum/signature → install), with
   progress on the card and a clear done/failed message.
2. **Yellow Update button:** opens a small pop-up with the version change
   (e.g. 0.1.2 → 0.1.3), the release notes/changes, size, and an
   **Update now** button (plus Cancel).
3. **Green Installed button / card with no update:** expands the card in
   place to show the add-on's details: version, publisher, what it does,
   permissions it uses, install location, last updated, release notes
   link, and actions (Open, Check for updates, Disable, Uninstall).
4. One **Update all** button at the top when more than one update is
   waiting.
5. Failures say what went wrong in plain words and offer Retry; a failed
   update leaves the previous version working.
6. Keep all existing verification (exact release tag URL, SHA-256,
   signature); only the clicks and layout change.

**Acceptance:** with an older amp-downloader installed, clicking its card
updates it; the Update button shows the changes pop-up and Update now works;
clicking Installed expands details; a simulated bad checksum fails clearly
and the old version still runs.

---

## Task 43 — Auto-organize after import (folder, file name, tags)

Owner request (2026-12-06). Extends Tasks 21 (Inbox), 37 (review inbox) and
38 (folder layout); main change: **automatic when confident** instead of
always review-first.

**Flow per imported song** (downloader handoff, Inbox, drag-and-drop):
1. Import (file stays where it is) → analysis (BPM, key, energy, sections,
   loudness) → identification (tags, file name, AcoustID/MusicBrainz,
   Genius/LRCLIB when available).
2. Decide clean title / artist / featured artists / version / genre / year /
   explicit, and the target folder from the Task 38 layout.
3. **Duplicate check first:** if the Library already has the song, keep the
   better-quality copy (bitrate, lossless, full length); the other goes to
   the holding folder.
4. **Confident → apply automatically:** move + rename + write tags.
   **Not confident** (unknown version, conflicting artist, album vs single,
   mix or not) → leave in place and send to the review inbox with the
   proposed changes.
5. Playlists, cues, preparation and Companion buttons keep working after
   the move (Task 31 permanent IDs).

**File names:**
- `Artist - Title (Version).ext`, e.g.
  `Rihanna - Only Girl (In The World) (Liam Keegan Remix).mp3`; no
  "(Version)" for the original.
- Featured artists in the title:
  `Usher - Yeah! (feat. Lil Jon & Ludacris).mp3`.
- Long mixes: `DJ Name - Mix Title.mp3`.
- Windows-safe characters; never overwrite (add "(2)" only if truly
  different audio).

**Tags written to the file:** title, artist, album artist, featured artists,
album, year, genre, version, explicit, BPM, key, artwork; DJ-pool spam
removed. AMP's cues/analysis stay in AMP's own data.

**Safety and settings:**
- Per-song change log with **Undo** (old path, name, tags).
- Auto-organize **On** (default for the owner) / **Ask first** / **Off**;
  confidence threshold; "write tags to file" on/off; dry-run preview for a
  batch.
- Never re-touches songs already organized and reviewed unless asked.

**Acceptance:** importing a messy DJ-pool file with a clear match ends up
renamed in the right artist folder with clean tags, still in its playlists
with cues intact; an ambiguous file stays put and appears in the review
inbox; a lower-quality duplicate goes to the holding folder; Undo restores
path, name and tags.

---

# Part 4 — LAN music library ("iTunes, but on the LAN") and remote playing

Goal: the server library is the home of the music, playlists and analysis.
Phones and computers on the LAN browse it, play or mix locally, download
playlists for offline use **with everything Auto Mix needs**, and any
computer can take over the room so a guest (RVP, family) plays their music
instead of the server. USB works as an offline delivery path too.

Much of this is already specified in `docs/LIBRARY-LIVE-REMOTE.md`
("requirements, not a claim that all have passed"). Part 4 is about
**finishing and proving** those requirements, not redesigning them. Each task
starts by running the listed scenario on real devices and recording
pass/fail before changing code.

---

## Task 17 — Acceptance run of the existing Library/Remote contract

**Do:** turn every bullet of `docs/LIBRARY-LIVE-REMOTE.md` into a scripted
scenario (where possible automated, otherwise a written checklist) run on:
server (Windows or Linux), one Windows desktop, one Android phone, same LAN.
Record pass/fail with build number in a single `docs/ACCEPTANCE_LAN.md`
table. Fix failures in order of user impact: discovery/pairing → browse →
play → download offline → sync.

**Acceptance:** the table exists, every row has a result, and all
discovery/browse/play rows pass.

---

## Task 18 — Offline playlists that can Auto Mix with no server

**Where:** Android `PlaylistSync.java`, `DjEngine.java`, `PhoneSmartRules.java`;
`apps/amp-cast/src/playlist_sync.rs`; `crates/amp-core` preparation export.

**Do:**
1. Define one **offline bundle** per playlist: audio files + preparation
   (BPM, beat/downbeat grid, key/key timeline, energy profile + sections,
   cues/regions, loudness) + playlist order/rules, with a manifest of hashes
   and the analysis engine version.
2. Android Auto Mix must use the bundle exactly as desktop would (same
   `amp-dj-policy` via JNI, same profile version handling from Parts 1–2).
3. When the server has newer analysis for a downloaded song, the phone shows
   "update available" and refreshes the analysis without re-downloading audio
   when the audio hash is unchanged.
4. Airplane-mode test: download a playlist, disconnect, run Auto Mix through
   the whole playlist.

**Acceptance:** airplane-mode Auto Mix completes a 20-song playlist with
energy/key-based transitions; analysis-only refresh transfers no audio bytes.

---

## Task 19 — Any LAN computer can take over the room

Two ways a guest plays their own music through the room system:

1. **Guest streams to the server (primary):** the guest runs AMP desktop (or
   the Android app) and uses **Broadcast to server**. The server's output
   switches from its own station to the guest's live Player/DJ master
   (`live_dj` source already exists). Must have: one clear "Take over room"
   button, a visible "Now playing from: <device name>" on the server UI and
   Remote, and an owner override ("Return to server music").
2. **Guest's music played by the server:** the guest shares a playlist from
   their device; the server pulls the songs (temporary, not added to the main
   library unless the owner approves) and Auto Mixes them.

**Do:**
- Smooth switch: when a guest takes over, fade the server station out and
  the guest in (no gap, no double audio); on return, fade back to the
  server's previous playlist/energy.
- If the guest's stream drops (Wi-Fi, laptop sleeps), fall back to server
  music within a few seconds instead of silence.
- Latency/buffer setting so guest audio stays stable on Wi-Fi.
- Guests never get library editing rights; take-over can be allowed per
  paired device (owner approves a device once).

**Acceptance:** guest laptop takes over and returns 20 times without a
silent gap > 1 s or overlapping audio; pulling the guest's network cable
falls back to server music within 5 s.

---

## Task 20 — USB as an offline path

**Do:**
1. **Export to USB:** pick playlists → write a portable library to a USB
   drive (audio + preparation + playlists + manifest), same bundle format as
   Task 18. Incremental: only changed files are rewritten.
2. **Play from USB:** desktop and server can open a USB library read-only
   and Player/DJ/Auto Mix it with no network and no import.
3. **Import from USB:** optionally copy a USB library into the server
   library, reusing existing songs by audio hash (no duplicates) and keeping
   the USB's cues as a proposal when the server already has preparation.
4. Android: open a USB-OTG library read-only (if the device supports it).

**Acceptance:** export → unplug → plug into another computer → Auto Mix plays
the playlist with cues and analysis intact; re-export after one change
rewrites only that song's files.

---

## Task 21 — Library ingestion from the separate downloader

**Reference (open-source):** Add collection **stages: Inbox → In Prep → Play Ready** (openDJ idea, GPL — don't copy code). New songs land in Inbox; the review inbox (Task 37) moves them to Play Ready; Auto DJ prefers Play Ready songs. Import options from beets: copy vs move, write tags or not, incremental (skip already imported).

The MP3 downloader is a separate app. AMP only needs a clean drop-off point.

**Do:**
1. Watched **Inbox** folder on the server library: new files are hashed,
   deduplicated against the library, tagged via the existing MusicBrainz
   lookup (plus AcoustID fingerprint when tags are missing), moved into the
   Task 38 layout (`Artist/Album (Year)/…`, `Remixes & Edits`, `Long Mixes`),
   and queued for analysis.
2. Never overwrite or rename a file that already has preparation or is
   referenced by a playlist/cue/Companion button; renames go through the
   library so song IDs are updated everywhere.
3. A review list for files that could not be identified.

**Acceptance:** dropping the same song twice leaves one copy; an
unidentified file lands in the review list, not in a random folder.

---

## Out of scope
- Spotify-style recommendations (needs data access an independent app is
  unlikely to get).
- New stem-separation models or stem effects.
- Stronger network security for the control API (closed network by design).
- Any change that rewrites saved cues, manual overrides or reviewed preparation.
