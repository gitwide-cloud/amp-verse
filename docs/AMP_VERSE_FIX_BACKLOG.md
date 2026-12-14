# Additional fix backlog — owner update, 2026-12-14

This supplements AMP_VERSE_IMPROVEMENT_QUEUE.md; it does not replace it. The owner supplied a code-review report against main/RC52. Reported released items below retain that attribution; verify exact code and release evidence before changing their status. Source changes, passing tests, publication, installation and real-device acceptance are separate states.

Every release must start with **Not in this build yet**, in plain words. Do not describe planned work as present. State whether the new section engine actually runs before recommending reanalysis. Real-phone/Windows checks must be reported as performed or not performed. Existing Pixel7 installer rejection is not a passing phone test.

## Reported released — verify at the affected seam

- 1.1/1.2: downloaded playlists to Player/DJ away from server, plain errors.
- 2.8/2.9/2.1b: deletion propagated to devices; plain menus; playlist song contents and smart exclusions/checkboxes, downloaded-song count explained.
- 2.11/2.12: device grouping, owner-only edits/deletes, Copy to my playlists.
- 3.1: test-data isolation and review-first cleanup.
- 6.0/6.1/6.4/6.7: integrated fixes, paired connections, reader/writer limits, isolated tests and release provenance. Private findings are tracked privately.
- 8.1/8.2/8.3/8.7: coloured/text server status, details, obsolete explainer removed, separate remote password and enable switch.
- 9.3/9.4/9.5/9.7/9.8: stable IDs, automatic public-key pairing/distribution and owner-managed pending/paired/banned/blocked devices.
- 11.0: signed Android Downloader included in Add-ons/catalog.
- 11.7: RC52 importer/To find with persistent positions. Remaining source-update/ISRC/duration/private-YouTube/cross-device placeholders stay open. The owner's simpler CSV/list import and mini-player minimise also need confirmation against their actual commits.

## Batch 1 — offline card follow-ups

- [ ] 1.3 Show source: On server / Downloaded / server has N new songs.
- [ ] 1.4 Analysis waiting count, finished notification and Update now; optional home-network automatic refresh.

## Batch 2 — complete existing sync, no parallel implementation

Inspect `_phone_local_draft`, retained edits and PlaylistSync classes first.
- [ ] 2.1 Preserve home-network streaming and downloading.
- [ ] 2.2 Add/remove/reorder/rename and smart-rule edits online, without a download, and offline; retain unsent edits.
- [ ] 2.3 Player/DJ dislikes offline and online feed shared learning and sync home.
- [ ] 2.4 Two-way Update download: push edits/dislikes, receive additions/removals, safely free removed copies, refresh analysis/cues/tags, show change counts.
- [ ] 2.5 One conflict review preserves both sides; reuse existing cue-conflict machinery.
- [ ] 2.6 Optional automatic download refresh on home Wi-Fi.
- [ ] 2.7 Survey and connect the existing sync machinery before coding.
- [ ] 2.10a Auto/manual sync setting in Settings and setup.
- [ ] 2.10 One Sync to server switch per phone playlist; never publish the whole library. Upload missing songs by audio identity, show progress and resume. Reachable server is sufficient; no repeated data prompts. Turning off asks whether to retain server copy.

## Batch 3 — library cleanup

- [ ] 3.2 Playlist names use at most two lines with ellipsis; menu title shows full name.

## Batches 4 and 6 — review/audit follow-up

Detailed findings, identifiers and reproduction notes remain in private audit storage, outside commits/PRs. Check current main before fixing. Track read/control separation and startup readiness, revision-safe learning saves/session timing, event scheduling, shared request checks/deadlines, safe database snapshots/recovery, and playback/UI reliability in the private checklist. Do not treat an old branch description as current evidence.

## Batch 5 — desktop UI

- [ ] 5.1 Verify PR163 merge/release state; integrate only if still missing.
- [ ] 5.2 Library, Player, Lab, Cast, Podcasts, Remote and Settings match owner mockups with real interactions and responsive sizes.

## Batch 7 — LAN web address and directory

- [ ] 7.1/7.2 Replace ampverse.ui with ampverse.local and announce with existing mDNS; resolve collisions using numbered names, no router setup.
- [ ] 7.3 Directory lists AMP servers/roles and other LAN devices advertising web pages.
- [ ] 7.4 Superseded by12.1 shared local/web server UI; preserve equivalent controls.
- [ ] 7.5 List LAN web pages in apps for clients lacking local-name resolution.
- [ ] 7.6 LAN HTTP, existing host/origin checks, view/control separation and bounded password guesses.

## Batch 8 — remaining Remote redesign

- [ ] 8.4 Top-level Manual/Web UI and per-server Open/Manage/Web UI controls.
- [ ] 8.5 Connected host becomes an honest status line, not an obsolete card.
- [ ] 8.6 Server management only in Remote Control; Listen & Cast only listening/casting.
- [ ] 8.8 Plain language for discovery, library editing and broadcasting states.

## Batch 9 — device settings/permissions

- [ ] 9.1/9.2 Suggest device name in setup; rename in Settings, retain stable identity and propagate name.
- [ ] 9.6 Server password required in setup and existing-server upgrade; pairing remains separate.
- [ ] 9.6a Paired devices listen/download and manage only their own playlists/copies/requests/Join. Server password manages server settings/devices/library/server-owned playlists/playback. Nobody edits another device's playlists, even with server password.
- [ ] 9.6b Optional device remote-control password with Save/Delete/Cancel. Paired control follows this device setting; server admin policy remains separate.

## Batch 10 — sharing

