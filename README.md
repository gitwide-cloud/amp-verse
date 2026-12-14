# AMP⚡VERSE

**Your music. Your mix. Your house.**

AMP Verse is a music player, a DJ app and a home music server in one project. It plays the music you already own, from your computer, a network drive or your own server. You don't need a subscription or a cloud account.

Put on an album while you work. Build a playlist for a road trip. Let Auto Mix run a party, or take the decks yourself. Keep one music collection on a home server and play it from every computer and phone in the house.

**[Download](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.52)** · **[User manual](docs/MANUAL.md)** · **[Website](https://gitwide-software.beadeddeer33.chatgpt.site)** · **[Report a problem](https://github.com/gitwide-cloud/amp-verse/issues)**

## What's inside

| | |
| --- | --- |
| **Player** | Everyday listening with a queue, sound controls, a visualizer and a compact mode. |
| **Library** | Browse, search and organise your music. Build playlists, or Smart Playlists that fill themselves from your rules and learn what you skip. |
| **DJ** | Two jog-wheel decks plus six track slots, with hot cues, loops, EQ, filters, sampler pads and stems. Mix by hand or let Auto Mix do it. |
| **Lab** | Make clips, trim songs, set fades and levels, then export or send to the sampler. |
| **Cast & Remote** | Run stations around the house, play to Google Cast and DLNA speakers, and control any computer from your phone. |
| **Podcasts** | Find shows, follow them and download episodes. |

## Pick your setup

**Just one computer.** Install the desktop app on Windows or Linux and point it at your music. Everything above works without a server.

**A whole house.** Add the server on an always-on Windows or Linux machine. It keeps one shared collection, playlists and song analysis for every device. Computers and phones pair with it automatically, stream or download its playlists, and sync their own playlists back.

**On your phone.** The Android app plays, mixes and downloads playlists for offline listening. It also works as a remote for your computers and server. **Full** includes every feature, and **Lite** keeps it small.

## Download

Current test release: **1.1.0-rc.52** (Android build 96).

| Desktop | Server | Android |
| --- | --- | --- |
| [Windows](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.52/amp-verse-windows-v1.1.0-rc.52.zip) | [Windows](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.52/amp-server-windows-v1.1.0-rc.52.zip) | [Full](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.52/amp-verse-full-1.1.0-rc.52-b96-arm64-v8a.apk) |
| [Linux](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.52/amp-verse-linux-v1.1.0-rc.52.zip) | [Linux](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.52/amp-verse-server-linux-v1.1.0-rc.52.zip) | [Lite](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.52/amp-verse-lite-1.1.0-rc.52-b96-arm64-v8a.apk) |

The [release page](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.52) also has the add-ons, checksums and what was tested. Install over an existing version to keep your settings and playlists, and update the server, computers and phones together. Newer versions update themselves from **Add-ons & Updates**.

GitHub's "Latest" badge can point to an older stable build. Use the links above for the newest test release.

RC52 adds **Downloader → Playlist importer** and **To find**, with YouTube/Spotify track-list readers, Library matching and persistent missing-song delivery. Update Downloader to **0.1.5** too. See the [five quick checks](docs/RC52_TEST_GUIDE.md) and [playlist importer setup](docs/PLAYLIST_IMPORTER_TEST_GUIDE.md). Service API setup is required; reading a playlist does not download its audio.

The optional desktop section preview, EDM hints and colors remain available. See the [section listening guide](docs/SECTION_MODEL_TEST_GUIDE.md). Musical accuracy, phrase-aware Auto Mix and cross-device unresolved placeholders remain open.

## Getting started

1. Install the desktop app and open it. **Library setup** asks how to handle your music. The default leaves your files exactly where they are.
2. Play something. Songs are analysed in the background for tempo, key, energy and sections, and Auto Mix and Smart Playlists get better as that finishes.
3. Want a server? Install it, point it at your music folder and leave it running. Your other devices find it on the home network.
4. Install the Android app, open **Library**, and download a playlist to take it with you.

The [user manual](docs/MANUAL.md) walks through each part in more detail.

## Project status

AMP Verse is in active beta. Playback, the DJ tools, Lab, the server and the Android app all work today. Current work is on mix quality, song-section analysis, cross-device reliability and easier setup. Each release's notes say what was tested and what's still open.

Feedback helps: [open an issue](https://github.com/gitwide-cloud/amp-verse/issues) with your platform, app version, what you tried and what happened.

## Network and security

The server is built for your home network. Devices pair with it automatically and each one has its own identity. Playlists belong to the device that made them. An optional access code protects control of the server, while listening and playlist sync stay open. Don't expose the server's port to the internet. Use a VPN to reach it from outside.

Browsers must open the server by its IP address or local name. Set `AMP_ALLOWED_HOSTS` to allow another name, such as a VPN address. Releases can be signed with an offline key so installed apps only accept your updates; see [release signing](docs/RELEASE_SIGNING.md).

## For developers

Build and test with Rust:

```bash
git clone https://github.com/gitwide-cloud/amp-verse.git
cd amp-verse
cargo build --workspace --release --locked
cargo test --workspace --locked
cargo run -p amp-player -- /path/to/music    # desktop app
cargo run -p amp-cast -- /path/to/music      # server
```

| Folder | What's in it |
| --- | --- |
| `apps/amp-player` | Desktop app (Rust, egui) |
| `apps/amp-cast` | Server |
| `apps/amp-server-manager` | Windows Server Manager |
| `crates/` | Shared libraries, including `amp-core` |
| `android/` | Android app and add-on apps |
| `plugins/`, `integrations/` | Plug-ins and Bitfocus Companion |
| `tools/`, `tests/`, `evaluation/` | Build, release and test tooling |
| `docs/` | Manual and reference docs ([index](docs/README.md)) |

Good places to start reading:
- [Architecture](docs/ARCHITECTURE.md)
- [DJ mixer](docs/DJ_MIXER.md)
- [Library](docs/LIBRARY.md)
- [Server setup](docs/SERVER_DEPLOYMENT.md)
- [Android](docs/ANDROID.md)
- [Companion and the remote API](docs/COMPANION.md)
- [Plug-in development](docs/PLUGIN_DEVELOPMENT.md)

The desktop runs third-party plug-ins on Windows and Linux. Plug-ins are trusted programs, not sandboxed ones. See the [plug-in guide](docs/PLUGIN_DEVELOPMENT.md) for the SDK, package format and permissions.

## License and credits

AMP Verse is MIT licensed. Bundled tools, codecs and models keep their own licenses; see [third-party notices](THIRD_PARTY_NOTICES.md).

Lab builds on the separate [MP3 Lab](https://github.com/gitwide-cloud/mp3-lab) project. AMP Verse is an independent project and isn't affiliated with any of the apps that inspired it.
