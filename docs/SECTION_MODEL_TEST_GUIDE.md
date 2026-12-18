# Trying the optional section engine

You do not need to prepare annotations or understand music theory to help test.
The new engine suggests names such as Intro, Verse and Chorus. Those suggestions
can be wrong; your existing cues and reviewed beat grid stay active.

## Before starting

RC57 Full can run section suggestions on one song or a whole selection. Open the
Install folder in the Full download to find the section pack for your computer.
Use the matching Live stems files in the Full package. Install only official
model packs, because they contain executable code.

## Try a selection

Install the pack as described below. Open Library → Re-analyse library, choose a
small folder or playlist of previously analysed songs, and select Use installed
section engine. The engine handles one song at a time. Leave at least 4 GiB
available. Stop the queue to cancel. Existing preparation stays active until you
review and accept a suggestion. Reopen each song to review its new suggestions.

## Try one song

1. In Library, choose a familiar MP3 shorter than 5 minutes 27 seconds. A song
   with a clear introduction and chorus is a useful first choice.
2. Open its preparation view. Run ordinary Analyze track first if it has not
   been analyzed by the current energy engine. Finish any pending review and
   save your choices before requesting another suggestion.
3. Expand Optional section model, choose the downloaded `.ampmodel`, and press
   Install selected pack. This verifies files; it does not analyze your music.
4. Press Suggest song sections. It may take several minutes. Cancel optional
   analysis stops the job without applying its suggestions.
5. Expand Section suggestion. It lists each suggested section's name, start/end
   times and confidence. Bar count unknown is expected without a reviewed
   variable downbeat grid; it is not a reason to guess a count.
6. Listen in the existing preview controls. Note whether the named section starts
   where you would expect. A useful report is: “Song name, chorus actually starts
   at 1:02, suggestion says 0:54.” Saying “this sounds right” is useful too.

You can leave everything as a suggestion. To use a result, choose Review this
section suggestion, then Use suggested energy profile, and finally Save
preparation. That is an explicit change to AMP's saved analysis. It keeps your
manual cues and reviewed beat grid; it does not rewrite the MP3 or its tags.

## What to report

- Song name and the release number.
- A wrong label or time, or a section that was missed.
- Whether Cancel, model refresh or rollback failed, including the visible message.
- Whether playback paused or became choppy while analyzing.

There is no need to check 20 songs in one sitting. Two or three familiar songs
are enough to start. Keep uncertain suggestions unapproved.

## Current limits

This first integration runs on desktop with separate optional models. It needs
at least 4 GiB available memory and the installed audio tools. Longer MP3s and a
source-duration disagreement are reported without truncation or changing your
active preparation. Generated full-capacity source checks passed on Windows and
Linux; that does not prove musical accuracy. RC50 does not include the later EDM
hints or configurable section colors now merged on main. Accuracy across your
library and listening checks remain open.
