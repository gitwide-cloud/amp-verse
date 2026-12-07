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
- ID-addressed preparation read/edit snapshots now use the existing catalog
  namespace and atomic publication, with exact revision, source-content and
  library/backend checks. Seven workflow tests and the analysis-enabled core
  suite pass; details in [REGISTERED_PREPARATION.md](REGISTERED_PREPARATION.md).
  Initial record seeding, activation and existing-reader/automatic-writer routing
  are still required. This is not an enabled migration.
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
- Regular playlist loading/saving now understands additive `_amp_song_refs`
  entries once a registry has been adopted. Ordered/repeated entries resolve by
  ID after moves, including when another song reuses the old filename. Legacy
  path-only lists resolve through their preserved initial-ID aliases. Reads do
  not rewrite playlists. Missing identities and mismatched hints report errors;
  they never select another song by filename. Batch readers share one lookup
  index. This does not enable initial registry adoption in normal app scans.
- Playlist drafts retain these references and the originating library identity;
  a name-only save of an already-open list resolves its old IDs again rather
  than rebinding old filenames to replacement audio. Before editing paths, call
  `Playlist::refresh_locations`: the Downloader importer does this before
  deduplication and append. This prevents a newly added file at a reused name
  from inheriting a retained entry's identity. Consolidation/archive remapping
  and queue-to-playlist reconstruction still need their Task 31 identity audit.
  The three edits in `performance.rs` only initialize the additive field in
  existing test fixtures; they do not change the engine.
- Read-only background bootstrap planner enumerates complete sources, measures
  file hashes, reports progress, accepts cancellation and rejects changed source
  evidence. Its original exact-source qualification passed 261 core tests (two
  ignored) and strict Clippy. It neither publishes nor enables runtime adoption.
- Adoption preflight also rechecks exact preparation revisions, including the
  original record for a moved song and the absence of a destination record. New
  cues or edits after planning invalidate the plan without replacing anything.
  Five planner tests and strict all-target core Clippy pass. The eventual
  publisher must hold the shared metadata lock through final verification and
  publication; preflight alone does not establish an atomic adoption transaction.
- Initial hashing reports progress and accepts cancellation within a source in
  bounded 1 MiB reads. A large-file fixture cancels before completion, leaves
  original bytes unchanged and verifies a completed read matches the existing
  source-SHA256 scheme. Latest local qualification: 269 core tests passed, two
  existing tests ignored; strict all-target core Clippy passed. No normal scan
  or household library has been switched to this migration path.
- Preparation projection checks a saved registered ID as well as source hashes.
  Unhashed manual preparation is attributed through its original path-ID alias;
  a replacement at that path needs review rather than inheriting those cues.
  Existing ownership, move and planner tests pass; the ownership increment passed
  270 core tests and strict Clippy. The subsequent malformed-revision guard awaits
  exact-source CI after Windows refused to launch rustc (error 193).

Normal application scans do not yet invoke migration. Still open: worker/UI
wiring and incremental hash evidence; atomic adoption/preparation
record initialization and preparation reader/writer routing; remaining
smart/runtime reference consumers; consolidation;
server/Android/offline synchronization; full application acceptance. The existing
analysis `audio_sha256` is decoded-audio evidence; `source_sha256` is whole-file
evidence. They must not be compared as the same hash scheme.

Before enabling adoption, also qualify path-casing aliases on Windows/SMB and
explicit identity retention through tag-only rewrites. A plain path alias or
unchanged file size is not sufficient evidence for those cases.
