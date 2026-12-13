# RC50 testing guide

RC50 is a test update with an optional desktop song-section analysis preview.
It does not automatically re-analyze your library. No annotations are needed.
Use these steps after RC50 is published and you have updated through the normal
updater. Android should show build 94.

## Get the optional section pack

Install Live stems from Add-ons, then download the section pack for your computer
from the RC50 release:

- [Windows section pack](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.50/amp-sections-0.1.0-windows-x64.ampmodel)
- [Linux section pack](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.50/amp-sections-0.1.0-linux-x64.ampmodel)

These are separate from the existing `amp-structure` beat-model packs. In Library,
select a song, open its preparation view, expand Optional section model, choose
the downloaded file, and install it. Installation checks files; it never starts
music or analysis.

## Five quick checks

1. **Suggest sections:** choose a familiar MP3 shorter than 5 minutes 27 seconds.
   Run ordinary Analyze track first if needed, finish any pending review and
   save. Press Suggest song sections. The job should finish with a section
   suggestion while your active cues and beat grid remain unchanged.
2. **Read and listen:** expand the suggestion. Check names such as Intro, Verse
   and Chorus against the preview. Report a song name and approximate time for
   a wrong label or boundary. Unknown bar counts are expected without a reviewed
   variable downbeat grid.
3. **Cancel:** try another suggestion and press Cancel optional analysis. It
   should return control without applying sections or deleting your cues.
4. **Use a result only if you want to:** Review this section suggestion stages
   it for review. Use suggested energy profile, then Save preparation applies
   the choice. Manual cues and reviewed grids should remain intact. The MP3
   and its tags are not rewritten. You can leave uncertain results unapproved.
5. **Refresh and compatibility:** reopen the app and refresh the installed model.
   If a previous model exists, rollback should select it without changing songs.
   After a normal playlist sync, check playback and Auto Mix on the updated phone.
   Note any unexpected pause, missing metadata or volume jump.

Two or three familiar songs are enough to begin. More listening tips are in
`SECTION_MODEL_TEST_GUIDE.md`; there is no need to prepare a marked-up song set.

## Limits to keep in mind

The optional neural job currently runs on desktop, needs at least 4 GiB available
memory, and supports MP3s up to 327.68 seconds. It may take several minutes. The
base app and Android do not gain a bundled neural runtime; Android can read the
shared version-3 section profile after updating.

Generated full-length checks passed on Windows and Linux under unchanged worker
limits. They do not establish musical accuracy across your library. EDM-specific
build/drop labels, section colors and phrase-aware Auto Mix are still open. The
real-music loudness result remains 19/21; report what you hear rather than assuming
the two remaining cases are solved.
