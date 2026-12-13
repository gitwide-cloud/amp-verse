# Next phone test batch

Owner direction: finish the source fixes and checks already underway, then this
batch, in order. This adds to the improvement queue. Codex owns the items here;
other Claude app-side work stays separate.

RC48 is already published and immutable. Use the next unused RC (expected RC49,
Android93, verify before bumping), rather than replacing published downloads.
The owner signs this batch's Android packages himself. No new signing keys,
password entry, owner media changes or D: storage.

## Build order

1. Remote card update PR186: merged after Android beta passed. Includes status
   colors and words, connection details, simpler labels and no explainer card.
2. Playlist contents: tapping a server/offline playlist opens it without playing.
   Header actions: Play, Play in DJ, Edit, Manage. List title, artist, duration and
   downloaded state. Smart matches have checkboxes using the canonical excluded
   list; unchecked songs stay grey and visible. Offline changes queue for sync.
   Regular lists support add/remove and drag reorder. Titles never show paths;
   the Library song count explains downloaded playlist tracks.
3. Remaining Remote design: Remote control password dialog with owner-specified
   text, Save/Delete password/Cancel and show/hide; separate Allow remote control
   switch. Confirm once before removing protection from enabled controls. Server
   management stays in Remote Control. Use plain language throughout.
4. Android Downloader: build amp-downloader/android-plugin, sign with the base
   app's historical identity, publish its APK and include downloader in the Android
   module catalog through package_android_modules.py. Verify Discover, install,
   update and opening from Add-ons and Lab.
5. Re-analyse library on desktop/server: all songs or a playlist/folder, preview
   count and estimate with Cancel. Replace generated analysis only; retain manual
   cues, reviewed grids, tags, playlists and dislikes. Never delete the DJ folder.
6. Merge each qualified task PR, run combined-source release checks, prepare the
   owner's Android signing step, then publish the test release through the updater.

The new section model is not enabled by this batch. Task7 production worker/model
integration and musical accuracy remain separate. Preserve the model memory
warning and the honest19/21 real-music loudness result until they actually pass.

## Five owner checks after installation (not yet performed)

- Open an offline/server playlist without starting audio; try Play and Play in DJ.
- Uncheck a Smart song, confirm it stays grey and is skipped; reconnect and verify
  the same exclusion elsewhere. Restore it by checking it again.
- Add, remove and drag a regular playlist entry; confirm titles, saved order and
  the Library's downloaded-song count remain clear after reopening.
- Check Remote cards and the remote-control switch/password dialog. Cancel must
  retain settings; deleting an enabled password asks once.
- Find and install/update Downloader in Add-ons; open it there and from Lab.

Also verify Re-analyse on a disposable test library with manual cues/reviewed grid
snapshots, preserving those records. No claim that owner playback or devices
were tested merely because compilation or screenshots pass.

After this release: follow CODEX-TASKS.md when available; Batch2 two-way/offline
sync, phone dislikes and Sync to server switch, then Task7 production integration.
