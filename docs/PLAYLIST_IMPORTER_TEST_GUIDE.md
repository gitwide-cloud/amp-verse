# Playlist importer — test guide

This update adds **Playlist importer** and **To find** inside Downloader on desktop and Android. Reading a playlist collects its track list; it does not download audio or start playback.

## Try this first

1. Update AMP Verse and Downloader together. Open Downloader → Playlist importer.
2. Paste a YouTube / YouTube Music or Spotify **playlist** link and choose **Read playlist link**.
3. Complete the service setup below if asked. Review the returned song list, then choose **Create in Library / review matches**.
4. Name the playlist and save it. Existing recordings fill their positions. Missing recordings keep their positions, including repeated songs.
5. Open **To find**. Copy one song, find an audio source yourself, and paste its link into that song's row. Choose **Use pasted link**, then download through a compatible installed provider.
6. After downloading, Library fills that exact position. If delivery fails or is canceled, choose **Retry Library delivery / handoff**; the audio does not need downloading again.
7. Restart both apps. The playlist and remaining To find rows should remain.

To use a recording you already own under different metadata, open Library → the imported playlist → **Imported playlist positions**. Choose the missing row and search Library. Confirm the recording explicitly. No playback starts.

## Service setup

- **YouTube / YouTube Music:** enable YouTube Data API v3 in your Google project and provide its API key in AMP Verse's source-access dialog. The reader supports public and unlisted playlists. Private playlists need an account-enabled provider or an exported track list. See [Google's setup guide](https://developers.google.com/youtube/v3/getting-started).
- **Spotify:** register a developer application and its redirect URI `http://127.0.0.1:43871/callback`. Enter the application's client ID, choose **Connect Spotify**, and sign in in your browser. No client secret is embedded in AMP Verse. Some accounts, development apps and service-owned lists have API access restrictions; the app reports denied access. See [Spotify's developer dashboard](https://developer.spotify.com/dashboard).
- Service access stays in AMP Verse's protected local credential storage. Downloader receives song metadata, never the service credentials.
- An installed provider can read other supported sources. It must explicitly support playlist inspection. Reading a track list does not mean its audio is downloadable. Spotify audio is never downloaded by this reader.

## Things to check

- A playlist with owned → missing → owned songs keeps that order after filling the middle position.
- Two occurrences of the same song stay in the original positions.
- **Copy this song** copies only that song; **Copy all** copies the remaining list.
- A recording with a different edit/remix or ambiguous duplicate requires confirmation; the importer must not silently substitute it.
- Cancel Library creation: no new playlist should appear. Try Create again to save it.
- Edit the created playlist manually: automatic filling pauses so it cannot undo your membership/order changes.
- Disconnect the network: existing downloaded audio and saved To find data remain; the service reader shows an error.

Report the source service, approximate song count, which step failed, and the displayed message. Do not send API keys, tokens or passwords.

## Limits to keep visible

Source lists are capped at 1,000 positions and bounded by saved-document size. Reads are paginated with a shared deadline. The Android missing-position record is currently local to the importing phone; cross-device propagation of unresolved placeholders is a separate sync increment. Actual playable songs use the existing playlist mechanisms. Source refresh with added/removed-song review, ISRC/duration-assisted matching, and private YouTube account sign-in are not claimed complete.

Live service acceptance requires the owner's API setup. Automated parser/storage/protocol checks are reported separately from that test. A successful build does not prove an API account can read every service playlist.
