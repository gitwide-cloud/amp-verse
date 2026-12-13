# Section colors

Open Settings → Appearance → Section colors. Choose colors for functional labels
and Build, Drop and Pre-chorus hints. Changes preview across the app's windows;
Save colors keeps them after restart. Revert changes returns to the last saved
palette. Reset colors previews the defaults and still needs Save.

The same preference colors the DJ overview, zoomed section strips and preparation
sections. Observed bar counts appear with the label when known. Narrow strips
retain hover details rather than inventing a count. Legacy sections without a
functional label keep their existing colors. The RGB audio waveform remains a
separate option; no playback, analysis or library data changes.

Preferences are loaded once per app context, with no frame-by-frame file reads.
Saving uses the existing appearance folder, a bounded JSON document and atomic
replacement. Read/write failures are visible in Appearance; malformed saved
preferences are not automatically rewritten. The source regression fixtures use
temporary settings and generated music, never the owner's real preferences.
