# Downloader client add-on integration (draft)

Desktop uses the existing API-2 process plug-in host and an .ampplugin package. Android discovers independently installed APK activities advertising cloud.gitwide.ampverse.LAB_ADDON with amp.lab.addon=1. The Add-ons screen and Lab import section open this same client-only list; no server is involved. The separate downloader APK owns its GUI, provider IPC and conversion.

Downloaded files can return to Lab through the content-URI-granted OPEN_IN_LAB entry. The bridge accepts only that action and content URIs. The normal editor opens a separate editing copy and retains unsaved-edit prompts. The base Player/DJ service remains the playback owner; this entry never starts music automatically.

These host changes need an ordinary future base/Full or Lab companion update. They do not change RC35 assets or existing installations. The downloader .ampplugin does not imply Android executable compatibility; Android providers use installed Android components rather than downloaded desktop executables.

## December 6 continuation

Desktop API-2 gains two brokered operations with separate permission grants: `lab.open` / `lab_open` and `library.add_reference` / `library_add_reference`. Existing Player transport grants do not authorize them. Lab keeps its unsaved-edit prompt. Library registers only the explicitly selected audio file in its originating folder, with persisted selected-file sources, then requests optional-engine analysis and missing-metadata suggestions. It never copies or moves audio or rewrites tags automatically. Older clients skip selected-file source IDs rather than scan sibling files.

Android ADD_TO_LIBRARY accepts content URIs with lasting read access, stores the URI through LibraryStore, and reads embedded metadata without copying the audio. The sender uses ACTION_CREATE_DOCUMENT / ACTION_OPEN_DOCUMENT and forwards URI grants. Android does not currently have the desktop local analysis engine or online metadata-enrichment worker; this handoff must not claim analysis completion. No server or Companion is required.

The downloader provides a local source picker and MP3/M4A conversion at 128/192/256/320 kbps. Conversion processing uses private temporary files; library entries still reference the completed saved file. Physical-device, restart-permission and end-to-end handoff checks remain required before release. RC35 and household installations remain unchanged.

Verification at this checkpoint: full `cargo check -p amp-player` passed; selected-file source persistence/audio/manual-cue preservation unit passed; all three `amp-plugin` tests passed; full Android Java source compile passed. Strict all-target Clippy caught two old startup-index test fixture constructors missing the new optional field; those fixtures were updated and the exact-source strict all-target Clippy check passed. Downloader repository 38a4e39 contains GUI/converter and generic provider handoff, with 26 CLI + 11 executable GUI + 3 clean-package checks passing. No source-specific private adapter is committed or packaged. No phone update, household modification, GitHub push or release was performed.

Playlist handoff: updated hosts advertise context.playlist_import=true only with library.add_reference permission. library_playlist_import {paths,name} opens a host-owned Create new/Add to existing chooser; the call alone never saves a playlist. The host reloads saved normal playlists in a push-notified worker. Only the user's destination confirmation registers references and saves through guarded Playlist APIs. Appends skip existing file references and preserve both prior order and source download order. Unsupported hosts keep the action disabled. No copies, moves, retagging, or transport ownership changes.
