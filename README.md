# AMP⚡VERSE

**Enjoy your music. Make a mix. Share the moment.**

AMP Verse brings your own music collection into one place: a music player for everyday listening, DJ tools for mixing, and a home music server you can control from your computer or phone.

Put on an album while you work. Make a playlist for a road trip. Mix music for a party. Or leave a station playing from your home server while you use your laptop for something else. You can start with a folder of songs on one computer and add the other pieces when you need them.

Ordinary local playback needs no cloud account or music subscription. Your music can stay on your computer, shared storage, or home server.

**[Website & downloads](https://gitwide-software.beadeddeer33.chatgpt.site)** · **[Test updates & releases](https://github.com/gitwide-cloud/amp-verse/releases)**

## Find your way in

| What you want to do | Where to start |
| --- | --- |
| **Listen to music** | **Player** keeps everyday listening simple, with a queue, sound controls, a visualizer, and a compact player. |
| **Find and organize songs** | **Library** lets you browse your folders, search your collection, and build playlists. Smart Playlists find songs that match rules you choose. |
| **Mix a party** | **DJ** gives you two jog-wheel control decks and six loadable track slots, plus cues, loops, effects and sampler pads. Mix by hand or use Auto Mix. |
| **Shape a sound** | **Lab** is for making clips, trimming tracks, adjusting fades and levels, and exporting your work. |
| **Play around the house** | **Cast & Remote** connects listening, broadcasts and supported speakers. Your phone or laptop can control a station running on the server. |
| **Follow a podcast** | **Podcasts** helps you find shows, follow them and manage downloads. |

The interface takes inspiration from the personality of classic music players and the practical controls of DJ software. AMP Verse is an independent project.

## One computer is enough. A server adds more.

**Desktop — Windows and Linux:** Play local files or music on shared storage. Browse your collection, prepare songs, DJ and edit audio. A NAS is optional.

**Server — Windows and Linux:** Keep a shared music collection, playlists and analysis available to your devices. Each device streams or downloads songs and plays or mixes its selected playlist. The server can also play music through its own speakers or host a live station when you start one. Closing a control window leaves server-owned playback running; a live broadcast still depends on its sending device.

**Android:** Listen on your phone, work with playlists, download supported playlists for offline listening, mix, or control a connected player. The phone uses prepared music information; the heavier analysis runs on desktop or server.

Desktop, Android and server can share playlists through the server. Discovery, synchronization and speaker support are still being refined across different devices and networks; see the release notes for what was tested.

## A little help with the mixing

During a mix, open **Requests** from Remote Control or the host's web DJ to search by song or artist and queue a choice. The current song keeps playing.

Auto Mix uses available information about a song's tempo, musical key, energy and structure to help choose transitions. Styles such as Hype, Steady and Chill let you try different approaches.

You can also take over and mix manually. Stem controls let you adjust parts of a song, such as its vocals or instruments, separately. Live stems process the loaded music in memory. Optional playlist preparation saves a compressed local cache for later use; preparing the whole library is not required. The number of tracks that can use live stems depends on your computer and its tested capabilities.

These tools are still improving. They are a starting point for making a mix your own.

## Install or update

**[Windows desktop](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.45/amp-verse-windows-v1.1.0-rc.45.zip)** · **[Android Full APK](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.45/amp-verse-full-1.1.0-rc.45-b89-arm64-v8a.apk)**

**[Linux desktop](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.45/amp-verse-linux-v1.1.0-rc.45.zip)** · **[Windows server](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.45/amp-server-windows-v1.1.0-rc.45.zip)** · **[Linux server](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.45/amp-verse-server-linux-v1.1.0-rc.45.zip)**

The [release page](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.45) includes optional add-ons, checksums, setup information and testing notes. GitHub's **Latest** badge may point to an older stable release; use the beta links above for the current published test build.

Recent versions can check for updates inside AMP Verse. Older versions that only look for stable releases may need the current installer or APK once. Install over the existing app to retain settings and playlists. Android asks you to approve installation and may ask you to allow installs from your browser.

On desktop, open **Library → Server playlists** to browse and search the playlists on your saved servers. Open a playlist to send its songs to Player or DJ, or choose **Download offline**. Playlist sync is on the same page; Sources is for choosing music folders.

On Android, the top **Cast** icon offers Google Cast, DLNA and AMP Verse receivers for the phone’s live Player/DJ mix. See [casting setup and limits](docs/ANDROID.md#cast-the-phones-player-or-dj-mix).

On Android, Library separates phone-only and server playlists. **Sync now** shares saved playlist changes; **Download offline** saves a selected playlist’s audio on the phone, with progress, Cancel and controls for managing the finished copy.

Add-ons show their status on each card: green **Installed**, red **Update available**, or yellow **Available**. A separate add-on app may need its own update even when it is included in Full.

The website and GitHub downloads above are public. See [the RC45 release notes](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.45) and [the detailed Auto Mix, Library and casting checklist](docs/TESTING_RC34.md).

## Where the project stands

AMP Verse is an open-source project in active beta development. Playback, DJ tools, editing and network features are implemented, with continued work on mixing quality, responsiveness, cross-device reliability and easier setup.

Desktop and Android have different capabilities. Live stems depend on suitable hardware, and speaker compatibility varies. Each release's testing notes describe its verified behavior and remaining limits.

Feedback is welcome: [report a problem or suggest an improvement](https://github.com/gitwide-cloud/amp-verse/issues). Include your platform, app version, what you tried and what happened.

## For builders and curious minds

- [Desktop DJ controls](docs/DJ_MIXER.md)
- [Library and music preparation](docs/LIBRARY.md)
- [Library setup: organising, server copies and backups](docs/LIBRARY_SETUP.md)
- [Smart Playlists](docs/PORTABLE_SMART_PLAYLISTS.md)
- [Server setup](docs/SERVER_DEPLOYMENT.md)
- [Android capabilities and build notes](docs/ANDROID.md)
- [Bitfocus Companion and remote API](docs/COMPANION.md)
- [Shared library coordination](docs/SHARED_LIBRARY_COORDINATION.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Builds and tests](https://github.com/gitwide-cloud/amp-verse/actions)

To build from source, install Rust and the audio/runtime dependencies described in the platform documentation:

```bash
git checkout v1.1.0-rc.45
cargo build --workspace --release --locked
cargo test --workspace --locked
cargo run -p amp-player -- /path/to/music
```

The independent server can be run with `cargo run -p amp-cast -- /path/to/music`.

## Network access

AMP Verse servers are meant for your home network. With no access code, any device on the LAN can play, send audio and sync. With an access code, listening, syncing from the server and downloading songs stay open, while control, sending audio, syncing to the server and the browser web UI need the code. Browsers must open the server by its IP address or local name; set `AMP_ALLOWED_HOSTS` to allow another name (for example a VPN or reverse-proxy address). Do not expose the server port to the internet.

Releases can be signed with an offline key so installed apps only accept your updates; see [release signing](docs/RELEASE_SIGNING.md).

## Open source and credits

AMP Verse's project code is MIT licensed. Bundled tools, codecs and other dependencies retain their own licenses; see [third-party notices](THIRD_PARTY_NOTICES.md).

AMP Lab builds on work from the separate [MP3 Lab project](https://github.com/gitwide-cloud/mp3-lab).

Current published beta: RC45 / Android build 89. Release assets include exact-source build and verification records.

## Third-party plug-in development

The desktop includes a process plug-in host for Windows and Linux. Install reviewed local `.ampplugin` packages, open their tabs, and retain their settings between sessions. See the [developer guide](docs/PLUGIN_DEVELOPMENT.md) for the MIT-licensed SDK, example, package format, permissions, and current platform limits. Process plug-ins are trusted programs, not sandboxed programs. Android module loading and WebAssembly remain future work.
