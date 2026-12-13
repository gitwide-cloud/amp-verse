# AMP Verse: testing the next update

Status: release candidate being prepared. This guide does not mean an update is
already published. The final release notes will name the build and enabled features.

You do not need to prepare technical annotations or learn audio engineering before
testing. Start with a small playlist of songs you know well. Normal listening and
clear examples of problems are useful.

## Quick phone checks

1. Update through AMP Verse. Keep your existing app and its saved data.
2. Open Library → Offline, then tap a playlist card. It should open the song list
   quietly. Play and Play in DJ should be separate choices.
3. In a Smart Playlist, uncheck one song. It should stay visible but greyed out.
   Close and reopen the list, including without a server connection. Check it again
   to restore it. The change applies to this playlist, not your whole library.
4. Check the Remote control password screen: Save, Delete password and Cancel must
   each be visible. Turning remote control on or off is separate from changing the
   password. Neither action should start music.
5. When Downloader is included in the published catalog, find it in Add-ons, install
   it, and open it from Add-ons and Lab. If Android cancels installation, retry the
   retained download. Report an installation error instead of uninstalling the core app.

## Analysis and mixing are different

Analysis measures a song and suggests useful information: tempo, musical key, beats
and sections. The DJ engine uses that information to choose and mix songs.

Re-analyse refreshes generated information. It must preserve manual cues, reviewed
beat grids, tags, playlists and dislikes. Try a short playlist first so the results
are easy to compare. Preview the song count, then either Cancel or confirm. Cancelling
before confirmation should not queue work. Pausing stops further jobs after the current
job yields; completed results remain saved.

Some optional section-model work is still experimental. A model passing numerical
checks does not establish that its musical labels are correct. Only test features
listed as enabled in the release notes. Do not delete the DJ data folder to force
analysis.

## Trying the existing optional beat model on desktop

This is a beat-grid suggestion, separate from the new section model that is still
being integrated. It does not replace your active grid automatically.

1. Download the Windows or Linux `.ampmodel` pack for your computer from the
   matching AMP Verse release.
2. Open a song in Library's preparation view. Expand **Optional beat model**, choose
   the pack, and select **Install selected pack**. Installation alone starts no analysis.
3. Choose **Suggest beat grid** for one familiar MP3. The computer needs at least
   3 GiB of available memory. Cancel is available while the suggestion is running.
4. The result appears under **Alternative beat grid**. Existing preparation stays
   active. The current suggestion view lists beat times; it is not a finished
   section-labeling or automatic grid-replacement feature.

Do not run a whole-library refresh expecting the new section model: that model is
not wired into production analysis yet. The release notes will name it when it is.

## What to listen for

- Do songs sound similarly loud, without sudden jumps, distortion or pumping?
- Does the new song enter on the beat? Does the overlap sound deliberate?
- Does a singer get cut off mid-sentence, or do two singers clash?
- Does Hype build energy, Chill stay relaxed, and Steady avoid large jumps?
- Does Balanced let a song play long enough?
- Does Auto Mix avoid another copy or edit of a song already playing?

Use **Flag last mix** as soon as something sounds wrong. Choose the closest reason
if offered. A short note such as “vocals overlapped near 8:15pm” helps; you do not need
to diagnose the cause.

## Optional: helping check beats and song sections

A **beat grid** is the set of lines marking the musical pulse. A **downbeat** is the
first beat of a bar: count “ONE, two, three, four” along with a familiar song.
**Bar 1** is the starting reference used by the grid. An intro can make its location
uncertain, so do not guess if you cannot hear it clearly.

A **section** is a larger part of a song, such as an intro, verse, chorus, build,
breakdown, drop or outro. Many songs do not contain every type.

When you feel comfortable, choose 10–20 familiar songs across a few styles. This is
optional help for a later accuracy check, not a requirement for this update:

1. Open a song's grid review view. Zoom in and play it. If available, enable the
   metronome click. The click should stay aligned with the music throughout the song.
2. Note whether the grid is right, consistently early/late, drifting, or uncertain.
3. Note obvious section changes and their displayed times. Approximate times help;
   “chorus starts around 1:02” is useful.
4. Only mark a grid reviewed when you are confident. Leave uncertain songs unreviewed.
   You do not need to change or create cues to help with this check.

| Song and artist | Grid: right / early / late / drifts / unsure | Section and time | What I heard |
| --- | --- | --- | --- |
| | | | |
| | | | |
| | | | |

For example: “Song title — Artist; grid drifts near the end; chorus around 1:02;
next song entered before the chorus finished.”

## What to send back

- Build number and device, such as desktop or Pixel 11.
- Playlist and song names, if you can catch them.
- What you pressed, what you expected, and what happened.
- A screenshot or a flagged transition report when available.

No passwords or private signing keys. If you are unsure what went wrong, describe
what you heard or saw; the technical investigation is ours to do.

## Still to qualify

Physical-phone installation/update, real receivers and real listening need the
published signed build. The optional section model still needs its production
integration and musical accuracy checks. Previous real-music loudness testing was
19/21, not a clean pass. First-run processing-time estimates currently have no local
measurement; the app should say so rather than promise an invented completion time.