- [ ] 10.1 Private (not advertised), Unlisted (requestable), Public (synced) per playlist; first default Unlisted, remember owner's last choice per device.
- [ ] 10.2 Advertise eligible playlists/podcasts to paired LAN/VPN peers; request/approve/decline. Approval makes shared item Public.
- [ ] 10.3 Optional Now playing, off by default; synchronized Join with ask-first/anyone, leaving never changes sender.
- [ ] 10.4 Sharing defaults, advertisement, Now playing and Join settings in setup/Settings.
- [ ] 10.5 Only eligible paired peers on LAN/VPN; hidden/blocked peers see nothing and cannot request.

## Batch 11 — Downloader and Lab

- [ ] 11.1 Separate private YouTube and Bandcamp provider ZIPs, one per source across OSs when pure Python works. Follow amp-downloader provider contracts: ping/resolve/fetch/inspect/list, pinned dependencies and notices; metadata inspection never downloads audio; native-container fetch, no re-encoding. Keep private ZIPs out of public repos/releases. Bandcamp only purchased/free/name-your-price authorized downloads; streaming previews unavailable. Albums preserve tracks/tags/artwork, FLAC/MP3 320 where offered. Check dry-run, decodability, idempotence and clear failures.
- [ ] 11.2 Android provider ZIP import with bundled Python, same process protocol, private storage/replacement backup/Check providers, refuse Windows executables, temporary fetch output and existing save step. Keep provider-APK interface. Physical-phone cancel/timeout/bad-ZIP acceptance required; Play Store is not planned.
- [ ] 11.4 Desktop Send to Library selects the imported song after scan and shows toast; do not leave feedback only in Plugin Manager.
- [ ] 11.5 Lab single current-edit Play/Pause, Stop, playhead/seek, filename/duration instead of Original/Processed buttons.
- [ ] 11.6 Downloader completed-file Preview/Stop and Send to Player through explicit host capabilities, separate from Library import.

## Batch 12 — packaging and shared UI

- [ ] 12.1 Server Windows/Linux includes all engines/modules, local and LAN web UI with matching behaviour/appearance; investigate egui/WASM compatibility rather than assume it works.
- [ ] 12.2 Client Windows/Linux Basic(Player/Library/Remote) and Full(all official add-ons); Android packaging unchanged.
- [ ] 12.3/12.4 Add-ons use normal updater; analysis/energy/cues in server/client Library, DJ engine ships with DJ add-on rather than Basic.
- [ ] 12.5 Consistent Server/Client(Basic/Full)/Add-ons naming across UI/installers/docs.
- [ ] 12.6 Release assets and update_manifest grouped Server/Client/Add-ons; private YouTube provider never included.

## Batch 13 — Library player/queue

- [ ] 13.1 Always-visible basic Library player with title, previous/play-pause/next, seek and volume; no DJ controls.
- [ ] 13.2 Temporary session queue: multi-add, clear, drag reorder, optional Save as playlist. Playing green, next yellow, queued orange, played red, each also labelled. Play now/next/add/remove menus; played entries remain until removed and can be requeued.

## Batch 14 — measure memory, then standby

- [ ] 14.1 Linux server RSS per process and phase(idle/play/analysis/Auto Mix), peak log/status; compare allocator changes instead of assuming. Limit workers by available RAM, bound caches/decoded PCM, serial section folds, unload idle models. Low-memory mode/defaultLinux and optional service MemoryHigh. Report measured targets, do not claim500MB/1.5GB without evidence; eight-fold model already exceeded2GiB, so disclose infeasible limits rather than hide them.
- [ ] 14.2 Server standby after configurable inactivity(default5min): retain listener/discovery/disk index/small scheduler, stop workers/unload models/free caches. Wake on connect/play/download/sync/scan/new music without noticeable first-song delay. Night/idle analysis option; show Active/Standby and RAM.
- [ ] 14.3 Windows server/Manager same behaviour and memory status; no Linux allocator configuration on Windows.
- [ ] 14.4 Desktop measure idle/Player/DJ/Auto Mix/Lab/analysis; lazy modules, bounded deck previews, RAM-aware workers, battery/busy deferral; minimized idle standby while discovery/control survives; background Player and mini-player load only necessary components. Memory in About.

## Batch 15 — stems and casting

- [ ] 15.1 Bound reusable stem cache outside music folders with incident-doc safeguards, ownership/size/cleanup; share model across decks, evaluate lighter2-stem/int8 CPU and optional high-quality modes/DirectML. Default at most2 live CPU decks, start only when controls move and free at neutral. Expose cache/live origin and memory/CPU. Never reinstate unsafe saved stems.
- [ ] 15.2 Measure receiver delay. AMP direct Opus/PCM low-latency socket with clock sync(target100–300ms buffer); evaluate Cast LL-HLS/custom receiver and DLNA PCM/WAV. Per-speaker offsets and local delay alignment. If an explicitly selected low-latency mode cannot stay stable, report/recover to normal stream visibly; never silently change audio ownership.

## Delivery acceptance

Every affected release lists fixed versus missing: server cards, song list/checkboxes, Android Downloader, imported-song focus, Lab singlePlay, Downloader preview/Player, Library queue and importer. Test on real Windows/phone where available; automated evidence cannot be relabelled physical acceptance. Never delete DJ data to force reanalysis.

Suggested owner batch order is retained: integration → offline → isolation/cleanup → pairing → playlist sync → remaining review items → rest. Engine lane is currently finishing Task8; coordinate app/library ownership in CLAUDE_HANDOFF_CURRENT.md before touching shared surfaces.
