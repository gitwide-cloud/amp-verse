# AMP Verse — owner improvement queue

Accepted 2026-12-03 from the owner's chat. Requirements and acceptance gates,
not completion claims. This order supersedes earlier backlog ordering.

## Build order

1. Engines: Tasks 1–5, then 6–10. Detailed requirements and corrections are in
   [AUTO_MIX_ENERGY_TASKS.md](AUTO_MIX_ENERGY_TASKS.md).
2. LAN Library and remote playing: Tasks 17–21.
3. Reliability: Task 16, before relying on unattended runs.
4. Companion / meeting show control: Tasks 11–14, last.

Task 15 is independent and may run at any time. Queued means authorized scope,
not evidence that work has been implemented, tested or released.

## Tasks 1–10 — engines

Keep the existing detailed contract: explicit incoming section-energy ranking;
normalized track/section scoring; richer rhythmic/band/flux features; supported
section boundaries/downbeat confidence; style energy arcs; optional Beat This
beat/downbeat analysis; optional All-In-One labeled sections and real bar counts;
key timeline; section-aware controls/cue rules; phrase-aware Auto Mix.

Models remain optional, outside the base player. Preserve reviewed/manual
preparation, propose changes separately, and do not trigger unsolicited library
reanalysis. Keep the hand-annotated 10–20-song set and 20-transition listening
gate; tests and actual listening are distinct evidence.

## Part 3 — meeting show control (build last)

Meeting machine: amp-player desktop feeds the mixer. Control chain:
Node-RED → OnTime → Companion → AMP Verse. Library owns cues/regions; Player
handles instant intros/walk-ups; DJ handles background/recognition; Lab makes
sampler clips. Keep the existing simple optional-password trusted-LAN model.

### Task 11 — named intro regions and instant Player playback

Library stores non-destructive named regions: start/end, fade-in/out, gain and
after-action (stop / hand back to DJ / next region). Player obeys exact bounds.
Companion arm_intro pre-decodes; fire_intro always starts at region start.
Second-press behavior is configurable restart / ignore / fade out. Support an
ordered intro run sheet and optional next-intro auto-arm.

Companion actions: arm_intro, fire_intro, stop_intro, intro next/previous.
Feedback: armed amber, playing green, failed red; variables: armed name and
time remaining. Armed command-accepted → first non-silent output frame target
is <100 ms, 50/50 trials. Verify sample-accurate fades/end and unchanged source
hash. Render latency does not by itself prove physical output latency.

### Task 12 — Player and DJ sharing the room

Allow independent output device/channel pairs for Player, DJ master and Sampler;
default remains shared output. An intro coordinates DJ duck/pause with per-intro
level/fade settings, then restores/resumes. Keep an interrupt stack so a
recognition/intro returns to the prior playlist/style/energy. Emergency mute is
global. Verify shared output never runs both at full level; separate routing
only reaches assigned channels; resume restores prior context.

### Task 13 — recognition and pre-meeting checks

Preload assigned recognition music; land on saved cue, otherwise a supported
chorus/drop from Task 7, play N bars, then hand back. A configured backup hype
song is explicitly authorized if assigned audio is missing/unprepared/unloadable;
show red Companion feedback. This is a visible configured backup, not a hidden
success path. Target backup within two seconds.

One pre-meeting check validates all Companion/run-sheet/show file references,
preparation, cues/regions and output devices. Show a green/red result and problem
list. Test deleted/renamed files and invalid cues. Merge docs/COMPANION.md into
the integration module README so the current setup has one authoritative guide.

### Task 14 — Lab clip and sampler maker

Export Lab clips directly into the sampler library with name/color/gain/trim/
fades. Assign banks from Library; add Companion bank selection and feedback to
existing sampler actions. Import a folder or AIMP playlist of existing clips as
a sampler bank or intro list; preserve source material and remapping identity.

### Task 15 — remove integrated YouTube and Suno downloads (independent)

Remove desktop lab_youtube/lab_suno and wiring in lab, lab_music_source and main;
Android SunoImport/UrlDownload and download-only YouTubeUrl/ImportUrl code/tests;
setup_lab_youtube tools/fixtures; yt-dlp/Deno paths in music-import verification,
music-import-engine/build workflows; obsolete LAB_YOUTUBE/SUNO_DOWNLOAD_RESEARCH
docs and related yt-dlp/Deno notices/assets. Inspect actual dependencies before
deleting shared utilities. Update distribution/module metadata accordingly.

