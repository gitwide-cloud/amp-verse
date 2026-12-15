# Playlist sync completion — source survey, 2026-12-15

Scope: owner missing-list items2.2–2.10a. Extend the existing system.

Existing code already has:

- `PlaylistSyncModel`: baseline/current/desired documents, captured revisions,
  conflict retention and idempotent publication.
- `PlaylistSync`: private atomic state, selected-server generation guards,
  connection/event wakeups and queued offline edits.
- `PlaylistSyncUi`: name/style/energy/filter edits and regular-song ordering.
- `PlaylistContentsUi/Edits`: song lists, Smart exclusions and regular entry edits.
- `PlaylistSyncSongPicker/Search`: debounced whole-server search and exact choice.
- `LibraryOffline/RadioOffline`: resumable saved audio and preparation/conflicts.

First gap found: the regular editor's Add button always used network search.
It could not add known server songs while offline. The new explicit **Add saved
server songs (offline)** choice searches the existing private catalog, clearly
labels its limited scope, retains exact references and queues through the same
revision-checked Save path. It never treats a failed server identity check as
permission to use another server or publish anything. Choosing a saved song does
not claim its audio is downloaded. Missing audio is handled by later sync work.

Tests cover bounded saved search, artist matching, no publication/cache mutation
on search, exact selected identity, removed cached choices, cancellation and
changed binding. Nine actual-source local JUnit tests passed (saved search and existing server-search regressions). Binding is checked again under the selection lock at main-thread delivery, and an exact-copy confirmation disambiguates identical titles. Full Android compilation/UI/lint and real-device acceptance are pending.

This is a partial2.2 increment, not completion of Batch2. Remaining work includes
all phone/local editing paths, dislikes/learning, two-way download summaries and
cleanup, unified conflict review, automatic refresh/manual settings, per-playlist
sync switch and resumable missing-song uploads. Existing source revisions and
offline tests must remain authoritative; never write through an unrelated API.

Physical acceptance, using disposable playlists/profiles only:

1. Connect phone and Windows test server; populate a test playlist and saved catalog.
2. Disconnect phone; edit name/order/Smart rules and add an exact saved server song.
3. Restart phone app; confirm edits remain; reconnect and confirm the Windows copy.
4. Change both copies and confirm neither is silently lost. Test a server switch
   while the picker is open; old choices must be refused.

Do not mark2.2 done until the complete workflow passes on real Android/Windows.
