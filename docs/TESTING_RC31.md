# Try the RC31 Library changes

RC31 adds a direct route to your home servers' playlists on Windows and Linux. It also includes matching Android and server packages. The Android screen layouts are unchanged in this release.

## Desktop

1. Open **Library → Server playlists**. Saved servers stay visible here. Select **Browse playlists** beside the server you want.
2. Search for a playlist, then choose **Open playlist**. Its song list opens without starting playback.
3. Choose **Send to Player** for listening or **Send to DJ** for mixing. Press Play when ready.
4. To save the selected playlist on this computer, choose **Download offline**. Playlist sync is on this same page.
5. Open **Analyze Music** and check the music folder printed above the counts. Your ordinary profile should show your own library, rather than an installer test song.

**On this computer** returns to local playlists. **Sources** is for choosing music folders.

## Verification and limits

Windows and Linux desktop/server builds, native Library contracts, Android interaction/native audio checks and Windows fresh-install fixtures are recorded in the release's `FULL-RELEASE-VERIFICATION.json`. The final desktop binary was rendered at normal and narrow sizes.

The updated household Windows app was checked with OFFICECOMP: 12 playlists synchronized, searching edm opened its 498-song list, and Player/DJ destinations appeared. The NAS collection still contained 18,143 indexed files. Playback stayed paused during this navigation check.

This check does not establish physical phone playback, every speaker's compatibility or a complete listening test. Household servers and phones receive the release through their normal updates; no USB installation was performed for RC31.
