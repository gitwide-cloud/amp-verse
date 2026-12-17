## Not in this build yet

- A directory of all web pages on the network, Android provider ZIP imports, the new desktop Library queue and standby mode.
- The Basic and Full desktop split and the six new Auto Mix styles.
- Playback on physical Google Home and DLNA speakers remains unverified. The two-receiver DLNA test used simulated receivers.
- The short web name needs local network support and the server port. There is no automatic redirect from port 80.

## What to test

Use temporary playlists and update the server, Windows app and phone together.

1. Open Remote on the phone and tap Web UI. Pick the server you want. Check that the player you were controlling stays selected.
2. On your home Wi-Fi, try http://ampverse.local:8787/ with the default server port. A second server may use ampverse-2.local. Use the address on its card if needed.
3. Download a playlist with one song unchecked. Interrupt the download, resume it and check that the unchecked song stays out of the download.
4. Turn on Wi-Fi updates, change the order on the server and check the downloaded playlist. Try Dislike on a test playlist and check that other lists stay unchanged.
5. In Downloader, try Preview, Stop, Send to Player and Send to Library on a completed file. Check that Library highlights the song.
6. Open an edit in Lab, play it, click the waveform, pause and resume. Stop should return to the selection start.

## What changed

- Android shows when downloads need refreshing, including reordered or removed songs. Wi-Fi refresh is optional. Interrupted downloads reuse completed audio.
- Phone playlist edits wake sync. Player feedback applies to the playlist that started the song.
- Remote shows connection status near the title. Its Web UI shortcut checks the server address before opening a browser. Listen & Cast uses simpler wording and leaves server-wide download settings to the server.
- Servers announce their web address on eligible home networks. A second server can take a numbered name.
- Lab uses one Play and Pause control for the current edit. Click the waveform to move the playhead.
- Windows includes support for Downloader 0.1.6 preview and Player actions. These buttons require the updated add-on. Android Downloader stays at 0.1.5.
