# Try RC34

[Get RC34](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.34)
through AMP Verse's **Add-ons & updates** screen or the platform download on
GitHub. Android is build **78**. Install over the existing app to keep its data;
Android still asks you to approve installation.

On desktop, update the analysis add-on to **1.0.23** as well. The Windows
installer includes the matching engine for a fresh installation.

## Auto Mix

Start with a small playlist you know well. Try Hype, Steady and Chill and listen
to where songs enter and leave. Check that changing style keeps the selected
playlist and that your saved cues still take precedence.

RC34 compares the energy of the section entering a mix and uses more consistent
measurements across songs. It also refines default playlist ordering and makes
large energy jumps more expensive. These are provisional improvements; knowing
the true chorus, drop or first bar of every song is still future work.

Existing analysis is kept. To try the new measurements on desktop, open a song's
preparation, choose **Analyze track**, review the result and choose **Save
preparation** when satisfied. Manual cues and reviewed preparation stay
protected. Installing the update does not start a whole-library reanalysis.

## Phone playback and live casting

Open a server playlist in Library and send it to DJ. Confirm the playlist name,
playing deck and audible output, then let Auto Mix complete several transitions.
Try disliking a waiting song and a live song separately.

Tap the top **Cast** icon to choose Google Cast, DLNA or an AMP Verse receiver.
An AMP receiver needs its listener enabled. If live phone casting needs the
existing beta mixer setting, follow [the Android setup](ANDROID.md#cast-the-phones-player-or-dj-mix).
Keep the sending phone connected while broadcasting.

Check that playback controls follow the active Player or DJ deck when switching
between them. Opening a receiver picker should leave current playback alone.

## Library and offline listening

On desktop, open **Library → Server playlists**. On Android, open **Library**.
Browse a saved server, send a playlist to Player or DJ, and try **Download
offline**. Wait for the download to finish before disconnecting from the server,
then test the downloaded playlist in Player and DJ.

Playlist availability means the server serves its songs when requested; the
phone or desktop does the playback and mixing. Library sync is separate from
live casting and remote controls.

## Lab

Open a local audio file or **Previously imported audio**. Preview it, make a trim
and export a copy. Confirm the original file remains unchanged and the main
navigation still works. The built-in web downloaders were removed; local import,
recording, existing clips and desktop third-party modules remain.

## What the checks establish

The release's [verification record](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.34/FULL-RELEASE-VERIFICATION.json)
records source identities, platform builds, automated UI/audio checks and
isolated installation checks. These do not establish musical quality, physical
speaker compatibility or 24-hour reliability. Optional neural structure analysis
is not included in RC34.

When reporting a problem, include the app version, device, playlist or song,
what you pressed and what happened. For a poor transition, name both songs and
the approximate point where the mix went wrong.
