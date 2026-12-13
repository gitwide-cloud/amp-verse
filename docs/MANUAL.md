# AMP Verse user manual

AMP Verse plays your own music collection. Use it as an everyday music player, mix with the DJ tools, or run a home music server that your computers and phones share.

This manual covers the current test release (1.1.0-rc.47). AMP Verse is in beta, so a few screens may differ from what's described here. The [release notes](https://github.com/gitwide-cloud/amp-verse/releases) list what changed in each version.

## Contents

1. [The pieces](#the-pieces)
2. [Install and update](#install-and-update)
3. [First run: your music](#first-run-your-music)
4. [Player](#player)
5. [Library and playlists](#library-and-playlists)
6. [DJ](#dj)
7. [Lab](#lab)
8. [Running a server](#running-a-server)
9. [Devices and shared playlists](#devices-and-shared-playlists)
10. [AMP Verse on your phone](#amp-verse-on-your-phone)
11. [Cast and Remote](#cast-and-remote)
12. [Podcasts](#podcasts)
13. [Add-ons and updates](#add-ons-and-updates)
14. [Troubleshooting](#troubleshooting)

## The pieces

**Desktop app (Windows, Linux).** It holds the Player, Library, DJ and Lab. It works on its own with music on the computer or a network drive. You don't need a server to use it.

**Server (Windows, Linux).** It keeps one shared music collection, its playlists and song analysis for every device in the house. It can also play through its own speakers, or run a station other devices listen to. Use it when more than one computer or phone should share the same music.

**Android app.** Listen, download playlists for offline listening, mix on the phone, or control a computer or server. Heavy song analysis happens on a computer or the server. The phone uses the results.

**Add-ons.** These are extra parts you can install: Podcasts, plug-ins from other developers, and on Android separate apps for DJ, Lab, Cast, Podcasts and Remote.

## Install and update

Downloads are on the [releases page](https://github.com/gitwide-cloud/amp-verse/releases). Pick the newest release marked "Pre-release". GitHub's "Latest" badge can point to an older stable build.

| You want | Download |
| --- | --- |
| Desktop on Windows | `amp-verse-windows-<version>.zip` |
| Desktop on Linux | `amp-verse-linux-<version>.zip` |
| Server on Windows | `amp-server-windows-<version>.zip` |
| Server on Linux | `amp-verse-server-linux-<version>.zip` |
| Phone, everything included | `amp-verse-full-<version>.apk` |
| Phone, small and simple | `amp-verse-lite-<version>.apk` |

**Desktop and server.** Unzip and run the app inside the folder. To update, install the new version over the old one. Your settings and playlists stay.

**Android.** Open the APK on the phone. Android asks you to approve the install, and may ask you to allow installs from your browser first. Install updates over the existing app.

**Updating later.** Recent versions check for updates themselves, under Add-ons & Updates. Update the server, computers and phones together. Since rc.47, older apps can't pair with updated ones.

## First run: your music

The first time the desktop opens a library, it shows **Library setup**. You can change these choices later under **Library > Sources**. Every option starts off. AMP Verse indexes your music where it is and doesn't rename, move or copy anything unless you ask it to.

- **Keep my folders as they are.** This is the default. One big folder of MP3s works fine.
- **Rename and file songs into folders.** Choose `Artist / Album / Title` or `Genre / Artist / Album / Title`. **Library > Organise library** shows a preview first. Nothing moves until you confirm.
- **Copy songs that are only on this computer to the server.** The server checks each song and only receives the ones it doesn't already have.
- **Keep a backup copy.** Backups go into a folder called `AMP Verse Backup` that belongs to this library only. Changed playlists, cues and song details trigger a new backup.

After setup, AMP Verse analyses your songs in the background: tempo, key, energy and song sections. You can play music straight away. Analysis makes Auto Mix and Smart Playlists work better.

## Player

The Player is for everyday listening. It has a queue, sound controls, a visualizer and a compact mode that takes up less of the screen.

Send songs or a playlist to the Player from the Library. On the phone, a downloaded playlist plays in the Player even when the server is out of reach.

## Library and playlists

The Library is where you browse folders, search your collection and build playlists.

**Playlists** are lists you put together by hand.

**Smart Playlists** fill themselves from rules you set, such as genre, energy, tempo or year. They can also use other playlists as a source. Smart Playlists learn from you: songs you dislike or skip drop out, and the playlist moves toward the energy you keep.

**Dislike** removes a song from the current Smart Playlist and from Auto Mix choices.

**Server playlists.** On the desktop, open **Library > Server playlists** to browse and search the playlists on your saved servers. Open one to send it to the Player or the DJ, or choose **Download offline** to keep a copy on this device.

**Who owns a playlist.** A synced playlist belongs to the device that made it. Other devices can play it, download it, or use **Copy to my playlists** to make their own editable copy. Only the owner can edit or delete the original. When the owner deletes a playlist, it's removed from every updated device.

## DJ

The DJ screen has two main decks with jog wheels and six slots you can load tracks into. Load a song by dragging it onto a deck, or send a playlist from the Library.

On each deck you have:

- Play/Pause and Cue
- Pitch, and **Sync** to match the other deck's tempo
- EQ and a filter
- Loops
- Hot cue pads (set your cues in the Library and both the Player and the DJ use them)
- Sampler pads

The mixer in the middle has the channel faders, the crossfader, headphone cue and level meters. If you'd rather use knobs than faders for EQ, change it in Settings.

**Auto Mix** mixes a playlist for you. It looks at each song's tempo, key, energy and sections to choose the next song and when to blend. Pick a style to change how it plays: **Hype**, **Steady** or **Chill**. Take over at any time and mix by hand.

**Stems** let you turn parts of a song up or down, such as the vocals or the drums. How many decks can use live stems depends on your computer.

**Requests.** Guests can open **Requests** from Remote Control or the host's web DJ, search for a song or artist and queue it. The current song keeps playing.

## Lab

Lab is for working on audio files:

- make short clips
- trim the start and end
- set fades and levels
- export the result

Clips made in Lab can go on the DJ's sampler pads.

## Running a server

Install the server on a computer that stays on, such as a desktop PC, a mini PC or a NAS that can run it. Point it at your music folder when it starts. It finds your music, analyses it, and shares playlists and songs with your other devices on the home network.

The server can play through its own speakers or run a **station** that other devices listen to. Closing a control window doesn't stop music the server is playing.

**Access code.** You can set an access code (password) on the server. Without one, any device on your home network can play, sync and control it. With one, listening, syncing playlists from the server and downloading songs stay open, while control and server changes need the code.

**Keep it at home.** The server is made for your home network. Don't open its port to the internet. To reach it from outside, use a VPN to your home network instead.

## Devices and shared playlists

Every computer, phone and server running AMP Verse has its own identity. Devices pair with the server automatically the first time they connect, with no password needed. After that, the device uses its own identity for playlist sync, song uploads and requests.

- Your phone's synced playlists show up on the server, grouped under your phone.
- Another device's playlist can be played, downloaded or copied, but not changed.
- On the server, **Studio** lists the paired devices. Banning a device there hides its playlists from everyone else.

## AMP Verse on your phone

The app has four tabs along the bottom: **Player**, **Library**, **DJ** and **Devices**.

**Library** shows phone playlists and server playlists separately:

- **Sync now** sends your saved playlist changes to the server.
- **Download offline** saves a playlist's songs on the phone. You see progress and can cancel. When the download is done, the card says "Available offline" and **Manage** lets you update or remove the copy.
- A downloaded playlist plays in the Player or the DJ when you're away from home.
- If the server has finished analysing new songs, update the download to get them.

**Devices** has two parts:

- **Listen & Cast** finds stations and speakers on your network and plays to them.
- **Remote Control** lists the computers and servers you can control. The music plays on that computer, not on the phone.

The **Cast** icon at the top sends the phone's Player or DJ mix to a Google Cast speaker, a DLNA device or another AMP Verse receiver.

## Cast and Remote

**Stations.** A server or computer can run a station. Other devices tune in from Listen & Cast and hear the same music.

**Speakers.** AMP Verse can play to Google Cast and DLNA speakers. Which speakers work depends on the model. The release notes list what was tested.

**Remote Control.** Control a computer's Player or DJ from your phone or another computer: play, pause, skip, volume, load playlists and send requests.

## Podcasts

The Podcasts add-on finds shows, follows them and downloads episodes. On desktop it installs as a plug-in. On Android it's included in Full, or available as its own app.

## Add-ons and updates

Open **Add-ons & Updates** to see what's installed and what's new. Each card shows its status:

- green **Installed**
- red **Update available**
- yellow **Available**

A separate add-on app on Android may need its own update even when its features are also in Full.

Plug-ins from other developers install as `.ampplugin` files. They're full programs, not sandboxed, so only install ones you trust.

## Troubleshooting

**The phone can't find the server.**
- Check that the phone and the server are on the same Wi-Fi.
- Check that the server is running.
- Check that the computer's firewall allows AMP Verse. The server uses port 8787.
- In Devices, tap **Refresh**. Offline servers stay listed so you can see what's missing.

**A playlist won't play away from home.** Only downloaded playlists play without the server. Download it while you're on your home network.

**"Some analysis is not ready on the server."** The server is still analysing some songs. Update the download once it's done.

**Devices don't pair or deleted playlists come back.** Update the server, computers and phones to the same version.

**Something else is wrong.** [Open an issue](https://github.com/gitwide-cloud/amp-verse/issues) with your platform, app version, what you tried and what happened.
