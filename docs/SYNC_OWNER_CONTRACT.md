# Sync and sharing — Pedro's corrected contract

Confirmed directly by Pedro on 2026-12-15 after questions and corrections.
This contract supersedes conflicting opt-in sync/upload and visibility rules
in the earlier missing list and sync/devices/sharing builder's spec. Their
unaffected acceptance, compatibility, data protection and release rules remain.

## Three separate choices

**Backup:** all client music and playlists are backed up to the server. Music
already present is matched rather than uploaded again. The server retains the
full playlist and everything needed to play it. Do not ship a default-off
per-playlist backup flag or limit backup to selected playlists. Do not change
the legacy deterministic playlist-ID inputs or create duplicate server copies.

**Visibility/access:** controls who can discover or receive a backed-up playlist,
not whether it is backed up. Pedro explicitly confirmed the final Private rule
below, replacing his earlier statement that Private never syncs.

| Setting | Other people see | How access is granted |
|---|---|---|
| Private | Nothing in browsing/search | A direct link grants immediate access to a paired device |
| Unlisted | Playlist name only | Request access; owner accepts |
| Public | Full playlist | Available to paired devices |

A Private link grants reading/streaming and optional offline downloads, never
editing rights or the owner's passwords. Private playlist metadata must not leak
through ordinary listings. Unlisted listings must not reveal song contents.
Accepting one request grants that recipient access; it does not make the list
public for everybody.

**Client storage:** playlist download defaults to every song, as today. The
recipient can deselect particular songs for offline download. Those songs remain
in the full playlist and remain streamable; this is not Dislike, a smart-rule
exclusion or removal from anyone's playlist. Choices are local to that client.
Missing client audio is downloaded when selected for offline use, or streamed.
Freeing space by removing a phone copy keeps the backed-up server audio.
Deleting server audio is a separate action on the server.

## Ownership, following and editing

- Each device pairs with a server. The server distributes the pairing trust
  information to paired clients and servers on the network. Distribute public
  trust data only. Cross-server pairing does not mirror music or playlists.
- Client playlists and music are backed up to the server; server playlists are
  also retained there in full.
- Receiving a playlist follows the owner's later updates. To modify someone
  else's playlist, use **Copy to my playlists** to create an independent copy.
- A server-owned playlist can be edited only through the server's authorized
  editing path. If the server has a password, edit/add/delete requires it.
  Merely being paired or receiving a sharing link does not grant editing rights.
- Owner playlist edits may change the followed list, but the recipient's download
  exclusions remain client-local and must not remove the server's audio.

## Playback without Stations

Remove Stations as a product feature, including station discovery, named station
hosting and independent Smart Radio station controls. The supported ways to
listen are casting to an output, streaming a playlist, downloading a playlist
for offline playback, and joining a paired device's live playback. Keep ordinary
server discovery and pairing for the Library and casting.

Join plays the sender's live audio in sync, including DJ transitions, with
minimal latency. Measure startup delay, end-to-end audio delay and drift on
actual devices. Opening a shared playlist starts independent playback.

Use one **Cast** output picker for Google Home, DLNA, AMP servers and AMP
desktop receivers. Select one output or several, including a mix of receiver
types, to hear the same playlist or live mix. Show which receivers are connected
or failed. One failed or disconnected receiver must leave the others playing.
Account for receiver buffering when aligning playback and measure the result on
each receiver type before claiming synchronized output.

Android Cast and desktop Cast currently mix station controls with server
discovery, playlist access and output controls. Move those retained actions to
their own flows before removing the station UI. Keep any underlying audio
transport still needed by casting or Join, and preserve older-client compatibility
during the transition. Acceptance covers playlist streaming, optional offline
downloads, casting and live Join without a station setup step.
Casting acceptance covers each receiver type alone, a mixed group, and removing
or losing one receiver while the remaining outputs continue.

## Smart playlists

Create a curated saved list once. New library songs or changed metadata do not
automatically rebuild it. An explicit Update proposes additions/removals for
review; Apply changes the saved list, Cancel changes nothing. Pins, exclusions
and other explicit decisions remain protected.

## Library device cards

Show each paired device as its own Library card, with its name and the playlists
visible to the viewer. Public playlists are open to paired devices. Unlisted
playlists show their names and a request action until access is granted. Private
playlists stay hidden from other devices unless they have access through a direct
link. Keep the device ID stable so a rename updates the card and its playlist
labels together.

## Pairing, passwords and receiver defaults

- With automatic pairing enabled, devices pair on first contact without a
  password. Each device keeps its private key. The server distributes the
  devices' public keys so they can recognize one another. With automatic
  pairing turned off, new devices wait under Pending.
- Server setup requires a password. It protects device management, editing
  server playlists and the library, changing settings, and controlling the
  server's own playback. Pairing and sending a cast to the server receiver
  work without the server management password.
- Devices can set a separate remote-control password. If a device has one,
  controllers must enter it. Otherwise paired devices can control it.
- Server Settings contains Pending, Paired, Banned and Blocked lists, the
  automatic-pairing switch, and Approve, Ban, Block, Unban, Unblock and Unpair
  actions as applicable. Remote and the web UI open those same server settings
  with the server password. Ordinary clients can rename themselves and forget
  their saved connection locally. Forgetting leaves the server pairing intact.
- Servers receive casts by default. Clients can enable their receiver through
  a built-in switch in the Cast add-on.

## Engineering and delivery

- Extend the existing sync and ownership mechanisms; preserve unknown JSON fields,
  older-client compatibility and stable IDs.
- Use events, network callbacks and push notifications; no new polling loops.
- One PR per coherent task. Passing source checks are not physical acceptance.
- Test with temporary profiles on real Android and Windows before calling a
  feature done. Never alter Pedro's actual music/tags/cues/playlists for tests.
- Release phase-sized RCs, notes starting **Not in this build yet**, at most six
  owner test steps, and exact existing-key signing commands. Never create keys
  or enter passwords. Record unsigned/signing-ready/published states separately.

The earlier default-off sync-flag prototype is paused and must not be merged or
released as the desired behavior. Existing unmerged offline-picker work must be
reviewed against this contract before it is integrated.
