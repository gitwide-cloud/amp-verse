# Task 32 — current Library screen survey

Source baseline: main b405f499, with the Task31 activation trial branch reviewed
separately. This is the required survey before shared-browser implementation;
it does not claim Task32 is built or Task31 is installed. Owner priority is
backup-backed permanent-ID activation first. No engine refactor is included.

## Current implementations and migration map

| Surface | Current source | Current responsibility | Shared Library destination |
| --- | --- | --- | --- |
| Desktop Library | `apps/amp-player/src/organized_library.rs` | Navigation, folder/song table, selection, normal/smart playlists, sources, analysis tools | Replace its separate music table with the shared browser; retain tools as actions/categories |
| Desktop DJ Library | `apps/amp-player/src/dj_browser.rs` | Source selection, Smart/regular lists, folders, search, columns, deck destination, cached membership | Starting interaction model; separate source/query/selection state from DJ load actions |
| Source cards/artwork | `apps/amp-player/src/library_cards.rs` | Navigation cards, artwork and playlist presentation | Starting card renderer; Sources and later Crates use this visual language |
| Track columns | `apps/amp-player/src/track_columns.rs` | Metadata cells and saved DJ column layout | One field/sort/column contract; settings shared rather than copied for Player and Library |
| Player queue and playlists | `apps/amp-player/src/main.rs`, `playlist_builder.rs`, `dj_browser.rs::player_library_ui` | Play/queue, selected-song controls, saved regular playlists | Shared chooser adds Player Play/Queue actions; browsing alone never starts audio |
| Smart builder | `apps/amp-player/src/show_editor.rs` | Rules, source choice, saved decisions and preview | Retain editor; its source/song chooser embeds the shared browser and stable IDs |
| Lab arrangement | `apps/amp-player/src/lab.rs` | Independent add-from-Library combo, arrangements | Replace combo with shared chooser whose only module action is Add/Open in Lab |
| Lab editor/local files | `apps/amp-player/src/lab_editor.rs` | File opening, waveform/trim/edit/export | Retain editor and direct file import; Library chooser resolves an existing source, not an imported copy |
| Cast/Studio desktop | `apps/amp-player/src/cast.rs`, `library_remote.rs`, `remote_catalog.rs`, `remote_devices.rs` | Remote catalog/playlist browsing, server selection and listening/control | Same Library source/query contract; actions distinguish stream locally, send live audio and remote control |
| Desktop server playlists | `apps/amp-player/src/library_remote_player.rs`, `playlist_sync.rs`, `library_assets.rs` | Authenticated LAN playlist assets, playback/offline handoff, saved server authority | Remote source adapter to shared browser, retaining the shared server registry and revisions |
| Desktop request picker | `apps/amp-player/src/song_lookup.rs`, `song_lookup_ui.rs` | Whole-Library search and DJ song requests | Common search/results renderer with Request action; retain request policy and playing DJ ownership |
| Sampler/clip browser | `apps/amp-player/src/sample_library.rs`, `sampler.rs` | Sound-effect/clip categories and banks | Retain clip domain; shared music chooser supplies Add to bank without duplicating song browsing |
| Genius results | `apps/amp-player/src/genius.rs` | Recommendation results over a Library snapshot | Reuse common result rows/actions; recommendation behavior remains Genius-owned |
| Android Library home | `android/app/src/main/java/cloud/gitwide/ampverse/PhoneLibraryPanel.java` | Local/server playlist cards, offline status, sync and details | Mobile renderer of the same source and action contract; retain clear local/server/offline ownership |
| Android tracks/folders | `MainActivity.java`, `PhoneLibraryFolders.java`, `LibraryStore.java` in the same Java package | Separate track list/search/folders, local media persistence and play actions | Replace list behavior with shared mobile browser state; LibraryStore remains platform storage adapter |
| Android normal/smart playlists | `PhonePlaylists.java`, `PhonePlaylistProjection.java`, `SmartPlaylistRuleDraft.java` | Saved local lists, rule drafts, selected projection | Same stable source/selection/query model; preserve draft/revision and offline data |
| Android DJ picker | `android/features/dj/java/cloud/gitwide/ampverse/DjSongPicker.java` | Deck-targeted song selection | Shared mobile chooser with DJ load destination and music-only policy |
| Android Cast Library | `android/features/cast/java/cloud/gitwide/ampverse/CastLibraryView.java`, shared `CastLibraryModel.java` | Server streaming playlists/catalog, connection state | Remote adapter to shared mobile browser; do not redirect ordinary Library downloads to live Cast |
| Android/TV remote catalog | `android/features/remote` and `MainActivity.java` | Remote controls, server web UI, TV interaction routes | Reuse Library source/query/action contract; preserve TV focus and basic remote-control permissions |
| Server Studio web | `apps/amp-cast/web/studio.html`, `studio.js` | Paged catalog search, play/queue/decks, playlist tools and DJ requests | Web renderer of common query/result/actions; authenticated server remains authoritative |
| Server station web | `apps/amp-cast/web/index.html` | Live station listening/control and playlist options | Retain station controls; any song/source chooser uses the common Library contract |
| Downloader ownership preview | Host `third_party.rs` / Library-name capability and separate amp-downloader | Read-only name snapshot and download-result handoff | Retain read-only preview capability. Explicit Send to Library remains the write boundary; standalone preview says unavailable |

