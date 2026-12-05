# Remote DJ requests

Owner request, 2026-12-04: expose Requests in the web UI opened from AMP Verse, and in Remote whenever controlling a playing DJ. Search the host's entire indexed library and narrow results as the user types.

## Implemented source

- Server Studio DJ has a clearly labeled host Requests panel. This targets the server's running automatic station. Browser-local decks are separate and are never loaded or played by a request.
- Desktop Remote web has Requests in the existing authenticated connection. It searches `resources?scope=all`, rather than downloading or filtering only the active playlist. The standalone Requests page also searches artist and album and displays identifying metadata.
- Android Remote has a visible Requests action above the advanced DJ fold, title/artist search and a one-tap Request action. Advanced load/cue controls remain available for desktop hosts.
- Android-hosted DJ advertises song-request support. Remote searches its saved local library plus the active streamed DJ collection. Requests use the existing phone DJ queue; no Player takeover or media-file endpoint was added.
- Desktop normal Auto Mix playlists and manual DJ sessions can accept requests as well as Smart Playlists. Phone manual sessions can also queue a request without starting Auto Mix. Requests do not rewrite saved playlist membership, preparation or cues.

Active Smart Playlist genre/analysis filters and exclusions still apply. Search deliberately includes the whole library, so a visible result can be rejected with an explanation when it conflicts with those rules. A manual request does not silently remove the owner's filtering protections.

## Queue and connection behavior

Server requests carry the library identity, station generation and a per-process request epoch. Old connections cannot queue a song into a restarted host or a new playback session. Stable relative song paths are resolved only against that host's index. The pending queue is bounded to 100. Retrying a command preserves its ID and accepted requests are deduplicated.

The server consumes requests at its next available selection boundary, preserving audio already staged for the next transition. It prepares the requested song directly and identifies it as an explicit request in the transition report; it does not substitute another song and call the request fulfilled. Decode failures remain explicit errors under the existing station error policy.

Desktop and phone use their existing 1–5 song request window, with the one-tap action choosing five. Current playback and live transitions are preserved. Phone DJ can re-stage a stopped incoming deck using its existing request behavior. Search requests follow typing events with a short debounce; there is no periodic catalog/status polling or automatic request retry. Late search results and closed connections cannot replace the current view.

## Verification boundary

Broadcast qualification exposed a separate startup race: attaching the master capture
before the encoder consumer's first read could overflow the 250 ms queue before any
upload. The deterministic delayed-consumer regression reproduced the same 480-frame
capacity rejection. Capture now stays suspended until the consumer acknowledges its
first read, then starts with current audio. This does not enlarge the queue, retry
failed audio, or suppress capacity failures after capture starts. All 12 broadcast
unit tests and seven phone HTTP tests pass locally; native codec execution remains
a separate required gate.

Local browser tests cover full-host search, identifying metadata, stale replies, unchanged playback, shared credentials/session, retry identity and no idle polling. Phone control API tests cover authentication, stale sessions, request search and duplicate submission. Full Android Java source type-check includes the changed DJ and Remote code. Server request tests cover bounded queues, duplicate IDs, stale station ownership and unchanged current playback.

This is source-only work. Cross-platform CI, packaged UI/device interaction and listening qualification must be recorded before release or claiming it is installed. No household app was restarted or updated for this change.

The separate Task 24 on-load-volume WIP remains in `\\LAG-qnap\Dev\AMPVerse\Source` on `fix/shared-loudness`; it is not part of this branch. The Balanced duration fix is the parent branch. See `CLAUDE_HANDOFF_2026-12-04.md` for the prior engine and R&B data work still outstanding.
