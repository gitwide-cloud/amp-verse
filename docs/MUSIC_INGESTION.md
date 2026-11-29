# Phone music backup ingestion

Sync-enabled phone Library originals are checked by content SHA-256 before any upload.
Cast/offline download folders are excluded. Phone originals are never removed. Existing
server audio with the same bytes is reused by its existing library-relative path.

Authenticated lookup: POST /api/library/ingest/lookup with {sha256,size}.
Missing bytes: PUT /api/library/ingest/{sha256}, raw audio, with x-amp-content-size and
x-amp-extension. Both require the selected x-amp-server/x-amp-library plus existing
password/origin guards. No caller destination path is accepted. Maximum file size
512 MiB, one content transaction per host, 30-second frame timeout, ten-minute upload
deadline, 15-second ffprobe validation. An interrupted/incomplete/checksum-invalid
body leaves no published original. After the immutable original is committed,
disconnect/retry is idempotent; content lookup discovers it.

New originals are retained under AMP Imports/<SHA-256>.<extension>. A shared root
publication lock prevents two servers creating separate copies of the same content.
The hash-to-path index is atomic and every positive is revalidated against actual
bytes. Missing uncached identities may require a metadata walk of the indexed
library and hashing same-size candidates; this is serialized, not performed per UI tick.
Prepared matching content hashes are checked first. No measured performance claim
has been made for large SMB libraries.

Catalog publication appends paths and refreshes metadata at fixed indices without moving existing numeric indices or changing
active audio state. In-flight requests and running audio own immutable snapshots.
A committed generation marker is read only after a verified catalog/library change
notification. Shared-root peers subscribe to authenticated events; no timer checks
the marker or rescans the catalog. Shared playlists and preparation remain in the
root's existing catalog; analysis work queues are device-local, with shared
analysis claims/publication. Ingestion queues analysis without overriding a
user-paused analysis setting.

Android backup runs on a separate app-context executor after playlist-definition
sync. Each admitted sync captures one finite Library pass. It checkpoints confirmed
mappings every eight items and at completion, without stopping at eight transfers
or waiting for a timer. A real change received while a pass is active coalesces into
one subsequent pass. A durable source URI/size/modified/digest/destination cache
avoids network work for unchanged known sources; sources without a reliable
modification timestamp are hash-checked when a real sync pass is admitted.
Pause/selection changes reject further mapping publication; Pause also cancels
the active network call. Completed path mappings are written only under the
still-selected server/library generation. Phone originals are retained.

Tests: catalog append/index/runtime snapshot regressions; ingestion router tests
with actual WAV bytes and ffprobe, cross-host hash reuse, repeated PUT, identity/origin
guards, checksum/path rejection and interrupted streams; MusicBackupDeviceTest
uses real phone WAV files and an HTTP fixture to check original retention, durable
cache, cross-server dedup, changed-source backup and cancellation without audio.
All compile/test execution remains an integration CI gate; no local large builds.

Normal phone playlists are copied automatically after every referenced song has a
content-verified server path. IDs derive from a durable phone owner identity, shared
library ID and local playlist ID, so another server on the same storage adopts the
same copy. Repeated song entries and order are retained. Phone drafts/history remain
local; last acknowledged server revisions prevent overwriting remote edits. Missing
song mappings stay visibly pending. Local Smart Playlists retain their actual rule fields while phone-all, selected songs,
folder descendants, local normal playlists and cycle-checked recursive Smart sources
are mapped to content-verified memberships. Deterministic normal source documents
retain those memberships; the Smart wire format embeds membership snapshots and is
refreshed by Sync, rather than claiming server-side live document references.
Unknown source bindings and cycles remain explicit review states, never a fallback
to every song on the server. Incomplete content mappings remain pending.


Generated documents carry versioned phone_sync origin metadata. Source helpers stay
in the full sync snapshot/history but are excluded from ordinary server/station
playlist menus. On the originating phone, its server copy occupies the original
logical card position with canonical synced state; the physical phone draft remains
in local storage/history and is accessible through Edit retained phone draft.
Other phones still see the real user playlist. Names alone never hide a playlist.

The background backup rechecks public server/library identity before each private
HTTP request and withholds its saved access code from a replacement host. Selected
server display names come from the verified host, are persisted with the binding,
and are read cheaply from selection preferences for Library headings.

## Library event delivery

`GET /api/library/events` is authenticated with the existing selected server/library headers and access code. It emits a current `ready` revision, then `changed` only after real changes. Each revision has `changes` counters for `playlists`, `catalog`, `preparation`, `analysis`, `tasks`, and `library`; consumers compare all counters because intermediate events may coalesce. A restarted epoch or explicit reconnection starts with one authoritative snapshot. Preparation/analysis/task counters do not require downloading playlist definitions.

App-managed changes travel between servers through `/api/library/peer-events`, independent of NAS filesystem notification support. Startup performs one bounded discovery action. A verified same-library server opens one SSE subscription; its authenticated incoming edge opens the reverse subscription. An explicit authenticated `POST /api/library/peers/reconnect` permits another bounded discovery/connection action. There is no periodic discovery, recurring GET, retry loop, alternate route, or polling watcher. A disconnected peer stays disconnected until a genuine new incoming connection or explicit reconnect.

Peer requests and every individual SSE payload are HMAC-SHA256 authenticated with the shared-root event-only key in `ampdj/library-events.key`. This key never appears in public status or client events and grants no playback authority. Request identity, timestamp, nonce, source listening port and target are signed. Responses bind their payload and cursor to that session nonce. Replay memory rejects overflow rather than evicting still-valid nonces. Only the actual private/loopback TCP peer address supplies the reverse host; no caller URL or host is accepted. Peer count is bounded to16.

`peer_state`, `peer_count`, and `peer_connected` expose connection state independently from `external_watch_state`. A native recursive filesystem watcher is supplementary: its `native_unqualified` state does not claim that a network mount reports remote changes. Unsupported/failed native watch is explicit and never switches to a polling backend. App metadata DB/WAL/queue writes are not guessed as playlist mutations; actual app commits publish typed events. Shared queue enqueue writes a task-change marker, and direct server queue admission publishes a task event.

The global analysis worker and the isolated ingest worker block on actual signals. The old configured recurring scan interval is unsupported and reported as such. Startup when enabled, explicit Resume, and actual source-file edits can admit one scan; task creation, preparation completion, radio stop, and engine availability wake queue processing without another full scan. Ingestion never enables the whole-library scanner. Original content publication remains successful independently of queued, completed, or failed preparation.
