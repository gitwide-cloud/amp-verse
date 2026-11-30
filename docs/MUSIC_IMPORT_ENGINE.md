# Music import engine

Paste a song link into **Lab → Import audio**, inspect it, then download a local MP3 for editing or use in your library. Desktop retains its separate, explicit YouTube playlist mode. Android imports one song per link.

| Source | Implemented route | Important limit |
| --- | --- | --- |
| YouTube / YouTube Music | One completed video, through the bundled yt-dlp extractor | No ongoing live broadcast, sign-in or protected audio |
| Suno | Public song/share metadata with an explicit downloadable audio file | Encoded/protected media is not decrypted; use a Suno-exported file when no ordinary download is exposed |
| SoundCloud | A public `soundcloud.com/creator/song` link through its specific extractor | No profile, set, station, subscription or sign-in route; short share URLs are not expanded |
| Bandcamp | An `artist.bandcamp.com/track/song` link through its specific extractor | No album expansion, purchase account access or redemption links |
| Pandora | Recognized and explained as unsupported for MP3 import | Pandora offline downloads remain within Pandora |
| Exported local audio | Existing **Local file / Open audio** | Uses the user's downloaded file, without accessing the service account |

Technical support does not establish permission to save someone else's music. Use your own work or audio you are authorized to download. A supported extractor may still fail when a service changes or removes a track. A public preview is not a purchased master.

## One job, one source

The existing download worker owns inspection, transfer, MP3 conversion, validation and publication. Source selection is explicit: a failed SoundCloud request never searches YouTube for a replacement, and no generic extractor is used for these single-song requests. Unsupported providers are rejected before starting a download tool. Metadata must identify the requested song; collections, live broadcasts and protected media are rejected.

Desktop uses `lab_music_source.rs` within the existing Lab importer. Android uses `ImportUrl` within `UrlDownload`. Both execute the same checked-in source fixtures, `music-import-sources.json`. This keeps platform routing behavior reviewable without introducing a second download queue, server dependency or unrelated service.

Each import stages work privately, retains completed downloads, and leaves current edits unchanged on failure. Cancellation owns the active process tree and conversion. Android conversion completion arrives by callback, rather than repeatedly checking its status. There is no background server polling or search fallback in the source resolver. The pre-existing network/process timeout and extractor retry behavior is separate from source routing.

## Output and resources

- MP3 at 256 kbps using the existing FFmpeg tooling; conversion cannot improve source quality.
- Title and available artist, album, release date and original source link are written as metadata. Suno's existing AI-generated category is preserved.
- Known extractor duration must be positive and no more than four hours. Suno metadata may omit duration; the resulting file is checked by the existing codec pipeline.
- The extractor receives a 256 MB source-size limit, and the resulting source is checked before conversion. If a service omits the transfer size, this is not a hard streaming quota; the size check can occur after transfer. Suno's own reader enforces the bound while reading.
- Same-title downloads get collision-safe names. No original or completed download is overwritten.
- YouTube requires its bundled JavaScript runtime. SoundCloud and Bandcamp do not require Deno on desktop.

## Verification

Shared source fixtures cover routing, canonical links, lookalike domains, unsupported services and collection rejection. Metadata tests cover changed identities, protected media and invalid duration. Desktop pipeline fixtures enforce the selected extractor and exercise real FFmpeg conversion and final-file decoding for SoundCloud and Bandcamp shapes. These generated fixtures prove the pipeline, not current live service availability. Existing cancellation, collision, Suno-codec and Android end-to-end import tests remain required.

Current service references: [yt-dlp supported extractors](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md), [Pandora downloads](https://help.pandora.com/s/article/Offline-Mode-and-Downloads?language=en_US), [Suno export formats](https://help.suno.com/en/articles/13926081), [SoundCloud downloads](https://help.soundcloud.com/hc/en-us/articles/115003448787-Downloading-tracks), [Bandcamp downloads](https://get.bandcamp.help/en/articles/15263234-in-which-formats-can-i-download-my-purchases).
