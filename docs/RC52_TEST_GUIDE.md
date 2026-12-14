# RC52 test guide

This test update adds the dedicated **Downloader → Playlist importer** and **To find** workflow on desktop and Android. Update AMP Verse and Downloader together (Android core build 96, Downloader 0.1.5/build 5).

Start with [the playlist importer guide](PLAYLIST_IMPORTER_TEST_GUIDE.md). It explains YouTube/Spotify API setup and how to supply missing songs. No audio is downloaded while reading a playlist.

Five quick checks:

1. Downloader has separate **Playlist importer** and **To find** entries. Reading a playlist opens a review, without changing playback.
2. Create a playlist containing owned → missing → owned songs. The missing middle position remains visible in Library's **Imported playlist positions**.
3. Copy just that missing song, paste an audio-source link into its row, download, and confirm that Library fills the middle position.
4. Cancel or interrupt Library delivery. Retry from To find without downloading the audio again. If its playlist was deleted, keep the file and explicitly discard/skip that delivery so other songs can proceed.
5. Restart the apps. The remaining To find rows and saved playlist order survive. Confirm an already-owned recording from Library search when metadata does not match.

The optional desktop section model from RC50/51 remains available. This update does not claim new beat/section accuracy, fluid-key timelines, phrase-aware Auto Mix, or advanced tricks. Keep a **2 GiB memory margin** when using the eight-fold model; one qualification fold reached roughly **2.13 GB**. Android does not run that desktop model.

Missing-position records on Android remain local to the importing phone for now; unresolved placeholders are not yet synchronized across devices. Source-update review, ISRC/duration-assisted matching and private YouTube login remain open. Public-service testing needs your own API setup. These limits do not affect existing saved audio, cues or preparation.

If Google Play Protect rejects the update, keep the warning visible and report it. Physical Pixel 7 acceptance is not claimed until the ordinary installer accepts the app. Do not turn off protection just to complete a test.
