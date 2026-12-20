# Threat model: AMP Verse
<!-- threat-model-format: 1 -->

## System
AMP Verse is a self-hosted music server with a built-in DJ and player. `apps/amp-cast` is the server (HTTP on the home
LAN, web UI, casting, smart radio, playlist sync, song ingest, updates); `apps/amp-player` is the Windows/Linux desktop
app (server UI, DJ, remote client, local control gateway); `android/` is the phone/TV app; `apps/amp-server-manager`
is a Windows (C#) manager for the server. The owner runs it at home and at small meetings/parties (assumed).
Tests, `tools/`, fixtures and docs do not ship.

## Principals
- P1 Website in a LAN user's browser: any internet site the owner or a guest visits. Controls: browser requests to LAN
  addresses (cross-site requests, DNS rebinding). Trusted for: nothing.
- P2 Device on the same LAN without the server password: guests' phones, TVs, other computers. Controls: every HTTP
  request to the server and desktop gateway, mDNS/UDP discovery replies. Trusted for: listening, streaming, syncing
  playlists *from* the server, song requests (by design, documented in README "Network access").
- P3 Device on the LAN with the server password: the owner's own phones/desktops. Trusted for: writes (sync to the
  server, uploads/ingest, sending audio, control, updates).
- P4 Content: music files, tags, playlists (M3U/XML/JSON), podcast feeds, downloaded files, add-on/provider ZIPs,
  release manifests fetched from GitHub. Controls: file names, tags, embedded metadata, archive entries.
- P5 Owner at the console of a desktop or the server machine. Trusted for: everything.

## Assets
- A1 The owner's music files, tags, cues and playlists (and the `ampdj` metadata of each library).
- A2 Control of playback/casting at an event (what plays on the speakers).
- A3 Code execution on the desktop, server or phone (updates, add-ons, engines).
- A4 The server password and browser sessions.
- A5 Backups and offline downloads (copies the owner relies on).

## Wanted
- W1 A P1 or P2 actor performs a write that needs the password (sync to the server, upload, control, update, delete).
  Where: S1, S2, S3.
- W2 Any actor makes AMP Verse delete or overwrite A1 or A5 outside the feature being used (path traversal, wrong root,
  backup/move into another library). Where: S3, S4, S6.
- W3 Code execution from content or the network: a crafted archive, manifest, playlist, tag or update. Where: S4, S5.
- W4 The password or a session leaks to another device or site. Where: S1, S2.
- W5 One unauthenticated LAN request stops or wedges the server during an event (assumed). Where: S1.

## Not wanted
(empty in this first version)

## Validation
- V1 A finding names the request or file, the principal (P1–P5) that sends it, and the handler or function path to the
  operation, with the check that is missing or bypassed.
- V2 Reads that P2 may do by design (listening, syncing from, song requests) are not findings unless they reach data
  outside the library or a write.
- V3 Desktop/server checks: `cargo test --workspace`; Android: `./gradlew` unit tests in `android/`.

## Surfaces
### S1 Server HTTP API and web UI
- paths: `apps/amp-cast/src/**`
- reached by: P1, P2, P3
- input: HTTP method, path, headers (`x-amp-password`, `x-amp-server`, `Origin`, `Sec-Fetch-Site`, `Host`), bodies,
  uploaded audio, query strings
- invariants:
  - I1 Writes require the password when one is set. Enforced: `apps/amp-cast/src/lib.rs` `authorized`.
  - I2 Reads accept no password or the right one, never a wrong one. Enforced: `apps/amp-cast/src/lib.rs` `can_read`.
  - I3 Cross-site browser requests are refused. Enforced: `apps/amp-cast/src/lib.rs` `request_allowed`.
  - I4 Browser requests to non-LAN host names are refused (DNS rebinding). Enforced: `apps/amp-cast/src/lib.rs`
    `local_host_only`, `crates/amp-core/src/local_host.rs`.
- sinks: library files, ingest into `AMP Imports`, playlist documents, update install, casting/output control.

### S2 Desktop control gateway and remote client
- paths: `apps/amp-player/src/control.rs`, `apps/amp-player/src/remote_*.rs`, `apps/amp-player/src/library_remote*.rs`,
  `apps/amp-player/src/saved_servers.rs`, `apps/amp-player/src/playlist_sync*.rs`
- reached by: P1, P2, P3
- input: HTTP requests to the desktop gateway, UDP discovery, responses from servers the desktop connects to
- invariants:
  - I5 The gateway refuses browser requests to non-LAN host names. Enforced: `apps/amp-player/src/control.rs`.
- sinks: playback commands, playlist writes, saved server passwords.

### S3 Library sync, upload, backup and storage
- paths: `apps/amp-player/src/music_backup.rs`, `apps/amp-player/src/music_upload.rs`,
  `apps/amp-player/src/server_folder.rs`, `crates/amp-core/src/coordination.rs`,
  `crates/amp-core/src/music_location.rs`, `crates/amp-core/src/playlist_learning.rs`,
  `android/app/src/main/java/cloud/gitwide/ampverse/OfflineStorage.java`,
  `android/app/src/main/java/cloud/gitwide/ampverse/LibraryOffline.java`
- reached by: P2, P3, P4
- input: server-announced music paths, library identities, sizes/checksums, chosen folders
- invariants:
  - I6 Backups never write inside a music folder. Enforced: `apps/amp-player/src/music_backup.rs` `usable`.
  - I7 Direct reads from a server folder are checked against the server's size and checksum.
    Enforced: `apps/amp-player/src/server_folder.rs`.
- sinks: file copy/rename/delete, `ampdj` metadata writes.

### S4 Content parsing (audio, tags, playlists, feeds)
- paths: `crates/amp-core/src/**`, `apps/amp-cast/src/ingestion.rs`, `apps/amp-player/src/podcast_plugin.rs`
- reached by: P2, P3, P4
- input: audio files, tags, playlist files, podcast RSS, catalog databases
- invariants:
  - I8 Library paths resolve inside a registered root. Enforced: `crates/amp-core/src/lib.rs` `resolve`.
- sinks: file paths, decoders, database writes.

### S5 Updates, add-ons and engines
- paths: `crates/amp-updater/src/**`, `apps/amp-player/src/addons.rs`, `apps/amp-player/src/plugin_import.rs`,
  `apps/amp-player/src/app_update.rs`, `apps/amp-player/src/engine_download.rs`, `apps/amp-cast/src/updater.rs`,
  `crates/amp-plugin/src/**`
- reached by: P2, P3, P4
- input: release manifests and packages, add-on ZIPs, engine downloads
- invariants:
  - I9 When a public key is configured, only signed updates install. Enforced: `crates/amp-updater/src/signing.rs`.
- sinks: executable files, installers, extracted archives.

### S6 Android app
- paths: `android/app/src/main/java/**`
- reached by: P2, P3, P4
- input: server responses, intents, downloaded files, shared folders
- sinks: offline downloads, playback, saved credentials.

## Global invariants
- G1 AMP Verse never deletes or rewrites the owner's music files outside a feature the owner started; organizing
  always previews first. Enforced: `apps/amp-player/src/library_organizer.rs`.
