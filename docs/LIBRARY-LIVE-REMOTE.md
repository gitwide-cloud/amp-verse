# Library, live Cast and Remote workflows

User acceptance contract, clarified 2026-11-29. These are requirements, not a claim that all have passed.

## Library

- Discover library-capable LAN servers without entering Cast or joining a station. Reconnect the same paired collection across an address change; verify identity before sending a saved password. Show a named collection choice for ambiguous collections and ask for a password only if configured.
- A server keeps playlists, songs and analysis available on demand. It does not continuously play every playlist. The phone/desktop requests assets and plays or mixes them locally.
- Preview plays a bounded sample without replacing the existing Player queue or loading DJ decks; Send to Player / Send to DJ uses those local engines without starting a server station.
- Download offline explicitly saves the selected playlist songs, analysis and cues. Keep original ordering/repeats, preserve local cue changes, validate matching audio/analysis, show progress/cancel/manage and analysis availability honestly. No USB is required; USB fallback is a separate optional delivery path.
- Sync updates saved playlists and uploads phone music missing from the selected collection. Existing identical content is reused. Original phone files are retained; the server stores/indexes/analyzes a missing original as backup.
- Servers using the same shared music storage reuse its originals and shared metadata. Publish newly ingested songs to other servers without duplicating MP3s or renumbering active track indices. Distinct physical collections must not be silently merged.

## Cast

- Desktop and Android broadcast their current live Player/DJ audio, including to server speakers, Google Cast and DLNA where supported.
- Cast offers server playlist streams, live radio listening and explicit live broadcast management. Browsing or downloading Library assets must not start a station.
- Cast password protection is optional and set on the broadcasting device's local Cast UI.

## Remote

- Select a device's live source and control play/pause/next, Auto Mix, Mix Now, volume and playlist switching. Do not expose library editing in basic controls.
- Password-free LAN sources connect directly. Password-protected sources prompt without putting credentials into URLs.
- Remote to a library server opens its full web UI; ordinary phone/desktop live-source controls remain compact.

## Navigation preservation

Keep Settings, remove its Updates section, and rename the existing Add-ons entry/window to Add-ons and updates. Leave the add-on cards, tabs and update/install behavior unchanged.

## Change delivery and explicit failure

- Library definitions, preparation status, Remote state and server tasks use subscriptions and actual change notifications. No scheduled GET loops, periodic library scans or automatic retry loops.
- A subscription delivers one initial snapshot, then meaningful changes. Coalesced notifications carry per-kind counters so an intervening playlist change is not lost behind analysis progress.
- App-managed shared-storage commits notify peer servers directly. Native filesystem notifications supplement external edits; NAS notification support is not assumed.
- Startup, an explicit reconnect and an actual network-availability change may perform one discovery/connection attempt. Disconnection stays visible until one of those triggers. An older server without the required protocol shows update required.
- Saved passwords are sent only after verifying the selected server and collection. A failed selected authority never silently switches to another server or endpoint.
- Server stream, downloaded offline copy and retained phone originals are explicit playback choices. A failed stream does not silently replace the source with cached or phone audio. Current playback and retained drafts survive disconnection.
- Local animation/audio clocks, bounded request deadlines and audio ownership safety deadlines are not network polling. They must not issue recurring server reads or create synthetic state-change events.

### Candidate evidence (not a published release)

2026-11-29: ten focused JVM tests passed for Library event counters, identity/session guards, idle transport, one actual change, cancellation, unsupported-protocol closure and no authority substitution. Windows/Linux and complete Android CI remain required after integration. RC19 remains the public release until the complete candidate qualifies.
