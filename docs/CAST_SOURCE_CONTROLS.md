# Casting source and receiver controls

Cast views identify the source computer/program and each receiver. A green Google or DLNA label means recent confirmed playback, not merely discovery or an accepted Play command. Control source navigates to the source controls and does not start, pause, listen to, or redirect audio.

## Public status

`GET /api/status` adds `casting` version1, owner server/station IDs, safe host/station/source labels, source kind, fixed control target (`player` or `station`), and outputs. Clients bind both returned owner IDs to their trusted discovered/connected source. They derive control URLs from that source, never from a URL in the payload. Server Player queues select Player controls; live uploads remain station controls because the upstream DJ computer is not identified.

Player navigation uses `/?control=source#player` so an earlier browser-output selection cannot control the wrong player. It changes the control target only, preserves browser audio, does not write preferences, and requires the existing sign-in. Station navigation uses `/#cast` or the existing authenticated native station controls.

## Confirmation and expiry

Google status comes from the server-owned receiver controller and recent MEDIA_STATUS, with a15-second freshness budget. Every successful status refresh updates freshness even when PLAYING does not change.

Native DLNA monitoring checks GetTransportInfo PLAYING and exact GetMediaInfo CurrentURI. Confirmation expires after10seconds; explicit nonplaying/takeover/Stop clears immediately, while transient SOAP errors may retain a still-fresh observation. The monitor and its status publisher run independently of the window and currently browsed host.

The authenticated `POST /api/casting/receiver-state` publishes DLNA sender observations only. It accepts protocol, opaque sender ID, safe receiver label, state, confirmed_active and optional monotonic generation. It requires existing password/origin checks and exact server/station headers, caps bodies at4KiB, caps live sender slots at16, and expires reports after10seconds. Older generations cannot replace or refresh a newer route. There are no renderer URLs or outbound server probes. Public outputs mark this evidence as `confirmation_origin: sender`; this does not introduce a server-owned DLNA transport controller. Sender IDs, generations, passwords, stream tokens and addresses are not public labels.

Android and desktop discovery probes are bounded read-only requests. Replies must match discovery and owner IDs. Stale, paused, disconnected, unknown-protocol or unconfirmed states cannot retain a green station badge.

## Qualification

Regression tests cover ownership/authorization, bounded leases/generations, stale state, correct source navigation, preservation of browser audio, DLNA transport/media identity, publisher operation without UI frames and withholding saved credentials from a changed host. Build, package, actual device and physical listening evidence remain separate; see the release verification receipt.


RC16 physical-device corrections: Android uses compact dark status pills and opens bound station controls directly beneath Control source. Desktop paints its activity dot and uses plain source-to-receiver text so platform font coverage cannot replace symbols with missing-glyph boxes. The Android card emulator suite includes measured badge width and source-control entry tests. Opening controls remains a display-only action.
