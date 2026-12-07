# Preserve explicitly reviewed grids during automatic publication

Task6 integration review found a shared automatic-analysis protection gap.
The Library recognizes grid_reviewed:true independently of manual_override,
manual_cues or analysis.reviewed. Publication previously checked only those
other markers, allowing an automatic worker to replace a grid still displayed
as Reviewed. Extend the existing proposal path to the explicit grid marker.
No new writer or preparation route is introduced; explicit user saves remain
unchanged. Both filename and registered storage continue through save_record.

Regression uses an isolated audio fixture and covers a review already present
when work begins and a review saved while work is in progress. It verifies
active tempo/offset/cue/regions and source bytes remain unchanged, with one
attributable proposal carrying the automatic tempo. No owner files are read.
The real red run (features analysis enabled) failed exactly120→128BPM:
Build/beat-this-export/reviewed-grid-red-analysis.log, exit101. Initial default-
feature invocation ran0tests and is not qualification. Green:356core tests passed with analysis enabled,5explicitly ignored;
strict all-target core Clippy passed. Both review timing cases passed through
actual claimed publication. Fresh independent Spec/Standards reviews reported
no findings. This follow-up is separate from the fixed RC38 candidate.
