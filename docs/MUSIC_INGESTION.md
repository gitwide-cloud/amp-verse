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
A shared 36-byte generation marker is polled every three seconds by other servers;
only changed generations cause a scan and append. Shared playlists and preparation
remain in the root's existing catalog; analysis work queues are device-local, with
shared analysis claims/publication. Ingestion queues analysis without overriding a
user-paused analysis setting.

Android backup runs on a separate app-context executor after playlist-definition
sync. A durable source URI/size/modified/digest/destination cache and cursor limit each
wake to 256 inspected entries, eight transfers, and a two-minute admission budget
(one already-started transfer may take its bounded HTTP deadline). Unchanged known
sources reuse the cache; sources without a reliable modification timestamp are
rehash-checked at least daily. Pause/selection changes reject further mapping
publication; Pause also cancels the active network call. Completed path mappings
are written only under the still-selected server/library generation.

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