Keep local-file import, recording and every existing user clip. Workspace builds
and tests must pass; search yt-dlp/suno/youtube for remaining download code paths.
Historical documentation mentions are allowed. This supersedes earlier requests
to implement these integrated downloaders; the downloader is a separate app.

### Task 16 — unattended reliability (after LAN, before unattended reliance)

Audit unwrap/expect on control/file/decode/network paths and replace reachable
failures with logged, visible errors. Audio rendering must be panic-free. Bad
files, missing network storage and dropped outputs must skip/recover explicitly
rather than terminate the app. Keep minimized operation/autostart usable and
prevent modal dialogs blocking Companion.

Separate render/control/automation modules in mixer/main/performance without
behavior change. Qualify with a real 24-hour Auto DJ soak plus periodic intro/
recognition commands; record memory, handles, underruns and stalls. Start that
combined soak after its dependent meeting actions exist; do not claim it passed
from an engine-only run or add a perpetual polling monitor to the product.

## Part 4 — LAN library and remote playing (after engines)

Server serves music/playlists/preparation on demand. Clients play and mix
locally; serving a playlist does not mean the server plays it continuously.
Finish and prove [LIBRARY-LIVE-REMOTE.md](LIBRARY-LIVE-REMOTE.md), not a redesign.
Run each existing workflow on real devices and record the baseline before fixes.

### Task 17 — acceptance of current Library/Remote behavior

Turn every contract bullet into a script or written scenario. Run on one server
(Windows/Linux), Windows desktop and Android phone on the same LAN. Record
build-specific evidence in docs/ACCEPTANCE_LAN.md. Fix in order: discovery/pairing,
browse, play, offline download, sync. Every row needs an honest result; unavailable
equipment is blocked/not run, never pass. All discovery/browse/play rows must pass.

### Task 18 — complete offline Auto Mix bundles

Define one shared playlist bundle: audio; BPM/variable beat/downbeat grid;
key/timeline; energy profile/sections; cues/regions; loudness; playlist order/
rules; hash manifest and analyzer version. Android uses the shared JNI policy and
the same preparation versions as desktop. New server analysis shows update
available; unchanged audio hashes mean analysis-only refresh transfers zero
audio bytes. Download then airplane-mode Auto Mix a complete 20-song playlist.

### Task 19 — guest takeover of room audio

Primary: guest desktop/Android broadcasts live Player/DJ master to server
(existing live_dj source). One Take over room button; server/Remote show Now
playing from device; owner Return to server music. Secondary: server temporarily
pulls a guest-shared playlist and mixes it; no main-library addition without
owner approval. Approve takeover per paired device once; guests get no library
editing rights.

Fade station→guest and back without double audio; restore previous server
playlist/energy. Provide a latency/buffer setting. On source disconnect/sleep,
explicitly restore server music within five seconds. This owner-requested return
policy supersedes the earlier blanket no-fallback instruction only for this
case; show the source change, do not hide it. Use connection/stream events rather
than reintroducing server polling. Test 20 takeovers/returns with no silent gap
>1 s or overlapping audio, plus cable-pull recovery within five seconds.

### Task 20 — USB offline path

Use Task 18's bundle for playlist export to USB, with incremental changed-file
writes. Desktop/server open read-only without network/import. Optional import
deduplicates by audio hash and treats incoming cues as proposals where server
preparation exists. Android supports read-only USB-OTG where available. Verify
export→different computer→Auto Mix preserving cues/analysis; one-song change
rewrites only its changed files and necessary manifest/index metadata.

### Task 21 — separate-downloader ingestion

Watch a server Inbox using filesystem events. Hash/deduplicate incoming audio;
identify using existing MusicBrainz lookup, plus AcoustID when tags are absent;
organize verified results as Artist/Album/Artist - Title.ext and queue analysis.
Unknown identification goes to review, never a guessed destination/tag.

Never directly overwrite/rename prepared or referenced songs. Any approved
rename goes through Library identity/reference updates for playlists/cues/
Companion. Test duplicate drop leaves one copy and unidentified audio enters
review. Verify service availability/credentials before enabling optional lookup.

## Shared exclusions and protections

No Spotify-style recommendations, new stem models/effects, stronger control API
security redesign, or overwriting saved cues/manual/reviewed preparation. Keep
optional passwords. Preserve existing user audio. The explicit backup/return
behaviors above do not authorize hidden generic fallbacks or recurring polling.
