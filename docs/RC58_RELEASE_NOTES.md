## Not in this build yet

- Festival uses the live vocal stem to keep short, loud calls. It cannot understand the words, so it may let a sung syllable through or miss a shout. During warm-up or if separation is unavailable you may hear the original mix.
- The new mixing controls are for desktop Full. Android gets the matching release build.
- Physical Google Cast and DLNA timing together is still unverified. A muted test paired a Google speaker with a simulated DLNA receiver.
- Section suggestions still need human review. The eight-fold experiment previously reached 2.13 GB near its 2 GiB limit. Keep at least 4 GiB free. No automatic library-wide changes.

## What to test

1. In desktop Full choose a playlist and turn on Auto Mix. Try a fresh start a few times. Shuffle first song starts on by default.
2. With Auto Mix off, load a song on deck B, then turn it on. Repeat on deck A. Your choice should play first.
3. Install Live stems, select Festival and listen for short calls over the beat. Compare with Balanced.
4. Install the section pack. In Library choose Re-analyse library, select a small test folder of analysed MP3s and turn on Use installed section engine. Check the suggestions and listen to any marked Check by ear.
5. Run the same selection again. Matching results should be reused. Check your cues and reviewed grid before accepting any suggestions.

## Changes

Auto Mix shuffles the first eligible song while keeping playlist order for later handoffs unless you choose shuffle. A staged song or request takes priority. Festival uses the separated vocal audio to reduce long phrases while leaving the beat and instruments alone.

Section analysis skips matching results for the same audio and model. Accepting the sections keeps the model information alongside the section map. Linux limits memory fragmentation in the separator without raising the memory limit.

## Server

Windows and Linux server packages are included.

## Client

Basic and Full ZIPs are separate downloads for Windows and Linux. Keep FFmpeg and FFprobe installed. Android build 102 includes Lite and Full.

## Add-ons

Install Live stems and the section pack for detailed analysis. Private provider ZIPs are separate.
