# Try RC32 on Android

Install the update through AMP Verse's Add-ons and updates screen, or use the RC32 APK on GitHub. Install over your existing app to retain its data.

## Local playlists

Open Library → Playlists and try a local playlist. Saving and reopening Library now preserves the song IDs used by the playlist. A card with missing links shows how many of its saved entries are linked on this phone. Add music or edit the playlist to repair missing entries; the app does not guess a replacement from similarly named server music. It asks before playing only the available songs.

This preserves links going forward. Already-lost references or missing audio need the original files/links; an update cannot reconstruct those reliably. Existing playlists with lost links still need their original files or a device check.

## Cast this phone's mix

1. Start a song or DJ mix on the phone.
2. Tap the **Cast icon** in the top bar.
3. Choose Google Cast, DLNA speakers & TVs, or AMP Verse receivers.
4. Choose a receiver. An AMP Verse receiver needs its listener server enabled; enter a password only if it has one.

If the picker offers Audio settings, stop playback, enable **Live casting audio (beta)**, restart AMP Verse once, then start playback and choose a receiver. This uses the existing opt-in phone audio mixer; it is not silently enabled on unqualified phones.

Google and DLNA receive live MP3 audio directly from the phone. They do not need an AMP server. Keep the phone connected while casting. AMP receivers use the existing live ingestion path and play the mix through their own speakers. Stopping the phone's sender leaves its local playback intact.

Opening the picker does not change playback. A failed receiver does not cause a hidden switch to another speaker. Receiver compatibility and physical Pixel listening remain device checks; see the release verification record for automated test results.

## Desktop and server

RC32 retains RC31's Library → Server playlists workflow, with matching-version Windows/Linux packages. Native inputs are byte-identical between the declared native and Android source commits except for two Android Java files; release verification records that comparison. No household desktop/server installation was changed during this Android fix.
