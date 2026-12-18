## Not in this build yet

- Updating a download while it is loaded still keeps the current copy in place. This fix is for removing a download from the phone.
- No changes to desktop mixing, section analysis or casting.

## What to test

1. Download a small test playlist, play it and pause it. Load one of its songs in DJ too.
2. In Library, choose Manage → Remove download from phone. Choose Keep and check that the download stays.
3. Try again and choose Stop and remove. Only songs from that download should leave Player and DJ.
4. Check that the playlist is still on the server and your other downloads still play.

## Changes

Android now offers to stop and clear songs from the selected download before removing it. This includes paused songs, queued songs and tracks remembered by DJ. Background sync cannot use this button. If removal is blocked, the explanation stays on screen.

## Server

Windows and Linux server packages are included.

## Client

Basic and Full ZIPs are separate downloads for Windows and Linux. Android build 104 includes Lite and Full.

## Add-ons

The Android companion apps are included. Private provider ZIPs are separate.
