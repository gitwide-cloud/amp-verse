# RC51 testing guide

RC51 adds the merged desktop section hints and configurable section colors.
Android should show build 95. It does not automatically re-analyze your library
or complete fluid key, phrase-aware Auto Mix or the advanced DJ tricks.

## Five quick checks

1. **Update normally:** install RC51 through Add-ons & Updates. Confirm your
   library, playlists, cues and paired servers remain available. No manual
   deletion of library data is needed.
2. **Try section suggestions:** install Live stems and the matching official
   `amp-sections` pack, then open Library preparation for a familiar MP3 shorter
   than 5 minutes 27 seconds. Finish ordinary analysis and pending review first;
   press Suggest song sections. It should produce a proposal without changing
   your active cues or reviewed grid. Cancel must leave them intact.
3. **Read the hints:** Build, Drop or Pre-chorus may appear with a reason when
   measured evidence supports them. Original model labels remain separate.
   Missing hints and unknown bar counts can be valid; report wrong timings or
   labels rather than approving uncertain suggestions.
4. **Choose section colors:** Settings → Appearance → Section colors. Change
   a color and check overview/zoom/preparation strips. Save, reopen the app and
   check it stayed. Revert returns to saved colors; Reset previews defaults.
   Smaller windows scroll; short strips retain full hover details.
5. **Playback and sync:** play a familiar list on desktop and the updated
   phone. Check cues, exclusions and normal mixing still work. Report a song
   name and approximate time for a pause, volume jump or bad section boundary.

Use the section listening guide for optional feedback. Two or three familiar
songs are enough; no annotations or music-theory knowledge are required.

## What remains open

The section model is an optional desktop preview, requiring at least 4 GiB
available memory and installed audio tools. Android reads the shared profile;
it does not run the neural job. MP3s longer than 327.68 seconds are rejected
without truncation. Generated capacity tests do not prove musical accuracy.

The key-scoring extraction preserves existing whole-track results; it is only
groundwork for a future key timeline. Fluid-key timelines, phrase-aware Auto Mix
and advanced tricks are not completed by RC51. Real-song loudness remains 19/21;
thresholds were not changed. Physical/LAN listening and endurance checks remain
separate from CI. The prior eight-fold export reached 2,132,500,480 bytes near
the unchanged 2 GiB inference ceiling; native separation retains its 3 GiB limit.
