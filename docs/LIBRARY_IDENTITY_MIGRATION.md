# Task 31: permanent song identity

This is implementation work in progress, not a claim that migration is enabled.

The first registration must adopt the existing `song_<path SHA256>` identifier.
Changing all identifiers immediately would invalidate saved smart-list exclusions,
requests and log records. After registration the identifier is stored independently
of the path. Content evidence can reconnect a missing location; names never prove
identity. Identical bytes may have several locations and legacy ID aliases.

The registry must not rewrite audio or preparation. A scan produces a complete,
validated plan before publication. Missing/offline locations stay recorded. A
replacement file at an existing path must not inherit the former song's identity.
Ambiguous legacy paths must fail visibly rather than redirect to the wrong audio.

## Current reference survey

| Reference | Current storage / reader | Migration requirement |
| --- | --- | --- |
| Runtime song ID | `show::song_id`, path SHA256 | Stored ID; retain old IDs as aliases |
| Normal playlists | `Playlist.tracks`, root-relative paths | Resolve legacy paths through registry; persist IDs in an additive format |
| Smart playlists | `show::SmartPlaylist`, allowed/excluded/preferred/source songs/recognition | Adopt current IDs; resolve aliases without losing decisions |
| Preparation, manual cues and regions | `preparation`, catalog `tracks/<path>.json`, legacy sidecars | Relink the existing record with its revision; never recreate/overwrite reviewed data |
| Consolidation | `consolidate`, explicit path/ID maps | Preserve permanent IDs and extend existing safety checks |
| Transition records and requests | Shared song IDs and relative paths | Preserve ID and resolve current location, keep historical path |
| Playlist sync | `playlist_sync_contract::TrackRef`, server `playlist_sync`, Android `PlaylistSyncModel`/`CastLibraryView` | Replace path-equality identity assumption with validated registered ID plus path hint |
| Offline data | Catalog and Android offline manifests / dislike records | Carry canonical ID and legacy aliases, retain existing file ownership |
| Companion | Song/playlist references in control integration | Resolve aliases; no changes to playback engine behavior |

## Qualification still required

Use fixture libraries only. Register twenty distinct songs, save references and
manual cues, move and rename all twenty outside AMP, rescan and restart. Assert
IDs, references, preparation revisions and audio bytes are unchanged and that no
new song records appear. Include duplicates, replacement-at-same-path, missing
files, stale writers, corruption, external sources and offline bundle round trips.

The current whole-file preparation SHA256 is useful for move detection but is not
an audio-only identity: tag writes can change it. Do not label it an acoustic
fingerprint or merge different mixes by artist/title. Tag-changing actions must
explicitly retain the registered ID after verifying the audio content.

## Implemented on the Task 31 branch

- Persistent ledger, immutable load revisions and guarded publication. Existing
  identities/content/path aliases cannot be discarded by publication.
- Read-only migration of ordered/repeated legacy playlist references and ID
  decisions; unknown offline exclusions are retained.
- Read-only scan projection relinks original preparation records and retains exact
  revision bytes. Conflicting duplicate preparation requires review. Original
  audio and preparation records stay untouched.
- The only playback-facing engine edit is the ID accessor in `show.rs`: it reads
  validated `amp_song_id` when supplied by the shared Library, otherwise retains
  the existing unmigrated path ID. Preparation validation rejects malformed IDs.
- Staged playlist sync protocol 2 validates permanent IDs and their registered
  historical/current paths using one validated lookup index per batch. Protocol 1
  still enforces its original path hash. No route advertises protocol 2 yet.
- Read-only background bootstrap planner enumerates complete sources, measures
  file hashes, reports progress, accepts cancellation and rejects changed source
  evidence. Its tests are pending exact-source CI after the local compiler launch
  failed. It neither publishes nor enables runtime adoption.

Normal application scans do not yet invoke migration. Still open: worker/UI
wiring and incremental hash evidence; atomic adoption/preparation
location lookup; normal/smart/runtime reference consumers; consolidation;
server/Android/offline synchronization; full application acceptance. The existing
analysis `audio_sha256` is decoded-audio evidence; `source_sha256` is whole-file
evidence. They must not be compared as the same hash scheme.