Paths abbreviated to the Android Java package in table rows refer to
`android/app/src/main/java/cloud/gitwide/ampverse/`. A concrete UI call site
must be rechecked before moving it; this survey is an observed source map,
not permission to change storage or engine algorithms.

## Starting shape

Build the native shared browser from DJ Library plus the existing card renderer,
not a new parallel screen. Its state stores source identity, stable selected song
IDs, query, sort, visible columns and folder expansion. The source adapter owns
local/remote/offline availability and revisions. The renderer receives explicit
module actions (Play/Queue, Load deck, Open Lab, Send to room, Request, Add bank).
It must not call engines when a view changes or a source reconnects.

The portable part is the Library query/source/result/action contract. Native
Egui, Android views and browser DOM need their own renderers, but must not grow
separate source registries, filtering semantics or persistent song identities.
Use existing Library storage, server registry, catalog events and sync envelopes.
No timed polling or silent alternate source is introduced.

Sources remain cards; Folders remain a real expandable filesystem tree; Artist
is a virtual many-credit view. Crates are introduced by Task33, not fabricated
as a second folder system during this refactor. Smart/regular playlist builders
remain current until Task34. DJ adds the explicit music-only filter so speech,
podcasts and audiobooks never become deck candidates.

## First implementation slice and evidence

1. Extract a shared native source/selection/query state and common song rows from
   DJ Library, preserving its card presentation and user column preferences.
2. Embed it in desktop Library and Player, then Lab/requests/Cast choosers through
   module actions. Do not move mixer/performance/analysis implementation files.
3. Publish/consume the same contract for Android and Studio; preserve phone/TV
   touch/focus behavior and current authenticated event streams.
4. With a fixture containing normal/smart playlists, folders, a multi-artist song
   and a podcast, compare source membership/order across Player, DJ, Lab and
   Remote. DJ excludes the podcast; every other song identity agrees. Verify
   selection survives sorting/events, drafts retain revisions, and browsing does
   not change playback. Then run narrow/wide/TV interaction checks.

Open dependencies: Task31 trial backup and activation qualification, additional
source ID ownership, existing legacy reference consumers and saved preferences.
No module is retired until its working actions are represented by this map.

## First native slice (in qualification)

`library/shared-browser` extracts the existing Library text matcher and DJ search
cache into `library_search.rs`. The normal Library, Player source picker and DJ
source picker now share case-insensitive, whitespace-token search across the same
metadata columns and file path. Source order and duplicate playlist members remain
intact. The DJ adapter filters speech/podcast/audiobook rows using the existing
media-kind classifier; the Player adapter retains them. Explicit snapshot capture
invalidates search results; no timed background task or filesystem access is added.

This is the first implementation slice, not Task32 completion. Source cards,
shared selection/columns/actions, Lab, Remote and mobile renderer adoption remain.
The existing Player source picker already embeds DJ Browser state; it is not a
separate source registry. Preserve its working queue/replace/play controls when
consolidating renderers.